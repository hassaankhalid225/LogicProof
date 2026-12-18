//! The HTML form (RP-03): one file, inline CSS and inline SVG, no script, no hyperlinks out,
//! no external resources (a Content-Security-Policy meta element blocks loading anything),
//! print styles for A4. Every verdict and mark is shown as glyph plus text, never by colour
//! alone (FR-051, WCAG 1.4.1). Output is a pure function of the report and the language.

#![allow(
    clippy::many_single_char_names,
    reason = "p is the page, r the report, f/t/h/s locals of one row"
)]

use std::fmt::Write as _;

use lp_canon::Value;
use lp_i18n::{Arg, Catalog, Lang, catalog};
use lp_render::svg::escape;
use lp_render::text::{LineRow, Seg, TextDiff};

use crate::regulation::{QUOTES, SIEMENS_SOURCE, SIEMENS_STEP_2, SIEMENS_STEP_3};
use crate::{
    LIMITATIONS, Report, ReportError, SigCheck, TEMPLATE_VERSION, field, int, list, opt_text,
    strings, text,
};

const CSS: &str = "\
:root{color-scheme:light}\
body{font-family:system-ui,-apple-system,'Segoe UI',Roboto,Arial,sans-serif;color:#111827;background:#fff;margin:0 auto;max-width:72rem;padding:1.5rem;line-height:1.45;font-size:15px}\
h1{font-size:1.7rem;margin:.2rem 0}h2{font-size:1.3rem;margin-top:2rem;border-bottom:2px solid #1f2937;padding-bottom:.2rem}h3{font-size:1.08rem;margin-top:1.3rem}\
.brand{font-weight:700;letter-spacing:.05em;color:#374151;margin:0}.sub{color:#374151;margin-top:0}\
.notice{border:2px solid #1f2937;padding:.6rem 1rem;background:#f3f4f6}.notice h2{border:0;margin-top:.2rem}\
table{border-collapse:collapse;width:100%;margin:.5rem 0 1rem}th,td{border:1px solid #9ca3af;padding:.3rem .45rem;text-align:left;vertical-align:top}\
thead th{background:#e5e7eb}th[scope=row]{width:30%;background:#f9fafb;font-weight:600}\
code,.mono,pre{font-family:ui-monospace,'Cascadia Mono',Consolas,'DejaVu Sans Mono',monospace;font-size:.88em}\
.hash{word-break:break-all}\
.v{font-weight:700;white-space:nowrap}.v-affected{color:#9a3412}.v-unknown{color:#1e3a8a}.v-not-affected{color:#166534}\
blockquote{margin:.5rem 0;padding:.4rem .9rem;border-left:4px solid #6b7280;background:#f9fafb}.src{font-size:.85em;color:#374151;word-break:break-all}\
pre.diff{border:1px solid #9ca3af;padding:.4rem;white-space:pre-wrap;word-break:break-word;margin:.4rem 0 1rem}\
del{background:#fee2e2;color:#7f1d1d;text-decoration:line-through}ins{background:#dcfce7;color:#14532d;text-decoration:underline}.mk{color:#4b5563}\
figure{margin:.6rem 0 1rem}figure svg{max-width:100%;height:auto;border:1px solid #d1d5db}\
.muted{color:#4b5563}footer{margin-top:2.5rem;border-top:1px solid #9ca3af;padding-top:.5rem;font-size:.85em;color:#374151}\
nav ol{columns:2}a{color:#1d4ed8}ol.path{margin:.2rem 0;padding-left:1.4rem}\
@page{size:A4;margin:14mm}\
@media print{body{max-width:none;padding:0;font-size:10.5pt}nav{display:none}h2{break-after:avoid}h3{break-after:avoid}tr,figure,blockquote{break-inside:avoid}a{color:inherit;text-decoration:none}}";

struct Page<'a> {
    c: &'a Catalog,
    lang: Lang,
    out: String,
}

impl Page<'_> {
    fn t(&self, id: &str) -> String {
        escape(&self.c.text(self.lang, id))
    }

    fn f(&self, id: &str, args: &[(&str, Arg)]) -> String {
        escape(&self.c.fmt(self.lang, id, args))
    }

    fn push(&mut self, s: &str) {
        self.out.push_str(s);
    }

    fn p(&mut self, html: &str) {
        let _ = write!(self.out, "<p>{html}</p>");
    }

    fn h2(&mut self, id: &str, msg: &str) {
        let t = self.t(msg);
        let _ = write!(
            self.out,
            "<section id=\"{id}\" aria-labelledby=\"{id}-h\"><h2 id=\"{id}-h\">{t}</h2>"
        );
    }

    fn end(&mut self) {
        self.out.push_str("</section>");
    }

    fn kv_open(&mut self) {
        self.out.push_str("<table class=\"kv\"><tbody>");
    }

    /// One key/value row; `value` is already HTML.
    fn kv(&mut self, key_id: &str, value: &str) {
        let k = self.t(key_id);
        let _ = write!(
            self.out,
            "<tr><th scope=\"row\">{k}</th><td>{value}</td></tr>"
        );
    }

    fn kv_close(&mut self) {
        self.out.push_str("</tbody></table>");
    }

    fn table_open(&mut self, cols: &[&str]) {
        self.out.push_str("<table><thead><tr>");
        for c in cols {
            let t = self.t(c);
            let _ = write!(self.out, "<th scope=\"col\">{t}</th>");
        }
        self.out.push_str("</tr></thead><tbody>");
    }

    fn row(&mut self, cells: &[String]) {
        self.out.push_str("<tr>");
        for c in cells {
            let _ = write!(self.out, "<td>{c}</td>");
        }
        self.out.push_str("</tr>");
    }

    fn table_close(&mut self) {
        self.out.push_str("</tbody></table>");
    }

    fn yes_no(&self, b: bool) -> String {
        self.t(if b { "report-yes" } else { "report-no" })
    }

    fn quote(&mut self, source_id: &str, quote: &str, source: &str) {
        let s = self.t(source_id);
        let _ = write!(
            self.out,
            "<p>{s}</p><blockquote lang=\"en\"><p>\u{201c}{}\u{201d}</p><p class=\"src\">{}</p></blockquote>",
            escape(quote),
            escape(source)
        );
    }

    fn list(&mut self, items: &[String], lang_en: bool) {
        if items.is_empty() {
            let n = self.t("report-none");
            self.p(&n);
            return;
        }
        self.out
            .push_str(if lang_en { "<ul lang=\"en\">" } else { "<ul>" });
        for i in items {
            let _ = write!(self.out, "<li>{}</li>", escape(i));
        }
        self.out.push_str("</ul>");
    }
}

