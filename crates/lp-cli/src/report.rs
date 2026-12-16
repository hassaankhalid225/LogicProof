//! `logicproof report …`: the change impact record as HTML, JSON or SARIF (`lp-report`,
//! ADR-0035). Reads an analysis result (`impact --json`) or a bare impact report, optionally a
//! signed change record, approvals and the two project folders for network diagrams. Every
//! input is checked against the others before anything is written. Deterministic: no clock,
//! no environment, no network; the same inputs give byte-identical files.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::Write as _;

use lp_canon::Value;
use lp_i18n::Lang;
use lp_ir::{Body, Network, NetworkContent, Unit};
use lp_report::{Diagram, Format, RecordInput, Report, ResultInput};
use lp_safety::Hints;

use crate::{Io, Outcome};

/// Usage text of `report`.
pub(crate) const USAGE: &str = "\
USAGE:
    logicproof report [OPTIONS] --out <file> <result-or-impact>

Writes the change impact record of an analysis: identification, changes, impact verdicts with
evidence paths, suggested revalidation scope, coverage and limits, decision and approvals, the
regulation mapping (verbatim quotes only) and the hashes needed to reproduce it. The input is
the result document of `logicproof impact --json` (with --revalidation for section D) or the
impact report a change record binds (`record --report-out`). LogicProof flags and suggests;
the record is evidence for a decision by a qualified person, not an acceptance.

OPTIONS:
    --format <f>        html (default; one self-contained file, print-friendly), json
                        (canonical, language-free, schema logicproof.report/1), sarif
                        (SARIF 2.1.0) or pdf (not available in this version, ADR-0035)
    --lang <l>          en (default) or de; changes the presentation only, never a hash
    --out <file>        File to write (must not exist)
    --record <file>     Signed change record (`logicproof record`); it must bind exactly
                        this impact report
    --approval <file>   Approval statement of that record (server); may be repeated
    --pubkey <file>     Trusted public key: check the record and approval signatures and
                        refuse on failure (without it they are read and marked \"not checked\")
    --old <folder>      Old version, for diagrams of the changed LAD/FBD networks
    --new <folder>      New version (with --old); both must be the analysed versions
    --hints <file>      Model hints used for the analysis (with --old/--new)

EXIT STATUS:
    0  report written   2  usage, input or consistency error (nothing written)";

fn usage(msg: &str) -> Outcome {
    Outcome::Usage(format!("logicproof report: {msg}\n\n{USAGE}"))
}

#[derive(Default)]
struct Args {
    input: Option<String>,
    format: Option<String>,
    lang: Option<String>,
    out: Option<String>,
    record: Option<String>,
    approvals: Vec<String>,
    pubkey: Option<String>,
    old: Option<String>,
    new: Option<String>,
    hints: Option<String>,
}

fn parse(args: &[String]) -> Result<Args, Outcome> {
    let mut a = Args::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| usage(&format!("{arg} needs a value")))
        };
        let slot = match arg.as_str() {
            "--format" => &mut a.format,
            "--lang" => &mut a.lang,
            "--out" => &mut a.out,
            "--record" => &mut a.record,
            "--pubkey" => &mut a.pubkey,
            "--old" => &mut a.old,
            "--new" => &mut a.new,
            "--hints" => &mut a.hints,
            "--approval" => {
                a.approvals.push(value()?);
                continue;
            }
            s if s.starts_with('-') => return Err(usage(&format!("unknown option: {s}"))),
            s => {
                if a.input.replace(s.to_owned()).is_some() {
                    return Err(usage("expected one result or impact-report file"));
                }
                continue;
            }
        };
        if slot.replace(value()?).is_some() {
            return Err(usage(&format!("{arg} given twice")));
        }
    }
    Ok(a)
}

/// Parses `--lang` (default `en`).
pub(crate) fn lang_of(v: Option<&str>) -> Result<Lang, String> {
    match v {
        None => Ok(Lang::En),
        Some(s) => Lang::parse(s).ok_or_else(|| format!("--lang {s:?}: expected en or de")),
    }
}

fn read(io: &Io<'_>, path: &str) -> Result<Vec<u8>, Outcome> {
    (io.read)(path).map_err(|e| usage(&format!("{path}: {e}")))
}

