//! `logicproof slice <folder>`: slices of criteria over the ScanDG of a linked project, with
//! witness paths and the standard-to-safety feeder trace (`lp-graph`, `lp-slice`).
//! Deterministic: no clock, no environment, no network.

use std::fmt::Write as _;
use std::io::Write;

use lp_canon::{Value, to_canonical_string};
use lp_graph::Mode;
use lp_intake::IngestOptions;
use lp_safety::{Boundary, Hints, Register, Resolver};
use lp_slice::feeder::Feeders;
use lp_slice::{Criterion, CriterionKind, Incompleteness, SliceMode, SliceReport, Slicer};

use crate::{Io, Outcome, i18n};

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
    /// `--max-graph-nodes`, `--is-clone-budget` (ADR-0060).
    limits: crate::limits::Flags,
    folder: Option<String>,
}

fn usage(msg: &str) -> Outcome {
    i18n::usage_error("slice", msg)
}

fn parse_args(args: &[String]) -> Result<Args, Outcome> {
    let mut a = Args::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut flag_value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| tr!("cli-needs-value", option = name))
        };
        match a.limits.take(arg, &mut flag_value) {
            Ok(true) => continue,
            Ok(false) => {}
            Err(m) => return Err(usage(&m)),
        }
        let mut value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| usage(&tr!("cli-needs-value", option = name)))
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
            s if s.starts_with('-') => return Err(usage(&tr!("cli-unknown-option", option = s))),
            s => {
                if a.folder.replace(s.to_owned()).is_some() {
                    return Err(usage(&tr!("cli-one-folder")));
                }
            }
        }
    }
    Ok(a)
}

fn read_text(io: &Io<'_>, path: &str) -> Result<String, Outcome> {
    let bytes = (io.read)(path).map_err(|e| usage(&i18n::io_error(path, &e)))?;
    String::from_utf8(bytes).map_err(|_| usage(&tr!("cli-not-utf8", path = path)))
}

/// `logicproof slice …`.
#[allow(
    clippy::too_many_lines,
    reason = "argument handling, criteria and output in order"
)]
pub(crate) fn run(args: &[String], io: &Io<'_>, out: &mut dyn Write) -> Outcome {
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        return Outcome::Stdout(tr!("cli-help-slice"));
    }
    let a = match parse_args(args) {
        Ok(a) => a,
        Err(o) => return o,
    };
    let mode = match a.mode.as_deref() {
        None => SliceMode::CiRefine,
        Some(m) => match SliceMode::parse(m) {
            Some(m) => m,
            None => return usage(&tr!("cli-unknown-mode", mode = m)),
        },
    };
    let kind = match a.kind.as_deref() {
        None => CriterionKind::SafetyOutput,
        Some(k) => match CriterionKind::parse(k) {
            Some(k) => k,
            None => return usage(&tr!("cli-slice-unknown-kind", kind = k)),
        },
    };
    if a.criteria.is_empty() && a.register.is_none() && !a.boundary && !a.feeders {
        return usage(&tr!("cli-slice-no-criterion"));
    }
    let hints = match &a.hints {
        Some(p) => match read_text(io, p).map(|t| Hints::parse(&t)) {
            Ok(Ok(h)) => h,
            Ok(Err(e)) => {
                return usage(&tr!(
                    "cli-invalid-file",
                    path = p.as_str(),
                    errors = e.join("; ")
                ));
            }
            Err(o) => return o,
        },
        None => Hints::none(),
    };
    let register = match &a.register {
        Some(p) => match read_text(io, p).map(|t| Register::parse(&t)) {
            Ok(Ok(r)) => Some(r),
            Ok(Err(e)) => {
                return usage(&tr!(
                    "cli-invalid-file",
                    path = p.as_str(),
                    errors = e.join("; ")
                ));
            }
            Err(o) => return o,
        },
        None => None,
    };
    let Some(path) = a.folder.clone() else {
        return usage(&tr!("cli-no-folder"));
    };
    let source = match (io.folder)(&path) {
        Some(Ok(s)) => s,
        Some(Err(e)) => return usage(&tr!("cli-folder-error", path = path.as_str(), error = e)),
        None => return usage(&tr!("cli-not-folder", path = path.as_str())),
    };
    let options = IngestOptions {
        hints: hints.model_hints(),
        ..IngestOptions::default()
    };
    let p = lp_intake::ingest(source.as_ref(), &options);
    let project_sem = match p.project_sem() {
        Ok(h) => h.to_hex(),
        Err(e) => return i18n::internal("slice", &e),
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
            Err(e) => {
                return usage(&tr!(
                    "cli-slice-criterion-invalid",
                    criterion = r.as_str(),
                    error = e.message()
                ));
            }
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
        Err(e) => return i18n::internal("slice", &e),
    };
    let gopts = lp_pipeline::graph_options(!a.no_kills, a.limits.limits());
    let mut slicer = Slicer::new(&p.model, catalog, mode, &gopts, &criteria);
    // Everything that is printed before the slices is computed first; then each slice is
    // written as soon as it is computed and dropped (no list of all reports in memory).
    let (coverage, project) = match slicer.graph(Mode::Ci) {
        Ok(g) => (g.coverage().clone(), Incompleteness::of_graph(g)),
        Err(e) => return i18n::graph_error("slice", &e),
    };
    // The feeder entries are computed while they are written, one at a time (lp-slice
    // S-14): the whole trace of a large project does not fit in memory.
    let feeders = if a.feeders {
        match slicer.graph(Mode::Ci) {
            Ok(g) => {
                let t = Feeders::new(g);
                findings |= !t.incomplete().is_empty();
                Some(t)
            }
            Err(e) => return internal(&e),
        }
    } else {
        None
    };
    let head = Head {
        project_sem: &project_sem,
        mode,
        limits: gopts.non_default_limits(),
        notes: &notes,
        feeders: feeders.as_ref(),
        project: &project,
        coverage: &coverage,
    };
    let streamed = if a.json {
        stream_json(&head, &mut slicer, &criteria, out)
    } else {
        stream_text(&head, &mut slicer, &criteria, a.witness, out)
    };
    match streamed.and_then(|f| out.flush().map(|()| f).map_err(Failure::Io)) {
        Ok(f) => Outcome::Written {
            findings: findings || f,
        },
        Err(Failure::Io(e)) => i18n::error(
            "slice",
            &tr!("cli-cannot-write-output", reason = i18n::io_reason(&e)),
        ),
        Err(Failure::Graph(e)) => i18n::graph_error("slice", &e),
    }
}

