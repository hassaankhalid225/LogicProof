//! A minimal HTTPS/1.1 client for the three requests of a relying party (discovery document,
//! JWK set, token endpoint). It exists so that `lp-server` links no general-purpose HTTP client
//! (`deny.toml` bans them, NFR-030): every request goes to an allow-listed `host:port` of the
//! configured identity provider, over TLS (rustls, the system trust store or a configured CA
//! file), with a time limit for the whole exchange and a size limit for the response.
//!
//! Deliberately left out: redirects (a 3xx is an error), proxies, compression, keep-alive,
//! HTTP/2, cookies. One request per connection (`Connection: close`).

use std::sync::Arc;
use std::time::Duration;

use rustls_pki_types::ServerName;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;

use crate::url::Url;

/// Largest response head (status line and headers) accepted, in bytes.
pub const MAX_HEAD_BYTES: usize = 16 * 1024;
/// Most response headers parsed.
const MAX_HEADERS: usize = 64;

/// A failed request. The text never contains request bodies, secrets or tokens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpError(pub String);

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// A response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    /// Status code.
    pub status: u16,
    /// `Content-Type` value (lower case, parameters kept), if any.
    pub content_type: Option<String>,
    /// Body (de-chunked).
    pub body: Vec<u8>,
}

impl Response {
    /// `true` if the content type is JSON (`application/json` or `application/*+json`).
    pub fn is_json(&self) -> bool {
        self.content_type.as_deref().is_some_and(|c| {
            let mime = c.split(';').next().unwrap_or("").trim();
            mime == "application/json"
                || (mime.starts_with("application/") && mime.ends_with("+json"))
        })
    }
}

/// The client: TLS settings, limits and the hosts it may reach.
#[derive(Clone)]
pub struct HttpClient {
    tls: Arc<rustls::ClientConfig>,
    timeout: Duration,
    max_body: usize,
    allowed: Vec<String>,
}

impl std::fmt::Debug for HttpClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpClient")
            .field("timeout", &self.timeout)
            .field("max_body", &self.max_body)
            .field("allowed", &self.allowed)
            .finish_non_exhaustive()
    }
}

/// Trust anchors: the operating system's store, or only the certificates of a PEM file.
#[derive(Debug, Clone)]
pub enum Trust {
    /// The platform's trust store (`rustls-native-certs`).
    System,
    /// Only these CA certificates (DER), e.g. a site CA for an on-premises identity provider.
    Only(Vec<Vec<u8>>),
}