fn hash(h: &str) -> String {
    if h.is_empty() {
        return "&#8212;".to_owned();
    }
    format!("<code class=\"hash\">{}</code>", escape(h))
}

fn code(s: &str) -> String {
    format!("<code>{}</code>", escape(s))
}

fn verdict_id(v: &str) -> (&'static str, &'static str, &'static str) {
    match v {
        "affected" => ("report-verdict-affected", "\u{25b2}", "v-affected"),
        "not affected" => ("report-verdict-not-affected", "\u{25cb}", "v-not-affected"),
        // Anything else is shown as unknown, never as not affected (FR-035).
        _ => ("report-verdict-unknown", "?", "v-unknown"),
    }
}

fn verdict(p: &Page<'_>, v: &str) -> String {
    let (id, glyph, class) = verdict_id(v);
    format!(
        "<span class=\"v {class}\"><span aria-hidden=\"true\">{glyph}</span> {}</span>",
        p.t(id)
    )
}

/// `Main n1/op0`, `Main.member`: the element notation of the evidence paths (language-free).
pub(crate) fn element_label(e: &Value) -> String {
    let name = opt_text(e, "name").unwrap_or_else(|| text(e, "unit"));
    let mut s = name.to_owned();
    if field(e, "net").is_some() {
        let _ = write!(s, " n{}", int(e, "net"));
        if field(e, "op").is_some() {
            let _ = write!(s, "/op{}", int(e, "op"));
        }
    }
    if let Some(m) = opt_text(e, "member") {
        let _ = write!(s, ".{m}");
    }
    let k = text(e, "k");
    if !k.is_empty() && k != "op" {
        let _ = write!(s, " ({k})");
    }
    s
}

pub(crate) fn change_label(ch: &Value) -> String {
    field(ch, "element_new")
        .or_else(|| field(ch, "element_old"))
        .map_or_else(|| text(ch, "id").chars().take(12).collect(), element_label)
}

fn segs(v: &[Seg], open: &str, close: &str, tag: &str) -> String {
    let mut s = String::new();
    for g in v {
        if g.changed {
            let _ = write!(
                s,
                "<{tag}><span class=\"mk\">{open}</span>{}<span class=\"mk\">{close}</span></{tag}>",
                escape(&g.text)
            );
        } else {
            s.push_str(&escape(&g.text));
        }
    }
    s
}

/// A unified line diff with intra-line marks: struck-through/underlined, coloured and with
/// `[-…-]`/`{+…+}` text markers, so it reads without colour and on paper.
fn text_diff(old: &str, new: &str) -> String {
    let d = TextDiff::new(old, new);
    let mut s = String::from("<pre class=\"diff\">");
    for r in &d.rows {
        match r {
            LineRow::Same { text, .. } => {
                let _ = writeln!(s, "  {}", escape(text));
            }
            LineRow::Change { old, new } => {
                if let Some((_, v)) = old {
                    let _ = writeln!(s, "\u{2212} {}", segs(v, "[-", "-]", "del"));
                }
                if let Some((_, v)) = new {
                    let _ = writeln!(s, "+ {}", segs(v, "{+", "+}", "ins"));
                }
            }
        }
    }
    s.push_str("</pre>");
    s
}

fn n(i: usize) -> Arg {
    Arg::Int(i64::try_from(i).unwrap_or(i64::MAX))
}

/// Renders the HTML report.
pub(crate) fn render(r: &Report, lang: Lang) -> Result<String, ReportError> {
    let c = catalog().map_err(|e| ReportError::Internal(e.to_string()))?;
    let mut p = Page {
        c,
        lang,
        out: String::with_capacity(64 * 1024),
    };
    let report_sha = r.report_sha256().to_hex();
    let title = p.t("report-title");
    let _ = write!(
        p.out,
        "<!DOCTYPE html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; img-src data:\">\
         <meta name=\"generator\" content=\"LogicProof {}\">\
         <title>{title}</title><style>{CSS}</style></head><body>",
        lang.as_str(),
        escape(&r.generator)
    );
    let sub = p.t("report-subtitle");
    let _ = write!(
        p.out,
        "<header><p class=\"brand\">LogicProof</p><h1>{title}</h1><p class=\"sub\">{sub}</p></header>"
    );
    let (nh, nt) = (p.t("report-notice-heading"), p.t("report-notice"));
    let _ = write!(
        p.out,
        "<section class=\"notice\" aria-labelledby=\"notice-h\"><h2 id=\"notice-h\">{nh}</h2><p>{nt}</p></section>"
    );
    let mut toc = vec![
        ("sec-a", "report-sec-a"),
        ("sec-b", "report-sec-b"),
        ("sec-c", "report-sec-c"),
        ("sec-d", "report-sec-d"),
        ("sec-e", "report-sec-e"),
        ("sec-f", "report-sec-f"),
        ("sec-g", "report-sec-g"),
    ];
    if r.rule_checks.is_some() {
        toc.push(("sec-rules", "report-sec-rules"));
    }
    if r.dispositions.is_some() {
        toc.push(("sec-disp", "report-sec-dispositions"));
    }
    toc.extend([
        ("sec-h", "report-sec-h"),
        ("sec-reg", "report-sec-reg"),
        ("sec-repro", "report-sec-repro"),
    ]);
    let th = p.t("report-toc");
    let _ = write!(
        p.out,
        "<nav aria-labelledby=\"toc-h\"><h2 id=\"toc-h\">{th}</h2><ol>"
    );
    for (id, msg) in &toc {
        let t = p.t(msg);
        let _ = write!(p.out, "<li><a href=\"#{id}\">{t}</a></li>");
    }
    p.push("</ol></nav><main>");

    section_a(&mut p, r);
    section_b(&mut p, r)?;
    section_c(&mut p, r);
    section_d(&mut p, r);
    p.h2("sec-e", "report-sec-e");
    let t = p.t("report-e-text");
    p.p(&t);
    p.end();
    section_f(&mut p, r);
    section_g(&mut p, r);
    optional_sections(&mut p, r);
    p.h2("sec-h", "report-sec-h");
    let t = p.t("report-h-text");
    let _ = write!(p.out, "<p><strong>{t}</strong></p>");
    p.end();
    annexes(&mut p, r, &report_sha);
    p.push("</main>");
    let foot = p.f(
        "report-footer",
        &[
            ("version", Arg::from(r.generator.as_str())),
            ("template", Arg::from(TEMPLATE_VERSION)),
            ("lang", Arg::from(lang.as_str())),
            ("hash", Arg::from(report_sha.as_str())),
        ],
    );
    let _ = writeln!(
        p.out,
        "<footer><p class=\"hash\">{foot}</p></footer></body></html>"
    );
    Ok(p.out)
}

