//! SARIF 2.1.0 form (RP-05). Only properties whose meaning was checked in the OASIS standard
//! (SARIF v2.1.0, OASIS Standard, 27 March 2020,
//! <https://docs.oasis-open.org/sarif/sarif/v2.1.0/os/sarif-v2.1.0-os.html>, accessed
//! 2026-12-16) are emitted:
//!
//! - `sarifLog.version` = `"2.1.0"` (§3.13.2) and `runs` (§3.13.4);
//! - `run.tool.driver.name` (§3.14.6, §3.18.2, §3.19.8) and `version` (§3.19.13);
//! - `result.ruleId` (§3.27.5), `message.text` (§3.27.11, §3.11);
//! - `result.kind` (§3.27.9): `review` for *affected* ("requires review by a human user to
//!   decide if it represents a problem"), `open` for *unknown* ("insufficient information to
//!   decide whether a problem exists"), `pass` for *not affected*, `informational` for
//!   suggested tests. `level` is omitted: for any kind other than `fail` it defaults to `none`
//!   (§3.27.10). No result has kind `fail`: LogicProof does not judge a change as a defect;
//! - `locations[].physicalLocation.artifactLocation.uri` (relative reference, §3.4.3, §3.10)
//!   and `region.startLine` (1-based, §3.30.2, §3.30.5), from the analysis source locations;
//! - property bags (`properties`, §3.8) for hashes and LogicProof fields.
//!
//! Output is canonical JSON, so it is byte-identical for the same report.

use std::fmt::Write as _;

use lp_canon::{Int, Object, Value, to_canonical_bytes};

use crate::html::change_label;
use crate::{DISCLAIMER, Report, field, list, opt_text, strings, text};

/// Percent-encodes a relative path as a URI reference (RFC 3986: unreserved characters and `/`
/// are kept).
pub(crate) fn uri_path(path: &str) -> String {
    let mut s = String::with_capacity(path.len());
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/') {
            s.push(char::from(b));
        } else {
            let _ = write!(s, "%{b:02X}");
        }
    }
    s
}

/// `file:line:col` or `file:line` → (file, line). Anything else → (whole text, none).
pub(crate) fn split_source(src: &str) -> (&str, Option<i64>) {
    let mut parts = src.rsplitn(3, ':');
    let last = parts.next().unwrap_or("");
    let mid = parts.next();
    let first = parts.next();
    let num = |s: &str| {
        (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<i64>().ok())
            .flatten()
            .filter(|n| *n >= 1)
    };
    match (first, mid) {
        (Some(f), Some(m)) if num(m).is_some() && num(last).is_some() => (f, num(m)),
        (None, Some(f)) if num(last).is_some() => (f, num(last)),
        _ => (src, None),
    }
}

fn location(src: &str) -> Value {
    let (file, line) = split_source(src);
    let mut al = Object::new();
    al.insert("uri", uri_path(file));
    let mut pl = Object::new();
    pl.insert("artifactLocation", Value::Object(al));
    if let Some(l) = line.and_then(|l| Int::try_from(l).ok()) {
        let mut rg = Object::new();
        rg.insert("startLine", Value::Int(l));
        pl.insert("region", Value::Object(rg));
    }
    let mut loc = Object::new();
    loc.insert("physicalLocation", Value::Object(pl));
    Value::Object(loc)
}

fn result(rule: &str, kind: &str, msg: String, locs: Vec<Value>, props: Object) -> Value {
    let mut o = Object::new();
    o.insert("ruleId", rule);
    o.insert("kind", kind);
    let mut m = Object::new();
    m.insert("text", msg);
    o.insert("message", Value::Object(m));
    if !locs.is_empty() {
        o.insert("locations", Value::Array(locs));
    }
    o.insert("properties", Value::Object(props));
    Value::Object(o)
}

