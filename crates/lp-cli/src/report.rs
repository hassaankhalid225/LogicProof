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

use crate::{Io, Outcome, i18n};

fn usage(msg: &str) -> Outcome {
    i18n::usage_error("report", msg)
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
                .ok_or_else(|| usage(&tr!("cli-needs-value", option = arg.as_str())))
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
            s if s.starts_with('-') => return Err(usage(&tr!("cli-unknown-option", option = s))),
            s => {
                if a.input.replace(s.to_owned()).is_some() {
                    return Err(usage(&tr!("cli-report-one-input")));
                }
                continue;
            }
        };
        if slot.replace(value()?).is_some() {
            return Err(usage(&tr!("cli-given-twice", option = arg.as_str())));
        }
    }
    Ok(a)
}

/// Parses `--lang` (default `en`).
pub(crate) fn lang_of(v: Option<&str>) -> Result<Lang, String> {
    match v {
        None => Ok(Lang::En),
        Some(s) => Lang::parse(s).ok_or_else(|| tr!("cli-lang-invalid", value = s)),
    }
}

fn read(io: &Io<'_>, path: &str) -> Result<Vec<u8>, Outcome> {
    (io.read)(path).map_err(|e| usage(&i18n::io_error(path, &e)))
}

/// Reads model hints (or none).
pub(crate) fn hints_of(io: &Io<'_>, path: Option<&str>) -> Result<Hints, String> {
    match path {
        None => Ok(Hints::none()),
        Some(p) => {
            let b = (io.read)(p).map_err(|e| i18n::io_error(p, &e))?;
            let t = String::from_utf8(b).map_err(|_| tr!("cli-not-utf8", path = p))?;
            Hints::parse(&t).map_err(|e| tr!("cli-invalid-file", path = p, errors = e.join("; ")))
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
        Some(Err(e)) => Err(tr!("cli-folder-error", path = path, error = e)),
        None => Err(tr!("cli-not-folder", path = path)),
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
            return Err(tr!("cli-go-together", first = "--old", second = "--new"));
        }
        if a.hints.is_some() {
            return Err(tr!(
                "cli-needs-option",
                option = "--hints",
                needed = "--old, --new"
            ));
        }
        return Ok((Vec::new(), 0));
    };
    let hints = hints_of(io, a.hints.as_deref())?;
    let pair = lp_pipeline::Pair::new(ingest(io, old, &hints)?, ingest(io, new, &hints)?)
        .map_err(|e| tr!("cli-internal-error", error = e.to_string()))?;
    let (so, sn) = pair
        .project_sems()
        .map_err(|e| tr!("cli-internal-error", error = e.to_string()))?;
    for (name, sem, key) in [
        ("--old", so, "old_project_sem"),
        ("--new", sn, "new_project_sem"),
    ] {
        match lp_report_field(&result.doc, key) {
            Some(stated) if stated == sem.to_hex() => {}
            Some(stated) => {
                return Err(tr!(
                    "cli-report-project-mismatch",
                    option = name,
                    sem = sem.to_string(),
                    stated = stated
                ));
            }
            None => {
                return Err(tr!("cli-report-no-project-hash", option = name, key = key));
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
        .map_err(|e| i18n::io_error(path, &e))?;
    f.write_all(bytes)
        .and_then(|()| f.sync_all())
        .map_err(|e| i18n::io_error(path, &e))
}

/// `logicproof report …`.
pub(crate) fn run(args: &[String], io: &Io<'_>) -> Outcome {
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        return Outcome::Stdout(tr!("cli-help-report"));
    }
    match build(args, io) {
        Ok(o) | Err(o) => o,
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "one step after the other; the messages made the steps longer (ADR-0048)"
)]
fn build(args: &[String], io: &Io<'_>) -> Result<Outcome, Outcome> {
    let a = parse(args)?;
    let format = match a.format.as_deref() {
        None => Format::Html,
        Some(s) => {
            Format::parse(s).ok_or_else(|| usage(&tr!("cli-report-format-invalid", value = s)))?
        }
    };
    let lang = lang_of(a.lang.as_deref()).map_err(|e| usage(&e))?;
    if format == Format::Pdf {
        return Err(i18n::error("report", &tr!("cli-report-pdf-unavailable")));
    }
    let input = a
        .input
        .as_deref()
        .ok_or_else(|| usage(&tr!("cli-report-one-input")))?;
    let out = a
        .out
        .as_deref()
        .ok_or_else(|| usage(&tr!("cli-required", option = "--out <file>")))?;
    let fail = |e: lp_report::ReportError| i18n::error("report", &e.to_string());
    let result = ResultInput::parse(&read(io, input)?).map_err(fail)?;
    let key = match &a.pubkey {
        None => None,
        Some(p) => {
            let t = String::from_utf8(read(io, p)?)
                .map_err(|_| usage(&tr!("cli-not-utf8", path = p.as_str())))?;
            Some(lp_evidence::PublicKey::from_pem(&t).map_err(|e| {
                usage(&tr!(
                    "cli-pubkey-invalid",
                    path = p.as_str(),
                    error = e.to_string()
                ))
            })?)
        }
    };
    let (diagrams, skipped) = diagrams(&a, io, &result).map_err(|e| usage(&e))?;
    let mut rep = Report::new(lp_pipeline::TOOL_VERSION, result);
    match &a.record {
        Some(p) => {
            let rec = RecordInput::read(&read(io, p)?, key.as_ref()).map_err(fail)?;
            rep = rep.with_record(rec).map_err(fail)?;
        }
        None if !a.approvals.is_empty() => {
            return Err(usage(&tr!(
                "cli-needs-option",
                option = "--approval",
                needed = "--record"
            )));
        }
        None if key.is_some() => {
            return Err(usage(&tr!(
                "cli-needs-option",
                option = "--pubkey",
                needed = "--record"
            )));
        }
        None => {}
    }
    for p in &a.approvals {
        rep.add_approval(&read(io, p)?, key.as_ref())
            .map_err(fail)?;
    }
    rep.diagrams = diagrams;
    rep.projects_read = a.old.is_some() && a.new.is_some();
    let bytes = rep.render(format, lang).map_err(fail)?;
    write_new(out, &bytes).map_err(|e| i18n::error("report", &e))?;
    let mut msg = tr!(
        "cli-report-done",
        out = out,
        format = format.as_str(),
        lang = lang.as_str(),
        report_sha256 = rep.report_sha256().to_string(),
        impact_hash = rep.result.impact_hash.to_string()
    );
    if let Some(r) = &rep.record {
        let _ = write!(
            msg,
            "{}",
            match r.signature {
                lp_report::SigCheck::Verified(_) => tr!(
                    "cli-report-record-verified",
                    record_hash = r.record_hash.to_string()
                ),
                lp_report::SigCheck::NotChecked => tr!(
                    "cli-report-record-not-checked",
                    record_hash = r.record_hash.to_string()
                ),
            }
        );
    }
    if skipped > 0 {
        let _ = write!(
            msg,
            "\n{}",
            tr!(
                "cli-report-not-drawn",
                networks = skipped,
                limit = MAX_DIAGRAMS
            )
        );
    }
    Ok(Outcome::Stdout(msg))
}
