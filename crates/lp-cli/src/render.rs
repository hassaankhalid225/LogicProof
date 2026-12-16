//! `logicproof render …`: deterministic, accessible SVG of one network, or of the old and new
//! version of a network side by side (`lp-render`, ADR-0035). Changed elements are marked by
//! shape and text label, never by colour alone (FR-051). With `--table` the text alternative
//! (one line per element) is written instead of the SVG.

use std::fmt::Write as _;

use lp_canon::Value;
use lp_render::{View, render_network, render_network_diff};

use crate::report::{changed_networks, hints_of, ingest, lang_of, network, write_new};
use crate::{Io, Outcome};

/// Usage text of `render`.
pub(crate) const USAGE: &str = "\
USAGE:
    logicproof render [OPTIONS] --unit <name> --network <n> <folder>
    logicproof render [OPTIONS] --unit <name> --network <n> <old-folder> <new-folder>
    logicproof render [OPTIONS] <old-folder> <new-folder>

Draws a LAD/FBD network of a folder of exports as SVG (SCL/ST networks as text), or the old
and new version of a network side by side with changed, added and removed elements marked by
shape and text label. Without --unit and --network, lists the networks the change set names.
The drawing is a presentation of the exports for review; it is not the vendor editor's view.

OPTIONS:
    --unit <name>       Block name (or its identity key, as `logicproof diff --json` shows it)
    --network <n>       Network number (1-based)
    --lang <l>          en (default) or de
    --hints <file>      Model hints (both versions)
    --table             Write the text alternative (one line per element) instead of SVG
    --out <file>        File to write (must not exist); default: standard output";

fn usage(msg: &str) -> Outcome {
    Outcome::Usage(format!("logicproof render: {msg}\n\n{USAGE}"))
}

#[derive(Default)]
struct Args {
    folders: Vec<String>,
    unit: Option<String>,
    network: Option<String>,
    lang: Option<String>,
    hints: Option<String>,
    out: Option<String>,
    table: bool,
}

fn parse(args: &[String]) -> Result<Args, Outcome> {
    let mut a = Args::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let slot = match arg.as_str() {
            "--unit" => &mut a.unit,
            "--network" => &mut a.network,
            "--lang" => &mut a.lang,
            "--hints" => &mut a.hints,
            "--out" => &mut a.out,
            "--table" => {
                a.table = true;
                continue;
            }
            s if s.starts_with('-') => return Err(usage(&format!("unknown option: {s}"))),
            s => {
                a.folders.push(s.to_owned());
                continue;
            }
        };
        let v = it
            .next()
            .cloned()
            .ok_or_else(|| usage(&format!("{arg} needs a value")))?;
        if slot.replace(v).is_some() {
            return Err(usage(&format!("{arg} given twice")));
        }
    }
    if a.folders.is_empty() || a.folders.len() > 2 {
        return Err(usage("expected one folder, or an old and a new folder"));
    }
    Ok(a)
}

/// The unit SIK for a name or SIK; refuses an ambiguous name.
fn resolve(
    units: &std::collections::BTreeMap<lp_ir::Sik, lp_ir::Unit>,
    name: &str,
) -> Result<Option<String>, String> {
    if units.keys().any(|s| s.as_str() == name) {
        return Ok(Some(name.to_owned()));
    }
    let hits: Vec<&str> = units
        .values()
        .filter(|u| u.name == name)
        .map(|u| u.sik.as_str())
        .collect();
    match hits.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some((*one).to_owned())),
        many => Err(format!(
            "--unit {name:?} names {} blocks; give the identity key: {}",
            many.len(),
            many.join(", ")
        )),
    }
}

fn table(v: &View) -> String {
    let mut s = format!("{}\n{}\n", v.title, v.desc);
    if let Some(n) = &v.note {
        s.push_str(n);
        s.push('\n');
    }
    for r in &v.rows {
        let _ = writeln!(
            s,
            "{}\t{}\t{}\t{}\t{}",
            r.side.map_or("-", lp_render::Side::as_str),
            r.element,
            r.mark.as_str(),
            r.kind,
            r.detail
        );
    }
    s
}