/// The graph size settings, when they are not the defaults (ADR-0060, RP-13): only then in
/// the report.
fn kv_limits(p: &mut Page<'_>, imp: &Value) {
    if let Some(l) = field(imp, "limits") {
        p.kv(
            "report-field-limits",
            &code(&format!(
                "analysis.max_counted_nodes {}, analysis.is_clone_budget {}",
                int(l, "max_counted_nodes"),
                int(l, "is_clone_budget")
            )),
        );
    }
}

fn section_a(p: &mut Page<'_>, r: &Report) {
    let doc = &r.result.doc;
    let imp = r.result.impact();
    p.h2("sec-a", "report-sec-a");
    let t = p.t("report-a-intro");
    p.p(&t);
    p.kv_open();
    p.kv(
        "report-field-analysis-version",
        &code(text(imp, "analysis_version")),
    );
    p.kv("report-field-mode", &code(text(imp, "mode")));
    kv_limits(p, imp);
    for (k, f) in [
        ("old_project_sem", "report-field-old-sem"),
        ("new_project_sem", "report-field-new-sem"),
        ("register_hash", "report-field-register-hash"),
    ] {
        if let Some(h) = opt_text(doc, k) {
            p.kv(f, &hash(h));
        }
    }
    p.kv(
        "report-field-impact-hash",
        &hash(&r.result.impact_hash.to_hex()),
    );
    p.kv(
        "report-field-impact-sha256",
        &hash(&r.result.impact_sha256.to_hex()),
    );
    p.kv("report-field-diff-hash", &hash(text(imp, "diff_hash")));
    for (k, f) in [
        ("revalidation_hash", "report-field-revalidation-hash"),
        ("vendor_compare_hash", "report-field-vendor-compare-hash"),
    ] {
        if let Some(h) = opt_text(doc, k) {
            p.kv(f, &hash(h));
        }
    }
    p.kv(
        "report-field-input-sha256",
        &hash(&r.result.file_sha256.to_hex()),
    );
    let rs = match (&r.rule_set, &r.rule_checks) {
        (Some(rs), _) => format!(
            "{} {}<br>{}",
            code(&rs.id),
            code(&rs.version),
            hash(&rs.content_hash)
        ),
        (None, Some(_)) => p.t("report-not-recorded"),
        (None, None) => p.t("report-ruleset-none"),
    };
    p.kv("report-field-ruleset", &rs);
    if let Some(rec) = &r.record {
        let b = &rec.record.binding;
        p.kv("report-field-tool-version", &code(&b.tool_version));
        p.kv(
            "report-field-catalogue",
            &format!(
                "{} {}",
                code(&b.catalogue_version),
                hash(&b.catalogue_hash.to_hex())
            ),
        );
        for (f, iv) in [
            ("report-field-old-snapshot", &b.old),
            ("report-field-new-snapshot", &b.new),
        ] {
            let files = p.f("report-field-files", &[("count", n(iv.files.len()))]);
            let blocking = format!(
                "{}: {}",
                p.t("report-field-blocking"),
                p.yes_no(iv.blocking)
            );
            p.kv(
                f,
                &format!("{}<br>{files}; {blocking}", hash(&iv.snapshot_id.to_hex())),
            );
        }
        p.kv(
            "report-field-register-sha256",
            &hash(&b.register_sha256.to_hex()),
        );
        if let Some(h) = &b.hints_sha256 {
            p.kv("report-field-hints-sha256", &hash(&h.to_hex()));
        }
        p.kv_close();
        let t = p.t("report-a-versions-from-record");
        p.p(&t);
    } else {
        p.kv_close();
        let t = p.t("report-a-versions-no-record");
        p.p(&t);
    }
    p.end();
}

