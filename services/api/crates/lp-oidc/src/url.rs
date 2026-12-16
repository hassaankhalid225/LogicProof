//! A deliberately small URL type: only absolute `https://` URLs (and, for the relying party's
//! own redirect URI, `http://` on a loopback host), ASCII only, no user info, no fragment.
//! Anything else is refused, so a metadata document cannot point the client at a `file:`,
//! `http:` or credential-carrying URL (OIDC-03 in `DESIGN_NOTES.md`).

use std::fmt;
use std::net::IpAddr;

/// Longest URL accepted (bytes).
pub const MAX_URL_BYTES: usize = 2048;

/// A parsed absolute URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Url {
    raw: String,
    tls: bool,
    host: String,
    port: u16,
    path_query: String,
}

impl Url {
    /// Parses an `https://` URL.
    ///
    /// # Errors
    /// A message naming the rule broken.
    pub fn https(s: &str) -> Result<Self, String> {
        Self::parse(s, false)
    }

    /// Parses an `https://` URL, or an `http://` URL whose host is a loopback address or
    /// `localhost` (the relying party's own redirect URI on a single host).
    ///
    /// # Errors
    /// A message naming the rule broken.
    pub fn https_or_loopback_http(s: &str) -> Result<Self, String> {
        Self::parse(s, true)
    }

    fn parse(s: &str, loopback_http: bool) -> Result<Self, String> {
        if s.len() > MAX_URL_BYTES {
            return Err("URL longer than 2048 bytes".to_owned());
        }
        if !s.bytes().all(|b| b.is_ascii_graphic()) {
            return Err("URL with spaces, control or non-ASCII characters".to_owned());
        }
        if s.contains('#') {
            return Err("URL with a fragment".to_owned());
        }
        let (tls, rest) = if let Some(r) = s.strip_prefix("https://") {
            (true, r)
        } else if let Some(r) = s.strip_prefix("http://") {
            (false, r)
        } else {
            return Err("URL must start with https://".to_owned());
        };
        let end = rest.find(['/', '?']).unwrap_or(rest.len());
        let (authority, tail) = rest.split_at(end);
        if authority.contains('@') {
            return Err("URL with user information".to_owned());
        }
        let (host, port) = split_host_port(authority)?;
        let port = port.unwrap_or(if tls { 443 } else { 80 });
        if !(tls || loopback_http && is_loopback(&host)) {
            return Err("URL must use https (http only for a loopback redirect URI)".to_owned());
        }
        let path_query = if tail.is_empty() {
            "/".to_owned()
        } else if tail.starts_with('?') {
            format!("/{tail}")
        } else {
            tail.to_owned()
        };
        Ok(Self {
            raw: s.to_owned(),
            tls,
            host,
            port,
            path_query,
        })
    }

    /// The URL as given.
    pub fn as_str(&self) -> &str {
        &self.raw
    }

    /// `true` for `https`.
    pub fn is_tls(&self) -> bool {
        self.tls
    }

    /// Host name or IP literal, lower case, without brackets.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Port (default 443 / 80).
    pub fn port(&self) -> u16 {
        self.port
    }

    /// `host:port` in lower case (IPv6 in brackets), for allow-list comparison.
    pub fn authority(&self) -> String {
        authority_of(&self.host, self.port)
    }

    /// Path and query, starting with `/`.
    pub fn path_query(&self) -> &str {
        &self.path_query
    }

    /// The host as an IP address, if it is one.
    pub fn ip(&self) -> Option<IpAddr> {
        self.host.parse().ok()
    }

    /// This URL with `params` appended to its query (form-encoded).
    pub fn with_query(&self, params: &[(&str, &str)]) -> String {
        let mut s = self.raw.clone();
        let mut sep = if s.contains('?') {
            if s.ends_with('?') || s.ends_with('&') {
                ""
            } else {
                "&"
            }
        } else {
            "?"
        };
        for (k, v) in params {
            s.push_str(sep);
            s.push_str(&form_encode(k));
            s.push('=');
            s.push_str(&form_encode(v));
            sep = "&";
        }
        s
    }
}

impl fmt::Display for Url {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.raw)
    }
}

/// `host:port`, IPv6 literals in brackets, lower case.
pub fn authority_of(host: &str, port: u16) -> String {
    if host.contains(':') {
        format!("[{}]:{port}", host.to_ascii_lowercase())
    } else {
        format!("{}:{port}", host.to_ascii_lowercase())
    }
}