/// `logicproof render …`.
pub(crate) fn run(args: &[String], io: &Io<'_>) -> Outcome {
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        return Outcome::Stdout(USAGE.to_owned());
    }
    match draw(args, io) {
        Ok(o) | Err(o) => o,
    }
}

fn draw(args: &[String], io: &Io<'_>) -> Result<Outcome, Outcome> {
    let a = parse(args)?;
    let lang = lang_of(a.lang.as_deref()).map_err(|e| usage(&e))?;
    let hints = hints_of(io, a.hints.as_deref()).map_err(|e| usage(&e))?;
    let net_no = match &a.network {
        None => None,
        Some(s) => Some(
            s.parse::<u32>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| usage(&format!("--network {s:?}: expected a number from 1")))?,
        ),
    };
    let view = if let [folder] = a.folders.as_slice() {
        let (Some(unit), Some(n)) = (&a.unit, net_no) else {
            return Err(usage("one folder needs --unit and --network"));
        };
        let ing = ingest(io, folder, &hints).map_err(|e| usage(&e))?;
        let sik = resolve(&ing.linked.units, unit)
            .map_err(|e| usage(&e))?
            .ok_or_else(|| usage(&format!("{folder}: no block {unit:?}")))?;
        let (u, net) = network(&ing.linked.units, &sik, n)
            .ok_or_else(|| usage(&format!("{folder}: {unit:?} has no network {n}")))?;
        render_network(net, &u.name, lang, "net").map_err(|e| usage(&e.0))?
    } else {
        let (old, new) = (&a.folders[0], &a.folders[1]);
        let pair = lp_pipeline::Pair::new(
            ingest(io, old, &hints).map_err(|e| usage(&e))?,
            ingest(io, new, &hints).map_err(|e| usage(&e))?,
        )
        .map_err(|e| usage(&format!("internal error: {e}")))?;
        let (Some(unit), Some(n)) = (&a.unit, net_no) else {
            if a.unit.is_some() || net_no.is_some() {
                return Err(usage("--unit and --network go together"));
            }
            let changes = match pair.changes.to_value() {
                Value::Object(o) => match o.get("changes") {
                    Some(Value::Array(c)) => c.clone(),
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };
            let mut s = String::from("Networks named by the change set (unit, network):\n");
            let nets = changed_networks(&changes);
            for (sik, n) in &nets {
                let name = network(&pair.new.linked.units, sik, *n)
                    .or_else(|| network(&pair.old.linked.units, sik, *n))
                    .map_or(sik.as_str(), |(u, _)| u.name.as_str());
                let _ = writeln!(s, "  --unit {name} --network {n}    ({sik})");
            }
            if nets.is_empty() {
                s.push_str("  none\n");
            }
            s.pop();
            return Ok(Outcome::Stdout(s));
        };
        let so = resolve(&pair.old.linked.units, unit).map_err(|e| usage(&e))?;
        let sn = resolve(&pair.new.linked.units, unit).map_err(|e| usage(&e))?;
        let o = so.and_then(|s| network(&pair.old.linked.units, &s, n));
        let nw = sn.and_then(|s| network(&pair.new.linked.units, &s, n));
        if o.is_none() && nw.is_none() {
            return Err(usage(&format!(
                "no network {n} of {unit:?} in either version"
            )));
        }
        let name = o.or(nw).map_or(unit.as_str(), |(u, _)| u.name.as_str());
        render_network_diff(o.map(|x| x.1), nw.map(|x| x.1), name, n, lang, "diff")
            .map_err(|e| usage(&e.0))?
    };
    let text = if a.table { table(&view) } else { view.svg };
    if let Some(p) = &a.out {
        write_new(p, text.as_bytes()).map_err(|e| usage(&e))?;
        Ok(Outcome::Stdout(format!("wrote {p}: {}", view.title)))
    } else {
        let mut t = text;
        if t.ends_with('\n') {
            t.pop();
        }
        Ok(Outcome::Stdout(t))
    }
}