impl HttpClient {
    /// A client that may reach only `allowed` (`host:port`, lower case).
    ///
    /// # Errors
    /// No usable trust anchor, or the TLS settings cannot be built.
    pub fn new(
        trust: &Trust,
        timeout: Duration,
        max_body: usize,
        allowed: Vec<String>,
    ) -> Result<Self, HttpError> {
        let mut roots = rustls::RootCertStore::empty();
        match trust {
            Trust::System => {
                let found = rustls_native_certs::load_native_certs();
                let (added, _ignored) = roots.add_parsable_certificates(found.certs);
                if added == 0 {
                    return Err(HttpError(
                        "no trust anchors in the system store; set sso.ca_file".to_owned(),
                    ));
                }
            }
            Trust::Only(certs) => {
                for c in certs {
                    roots
                        .add(rustls_pki_types::CertificateDer::from(c.clone()))
                        .map_err(|e| HttpError(format!("ca_file: {e}")))?;
                }
                if roots.is_empty() {
                    return Err(HttpError("ca_file holds no certificate".to_owned()));
                }
            }
        }
        let provider = Arc::new(ring_provider());
        let tls = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| HttpError(format!("TLS settings: {e}")))?
            .with_root_certificates(roots)
            .with_no_client_auth();
        Ok(Self {
            tls: Arc::new(tls),
            timeout,
            max_body,
            allowed,
        })
    }

    /// `true` if `url` is https and its `host:port` is allowed.
    pub fn allows(&self, url: &Url) -> bool {
        url.is_tls() && self.allowed.contains(&url.authority())
    }

    /// `GET url` with `Accept: application/json`.
    ///
    /// # Errors
    /// Not allowed, connection, TLS, time or size limit, or a malformed response.
    pub async fn get(&self, url: &Url) -> Result<Response, HttpError> {
        self.request("GET", url, &[("Accept", "application/json")], None)
            .await
    }

    /// `POST url` with a form-encoded body and extra headers.
    ///
    /// # Errors
    /// As [`HttpClient::get`].
    pub async fn post_form(
        &self,
        url: &Url,
        headers: &[(&str, &str)],
        body: &str,
    ) -> Result<Response, HttpError> {
        let mut h = vec![
            ("Accept", "application/json"),
            ("Content-Type", "application/x-www-form-urlencoded"),
        ];
        h.extend_from_slice(headers);
        self.request("POST", url, &h, Some(body.as_bytes())).await
    }

    async fn request(
        &self,
        method: &str,
        url: &Url,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<Response, HttpError> {
        if !self.allows(url) {
            return Err(HttpError(format!(
                "{} is not the configured identity provider (allowed: {})",
                url.authority(),
                self.allowed.join(", ")
            )));
        }
        tokio::time::timeout(self.timeout, self.exchange(method, url, headers, body))
            .await
            .map_err(|_| {
                HttpError(format!(
                    "{} did not answer within {} s",
                    url.authority(),
                    self.timeout.as_secs()
                ))
            })?
    }

    async fn exchange(
        &self,
        method: &str,
        url: &Url,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<Response, HttpError> {
        let who = url.authority();
        let tcp = TcpStream::connect((url.host(), url.port()))
            .await
            .map_err(|e| HttpError(format!("{who}: connect: {e}")))?;
        let _ = tcp.set_nodelay(true);
        let name = ServerName::try_from(url.host().to_owned())
            .map_err(|e| HttpError(format!("{who}: server name: {e}")))?;
        let connector = tokio_rustls::TlsConnector::from(Arc::clone(&self.tls));
        let mut tls = connector
            .connect(name, tcp)
            .await
            .map_err(|e| HttpError(format!("{who}: TLS: {e}")))?;
        let host_header = if url.port() == 443 {
            if url.host().contains(':') {
                format!("[{}]", url.host())
            } else {
                url.host().to_owned()
            }
        } else {
            url.authority()
        };
        let mut req = format!(
            "{method} {} HTTP/1.1\r\nHost: {host_header}\r\nUser-Agent: LogicProof-OIDC\r\nConnection: close\r\n",
            url.path_query()
        );
        for (k, v) in headers {
            req.push_str(k);
            req.push_str(": ");
            req.push_str(v);
            req.push_str("\r\n");
        }
        if let Some(b) = body {
            req.push_str("Content-Length: ");
            req.push_str(&b.len().to_string());
            req.push_str("\r\n");
        }
        req.push_str("\r\n");
        let mut out = zeroize::Zeroizing::new(req.into_bytes());
        if let Some(b) = body {
            out.extend_from_slice(b);
        }
        tls.write_all(&out)
            .await
            .map_err(|e| HttpError(format!("{who}: write: {e}")))?;
        tls.flush()
            .await
            .map_err(|e| HttpError(format!("{who}: write: {e}")))?;
        drop(out);
        let limit = MAX_HEAD_BYTES.saturating_add(self.max_body);
        let mut buf: Vec<u8> = Vec::with_capacity(8192);
        let mut chunk = [0u8; 8192];
        loop {
            if let Some(r) = parse_response(&buf, self.max_body, false)? {
                return Ok(r);
            }
            let n = match tls.read(&mut chunk).await {
                Ok(n) => n,
                // The peer closed without TLS close_notify. An attacker on the path can cause
                // that, so the connection end cannot delimit a body: only a response whose
                // framing (Content-Length or chunked) is already complete is used
                // (internal review OIDC-R-01, truncation).
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    return finish_unclean(&buf, self.max_body, &who);
                }
                Err(e) => return Err(HttpError(format!("{who}: read: {e}"))),
            };
            if n == 0 {
                return parse_response(&buf, self.max_body, true)?
                    .ok_or_else(|| HttpError(format!("{who}: response cut off")));
            }
            buf.extend_from_slice(chunk.get(..n).unwrap_or_default());
            if buf.len() > limit {
                return Err(HttpError(format!(
                    "{who}: response larger than {} bytes",
                    self.max_body
                )));
            }
        }
    }
}

