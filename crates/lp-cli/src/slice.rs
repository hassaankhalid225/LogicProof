//! `logicproof slice <folder>`: slices of criteria over the ScanDG of a linked project, with
//! witness paths and the standard-to-safety feeder trace (`lp-graph`, `lp-slice`).
//! Deterministic: no clock, no environment, no network.

use std::fmt::Write as _;

use lp_canon::{Object, Value, to_canonical_string};
use lp_graph::{GraphOptions, Mode};
use lp_intake::IngestOptions;
use lp_safety::{Boundary, Hints, Register, Resolver};
use lp_slice::{Criterion, CriterionKind, SliceMode, Slicer};

use crate::{Io, Outcome};

/// Usage text of `slice`.
pub(crate) const USAGE: &str = "\
USAGE:
    logicproof slice [OPTIONS] <folder>

Builds the scan dependence graph of a folder of exports linked into one project and prints,
for each criterion, the ops and value sources it may depend on (outputs: backward slice;
inputs: forward slice), how precise each part is, and shortest witness paths. The result is
evidence for review by a qualified person; it does not certify anything.

CRITERIA (at least one source, or --feeders):
    --criterion <ref>   A location, e.g. '\"Tag\"' or '\"DB\".member[3]' (repeatable)
    --kind <kind>       Kind of the --criterion locations: safety-output (default),
                        safety-input, standard-tag-read-by-safety, safety-domain-output
    --register <file>   Criteria of the confirmed safety functions of a register (JSON)
    --boundary          Criteria of the safety boundary ($boundary: K2 and K4)

OPTIONS:
    --mode <mode>       ci, is or ci+refine (default ci+refine)
    --hints <file>      Model hints (OB kinds, F-runtime groups, F-I/O channels)
    --feeders           Also print the standard-to-safety feeder trace
    --witness           Print witness paths
    --no-kills          Analysis option analysis.kills = off (A-08)
    --json              Canonical JSON instead of text

EXIT CODES:
    0  done
    1  done, with findings to review: a criterion location without node, a refinement that
       fell back to ci, an incomplete boundary (AN-02) or blocking project diagnostics
    2  usage or I/O error, invalid hints or register, or an internal graph error";

#[allow(
    clippy::struct_excessive_bools,
    reason = "independent command-line flags"
)]
#[derive(Debug, Default)]
struct Args {
    criteria: Vec<String>,
    kind: Option<String>,
    register: Option<String>,
    hints: Option<String>,
    mode: Option<String>,
    boundary: bool,
    feeders: bool,
    witness: bool,
    no_kills: bool,
    json: bool,
    folder: Option<String>,
}

fn usage(msg: &str) -> Outcome {
    Outcome::Usage(format!("logicproof slice: {msg}\n\n{USAGE}"))
}

fn parse_args(args: &[String]) -> Result<Args, Outcome> {
    let mut a = Args::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| usage(&format!("{name} needs a value")))
        };
        match arg.as_str() {
            "--criterion" => a.criteria.push(value("--criterion")?),
            "--kind" => a.kind = Some(value("--kind")?),
            "--register" => a.register = Some(value("--register")?),
            "--hints" => a.hints = Some(value("--hints")?),
            "--mode" => a.mode = Some(value("--mode")?),
            "--boundary" => a.boundary = true,
            "--feeders" => a.feeders = true,
            "--witness" => a.witness = true,
            "--no-kills" => a.no_kills = true,
            "--json" => a.json = true,
            s if s.starts_with('-') => return Err(usage(&format!("unknown option: {s}"))),
            s => {
                if a.folder.replace(s.to_owned()).is_some() {
                    return Err(usage("more than one folder given"));
                }
            }
        }
    }
    Ok(a)
}

fn read_text(io: &Io<'_>, path: &str) -> Result<String, Outcome> {
    let bytes = (io.read)(path).map_err(|e| usage(&format!("{path}: {e}")))?;
    String::from_utf8(bytes).map_err(|_| usage(&format!("{path}: not UTF-8")))
}