#[allow(
    clippy::too_many_lines,
    reason = "changes, reconciliation and diagrams in report order"
)]
fn section_b(p: &mut Page<'_>, r: &Report) -> Result<(), ReportError> {
    let imp = r.result.impact();
    let diff = field(imp, "diff").unwrap_or(&Value::Null);
    p.h2("sec-b", "report-sec-b");
    // Step 1 is a paraphrase (exact wording UNVERIFIED): shown without quotation marks.
    let (s, t) = (p.t("report-b-step-source"), p.t("report-b-step"));
    let _ = write!(
        p.out,
        "<p>{s}</p><blockquote><p><em>{t}</em></p></blockquote>"
    );
    let t = p.t("report-b-authority");
    p.p(&t);
    let sum = field(diff, "summary").unwrap_or(&Value::Null);
    let changed_units = int(sum, "units_changed");
    let s = p.f(
        "report-b-summary",
        &[
            ("changes", Arg::Int(int(sum, "changes"))),
            ("informational", Arg::Int(int(sum, "informational"))),
            ("units", Arg::Int(changed_units)),
            ("unchanged", Arg::Int(int(sum, "units_unchanged"))),
        ],
    );
    p.p(&s);
    let changes = list(diff, "changes");
    if !changes.is_empty() {
        let legend = p.t("report-diff-legend");
        let _ = write!(p.out, "<p class=\"muted\">{legend}</p>");
    }
    for (i, ch) in changes.iter().enumerate() {
        let h = p.f(
            "report-change-heading",
            &[
                ("n", n(i + 1)),
                ("element", Arg::from(change_label(ch).as_str())),
            ],
        );
        let _ = write!(p.out, "<h3 id=\"change-{}\">{h}</h3>", i + 1);
        p.kv_open();
        p.kv("report-field-change-id", &hash(text(ch, "id")));
        p.kv(
            "report-field-categories",
            &escape(&strings(ch, "categories").join(", ")),
        );
        let sem = match field(ch, "semantic") {
            Some(Value::Bool(true)) => p.t("report-semantic-yes"),
            Some(Value::Bool(false)) => p.t("report-semantic-no"),
            _ => p.t("report-semantic-unknown"),
        };
        p.kv("report-field-semantic", &sem);
        let mut src = Vec::new();
        for (side, k) in [
            ("report-col-old", "source_old"),
            ("report-col-new", "source_new"),
        ] {
            let l = strings(ch, k);
            if !l.is_empty() {
                src.push(format!("{}: {}", p.t(side), code(&l.join(", "))));
            }
        }
        if !src.is_empty() {
            p.kv("report-field-source", &src.join("<br>"));
        }
        let edits: Vec<String> = list(ch, "edits")
            .iter()
            .map(|e| format!("{} ({})", text(e, "at"), text(e, "category")))
            .collect();
        if !edits.is_empty() {
            p.kv("report-field-edits", &code(&edits.join("; ")));
        }
        p.kv_close();
        let (old, new) = (opt_text(ch, "value_old"), opt_text(ch, "value_new"));
        if old.is_none() && new.is_none() {
            let t = p.t("report-diff-none");
            let _ = write!(p.out, "<p class=\"muted\">{t}</p>");
        } else {
            let d = text_diff(old.unwrap_or(""), new.unwrap_or(""));
            p.push(&d);
        }
    }
    // Reconciliation with the vendor compare (FR-040).
    let h = p.t("report-recon-heading");
    let _ = write!(p.out, "<h3 id=\"recon\">{h}</h3>");
    match field(&r.result.doc, "vendor_compare") {
        None => {
            let t = p.t("report-recon-none");
            p.p(&t);
        }
        Some(vc) => {
            let findings = list(vc, "findings");
            if findings.is_empty() {
                let t = p.t("report-recon-clean");
                p.p(&t);
            } else {
                let blocking = findings
                    .iter()
                    .filter(|f| matches!(field(f, "blocking"), Some(Value::Bool(true))))
                    .count();
                if blocking > 0 {
                    let t = p.f("report-recon-blocking", &[("count", n(blocking))]);
                    let _ = write!(p.out, "<p><strong>{t}</strong></p>");
                }
                p.table_open(&[
                    "report-col-kind",
                    "report-col-subject",
                    "report-col-text",
                    "report-col-blocking",
                ]);
                for f in findings {
                    let b = matches!(field(f, "blocking"), Some(Value::Bool(true)));
                    let cells = [
                        code(text(f, "kind")),
                        code(text(f, "subject")),
                        format!("<span lang=\"en\">{}</span>", escape(text(f, "text"))),
                        if b {
                            format!("<strong>! {}</strong>", p.yes_no(true))
                        } else {
                            p.yes_no(false)
                        },
                    ];
                    p.row(&cells);
                }
                p.table_close();
            }
        }
    }
    // Diagrams.
    let h = p.t("report-diagrams-heading");
    let _ = write!(p.out, "<h3 id=\"diagrams\">{h}</h3>");
    // With the project exports read, an empty list means that no LAD/FBD network changed:
    // text networks are already shown as line diffs in the change list.
    if r.projects_read {
        let t = p.t(if r.diagrams.is_empty() {
            "report-diagrams-text-only"
        } else {
            "report-diagrams-text-also"
        });
        p.p(&t);
    } else if r.diagrams.is_empty() {
        let t = p.t("report-diagrams-none");
        p.p(&t);
    }
    for (i, d) in r.diagrams.iter().enumerate() {
        let v = lp_render::render_network_diff(
            d.old.as_ref(),
            d.new.as_ref(),
            &d.unit,
            d.network,
            p.lang,
            &format!("dg{}", i + 1),
        )
        .map_err(|e| ReportError::Internal(e.0))?;
        let _ = write!(
            p.out,
            "<figure id=\"diagram-{}\">{}<figcaption>{}</figcaption></figure>",
            i + 1,
            v.svg_inline(),
            escape(&v.title)
        );
        if let Some(note) = &v.note {
            p.p(&escape(note));
        }
        let cap = p.t("report-diagram-table");
        let _ = write!(p.out, "<table><caption>{cap}</caption><thead><tr>");
        for col in [
            "report-col-side",
            "report-col-element",
            "report-col-kind",
            "report-col-detail",
            "report-col-mark",
        ] {
            let t = p.t(col);
            let _ = write!(p.out, "<th scope=\"col\">{t}</th>");
        }
        p.push("</tr></thead><tbody>");
        for row in &v.rows {
            let side = row.side.map_or_else(String::new, |s| {
                p.t(match s {
                    lp_render::Side::Old => "render-side-old",
                    lp_render::Side::New => "render-side-new",
                })
            });
            let mark = p.t(row.mark.label_id());
            let mark = if row.mark == lp_render::Mark::Unchanged {
                mark
            } else {
                format!("<strong>{mark}</strong>")
            };
            p.row(&[
                side,
                code(&row.element),
                escape(&row.kind),
                escape(&row.detail),
                mark,
            ]);
        }
        p.table_close();
    }
    p.end();
    Ok(())
}