/// The response after a connection end without TLS `close_notify`: complete only if its own
/// framing says so (a body delimited by the connection end could be truncated).
///
/// # Errors
/// The response is incomplete or malformed.
pub fn finish_unclean(buf: &[u8], max_body: usize, who: &str) -> Result<Response, HttpError> {
    parse_response(buf, max_body, false)?.ok_or_else(|| {
        HttpError(format!(
            "{who}: connection closed without TLS close_notify before the response was complete"
        ))
    })
}

/// rustls with the *ring* provider. rustls 0.23.48 deprecated it because *ring* has no
/// post-quantum key exchange; the alternative provider (aws-lc-rs) carries the OpenSSL licence,
/// which is not on the allow-list (`deny.toml`). Recorded in ADR-0041; revisit when *ring* or a
/// permissively licensed provider offers ML-KEM.
#[allow(
    deprecated,
    reason = "ADR-0041: ring provider until a permissive PQ provider exists"
)]
pub fn ring_provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

/// Parses a complete response from `buf`. `Ok(None)`: more bytes are needed. `eof`: the peer
/// closed the connection (a body without length ends there).
///
/// # Errors
/// Malformed head, unsupported framing, or a body over `max_body`.
pub fn parse_response(
    buf: &[u8],
    max_body: usize,
    eof: bool,
) -> Result<Option<Response>, HttpError> {
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut res = httparse::Response::new(&mut headers);
    let head_len = match res.parse(buf) {
        Ok(httparse::Status::Complete(n)) => n,
        Ok(httparse::Status::Partial) => {
            if buf.len() > MAX_HEAD_BYTES {
                return Err(HttpError("response head too large".to_owned()));
            }
            if eof {
                return Err(HttpError("response cut off in the head".to_owned()));
            }
            return Ok(None);
        }
        Err(e) => return Err(HttpError(format!("malformed response: {e}"))),
    };
    if head_len > MAX_HEAD_BYTES {
        return Err(HttpError("response head too large".to_owned()));
    }
    let status = res.code.unwrap_or(0);
    let mut content_length: Option<usize> = None;
    let mut chunked = false;
    let mut content_type = None;
    for h in res.headers.iter() {
        let value = std::str::from_utf8(h.value)
            .map_err(|_| HttpError("non-UTF-8 header".to_owned()))?
            .trim();
        if h.name.eq_ignore_ascii_case("content-length") {
            // RFC 9110 §8.6: 1*DIGIT. `str::parse` would also take a leading `+`.
            if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                return Err(HttpError("bad Content-Length".to_owned()));
            }
            let n: usize = value
                .parse()
                .map_err(|_| HttpError("bad Content-Length".to_owned()))?;
            if content_length.is_some_and(|m| m != n) {
                return Err(HttpError("conflicting Content-Length".to_owned()));
            }
            content_length = Some(n);
        } else if h.name.eq_ignore_ascii_case("transfer-encoding") {
            if value.eq_ignore_ascii_case("chunked") {
                chunked = true;
            } else {
                return Err(HttpError(format!(
                    "unsupported Transfer-Encoding {value:?}"
                )));
            }
        } else if h.name.eq_ignore_ascii_case("content-encoding")
            && !value.eq_ignore_ascii_case("identity")
        {
            return Err(HttpError(format!("unsupported Content-Encoding {value:?}")));
        } else if h.name.eq_ignore_ascii_case("content-type") {
            content_type = Some(value.to_ascii_lowercase());
        }
    }
    if chunked && content_length.is_some() {
        return Err(HttpError("both Content-Length and chunked".to_owned()));
    }
    let rest = buf.get(head_len..).unwrap_or_default();
    let body = if chunked {
        match dechunk(rest, max_body)? {
            Some(b) => b,
            None if eof => return Err(HttpError("chunked body cut off".to_owned())),
            None => return Ok(None),
        }
    } else if let Some(n) = content_length {
        if n > max_body {
            return Err(HttpError(format!("response larger than {max_body} bytes")));
        }
        if rest.len() < n {
            if eof {
                return Err(HttpError("body shorter than Content-Length".to_owned()));
            }
            return Ok(None);
        }
        rest.get(..n).unwrap_or_default().to_vec()
    } else if status == 204 || status == 304 || (100..200).contains(&status) {
        Vec::new()
    } else {
        if !eof {
            return Ok(None);
        }
        if rest.len() > max_body {
            return Err(HttpError(format!("response larger than {max_body} bytes")));
        }
        rest.to_vec()
    };
    Ok(Some(Response {
        status,
        content_type,
        body,
    }))
}