/// Reads model hints (or none).
pub(crate) fn hints_of(io: &Io<'_>, path: Option<&str>) -> Result<Hints, String> {
    match path {
        None => Ok(Hints::none()),
        Some(p) => {
            let b = (io.read)(p).map_err(|e| format!("{p}: {e}"))?;
            let t = String::from_utf8(b).map_err(|_| format!("{p}: not UTF-8"))?;
            Hints::parse(&t).map_err(|e| format!("{p} is not valid: {}", e.join("; ")))
        }
    }
}

/// Ingests one folder (same path as `diff` and `impact`).
pub(crate) fn ingest(
    io: &Io<'_>,
    path: &str,
    hints: &Hints,
) -> Result<lp_intake::Ingested, String> {
    match (io.folder)(path) {
        Some(Ok(s)) => Ok(lp_pipeline::ingest(s.as_ref(), hints)),
        Some(Err(e)) => Err(format!("{path}: {e}")),
        None => Err(format!("{path}: not a folder")),
    }
}

/// The networks a change list names, as (unit SIK, network ordinal), in order.
pub(crate) fn changed_networks(changes: &[Value]) -> BTreeSet<(String, u32)> {
    let mut out = BTreeSet::new();
    for ch in changes {
        for side in ["element_old", "element_new"] {
            let Some(Value::Object(e)) = (match ch {
                Value::Object(o) => o.get(side),
                _ => None,
            }) else {
                continue;
            };
            let (Some(Value::String(unit)), Some(Value::Int(net))) = (e.get("unit"), e.get("net"))
            else {
                continue;
            };
            if let Ok(n) = u32::try_from(net.get())
                && n > 0
            {
                out.insert((unit.clone(), n));
            }
        }
    }
    out
}

/// The network with this ordinal of the unit with this SIK.
pub(crate) fn network<'a>(
    units: &'a std::collections::BTreeMap<lp_ir::Sik, Unit>,
    sik: &str,
    ordinal: u32,
) -> Option<(&'a Unit, &'a Network)> {
    let u = units.values().find(|u| u.sik.as_str() == sik)?;
    match &u.body {
        Some(Body::Networks(ns)) => ns.iter().find(|n| n.ordinal == ordinal).map(|n| (u, n)),
        _ => None,
    }
}

/// Most diagrams in one report; the rest are named in the output message.
const MAX_DIAGRAMS: usize = 200;