fn internal(e: &dyn std::fmt::Display) -> Outcome {
    i18n::internal("slice", e)
}

/// Why streaming stopped.
enum Failure {
    /// Writing to the output failed.
    Io(std::io::Error),
    /// Building a graph failed.
    Graph(lp_graph::GraphError),
}

impl From<std::io::Error> for Failure {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// What is printed besides the slices.
struct Head<'a> {
    project_sem: &'a str,
    mode: SliceMode,
    /// The graph size settings when they are not the defaults (ADR-0060).
    limits: Option<lp_graph::GraphLimits>,
    notes: &'a [String],
    /// The feeder trace, computed entry by entry while it is written (`ci` graph).
    feeders: Option<&'a Feeders>,
    project: &'a Incompleteness,
    coverage: &'a lp_graph::Coverage,
}

/// Computes the slice of each criterion in order, hands it to `emit` and drops it. Returns
/// whether a slice has findings to review.
fn each_slice(
    slicer: &mut Slicer<'_>,
    criteria: &[Criterion],
    mut emit: impl FnMut(usize, &SliceReport) -> std::io::Result<()>,
) -> Result<bool, Failure> {
    let mut findings = false;
    for (i, c) in criteria.iter().enumerate() {
        let r = slicer.slice(c).map_err(Failure::Graph)?;
        findings |=
            !r.unmatched.is_empty() || r.refine.is_some_and(|x| !x.projection_ok || x.is_refused);
        emit(i, &r)?;
    }
    Ok(findings)
}