/// Decodes a chunked body. `Ok(None)`: incomplete.
fn dechunk(mut b: &[u8], max_body: usize) -> Result<Option<Vec<u8>>, HttpError> {
    let mut out = Vec::new();
    loop {
        let Some(eol) = b.windows(2).position(|w| w == b"\r\n") else {
            if b.len() > 1024 {
                return Err(HttpError("chunk size line too long".to_owned()));
            }
            return Ok(None);
        };
        let line = std::str::from_utf8(b.get(..eol).unwrap_or_default())
            .map_err(|_| HttpError("bad chunk size".to_owned()))?;
        let size_hex = line.split(';').next().unwrap_or("").trim();
        // RFC 9112 §7.1: chunk-size = 1*HEXDIG (`from_str_radix` would also take a `+`).
        if size_hex.is_empty()
            || size_hex.len() > 8
            || !size_hex.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(HttpError("bad chunk size".to_owned()));
        }
        let size = usize::from_str_radix(size_hex, 16)
            .map_err(|_| HttpError("bad chunk size".to_owned()))?;
        b = b.get(eol + 2..).unwrap_or_default();
        if size == 0 {
            // Trailers are ignored; the connection closes after the response.
            return Ok(Some(out));
        }
        if out.len().saturating_add(size) > max_body {
            return Err(HttpError(format!("response larger than {max_body} bytes")));
        }
        if b.len() < size + 2 {
            return Ok(None);
        }
        out.extend_from_slice(b.get(..size).unwrap_or_default());
        if b.get(size..size + 2) != Some(b"\r\n".as_slice()) {
            return Err(HttpError("chunk not followed by CRLF".to_owned()));
        }
        b = b.get(size + 2..).unwrap_or_default();
    }
}

#[cfg(test)]
#[allow(clippy::similar_names, reason = "tests")]
mod tests {
    use super::*;