fn path_html(p: &Page<'_>, f: &Value) -> String {
    let Some(path) = field(f, "path") else {
        return p.t("report-path-none");
    };
    let hops = strings(path, "hops");
    let mut s = p.f(
        "report-path",
        &[
            (
                "side",
                Arg::from(p.c.text(
                    p.lang,
                    if text(path, "version") == "old" {
                        "render-side-old"
                    } else {
                        "render-side-new"
                    },
                )),
            ),
            ("hops", n(hops.len())),
        ],
    );
    s.push_str("<ol class=\"mono\" lang=\"en\">");
    for h in &hops {
        let _ = write!(s, "<li>{}</li>", escape(h));
    }
    s.push_str("</ol>");
    s
}

fn section_c(p: &mut Page<'_>, r: &Report) {
    let imp = r.result.impact();
    p.h2("sec-c", "report-sec-c");
    p.quote("report-c-step-source", SIEMENS_STEP_2, SIEMENS_SOURCE);
    let sum = field(imp, "summary").unwrap_or(&Value::Null);
    let s = p.f(
        "report-c-summary",
        &[
            ("affected", Arg::Int(int(sum, "affected"))),
            ("unknown", Arg::Int(int(sum, "unknown"))),
            ("notaffected", Arg::Int(int(sum, "not affected"))),
        ],
    );
    let _ = write!(p.out, "<p><strong>{s}</strong></p>");
    let (a, b) = (p.t("report-c-unknown-note"), p.t("report-c-lang-note"));
    p.p(&format!("{a} {b}"));
    p.table_open(&[
        "report-col-function",
        "report-col-verdict",
        "report-col-rule",
        "report-col-reason",
        "report-col-path",
    ]);
    for f in list(imp, "functions") {
        let mut reason = format!("<span lang=\"en\">{}</span>", escape(text(f, "reason")));
        let q = strings(f, "qualifiers");
        if !q.is_empty() {
            let _ = write!(
                reason,
                "<br>{}: {}",
                p.t("report-field-qualifiers"),
                code(&q.join(", "))
            );
        }
        let notes = strings(f, "notes");
        for note in &notes {
            let _ = write!(reason, "<br><span lang=\"en\">{}</span>", escape(note));
        }
        let changes = strings(f, "changes");
        if !changes.is_empty() {
            let _ = write!(
                reason,
                "<br>{}: {}",
                p.t("report-field-changes"),
                changes.len()
            );
        }
        let cells = [
            format!("{}<br>{}", code(text(f, "id")), escape(text(f, "name"))),
            verdict(p, text(f, "verdict")),
            code(text(f, "rule")),
            reason,
            path_html(p, f),
        ];
        p.row(&cells);
    }
    p.table_close();
    let ua = list(imp, "unchanged_affected");
    if !ua.is_empty() {
        let h = p.t("report-unchanged-affected-heading");
        let _ = write!(p.out, "<h3>{h}</h3>");
        p.table_open(&["report-col-unit", "report-col-functions", "report-col-path"]);
        for u in ua {
            let cells = [
                escape(text(u, "name")),
                code(&strings(u, "functions").join(", ")),
                path_html(p, u),
            ];
            p.row(&cells);
        }
        p.table_close();
    }
    p.end();
}

fn section_d(p: &mut Page<'_>, r: &Report) {
    p.h2("sec-d", "report-sec-d");
    p.quote("report-d-step-source", SIEMENS_STEP_3, SIEMENS_SOURCE);
    let Some(rv) = field(&r.result.doc, "revalidation") else {
        let t = p.t("report-d-none");
        p.p(&t);
        p.end();
        return;
    };
    let sum = field(rv, "summary").unwrap_or(&Value::Null);
    let s = p.f(
        "report-d-summary",
        &[
            ("suggested", Arg::Int(int(sum, "suggested"))),
            ("notsuggested", Arg::Int(int(sum, "not_suggested"))),
            ("items", Arg::Int(int(sum, "items"))),
            ("flags", Arg::Int(int(sum, "flags"))),
        ],
    );
    p.p(&s);
    p.table_open(&[
        "report-col-test",
        "report-col-title",
        "report-col-suggested",
        "report-col-functions",
        "report-col-reason",
    ]);
    for t in list(rv, "tests") {
        let sug = matches!(field(t, "suggested"), Some(Value::Bool(true)));
        let reasons: Vec<String> = list(t, "reasons")
            .iter()
            .map(|x| format!("{} {}", text(x, "rule"), text(x, "text")))
            .collect();
        let cells = [
            code(text(t, "id")),
            escape(text(t, "title")),
            if sug {
                format!("<strong>\u{2713} {}</strong>", p.yes_no(true))
            } else {
                format!("\u{2013} {}", p.yes_no(false))
            },
            code(&strings(t, "functions").join(", ")),
            format!("<span lang=\"en\">{}</span>", escape(&reasons.join("; "))),
        ];
        p.row(&cells);
    }
    p.table_close();
    let items: Vec<String> = list(rv, "items")
        .iter()
        .map(|i| {
            format!(
                "{} {}: {}",
                text(i, "rule"),
                text(i, "subject"),
                text(i, "text")
            )
        })
        .collect();
    if !items.is_empty() {
        let h = p.t("report-d-items");
        let _ = write!(p.out, "<h3>{h}</h3>");
        p.list(&items, true);
    }
    let flags: Vec<String> = list(rv, "flags")
        .iter()
        .map(|i| {
            format!(
                "{} {}: {}",
                text(i, "rule"),
                text(i, "function"),
                text(i, "text")
            )
        })
        .collect();
    if !flags.is_empty() {
        let h = p.t("report-d-flags");
        let _ = write!(p.out, "<h3>{h}</h3>");
        p.list(&flags, true);
    }
    let t = p.t("report-d-note");
    p.p(&t);
    p.end();
}