/// Canonical JSON written piece by piece: the bytes equal `to_canonical_string` of the
/// object `{analysis_version, feeders?, incompleteness, limits?, mode, notes, project_sem,
/// slices}` (member names in canonical order, no whitespace), followed by a newline.
/// `limits` is there only when a graph size setting is not the default (ADR-0060).
fn stream_json(
    h: &Head<'_>,
    slicer: &mut Slicer<'_>,
    criteria: &[Criterion],
    out: &mut dyn Write,
) -> Result<bool, Failure> {
    let member = |out: &mut dyn Write, name: &str, v: &Value| -> std::io::Result<()> {
        out.write_all(to_canonical_string(&Value::from(name)).as_bytes())?;
        out.write_all(b":")?;
        out.write_all(to_canonical_string(v).as_bytes())?;
        out.write_all(b",")
    };
    out.write_all(b"{")?;
    member(
        out,
        "analysis_version",
        &Value::from(lp_ir::ANALYSIS_VERSION),
    )?;
    if let Some(t) = h.feeders {
        // `{"entries":[…],"incomplete":[…]}`, members in canonical order, each entry written
        // and dropped before the next is computed.
        out.write_all(to_canonical_string(&Value::from("feeders")).as_bytes())?;
        out.write_all(b":{")?;
        out.write_all(to_canonical_string(&Value::from("entries")).as_bytes())?;
        out.write_all(b":[")?;
        let g = slicer.graph(Mode::Ci).map_err(Failure::Graph)?;
        for (i, e) in t.entries(g).enumerate() {
            if i > 0 {
                out.write_all(b",")?;
            }
            out.write_all(to_canonical_string(&e.to_value()).as_bytes())?;
        }
        out.write_all(b"],")?;
        out.write_all(to_canonical_string(&Value::from("incomplete")).as_bytes())?;
        out.write_all(b":")?;
        let incomplete = t.incomplete().iter().map(|x| Value::from(x.as_str()));
        out.write_all(to_canonical_string(&Value::Array(incomplete.collect())).as_bytes())?;
        out.write_all(b"},")?;
    }
    member(out, "incompleteness", &h.project.to_value())?;
    if let Some(l) = &h.limits {
        member(out, "limits", &l.to_value())?;
    }
    member(out, "mode", &Value::from(h.mode.as_str()))?;
    member(
        out,
        "notes",
        &Value::Array(h.notes.iter().map(|n| Value::from(n.as_str())).collect()),
    )?;
    member(out, "project_sem", &Value::from(h.project_sem))?;
    out.write_all(to_canonical_string(&Value::from("slices")).as_bytes())?;
    out.write_all(b":[")?;
    let findings = each_slice(slicer, criteria, |i, r| {
        if i > 0 {
            out.write_all(b",")?;
        }
        out.write_all(to_canonical_string(&r.to_value()).as_bytes())
    })?;
    out.write_all(b"]}\n")?;
    Ok(findings)
}

