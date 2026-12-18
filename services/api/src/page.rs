//! Pages that lp-server renders itself, for a person whose browser navigated to an API route
//! (ADR-0062). Today one page: `429 sso.rate-limited` on the anonymous single sign-on routes,
//! which a person reaches by clicking "Sign in with <provider>" (a top-level navigation).
//!
//! - **Browser or API client** ([`wants_html`]): HTML only for a navigation. `Sec-Fetch-Mode:
//!   navigate` decides when the browser sends it (a forbidden request header: scripts cannot
//!   set it, so a `fetch()` always says `cors`, `no-cors` or `same-origin` and keeps the
//!   JSON). Without the header (older browsers), an `Accept` that names `text/html` with a
//!   weight above 0 decides; `*/*` alone does not, so curl and other tools keep the JSON.
//! - **Language** ([`lang_of`]): `Accept-Language`, the highest-weighted range whose primary
//!   subtag is `en` or `de` (on equal weight the earlier one); English otherwise. Texts come
//!   from `locales/*/server.ftl` (embedded, as every lp-i18n text).
//! - **Same answer otherwise**: the same status and `Retry-After`; `Vary` names the request
//!   fields that chose the form; `Cache-Control: no-store` as on every API response.
//! - **Self-contained, strict CSP**: one inline `<style>` block and nothing else (no script,
//!   no image, no font, no external file). The page's own policy ([`page_csp`]) allows that
//!   one block by its SHA-256 and nothing else; every directive is the same as or narrower
//!   than the app policy (`web::CSP`). The security-header middleware keeps it because the
//!   response carries [`OwnCsp`].
//! - **WCAG 2.2 AA**: `lang` on the root, one `h1`, text in paragraphs, a real link back to
//!   sign-in with a visible focus outline, colours from the design tokens (contrast ≥ 4.5:1 in
//!   the light and the dark scheme), no automatic refresh (WCAG 2.2.1/3.2.5: the person
//!   decides when to try again), text that reflows at 320 px and 200 % zoom.

use std::sync::LazyLock;

use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use lp_i18n::{Arg, Lang};

use crate::limit::Scope;

/// A response that brings its own Content-Security-Policy; the security-header middleware
/// sets this value instead of the app policy.
#[derive(Debug, Clone)]
pub(crate) struct OwnCsp(pub(crate) HeaderValue);