fn is_loopback(host: &str) -> bool {
    host == "localhost" || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

fn split_host_port(authority: &str) -> Result<(String, Option<u16>), String> {
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        let (h, after) = rest
            .split_once(']')
            .ok_or_else(|| "URL with an unclosed IPv6 bracket".to_owned())?;
        if h.parse::<std::net::Ipv6Addr>().is_err() {
            return Err("URL with an invalid IPv6 address".to_owned());
        }
        let port = match after {
            "" => None,
            p => Some(
                p.strip_prefix(':')
                    .ok_or_else(|| "URL with text after the IPv6 address".to_owned())?,
            ),
        };
        (h.to_ascii_lowercase(), port)
    } else {
        let (h, p) = match authority.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (authority, None),
        };
        if h.is_empty()
            || h.len() > 253
            || !h
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
            || h.starts_with(['.', '-'])
        {
            return Err("URL with an invalid host name".to_owned());
        }
        (h.to_ascii_lowercase(), p)
    };
    let port = match port {
        None => None,
        Some(p) => {
            if p.is_empty() || p.len() > 5 || !p.bytes().all(|b| b.is_ascii_digit()) {
                return Err("URL with an invalid port".to_owned());
            }
            match p.parse::<u16>() {
                Ok(0) | Err(_) => return Err("URL with an invalid port".to_owned()),
                Ok(n) => Some(n),
            }
        }
    };
    Ok((host, port))
}

/// `application/x-www-form-urlencoded` encoding of one name or value (RFC 6749 Appendix B):
/// unreserved characters stay, a space becomes `+`, every other byte becomes `%XX`.
pub fn form_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(char::from(b));
            }
            b' ' => out.push('+'),
            _ => {
                const HEX: &[u8; 16] = b"0123456789ABCDEF";
                out.push('%');
                out.push(char::from(HEX[usize::from(b >> 4)]));
                out.push(char::from(HEX[usize::from(b & 15)]));
            }
        }
    }
    out
}

/// A form-encoded body from name/value pairs.
pub fn form_body(params: &[(&str, &str)]) -> String {
    params
        .iter()
        .map(|(k, v)| format!("{}={}", form_encode(k), form_encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

#[cfg(test)]
#[allow(clippy::similar_names, reason = "tests")]
mod tests {
    use super::*;

    #[test]
    fn https_urls() {
        let u =
            Url::https("https://idp.example/realms/a/.well-known/openid-configuration").unwrap();
        assert_eq!(u.host(), "idp.example");
        assert_eq!(u.port(), 443);
        assert_eq!(u.authority(), "idp.example:443");
        assert_eq!(u.path_query(), "/realms/a/.well-known/openid-configuration");
        let u = Url::https("https://IDP.example:8443?x=1").unwrap();
        assert_eq!(u.authority(), "idp.example:8443");
        assert_eq!(u.path_query(), "/?x=1");
        let u = Url::https("https://[::1]:9000/a").unwrap();
        assert_eq!(u.authority(), "[::1]:9000");
        assert!(u.ip().is_some());
        let u = Url::https("https://127.0.0.1:9000").unwrap();
        assert_eq!(u.path_query(), "/");
    }

    #[test]
    fn refused_urls() {
        for bad in [
            "http://idp.example/",
            "file:///etc/passwd",
            "https://user:pw@idp.example/",
            "https://idp.example/#frag",
            "https://idp.example:0/",
            "https://idp.example:99999/",
            "https://idp.example:/",
            "https:///path",
            "https://idp example/",
            "https://idp.exämple/",
            "https://[::1/",
            "https://[nonsense]/",
            "https://-idp.example/",
            "//idp.example/",
        ] {
            assert!(Url::https(bad).is_err(), "{bad}");
        }
        assert!(Url::https(&format!("https://a.example/{}", "x".repeat(MAX_URL_BYTES))).is_err());
    }

    #[test]
    fn loopback_http_only_for_redirects() {
        assert!(Url::https("http://127.0.0.1:8080/cb").is_err());
        assert!(Url::https_or_loopback_http("http://127.0.0.1:8080/cb").is_ok());
        assert!(Url::https_or_loopback_http("http://localhost/cb").is_ok());
        assert!(Url::https_or_loopback_http("http://[::1]:1/cb").is_ok());
        assert!(Url::https_or_loopback_http("http://logicproof.example/cb").is_err());
        assert!(Url::https_or_loopback_http("http://127.0.0.1.example/cb").is_err());
    }

    #[test]
    fn query_and_form_encoding() {
        assert_eq!(form_encode("a b&c=d/é~"), "a+b%26c%3Dd%2F%C3%A9~");
        let u = Url::https("https://idp.example/auth").unwrap();
        assert_eq!(
            u.with_query(&[("a", "1"), ("b", "x y")]),
            "https://idp.example/auth?a=1&b=x+y"
        );
        let u = Url::https("https://idp.example/auth?p=q").unwrap();
        assert_eq!(
            u.with_query(&[("a", "1")]),
            "https://idp.example/auth?p=q&a=1"
        );
        assert_eq!(form_body(&[("k", "v w"), ("x", "")]), "k=v+w&x=");
    }
}