fn section_f(p: &mut Page<'_>, r: &Report) {
    let imp = r.result.impact();
    p.h2("sec-f", "report-sec-f");
    let inc = field(imp, "incomplete").unwrap_or(&Value::Null);
    let s = p.f(
        "report-f-unresolved",
        &[("count", Arg::Int(int(inc, "unresolved_calls")))],
    );
    let _ = write!(p.out, "<p><strong>{s}</strong></p>");
    let calls: Vec<String> = list(inc, "calls")
        .iter()
        .map(|c| {
            format!(
                "{} ({})",
                text(c, "call"),
                strings(c, "versions").join(", ")
            )
        })
        .collect();
    let groups = [
        ("report-f-calls", calls),
        ("report-f-not-analysed", strings(imp, "not_analysed")),
        ("report-f-unmapped", strings(imp, "unmapped_seeds")),
        (
            "report-f-reached-no-output",
            strings(imp, "reached_no_output"),
        ),
        (
            "report-f-not-called",
            list(imp, "not_called")
                .iter()
                .map(|x| text(x, "element").to_owned())
                .collect(),
        ),
    ];
    for (h, items) in groups {
        let h = p.t(h);
        let _ = write!(p.out, "<h3>{h}</h3>");
        p.list(&items, true);
    }
    let h = p.t("report-f-limitations");
    let _ = write!(p.out, "<h3>{h}</h3><table><tbody>");
    for l in LIMITATIONS {
        let t = p.t(&format!("report-lim-{l}"));
        let _ = write!(p.out, "<tr><th scope=\"row\">{l}</th><td>{t}</td></tr>");
    }
    p.table_close();
    p.end();
}

fn sig_text(p: &Page<'_>, s: &SigCheck) -> String {
    match s {
        SigCheck::Verified(k) => p.f("report-g-sig-verified", &[("key", Arg::from(k.as_str()))]),
        SigCheck::NotChecked => format!("<strong>{}</strong>", p.t("report-g-sig-not-checked")),
    }
}

fn section_g(p: &mut Page<'_>, r: &Report) {
    p.h2("sec-g", "report-sec-g");
    if r.record.is_none() && r.workflow.is_none() {
        let t = p.t("report-g-none");
        p.p(&t);
    }
    if let Some(rec) = &r.record {
        let h = p.t("report-g-record");
        let _ = write!(p.out, "<h3>{h}</h3>");
        let d = &rec.record.decision;
        p.kv_open();
        p.kv("report-field-record-hash", &hash(&rec.record_hash.to_hex()));
        p.kv("report-field-file-sha256", &hash(&rec.file_sha256.to_hex()));
        let sig = sig_text(p, &rec.signature);
        p.kv("report-field-key", &sig);
        p.kv("report-field-reviewer", &escape(&d.reviewer));
        let dec = p.t(&format!("report-decision-{}", d.decision.as_str()));
        p.kv("report-field-decision", &format!("<strong>{dec}</strong>"));
        p.kv("report-field-reason", &escape(&d.reason));
        p.kv("report-field-at", &code(&d.at));
        p.kv_close();
        let (a, b) = (
            p.t("report-g-record-consistent"),
            p.t("report-g-reviewer-note"),
        );
        p.p(&format!("{a} {b}"));
    }
    for (i, a) in r.approvals.iter().enumerate() {
        let h = p.f("report-g-approval", &[("n", n(i + 1))]);
        let _ = write!(p.out, "<h3>{h}</h3>");
        let ap = &a.approval;
        p.kv_open();
        let who = ap.reviewer.display_name.as_ref().map_or_else(
            || escape(&ap.reviewer.id),
            |d| format!("{} ({})", escape(d), escape(&ap.reviewer.id)),
        );
        p.kv("report-field-reviewer", &who);
        p.kv("report-field-role", &code(&ap.reviewer.role));
        p.kv("report-field-reason", &escape(&ap.reason));
        p.kv("report-field-at", &code(&ap.at));
        p.kv(
            "report-field-policy",
            &code(&format!("{}@{}", ap.policy_id, ap.policy_version)),
        );
        p.kv("report-field-reauth", &code(&ap.reauthentication));
        if let Some(an) = &ap.audit_anchor {
            p.kv(
                "report-field-audit-anchor",
                &format!("#{} {}", an.seq, hash(&an.entry_hash.to_hex())),
            );
        }
        p.kv("report-field-file-sha256", &hash(&a.file_sha256.to_hex()));
        let sig = sig_text(p, &a.signature);
        p.kv("report-field-key", &sig);
        p.kv_close();
    }
    if let Some(w) = &r.workflow {
        let h = p.t("report-g-workflow");
        let _ = write!(p.out, "<h3>{h}</h3>");
        p.kv_open();
        p.kv("report-field-title", &escape(&w.title));
        p.kv("report-field-status", &code(&w.status));
        p.kv("report-field-author", &escape(&w.author));
        p.kv("report-field-created", &code(&w.created_at));
        if let Some(a) = &w.approval {
            p.kv(
                "report-field-reviewer",
                &format!("{} ({})", escape(&a.approver), code(&a.role)),
            );
            p.kv("report-field-reason", &escape(&a.reason));
            p.kv("report-field-at", &code(&a.at));
            p.kv("report-field-policy", &code(&a.policy));
            p.kv("report-field-record-hash", &hash(&a.record_hash));
            p.kv("report-field-key", &hash(&a.key_id));
        }
        p.kv_close();
        if !w.history.is_empty() {
            p.table_open(&[
                "report-col-at",
                "report-col-actor",
                "report-col-action",
                "report-col-role",
                "report-col-status",
                "report-col-reason",
            ]);
            for h in &w.history {
                p.row(&[
                    code(&h.at),
                    escape(&h.actor),
                    code(&h.action),
                    h.role.as_deref().map_or_else(String::new, code),
                    code(&h.status),
                    h.reason.as_deref().map_or_else(String::new, escape),
                ]);
            }
            p.table_close();
        }
    }
    p.end();
}