/// The page's only style block (hashed into its CSP; change it and the hash follows).
/// Colours: `apps/web/src/styles/tokens.css` (light and dark).
const STYLE: &str = "\
:root{color-scheme:light dark;--bg:#f6f7f9;--surface:#ffffff;--text:#141922;--muted:#465061;--accent:#3a4fd0;--border:#7d8695}
@media (prefers-color-scheme:dark){:root{--bg:#0e1116;--surface:#151a21;--text:#e7eaf0;--muted:#b0b8c5;--accent:#8c9bff;--border:#6b7585}}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--text);font-family:ui-sans-serif,system-ui,\"Segoe UI\",Roboto,\"Helvetica Neue\",Arial,sans-serif;font-size:1rem;line-height:1.5}
main{max-width:36rem;margin:4rem auto;padding:1.5rem 2rem;background:var(--surface);border:1px solid var(--border);border-radius:10px}
.brand{margin:0 0 1rem;color:var(--muted);font-weight:600;letter-spacing:.02em}
h1{margin:0 0 1rem;font-size:1.5rem;line-height:1.25}
p{margin:0 0 1rem}
.code{color:var(--muted);font-size:.875rem}
code{font-family:ui-monospace,Consolas,\"DejaVu Sans Mono\",monospace}
a{color:var(--accent);font-weight:600;text-underline-offset:.15em}
a:focus-visible{outline:3px solid var(--accent);outline-offset:3px;border-radius:2px}
@media (max-width:40rem){main{margin:1rem;padding:1rem}}
";

/// The page's Content-Security-Policy: nothing but its own style block.
pub(crate) fn page_csp() -> &'static str {
    static CSP: LazyLock<String> = LazyLock::new(|| {
        let hash = <base64ct::Base64 as base64ct::Encoding>::encode_string(
            lp_canon::sha256(STYLE.as_bytes()).as_bytes(),
        );
        format!(
            "default-src 'none'; style-src 'sha256-{hash}'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
        )
    });
    &CSP
}

/// The weight of one `;`-parameter list (RFC 9110 §12.4.2) in thousandths: 1000 without `q`,
/// `None` for a malformed `q` (the entry is then ignored).
fn weight(params: &str) -> Option<u16> {
    let mut w = 1000;
    for p in params.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let Some((k, v)) = p.split_once('=') else {
            continue;
        };
        if !k.trim().eq_ignore_ascii_case("q") {
            continue;
        }
        let v = v.trim();
        let (int, frac) = v.split_once('.').unwrap_or((v, ""));
        if frac.len() > 3 || !frac.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let mut thousandths: u16 = 0;
        for (i, b) in frac
            .bytes()
            .chain(std::iter::repeat(b'0'))
            .take(3)
            .enumerate()
        {
            let scale = [100, 10, 1][i];
            thousandths += u16::from(b - b'0') * scale;
        }
        w = match int {
            "0" => thousandths,
            "1" if thousandths == 0 => 1000,
            _ => return None,
        };
    }
    Some(w)
}

/// The values of a list header, split at commas, each as (value, weight).
fn weighted(headers: &HeaderMap, name: header::HeaderName) -> Vec<(&str, u16)> {
    headers
        .get_all(name)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .filter_map(|item| {
            let (value, params) = item.split_once(';').unwrap_or((item, ""));
            Some((value.trim(), weight(params)?))
        })
        .filter(|(v, _)| !v.is_empty())
        .collect()
}

/// `true` when the request is a browser navigation that should get a page, not JSON.
pub(crate) fn wants_html(headers: &HeaderMap) -> bool {
    if let Some(mode) = headers.get("sec-fetch-mode") {
        return mode.as_bytes().eq_ignore_ascii_case(b"navigate");
    }
    weighted(headers, header::ACCEPT)
        .iter()
        .any(|(t, w)| *w > 0 && t.eq_ignore_ascii_case("text/html"))
}

/// The page language from `Accept-Language`: the highest-weighted `en…`/`de…` range (the
/// earlier one on a tie), else English.
pub(crate) fn lang_of(headers: &HeaderMap) -> Lang {
    let mut best: Option<(Lang, u16)> = None;
    for (range, w) in weighted(headers, header::ACCEPT_LANGUAGE) {
        let primary = range.split('-').next().unwrap_or("").to_ascii_lowercase();
        let Some(lang) = Lang::parse(&primary) else {
            continue;
        };
        if w > 0 && best.is_none_or(|(_, bw)| w > bw) {
            best = Some((lang, w));
        }
    }
    best.map_or(Lang::En, |(l, _)| l)
}

/// Escapes text for HTML element content and attribute values.
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

fn t(lang: Lang, id: &str, args: &[(&str, Arg)]) -> String {
    lp_i18n::catalog().map_or_else(|e| format!("[{id}: {e}]"), |c| c.fmt(lang, id, args))
}

/// The HTML of the rate-limit page.
pub(crate) fn rate_limited_html(lang: Lang, retry_after: u64, scope: Scope) -> String {
    let reason = match scope {
        Scope::Source => "server-page-rate-limited-source",
        Scope::Global => "server-page-rate-limited-global",
    };
    let title = esc(&t(lang, "server-page-rate-limited-title", &[]));
    let brand = esc(&t(lang, "server-page-brand", &[]));
    let reason = esc(&t(lang, reason, &[]));
    let retry = esc(&t(
        lang,
        "server-page-rate-limited-retry",
        &[("seconds", Arg::from(retry_after))],
    ));
    let back = esc(&t(lang, "server-page-back-to-sign-in", &[]));
    let help = esc(&t(lang, "server-page-rate-limited-help", &[]));
    let code = esc(&t(
        lang,
        "server-page-error-code",
        &[("code", Arg::from("sso.rate-limited"))],
    ));
    let lang = lang.as_str();
    format!(
        "<!DOCTYPE html>\n<html lang=\"{lang}\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta name=\"robots\" content=\"noindex\">\n<title>{title} – {brand}</title>\n<style>{STYLE}</style>\n</head>\n<body>\n<main>\n<p class=\"brand\">{brand}</p>\n<h1>{title}</h1>\n<p>{reason}</p>\n<p><strong>{retry}</strong></p>\n<p><a href=\"/\">{back}</a></p>\n<p>{help}</p>\n<p class=\"code\">{code}</p>\n</main>\n</body>\n</html>\n"
    )
}

/// `429` as a page: the same status and `Retry-After` as the problem JSON, the page's own CSP.
pub(crate) fn rate_limited(headers: &HeaderMap, retry_after: u64, scope: Scope) -> Response {
    let lang = lang_of(headers);
    let mut res = (
        StatusCode::TOO_MANY_REQUESTS,
        rate_limited_html(lang, retry_after, scope),
    )
        .into_response();
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    h.insert(
        header::CONTENT_LANGUAGE,
        HeaderValue::from_static(lang.as_str()),
    );
    if let Ok(v) = HeaderValue::from_str(&retry_after.to_string()) {
        h.insert(header::RETRY_AFTER, v);
    }
    res.extensions_mut()
        .insert(OwnCsp(HeaderValue::from_static(page_csp())));
    res
}

/// `Vary` of both forms of a response chosen by [`wants_html`] and [`lang_of`].
pub(crate) const VARY: &str = "Accept, Accept-Language, Sec-Fetch-Mode";

#[cfg(test)]
mod tests {
    use super::*;

    fn h(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut m = HeaderMap::new();
        for (k, v) in pairs {
            m.append(
                header::HeaderName::from_bytes(k.as_bytes()).unwrap(),
                HeaderValue::from_str(v).unwrap(),
            );
        }
        m
    }

    #[test]
    fn navigations_get_html_and_api_clients_json() {
        // A browser navigation (Chrome/Firefox/Safari send both headers).
        assert!(wants_html(&h(&[
            ("sec-fetch-mode", "navigate"),
            ("accept", "text/html,application/xhtml+xml,*/*;q=0.8"),
        ])));
        // fetch() from a page: the browser says cors/same-origin, whatever Accept says.
        for mode in ["cors", "same-origin", "no-cors", "websocket"] {
            assert!(!wants_html(&h(&[
                ("sec-fetch-mode", mode),
                ("accept", "text/html")
            ])));
        }
        // No fetch metadata (older browser): Accept decides.
        assert!(wants_html(&h(&[("accept", "text/html, */*;q=0.1")])));
        assert!(wants_html(&h(&[("accept", "TEXT/HTML;q=0.5")])));
        // API clients and tools.
        assert!(!wants_html(&h(&[])));
        assert!(!wants_html(&h(&[("accept", "*/*")])));
        assert!(!wants_html(&h(&[("accept", "application/json")])));
        assert!(!wants_html(&h(&[(
            "accept",
            "application/problem+json, application/json"
        )])));
        // text/html marked not acceptable, or a malformed weight.
        assert!(!wants_html(&h(&[("accept", "text/html;q=0, */*")])));
        assert!(!wants_html(&h(&[("accept", "text/html;q=2")])));
        assert!(!wants_html(&h(&[("accept", "text/html;q=0.0001")])));
    }

    #[test]
    fn the_language_follows_accept_language() {
        let l = |v: &str| lang_of(&h(&[("accept-language", v)]));
        assert_eq!(lang_of(&h(&[])), Lang::En);
        assert_eq!(l("de-DE,de;q=0.9,en;q=0.8"), Lang::De);
        assert_eq!(l("de-AT"), Lang::De);
        assert_eq!(l("en-GB,en;q=0.9,de;q=0.8"), Lang::En);
        // Weights decide, not the order.
        assert_eq!(l("en;q=0.5, de;q=0.7"), Lang::De);
        assert_eq!(l("fr-FR, fr;q=0.9, de;q=0.8, en;q=0.7"), Lang::De);
        // Equal weights: the earlier one.
        assert_eq!(l("de, en"), Lang::De);
        assert_eq!(l("en, de"), Lang::En);
        // Neither language, a wildcard, not acceptable, or malformed: English.
        assert_eq!(l("fr, it"), Lang::En);
        assert_eq!(l("*"), Lang::En);
        assert_eq!(l("de;q=0"), Lang::En);
        assert_eq!(l("de;q=x"), Lang::En);
        assert_eq!(l("DE-de"), Lang::De);
    }

    #[test]
    fn weights_follow_rfc_9110() {
        assert_eq!(weight(""), Some(1000));
        assert_eq!(weight("q=1"), Some(1000));
        assert_eq!(weight("q=1.000"), Some(1000));
        assert_eq!(weight(" q=0.8"), Some(800));
        assert_eq!(weight("Q=0.05"), Some(50));
        assert_eq!(weight("q=0.001"), Some(1));
        assert_eq!(weight("q=0"), Some(0));
        assert_eq!(weight("level=1; q=0.5"), Some(500));
        assert_eq!(weight("q=1.5"), None);
        assert_eq!(weight("q=0.1234"), None);
        assert_eq!(weight("q=.5"), None);
        assert_eq!(weight("q=-0"), None);
    }

    #[test]
    fn the_page_is_self_contained_and_localised() {
        for (lang, title, retry) in [
            (
                Lang::En,
                "Too many sign-in attempts",
                "Try again in 42 seconds.",
            ),
            (
                Lang::De,
                "Zu viele Anmeldeversuche",
                "Versuchen Sie es in 42 Sekunden erneut.",
            ),
        ] {
            let p = rate_limited_html(lang, 42, Scope::Source);
            assert!(p.starts_with("<!DOCTYPE html>"), "{p}");
            assert!(p.contains(&format!("<html lang=\"{lang}\">")), "{p}");
            assert!(p.contains(&format!("<h1>{title}</h1>")), "{p}");
            assert!(p.contains(retry), "{p}");
            assert!(p.contains("<a href=\"/\">"), "{p}");
            assert!(p.contains("sso.rate-limited"), "{p}");
            assert!(!p.contains("[server-page"), "a message is missing: {p}");
            // Nothing loaded from anywhere: no script, no external reference, no inline
            // style attribute (only the hashed block).
            for banned in [
                "<script", "src=", "<link", "url(", "@import", "http:", "https:", "style=",
            ] {
                assert!(!p.contains(banned), "{banned} in {p}");
            }
            assert_eq!(p.matches("<style>").count(), 1);
        }
        assert!(rate_limited_html(Lang::En, 1, Scope::Source).contains("Try again in 1 second."));
        assert!(
            rate_limited_html(Lang::De, 1, Scope::Global)
                .contains("Versuchen Sie es in 1 Sekunde erneut.")
        );
        assert_ne!(
            rate_limited_html(Lang::En, 5, Scope::Source),
            rate_limited_html(Lang::En, 5, Scope::Global)
        );
    }

    #[test]
    fn the_csp_allows_exactly_the_style_block() {
        let csp = page_csp();
        let hash = <base64ct::Base64 as base64ct::Encoding>::encode_string(
            lp_canon::sha256(STYLE.as_bytes()).as_bytes(),
        );
        assert!(csp.contains(&format!("style-src 'sha256-{hash}'")), "{csp}");
        assert!(csp.starts_with("default-src 'none';"), "{csp}");
        for d in [
            "frame-ancestors 'none'",
            "base-uri 'none'",
            "form-action 'none'",
        ] {
            assert!(csp.contains(d), "{csp}");
        }
        assert!(!csp.contains("unsafe"), "{csp}");
        // The block in the page is byte for byte the hashed one.
        let p = rate_limited_html(Lang::En, 3, Scope::Source);
        let inner = p
            .split_once("<style>")
            .and_then(|(_, r)| r.split_once("</style>"))
            .map(|(s, _)| s)
            .unwrap();
        assert_eq!(inner, STYLE);
    }

    #[test]
    fn text_is_escaped() {
        assert_eq!(
            esc("<a href=\"x\">&'"),
            "&lt;a href=&quot;x&quot;&gt;&amp;&#39;"
        );
    }
}
