//! Self-contained HTML pages of the pack (PK-05): inline CSS, no script, no external resource
//! (a Content-Security-Policy meta element blocks loading anything), no hyperlink out of the
//! pack, tables with captions and header scopes (WCAG 2.2 AA: 1.3.1, 1.4.1), print styles for
//! A4. All visible text comes from `locales/{en,de}/release.ftl`. Output is a pure function of
//! the content and the language.

use std::fmt::Write as _;

use lp_i18n::{Arg, Catalog, Lang};

/// Escapes text for HTML element content and attribute values.
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c if c.is_control() && c != '\t' && c != '\n' => out.push('\u{FFFD}'),
            c => out.push(c),
        }
    }
    out
}

const CSS: &str = "\
:root{color-scheme:light}\
body{font-family:system-ui,-apple-system,'Segoe UI',Roboto,Arial,sans-serif;color:#111827;background:#fff;margin:0 auto;max-width:72rem;padding:1.5rem;line-height:1.45;font-size:15px}\
h1{font-size:1.6rem;margin:.2rem 0}h2{font-size:1.25rem;margin-top:1.8rem;border-bottom:2px solid #1f2937;padding-bottom:.2rem}\
.brand{font-weight:700;letter-spacing:.05em;color:#374151;margin:0}\
.notice{border:2px solid #1f2937;padding:.6rem 1rem;background:#f3f4f6}\
table{border-collapse:collapse;width:100%;margin:.5rem 0 1rem}th,td{border:1px solid #9ca3af;padding:.3rem .45rem;text-align:left;vertical-align:top}\
caption{text-align:left;font-weight:600;padding:.2rem 0}thead th{background:#e5e7eb}th[scope=row]{width:30%;background:#f9fafb;font-weight:600}\
code,.mono{font-family:ui-monospace,'Cascadia Mono',Consolas,'DejaVu Sans Mono',monospace;font-size:.88em;word-break:break-all}\
blockquote{margin:.4rem 0;padding:.4rem .9rem;border-left:4px solid #6b7280;background:#f9fafb}\
.muted{color:#4b5563}footer{margin-top:2rem;border-top:1px solid #9ca3af;padding-top:.5rem;font-size:.85em;color:#374151}\
@page{size:A4;margin:14mm}\
@media print{body{max-width:none;padding:0;font-size:10.5pt}h2{break-after:avoid}tr,blockquote{break-inside:avoid}}";

/// An HTML page being built.
pub struct Page<'a> {
    c: &'a Catalog,
    lang: Lang,
    out: String,
}

impl<'a> Page<'a> {
    /// Starts a page: `<head>` with the title message, the brand line and the `<h1>`.
    pub fn new(
        c: &'a Catalog,
        lang: Lang,
        title_id: &str,
        args: &[(&str, Arg)],
        tool: &str,
    ) -> Self {
        let title = esc(&c.fmt(lang, title_id, args));
        let brand = esc(&c.text(lang, "pack-brand"));
        let mut out = String::new();
        let _ = write!(
            out,
            "<!DOCTYPE html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\">\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
             <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">\
             <meta name=\"generator\" content=\"LogicProof {}\">\
             <title>{title}</title><style>{CSS}</style></head><body><header><p class=\"brand\">{brand}</p><h1>{title}</h1></header><main>",
            lang.as_str(),
            esc(tool)
        );
        Self { c, lang, out }
    }

    /// Escaped text of a message.
    pub fn t(&self, id: &str) -> String {
        esc(&self.c.text(self.lang, id))
    }

    /// Escaped text of a message with arguments.
    pub fn f(&self, id: &str, args: &[(&str, Arg)]) -> String {
        esc(&self.c.fmt(self.lang, id, args))
    }

    /// A section heading.
    pub fn h2(&mut self, id: &str) {
        let t = self.t(id);
        let _ = write!(self.out, "<h2>{t}</h2>");
    }

    /// A paragraph of a message.
    pub fn p(&mut self, id: &str) {
        let t = self.t(id);
        let _ = write!(self.out, "<p>{t}</p>");
    }

    /// A paragraph of already escaped HTML.
    pub fn p_html(&mut self, html: &str) {
        let _ = write!(self.out, "<p>{html}</p>");
    }

    /// The decision-support notice box.
    pub fn notice(&mut self, id: &str) {
        let t = self.t(id);
        let _ = write!(
            self.out,
            "<div class=\"notice\" role=\"note\"><p>{t}</p></div>"
        );
    }

    /// A key/value table (row headers), values already escaped.
    pub fn kv(&mut self, caption_id: &str, rows: &[(&str, String)]) {
        let cap = self.t(caption_id);
        let _ = write!(self.out, "<table><caption>{cap}</caption><tbody>");
        for (k, v) in rows {
            let key = self.t(k);
            let _ = write!(
                self.out,
                "<tr><th scope=\"row\">{key}</th><td>{v}</td></tr>"
            );
        }
        self.out.push_str("</tbody></table>");
    }

    /// A table with column headers (message ids) and rows of already escaped cells. An empty
    /// table shows the `none_id` message instead.
    pub fn table(&mut self, caption_id: &str, cols: &[&str], rows: &[Vec<String>], none_id: &str) {
        let cap = self.t(caption_id);
        if rows.is_empty() {
            let none = self.t(none_id);
            let _ = write!(self.out, "<p><strong>{cap}:</strong> {none}</p>");
            return;
        }
        let _ = write!(self.out, "<table><caption>{cap}</caption><thead><tr>");
        for c in cols {
            let h = self.t(c);
            let _ = write!(self.out, "<th scope=\"col\">{h}</th>");
        }
        self.out.push_str("</tr></thead><tbody>");
        for r in rows {
            self.out.push_str("<tr>");
            for cell in r {
                let _ = write!(self.out, "<td>{cell}</td>");
            }
            self.out.push_str("</tr>");
        }
        self.out.push_str("</tbody></table>");
    }

    /// A quotation in English with its source (quotes are never translated).
    pub fn quote(&mut self, text: &str, source: &str) {
        let src = self.t("pack-quote-source");
        let _ = write!(
            self.out,
            "<blockquote lang=\"en\"><p>\u{201c}{}\u{201d}</p></blockquote><p class=\"muted\">{src}: {}</p>",
            esc(text),
            esc(source)
        );
    }

    /// Raw, already escaped HTML.
    pub fn raw(&mut self, html: &str) {
        self.out.push_str(html);
    }

    /// Ends the page with the footer (pack id) and returns the bytes.
    pub fn finish(mut self, pack_id: &str) -> Vec<u8> {
        let foot = self.f("pack-footer", &[("pack", Arg::from(pack_id))]);
        let _ = writeln!(
            self.out,
            "</main><footer><p>{foot}</p></footer></body></html>"
        );
        self.out.into_bytes()
    }
}

/// `<code>` of escaped text.
pub fn code(s: &str) -> String {
    format!("<code>{}</code>", esc(s))
}