/// Renders the SARIF log.
#[allow(
    clippy::too_many_lines,
    reason = "one block per result kind, in log order"
)]
pub(crate) fn render(r: &Report) -> Vec<u8> {
    let imp = r.result.impact();
    let changes = list(field(imp, "diff").unwrap_or(&Value::Null), "changes");
    let mut results = Vec::new();
    for f in list(imp, "functions") {
        let v = text(f, "verdict");
        let (kind, rule) = match v {
            "affected" => ("review", "impact/affected"),
            "not affected" => ("pass", "impact/not-affected"),
            _ => ("open", "impact/unknown"),
        };
        let ids = strings(f, "changes");
        let mut locs = Vec::new();
        for ch in changes
            .iter()
            .filter(|c| ids.iter().any(|i| i == text(c, "id")))
        {
            let mut src = strings(ch, "source_new");
            if src.is_empty() {
                src = strings(ch, "source_old");
            }
            locs.extend(src.iter().map(|s| location(s)));
        }
        locs.sort_by_key(|l| String::from_utf8(to_canonical_bytes(l)).unwrap_or_default());
        locs.dedup();
        let msg = format!(
            "Safety function {} ({}): {} (rule {}). {}",
            text(f, "id"),
            text(f, "name"),
            if kind == "open" { "unknown" } else { v },
            text(f, "rule"),
            text(f, "reason")
        );
        let mut props = Object::new();
        props.insert("functionId", text(f, "id"));
        props.insert("verdict", if kind == "open" { "unknown" } else { v });
        props.insert("verdictRule", text(f, "rule"));
        if let Some(path) = field(f, "path") {
            props.insert("evidencePath", path.clone());
        }
        props.insert(
            "changes",
            Value::Array(ids.into_iter().map(Value::from).collect()),
        );
        results.push(result(rule, kind, msg, locs, props));
    }
    if let Some(vc) = field(&r.result.doc, "vendor_compare") {
        for f in list(vc, "findings") {
            let blocking = matches!(field(f, "blocking"), Some(Value::Bool(true)));
            let msg = format!(
                "Reconciliation {} for {}: {}",
                text(f, "kind"),
                text(f, "subject"),
                text(f, "text")
            );
            let mut props = Object::new();
            props.insert("blocking", blocking);
            props.insert("subject", text(f, "subject"));
            results.push(result(
                &format!("reconciliation/{}", text(f, "kind")),
                "review",
                msg,
                Vec::new(),
                props,
            ));
        }
    }
    if let Some(rv) = field(&r.result.doc, "revalidation") {
        for t in list(rv, "tests") {
            if !matches!(field(t, "suggested"), Some(Value::Bool(true))) {
                continue;
            }
            let msg = format!(
                "Revalidation test {} suggested: {}",
                text(t, "id"),
                opt_text(t, "title").unwrap_or("")
            );
            let mut props = Object::new();
            props.insert("testId", text(t, "id"));
            props.insert(
                "functions",
                Value::Array(
                    strings(t, "functions")
                        .into_iter()
                        .map(Value::from)
                        .collect(),
                ),
            );
            results.push(result(
                "revalidation/suggested",
                "informational",
                msg,
                Vec::new(),
                props,
            ));
        }
    }
    for ch in changes {
        let mut locs: Vec<Value> = strings(ch, "source_new")
            .iter()
            .map(|s| location(s))
            .collect();
        if locs.is_empty() {
            locs = strings(ch, "source_old")
                .iter()
                .map(|s| location(s))
                .collect();
        }
        let msg = format!(
            "Change {}: {}",
            change_label(ch),
            strings(ch, "categories").join(", ")
        );
        let mut props = Object::new();
        props.insert("changeId", text(ch, "id"));
        if let Some(s) = field(ch, "semantic") {
            props.insert("semantic", s.clone());
        }
        results.push(result("change", "informational", msg, locs, props));
    }

    let mut driver = Object::new();
    driver.insert("name", "LogicProof");
    driver.insert("version", r.generator.as_str());
    let mut tool = Object::new();
    tool.insert("driver", Value::Object(driver));
    let mut props = Object::new();
    props.insert("notice", DISCLAIMER);
    props.insert("analysisVersion", text(imp, "analysis_version"));
    props.insert("impactHash", r.result.impact_hash.to_hex());
    props.insert("impactSha256", r.result.impact_sha256.to_hex());
    props.insert("diffHash", text(imp, "diff_hash"));
    props.insert("reportSha256", r.report_sha256().to_hex());
    if let Some(rec) = &r.record {
        props.insert("recordHash", rec.record_hash.to_hex());
    }
    let mut run = Object::new();
    run.insert("tool", Value::Object(tool));
    run.insert("results", Value::Array(results));
    run.insert("properties", Value::Object(props));
    let mut log = Object::new();
    log.insert("version", "2.1.0");
    log.insert("runs", Value::Array(vec![Value::Object(run)]));
    to_canonical_bytes(&Value::Object(log))
}