/// Diagrams of the changed graph (LAD/FBD) networks; text networks are shown as line diffs in
/// the report already.
fn diagrams(a: &Args, io: &Io<'_>, result: &ResultInput) -> Result<(Vec<Diagram>, usize), String> {
    let (Some(old), Some(new)) = (&a.old, &a.new) else {
        if a.old.is_some() || a.new.is_some() {
            return Err("--old and --new go together".to_owned());
        }
        if a.hints.is_some() {
            return Err("--hints needs --old and --new".to_owned());
        }
        return Ok((Vec::new(), 0));
    };
    let hints = hints_of(io, a.hints.as_deref())?;
    let pair = lp_pipeline::Pair::new(ingest(io, old, &hints)?, ingest(io, new, &hints)?)
        .map_err(|e| format!("internal error: {e}"))?;
    let (so, sn) = pair
        .project_sems()
        .map_err(|e| format!("internal error: {e}"))?;
    for (name, sem, key) in [
        ("--old", so, "old_project_sem"),
        ("--new", sn, "new_project_sem"),
    ] {
        match lp_report_field(&result.doc, key) {
            Some(stated) if stated == sem.to_hex() => {}
            Some(stated) => {
                return Err(format!(
                    "{name}: this folder has project hash {sem}, the result was made from {stated}"
                ));
            }
            None => {
                return Err(format!(
                    "{name}: the input has no {key}; diagrams need the result document of `impact --json`"
                ));
            }
        }
    }
    let changes = match result.impact() {
        Value::Object(o) => match o.get("diff") {
            Some(Value::Object(d)) => match d.get("changes") {
                Some(Value::Array(a)) => a.clone(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    let mut out = Vec::new();
    let mut skipped = 0;
    for (sik, net) in changed_networks(&changes) {
        let o = network(&pair.old.linked.units, &sik, net);
        let n = network(&pair.new.linked.units, &sik, net);
        let is_graph = |x: Option<(&Unit, &Network)>| {
            x.is_some_and(|(_, n)| matches!(n.content, NetworkContent::Graph(_)))
        };
        if !is_graph(o) && !is_graph(n) {
            continue;
        }
        if out.len() == MAX_DIAGRAMS {
            skipped += 1;
            continue;
        }
        let unit = o.or(n).map_or_else(|| sik.clone(), |(u, _)| u.name.clone());
        out.push(Diagram {
            unit,
            network: net,
            old: o.map(|(_, n)| n.clone()),
            new: n.map(|(_, n)| n.clone()),
        });
    }
    Ok((out, skipped))
}

fn lp_report_field(v: &Value, k: &str) -> Option<String> {
    match v {
        Value::Object(o) => match o.get(k) {
            Some(Value::String(s)) => Some(s.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// Writes a new file; refuses to overwrite.
pub(crate) fn write_new(path: &str, bytes: &[u8]) -> Result<(), String> {
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("{path}: {e}"))?;
    f.write_all(bytes)
        .and_then(|()| f.sync_all())
        .map_err(|e| format!("{path}: {e}"))
}

/// `logicproof report …`.
pub(crate) fn run(args: &[String], io: &Io<'_>) -> Outcome {
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        return Outcome::Stdout(USAGE.to_owned());
    }
    match build(args, io) {
        Ok(o) | Err(o) => o,
    }
}

fn build(args: &[String], io: &Io<'_>) -> Result<Outcome, Outcome> {
    let a = parse(args)?;
    let format = match a.format.as_deref() {
        None => Format::Html,
        Some(s) => Format::parse(s).ok_or_else(|| {
            usage(&format!(
                "--format {s:?}: expected html, json, sarif or pdf"
            ))
        })?,
    };
    let lang = lang_of(a.lang.as_deref()).map_err(|e| usage(&e))?;
    if format == Format::Pdf {
        return Err(Outcome::Usage(format!(
            "logicproof report: {}",
            lp_report::ReportError::PdfUnavailable
        )));
    }
    let input = a
        .input
        .as_deref()
        .ok_or_else(|| usage("expected a result or impact-report file"))?;
    let out = a.out.as_deref().ok_or_else(|| usage("--out is required"))?;
    let fail = |e: lp_report::ReportError| Outcome::Usage(format!("logicproof report: {e}"));
    let result = ResultInput::parse(&read(io, input)?).map_err(fail)?;
    let key = match &a.pubkey {
        None => None,
        Some(p) => {
            let t =
                String::from_utf8(read(io, p)?).map_err(|_| usage(&format!("{p}: not UTF-8")))?;
            Some(lp_evidence::PublicKey::from_pem(&t).map_err(|e| usage(&format!("{p}: {e}")))?)
        }
    };
    let (diagrams, skipped) = diagrams(&a, io, &result).map_err(|e| usage(&e))?;
    let mut rep = Report::new(lp_pipeline::TOOL_VERSION, result);
    match &a.record {
        Some(p) => {
            let rec = RecordInput::read(&read(io, p)?, key.as_ref()).map_err(fail)?;
            rep = rep.with_record(rec).map_err(fail)?;
        }
        None if !a.approvals.is_empty() => return Err(usage("--approval needs --record")),
        None if key.is_some() => return Err(usage("--pubkey needs --record")),
        None => {}
    }
    for p in &a.approvals {
        rep.add_approval(&read(io, p)?, key.as_ref())
            .map_err(fail)?;
    }
    rep.diagrams = diagrams;
    rep.projects_read = a.old.is_some() && a.new.is_some();
    let bytes = rep.render(format, lang).map_err(fail)?;
    write_new(out, &bytes).map_err(|e| Outcome::Usage(format!("logicproof report: {e}")))?;
    let mut msg = format!(
        "wrote {out} ({}, {}): report JSON SHA-256 {}, impact hash {}",
        format.as_str(),
        lang.as_str(),
        rep.report_sha256(),
        rep.result.impact_hash
    );
    if let Some(r) = &rep.record {
        let _ = write!(
            msg,
            ", record {} (signature {})",
            r.record_hash,
            match r.signature {
                lp_report::SigCheck::Verified(_) => "verified",
                lp_report::SigCheck::NotChecked => "not checked",
            }
        );
    }
    if skipped > 0 {
        let _ = write!(
            msg,
            "\n{skipped} more changed networks are not drawn (limit {MAX_DIAGRAMS}); use `logicproof render`"
        );
    }
    Ok(Outcome::Stdout(msg))
}