/// `logicproof slice …`.
#[allow(
    clippy::too_many_lines,
    reason = "argument handling, criteria and output in order"
)]
pub(crate) fn run(args: &[String], io: &Io<'_>) -> Outcome {
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        return Outcome::Stdout(USAGE.to_owned());
    }
    let a = match parse_args(args) {
        Ok(a) => a,
        Err(o) => return o,
    };
    let mode = match a.mode.as_deref() {
        None => SliceMode::CiRefine,
        Some(m) => match SliceMode::parse(m) {
            Some(m) => m,
            None => return usage(&format!("unknown mode: {m}")),
        },
    };
    let kind = match a.kind.as_deref() {
        None => CriterionKind::SafetyOutput,
        Some(k) => match CriterionKind::parse(k) {
            Some(k) => k,
            None => return usage(&format!("unknown kind: {k}")),
        },
    };
    if a.criteria.is_empty() && a.register.is_none() && !a.boundary && !a.feeders {
        return usage("no criterion given (--criterion, --register, --boundary or --feeders)");
    }
    let hints = match &a.hints {
        Some(p) => match read_text(io, p).map(|t| Hints::parse(&t)) {
            Ok(Ok(h)) => h,
            Ok(Err(e)) => return usage(&format!("{p} is not valid: {}", e.join("; "))),
            Err(o) => return o,
        },
        None => Hints::none(),
    };
    let register = match &a.register {
        Some(p) => match read_text(io, p).map(|t| Register::parse(&t)) {
            Ok(Ok(r)) => Some(r),
            Ok(Err(e)) => return usage(&format!("{p} is not valid: {}", e.join("; "))),
            Err(o) => return o,
        },
        None => None,
    };
    let Some(path) = a.folder.clone() else {
        return usage("no folder given");
    };
    let source = match (io.folder)(&path) {
        Some(Ok(s)) => s,
        Some(Err(e)) => return usage(&format!("{path}: {e}")),
        None => return usage(&format!("{path}: not a folder")),
    };
    let options = IngestOptions {
        hints: hints.model_hints(),
        ..IngestOptions::default()
    };
    let p = lp_intake::ingest(source.as_ref(), &options);
    let project_sem = match p.project_sem() {
        Ok(h) => h.to_hex(),
        Err(e) => return Outcome::Usage(format!("logicproof slice: internal error: {e}")),
    };
    let mut findings = p.has_blocking();
    // Criteria.
    let resolver = Resolver::new(&p.model);
    let mut criteria: Vec<Criterion> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    for r in &a.criteria {
        match resolver.resolve_text(r) {
            Ok(res) => criteria.push(Criterion {
                id: r.clone(),
                locations: vec![res.location],
                kind,
            }),
            Err(e) => return usage(&format!("criterion {r}: {}", e.message())),
        }
    }
    if let Some(reg) = &register {
        let (c, diags) = lp_safety::criteria::from_register(reg, &resolver);
        criteria.extend(c);
        for d in diags {
            findings = true;
            notes.push(d.message);
        }
    }
    if a.boundary {
        let b = Boundary::compute(&p.model, &hints);
        criteria.extend(lp_safety::criteria::from_boundary(&b));
    }
    let catalog = match lp_catalog::Catalogue::builtin() {
        Ok(c) => c,
        Err(e) => return Outcome::Usage(format!("logicproof slice: internal error: {e}")),
    };
    let gopts = GraphOptions {
        kills: !a.no_kills,
        ..GraphOptions::default()
    };
    let mut slicer = Slicer::new(&p.model, catalog, mode, &gopts, &criteria);
    let mut reports = Vec::new();
    for c in &criteria {
        match slicer.slice(c) {
            Ok(r) => {
                findings |= !r.unmatched.is_empty() || r.refine.is_some_and(|x| !x.projection_ok);
                reports.push(r);
            }
            Err(e) => return Outcome::Usage(format!("logicproof slice: internal error: {e}")),
        }
    }
    let feeders = if a.feeders {
        match slicer.graph(Mode::Ci) {
            Ok(g) => {
                let t = lp_slice::feeder::trace(g);
                findings |= !t.incomplete.is_empty();
                Some(t)
            }
            Err(e) => return Outcome::Usage(format!("logicproof slice: internal error: {e}")),
        }
    } else {
        None
    };
    let coverage = match slicer.graph(Mode::Ci) {
        Ok(g) => g.coverage().clone(),
        Err(e) => return Outcome::Usage(format!("logicproof slice: internal error: {e}")),
    };
    let text = if a.json {
        let mut o = Object::new();
        o.insert("project_sem", project_sem.as_str());
        o.insert("mode", mode.as_str());
        o.insert(
            "notes",
            Value::Array(notes.iter().map(|n| Value::from(n.as_str())).collect()),
        );
        o.insert(
            "slices",
            Value::Array(
                reports
                    .iter()
                    .map(lp_slice::SliceReport::to_value)
                    .collect(),
            ),
        );
        if let Some(t) = &feeders {
            o.insert("feeders", t.to_value());
        }
        to_canonical_string(&Value::Object(o))
    } else {
        let mut s = format!(
            "project.sem {project_sem}\nmode {} (ci graph: {} nodes, {} edges, {} widened nodes)\n",
            mode.as_str(),
            coverage.nodes,
            coverage.edges,
            coverage.widened_nodes.len()
        );
        for n in &notes {
            let _ = writeln!(s, "NOTE {n}");
        }
        for r in &reports {
            s.push_str(&r.render_text(a.witness));
        }
        if let Some(t) = &feeders {
            s.push_str(&t.render_text(a.witness));
        }
        s
    };
    if findings {
        Outcome::Findings(text)
    } else {
        Outcome::Stdout(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_args(args: &[&str]) -> Outcome {
        let mut v = vec!["slice".to_owned()];
        v.extend(args.iter().map(|s| (*s).to_owned()));
        crate::run(
            &v,
            &Io {
                read: &|p| std::fs::read(p),
                folder: &crate::fs_folder,
            },
        )
    }

    fn text(o: &Outcome) -> &str {
        match o {
            Outcome::Stdout(t) | Outcome::Findings(t) | Outcome::Usage(t) => t,
        }
    }

    fn fixture() -> String {
        format!(
            "{}/../lp-slice/tests/projects/cell",
            env!("CARGO_MANIFEST_DIR")
        )
    }

    #[test]
    fn slice_text_and_json_are_deterministic() {
        let f = fixture();
        let args = ["--criterion", "\"Out\".motor", "--witness", f.as_str()];
        let a = run_args(&args);
        let b = run_args(&args);
        assert_eq!(a, b);
        let t = text(&a);
        assert!(t.contains("criterion \"Out\".motor"), "{t}");
        assert!(t.contains("witness for"), "{t}");
        let j1 = run_args(&["--json", "--feeders", "--criterion", "\"Out\".motor", &f]);
        let j2 = run_args(&["--json", "--feeders", "--criterion", "\"Out\".motor", &f]);
        assert_eq!(j1, j2);
        assert!(text(&j1).starts_with('{'), "{}", text(&j1));
    }

    #[test]
    fn usage_errors_exit_2() {
        assert!(matches!(run_args(&[]), Outcome::Usage(_)));
        assert!(matches!(
            run_args(&["--mode", "fast", "--feeders", "x"]),
            Outcome::Usage(_)
        ));
        let f = fixture();
        assert!(matches!(
            run_args(&["--criterion", "\"NoSuchTag\"", &f]),
            Outcome::Usage(_)
        ));
        let t = USAGE.to_lowercase();
        assert!(!t.contains("guarantee") && !t.contains("certifies"));
    }
}