/// Glyph and Fluent id of a rule check status. Anything but the three known statuses is shown
/// as recorded with a question mark, never as checked.
fn status_of(s: &str) -> (&'static str, Option<&'static str>) {
    match s {
        "checked" => ("\u{2713}", Some("rule-status-checked")),
        "partial" => ("\u{25d0}", Some("rule-status-partial")),
        "not-checked" => ("\u{2717}", Some("rule-status-not-checked")),
        _ => ("?", None),
    }
}

fn rule_status(p: &Page<'_>, s: &str) -> String {
    let (glyph, id) = status_of(s);
    let label = id.map_or_else(|| code(s), |id| p.t(id));
    let help = id.map_or_else(String::new, |id| {
        format!(
            "<br><span class=\"muted\">{}</span>",
            p.t(&id.replace("rule-status-", "rule-status-help-"))
        )
    });
    format!("<strong><span aria-hidden=\"true\">{glyph}</span> {label}</strong>{help}")
}

fn severity(p: &Page<'_>, s: &str) -> String {
    let (glyph, id) = match s {
        "high" => ("\u{25b2}", "rule-severity-high"),
        "medium" => ("\u{25c6}", "rule-severity-medium"),
        "low" => ("\u{25bd}", "rule-severity-low"),
        _ => return code(s),
    };
    format!(
        "<strong><span aria-hidden=\"true\">{glyph}</span> {}</strong>",
        p.t(id)
    )
}

/// The localized rule title, not escaped.
fn rule_title_text(p: &Page<'_>, rule: &str) -> String {
    let id = format!("rule-{rule}-title");
    if p.c.has(p.lang, &id) {
        p.c.text(p.lang, &id)
    } else {
        p.c.fmt(p.lang, "rule-unknown-title", &[("rule", Arg::from(rule))])
    }
}

fn rule_title(p: &Page<'_>, rule: &str) -> String {
    escape(&rule_title_text(p, rule))
}

fn disposition_label(p: &Page<'_>, source: &str, kind: &str) -> String {
    let id = crate::rules::disposition_label_id(source, kind);
    if id.is_empty() { code(kind) } else { p.t(id) }
}