    #[test]
    fn content_length_and_partial() {
        let full =
            b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}";
        let r = parse_response(full, 100, false).unwrap().unwrap();
        assert_eq!((r.status, r.body.as_slice()), (200, b"{}".as_slice()));
        assert!(r.is_json());
        assert_eq!(
            parse_response(&full[..full.len() - 1], 100, false).unwrap(),
            None
        );
        assert!(parse_response(&full[..full.len() - 1], 100, true).is_err());
        assert!(parse_response(full, 1, false).is_err());
        assert_eq!(
            parse_response(b"HTTP/1.1 200 OK\r\nCont", 100, false).unwrap(),
            None
        );
    }

    #[test]
    fn chunked_bodies() {
        let r = parse_response(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2;x=y\r\n{\"\r\n3\r\na\":\r\n1\r\n1\r\n0\r\n\r\n",
            100,
            false,
        )
        .unwrap()
        .unwrap();
        assert_eq!(r.body, b"{\"a\":1");
        assert!(r.content_type.is_none());
        // Over the limit, wrong framing, incomplete.
        assert!(
            parse_response(
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nff\r\n",
                10,
                false
            )
            .is_err()
        );
        assert!(
            parse_response(
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\nab\r\n0\r\n\r\n",
                10,
                false
            )
            .is_err()
        );
        assert_eq!(
            parse_response(
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nab",
                10,
                false
            )
            .unwrap(),
            None
        );
        assert!(
            parse_response(
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip\r\n\r\n",
                10,
                true
            )
            .is_err()
        );
        assert!(
            parse_response(
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: 1\r\n\r\n",
                10,
                true
            )
            .is_err()
        );
        assert!(
            parse_response(
                b"HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: 0\r\n\r\n",
                10,
                true
            )
            .is_err()
        );
    }

    #[test]
    fn eof_delimited_and_bad_heads() {
        let r = parse_response(b"HTTP/1.1 200 OK\r\n\r\nabc", 10, true)
            .unwrap()
            .unwrap();
        assert_eq!(r.body, b"abc");
        assert_eq!(
            parse_response(b"HTTP/1.1 200 OK\r\n\r\nabc", 10, false).unwrap(),
            None
        );
        assert!(parse_response(b"NOT HTTP\r\n\r\n", 10, true).is_err());
        assert!(
            parse_response(
                b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\nab",
                10,
                true
            )
            .is_err()
        );
        let big = format!("HTTP/1.1 200 OK\r\nX: {}\r\n", "a".repeat(MAX_HEAD_BYTES));
        assert!(parse_response(big.as_bytes(), 10, false).is_err());
    }

    #[test]
    fn unclean_close_needs_complete_framing() {
        // Internal review OIDC-R-01: without close_notify the connection end may be an
        // attacker's truncation, so an EOF-delimited body is refused...
        assert!(finish_unclean(b"HTTP/1.1 200 OK\r\n\r\n{\"keys\":[]}", 100, "idp").is_err());
        assert!(
            finish_unclean(
                b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\n{}",
                100,
                "idp"
            )
            .is_err()
        );
        // ...while a response complete by its own framing is used.
        let r = finish_unclean(
            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}",
            100,
            "idp",
        )
        .unwrap();
        assert_eq!(r.body, b"{}");
        let r = finish_unclean(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\n{}\r\n0\r\n\r\n",
            100,
            "idp",
        )
        .unwrap();
        assert_eq!(r.body, b"{}");
    }

    #[test]
    fn signed_lengths_are_refused() {
        // Internal review OIDC-R-03: `+` signs were accepted by `str::parse`/`from_str_radix`.
        assert!(
            parse_response(b"HTTP/1.1 200 OK\r\nContent-Length: +2\r\n\r\n{}", 10, true).is_err()
        );
        assert!(parse_response(b"HTTP/1.1 200 OK\r\nContent-Length: \r\n\r\n", 10, true).is_err());
        assert!(
            parse_response(
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n+2\r\n{}\r\n0\r\n\r\n",
                10,
                true
            )
            .is_err()
        );
        let r = parse_response(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n02 ;ext\r\n{}\r\n0\r\n\r\n",
            10,
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(r.body, b"{}");
    }

    proptest::proptest! {
        /// Whatever bytes arrive, parsing ends in a response, a refusal or "need more"; it
        /// never panics, and a body never exceeds the limit.
        #[test]
        fn parse_never_panics(bytes in proptest::collection::vec(proptest::prelude::any::<u8>(), 0..512), eof in proptest::prelude::any::<bool>()) {
            if let Ok(Some(r)) = parse_response(&bytes, 64, eof) {
                proptest::prop_assert!(r.body.len() <= 64);
            }
        }
    }
}