/// Text written piece by piece: header, notes, each slice, feeder trace, final newline.
fn stream_text(
    h: &Head<'_>,
    slicer: &mut Slicer<'_>,
    criteria: &[Criterion],
    witness: bool,
    out: &mut dyn Write,
) -> Result<bool, Failure> {
    let mut s = format!(
        "project.sem {}\nanalysis {}\nmode {} (ci graph: {} nodes, {} edges, {} widened nodes)\n\
         project {}\n",
        h.project_sem,
        lp_ir::ANALYSIS_VERSION,
        h.mode.as_str(),
        h.coverage.nodes,
        h.coverage.edges,
        h.coverage.widened_nodes.len(),
        h.project.headline()
    );
    if let Some(l) = &h.limits {
        let _ = writeln!(s, "graph limits {}", l.text());
    }
    for n in h.notes {
        let _ = writeln!(s, "NOTE {n}");
    }
    out.write_all(s.as_bytes())?;
    let findings = each_slice(slicer, criteria, |_, r| {
        out.write_all(r.render_text(witness).as_bytes())
    })?;
    if let Some(t) = h.feeders {
        out.write_all(lp_slice::feeder::render_text_head(t.len(), t.incomplete()).as_bytes())?;
        let g = slicer.graph(Mode::Ci).map_err(Failure::Graph)?;
        for e in t.entries(g) {
            out.write_all(e.render_text(witness).as_bytes())?;
        }
    }
    out.write_all(b"\n")?;
    Ok(findings)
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
            Outcome::Written { .. } => "",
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

    fn run_to(args: &[&str], out: &mut dyn Write) -> Outcome {
        let mut v = vec!["slice".to_owned()];
        v.extend(args.iter().map(|s| (*s).to_owned()));
        crate::run_to(
            &v,
            &Io {
                read: &|p| std::fs::read(p),
                folder: &crate::fs_folder,
            },
            out,
        )
    }

    /// The streamed JSON is canonical and byte-equal to the document built in memory from the
    /// same reports (the form `slice` printed before it streamed).
    #[test]
    fn streamed_json_equals_the_collected_document() {
        let dir = fixture();
        let mut buf = Vec::new();
        let outcome = run_to(&["--json", "--feeders", "--boundary", &dir], &mut buf);
        assert!(matches!(outcome, Outcome::Written { .. }), "{outcome:?}");
        assert_eq!(buf.pop(), Some(b'\n'));
        assert_eq!(lp_canon::is_canonical(&buf), Ok(true));

        let project = lp_intake::ingest(
            &lp_intake::FsSource::new(&dir).unwrap(),
            &IngestOptions::default(),
        );
        let boundary = Boundary::compute(&project.model, &Hints::none());
        let criteria = lp_safety::criteria::from_boundary(&boundary);
        let catalog = lp_catalog::Catalogue::builtin().unwrap();
        let mut slicer = Slicer::new(
            &project.model,
            catalog,
            SliceMode::CiRefine,
            &lp_graph::GraphOptions::default(),
            &criteria,
        );
        let reports: Vec<Value> = criteria
            .iter()
            .map(|c| slicer.slice(c).unwrap().to_value())
            .collect();
        assert!(reports.len() >= 2);
        let graph = slicer.graph(Mode::Ci).unwrap();
        let mut doc = lp_canon::Object::new();
        doc.insert("analysis_version", lp_ir::ANALYSIS_VERSION);
        doc.insert(
            "project_sem",
            project.project_sem().unwrap().to_hex().as_str(),
        );
        doc.insert("mode", "ci+refine");
        doc.insert("notes", Value::Array(Vec::new()));
        doc.insert("slices", Value::Array(reports));
        doc.insert("feeders", lp_slice::feeder::trace(graph).to_value());
        doc.insert("incompleteness", Incompleteness::of_graph(graph).to_value());
        let expected = to_canonical_string(&Value::Object(doc));
        assert_eq!(String::from_utf8(buf).unwrap(), expected);
    }

    /// The streamed text of the feeder trace (entry by entry, lp-slice S-14) equals the text
    /// of the trace collected in memory, with and without witnesses.
    #[test]
    fn streamed_feeder_text_equals_the_collected_trace() {
        let dir = fixture();
        let project = lp_intake::ingest(
            &lp_intake::FsSource::new(&dir).unwrap(),
            &IngestOptions::default(),
        );
        let catalog = lp_catalog::Catalogue::builtin().unwrap();
        let mut slicer = Slicer::new(
            &project.model,
            catalog,
            SliceMode::CiRefine,
            &lp_graph::GraphOptions::default(),
            &[],
        );
        let graph = slicer.graph(Mode::Ci).unwrap();
        let trace = lp_slice::feeder::trace(graph);
        assert!(!trace.entries.is_empty(), "the fixture has feeder entries");
        for witness in [false, true] {
            let mut args = vec!["--feeders"];
            if witness {
                args.push("--witness");
            }
            args.push(&dir);
            let mut buf = Vec::new();
            let o = run_to(&args, &mut buf);
            assert!(matches!(o, Outcome::Written { .. }), "{o:?}");
            let text = String::from_utf8(buf).unwrap();
            let expected = format!("{}\n", trace.render_text(witness));
            assert!(text.ends_with(&expected), "{text}");
        }
    }

    /// A writer that accepts `left` bytes, then fails.
    struct Short {
        left: usize,
        got: Vec<u8>,
    }

    impl Write for Short {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            if self.left == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::BrokenPipe,
                    "closed",
                ));
            }
            let n = b.len().min(self.left);
            self.left -= n;
            self.got.extend_from_slice(&b[..n]);
            Ok(n)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Text is written slice by slice (the header reaches the writer before the slices), and a
    /// failing output is an error (exit 2), never a silent success.
    #[test]
    fn streamed_text_reaches_the_writer_in_order_and_write_errors_exit_2() {
        let f = fixture();
        let mut full = Vec::new();
        let o = run_to(&["--boundary", "--witness", &f], &mut full);
        let Outcome::Written { findings } = o else {
            panic!("{o:?}");
        };
        let full = String::from_utf8(full).unwrap_or_default();
        assert!(full.starts_with("project.sem "), "{full}");
        assert!(full.contains("\nproject complete\n"), "{full}");
        assert_eq!(full.matches("criterion $boundary").count(), 2, "{full}");
        let text = full.strip_suffix('\n').unwrap_or_default().to_owned();
        assert_eq!(
            run_args(&["--boundary", "--witness", &f]),
            if findings {
                Outcome::Findings(text)
            } else {
                Outcome::Stdout(text)
            }
        );
        let mut short = Short {
            left: 40,
            got: Vec::new(),
        };
        let o = run_to(&["--boundary", &f], &mut short);
        assert!(
            matches!(&o, Outcome::Usage(t) if t.contains("cannot write")),
            "{o:?}"
        );
        assert_eq!(short.got, full.as_bytes()[..40].to_vec());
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
        let t = tr!("cli-help-slice").to_lowercase();
        assert!(!t.contains("guarantee") && !t.contains("certifies"));
    }
}