#[allow(
    clippy::too_many_lines,
    reason = "rule table, rule findings and dispositions in report order"
)]
fn optional_sections(p: &mut Page<'_>, r: &Report) {
    let disp: std::collections::BTreeMap<&str, &crate::Disposition> = r
        .dispositions
        .iter()
        .flatten()
        .map(|d| (d.finding.as_str(), d))
        .collect();
    if let Some(rc) = &r.rule_checks {
        p.h2("sec-rules", "report-sec-rules");
        let t = p.t("report-rules-intro");
        p.p(&t);
        if let Some(rs) = &r.rule_set {
            p.kv_open();
            p.kv(
                "report-rules-set",
                &format!(
                    "{} {}<br>{}",
                    code(&rs.id),
                    code(&rs.version),
                    hash(&rs.content_hash)
                ),
            );
            p.kv_close();
        }
        let not_full = rc.iter().filter(|c| c.result != "checked").count();
        if not_full > 0 {
            let t = p.f("report-rules-not-full", &[("count", n(not_full))]);
            let _ = write!(p.out, "<p><strong>! {t}</strong></p>");
        }
        let findings: Vec<(&crate::RuleCheck, &crate::RuleFinding)> = rc
            .iter()
            .flat_map(|c| c.findings.iter().map(move |f| (c, f)))
            .collect();
        if findings.is_empty() {
            let t = p.t("report-rules-no-findings");
            p.p(&t);
        } else {
            let blocking = findings.iter().filter(|(_, f)| f.blocking).count();
            let t = p.f(
                "report-rules-findings",
                &[("count", n(findings.len())), ("blocking", n(blocking))],
            );
            p.p(&t);
        }
        if rc.is_empty() {
            let t = p.t("report-none");
            p.p(&t);
        } else {
            p.table_open(&[
                "report-col-rule",
                "report-col-title",
                "report-col-status",
                "report-col-findings",
                "report-col-reason",
                "report-col-not-checked",
            ]);
            for c in rc {
                let not_checked = if c.not_checked.is_empty() {
                    String::new()
                } else {
                    let mut s = String::from("<ul lang=\"en\">");
                    for x in &c.not_checked {
                        let _ = write!(s, "<li>{}</li>", escape(x));
                    }
                    s.push_str("</ul>");
                    s
                };
                p.row(&[
                    format!(
                        "{}<br><span class=\"muted\">{}</span>",
                        code(&c.rule),
                        code(&c.subject)
                    ),
                    rule_title(p, &c.rule),
                    rule_status(p, &c.result),
                    n_text(c.findings.len()),
                    format!("<span lang=\"en\">{}</span>", escape(&c.text)),
                    not_checked,
                ]);
            }
            p.table_close();
        }
        for (i, (c, f)) in findings.iter().enumerate() {
            let title = rule_title_text(p, &c.rule);
            let h = p.f(
                "report-rule-finding-heading",
                &[
                    ("n", n(i + 1)),
                    ("rule", Arg::from(c.rule.as_str())),
                    ("title", Arg::from(title.as_str())),
                ],
            );
            let _ = write!(p.out, "<h3 id=\"rule-finding-{}\">{h}</h3>", i + 1);
            p.kv_open();
            // The localized message is rendered from the finding's parameters after hashing
            // (ADR-0038); the engine's English text stays next to it.
            let msg_id = format!("rule-{}-message", c.rule);
            let args = f.args();
            if p.c.has(p.lang, &msg_id) && f.has_message_params(&c.rule) {
                let fa: Vec<(&str, Arg)> = args
                    .iter()
                    .map(|(k, v)| (*k, Arg::from(v.as_str())))
                    .collect();
                let m = p.f(&msg_id, &fa);
                p.kv("report-field-message", &format!("<strong>{m}</strong>"));
            }
            p.kv(
                "rule-engine-message",
                &format!("<span lang=\"en\">{}</span>", escape(&f.message)),
            );
            p.kv("report-field-rule-finding-id", &code(&f.id));
            p.kv("report-field-finding-id", &hash(&f.finding_id));
            p.kv("report-field-severity", &severity(p, &f.severity));
            let b = if f.blocking {
                format!("<strong>! {}</strong>", p.yes_no(true))
            } else {
                p.yes_no(false)
            };
            p.kv("report-col-blocking", &b);
            if let Some(func) = &f.function {
                p.kv("report-field-function", &code(func));
            }
            p.kv("report-field-location", &code(&f.location));
            if let Some(u) = &f.unit {
                p.kv("report-field-block", &code(u));
            }
            if !f.source_refs.is_empty() {
                p.kv("report-field-source", &code(&f.source_refs.join(", ")));
            }
            for (k, v) in &f.evidence {
                let id = format!("rule-evidence-{k}");
                let label = if p.c.has(p.lang, &id) {
                    p.t(&id)
                } else {
                    code(k)
                };
                let _ = write!(
                    p.out,
                    "<tr><th scope=\"row\">{label}</th><td><code lang=\"en\">{}</code></td></tr>",
                    escape(v)
                );
            }
            if !f.path.is_empty() {
                let mut s = String::from("<ol class=\"path\">");
                for hop in &f.path {
                    let _ = write!(s, "<li><code>{}</code></li>", escape(hop));
                }
                s.push_str("</ol>");
                if f.widened {
                    let _ = write!(s, "<p><strong>! {}</strong></p>", p.t("rule-path-widened"));
                }
                p.kv("report-field-evidence-path", &s);
            }
            if let Some(d) = disp.get(f.finding_id.as_str()) {
                p.kv(
                    "report-field-disposition",
                    &format!(
                        "<strong>{}</strong> ({}, {}, {})<br>{}",
                        disposition_label(p, &d.source, &d.disposition),
                        escape(&d.by),
                        escape(&d.role),
                        code(&d.at),
                        escape(&d.reason)
                    ),
                );
            }
            p.kv_close();
        }
        p.end();
    }
    if let Some(ds) = &r.dispositions {
        p.h2("sec-disp", "report-sec-dispositions");
        let t = p.t("report-disp-intro");
        p.p(&t);
        if ds.is_empty() {
            let t = p.t("report-disp-none");
            p.p(&t);
        } else {
            p.table_open(&[
                "report-col-finding",
                "report-col-source",
                "report-col-disposition",
                "report-col-by",
                "report-col-at",
                "report-col-justification",
            ]);
            for d in ds {
                let mut finding = code(&d.finding_kind);
                if let Some(s) = &d.subject {
                    let _ = write!(finding, " {}", code(s));
                }
                if let Some(rf) = &d.rule_finding {
                    let _ = write!(finding, "<br>{}", code(rf));
                }
                let _ = write!(finding, "<br>{}", hash(&d.finding));
                let source = match d.source.as_str() {
                    "reconciliation" => p.t("report-source-reconciliation"),
                    "verdict" => p.t("report-source-verdict"),
                    "rule" => p.t("report-source-rule"),
                    other => code(other),
                };
                p.row(&[
                    finding,
                    source,
                    format!(
                        "<strong>{}</strong>",
                        disposition_label(p, &d.source, &d.disposition)
                    ),
                    format!("{} ({})", escape(&d.by), escape(&d.role)),
                    code(&d.at),
                    escape(&d.reason),
                ]);
            }
            p.table_close();
        }
        p.end();
    }
}

fn n_text(i: usize) -> String {
    i.to_string()
}

fn annexes(p: &mut Page<'_>, r: &Report, report_sha: &str) {
    p.h2("sec-reg", "report-sec-reg");
    let (a, b) = (p.t("report-reg-intro"), p.t("report-quoted-en"));
    p.p(&format!("{a} {b}"));
    p.table_open(&[
        "report-col-anchor",
        "report-col-quote",
        "report-col-role-lp",
        "report-col-still",
    ]);
    for q in QUOTES {
        let cells = [
            format!("<span lang=\"en\">{}</span>", escape(q.anchor)),
            format!(
                "<span lang=\"en\">\u{201c}{}\u{201d}</span><br><span class=\"src\" lang=\"en\">{}</span>",
                escape(q.text),
                escape(q.source)
            ),
            p.t(q.role_id),
            p.t(q.still_id),
        ];
        p.row(&cells);
    }
    p.table_close();
    p.end();
    p.h2("sec-repro", "report-sec-repro");
    let t = p.t("report-repro-text");
    p.p(&t);
    p.kv_open();
    p.kv("report-field-report-sha256", &hash(report_sha));
    p.kv(
        "report-field-generator",
        &code(&format!("LogicProof {}", r.generator)),
    );
    p.kv("report-field-template", &code(TEMPLATE_VERSION));
    p.kv("report-field-render", &code(lp_render::RENDER_VERSION));
    p.kv("report-field-language", &code(p.lang.as_str()));
    p.kv_close();
    p.end();
}
