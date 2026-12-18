//! Traceability graph (FR-055, `DESIGN_NOTES.md` IM-23, IM-24) on SYNTHETIC fixtures
//! (self-authored SCL and the lp-safety `press` project; not vendor exports):
//!
//! - golden graphs of the press project (one logic edit in the safety program): the stored
//!   `logicproof.trace/2` form pinned as a file and by hash, and its expansion, which must stay
//!   byte-identical to the `logicproof.trace/1` golden file of the first version;
//! - chain collapsing, call glue, the path's last step at the actuator, a widened (V3) path;
//! - properties over random multi-block programs: the graph is a pure function of the inputs
//!   (byte-identical across runs and file orders), every hop of every explanation path and of
//!   every "unchanged but affected" path in the report maps onto the graph in order, ids are
//!   unique and edges name existing nodes, a *not affected* function has no impacted element,
//!   the report's own JSON and hash do not depend on the graph, every stored document matches
//!   `schemas/trace/logicproof.trace-2.schema.json` and every expansion
//!   `schemas/trace/logicproof.trace-1.schema.json`. (The equality with the first version's
//!   builder on random projects is checked by the oracle unit tests, `src/trace/oracle_tests.rs`.)
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::print_stdout,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

mod common;

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use common::{ingest_files, ingest_scl, register, run, tags_xml};
use lp_impact::trace::{ElementKind, FunctionTrace, Impact, TracePath};
use lp_impact::{ImpactReport, Verdict, impact};
use lp_intake::{IngestOptions, Ingested, MemSource};
use lp_slice::SliceMode;
use proptest::prelude::*;

// ---------------------------------------------------------------- schema check

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The schema of the stored form (`logicproof.trace/2`) or of the expansion (`/1`).
fn schema(v2: bool) -> &'static serde_json::Value {
    static S1: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    static S2: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    let (cell, name) = if v2 {
        (&S2, "logicproof.trace-2.schema.json")
    } else {
        (&S1, "logicproof.trace-1.schema.json")
    };
    cell.get_or_init(|| {
        let t = std::fs::read_to_string(repo().join("schemas/trace").join(name)).unwrap();
        serde_json::from_str(&t).unwrap()
    })
}

/// A checker for the JSON-Schema subset the trace schema uses: `type`, `enum`, `required`,
/// `properties`, `additionalProperties: false`, `items`, `$ref` to `#/$defs/…`, `minimum` and
/// the one `pattern` (64 lowercase hex digits).
fn check(
    v: &serde_json::Value,
    s: &serde_json::Value,
    root: &serde_json::Value,
    at: &str,
    errors: &mut Vec<String>,
) {
    use serde_json::Value as J;
    if let Some(r) = s.get("$ref").and_then(J::as_str) {
        let name = r.trim_start_matches("#/$defs/");
        check(v, &root["$defs"][name], root, at, errors);
        return;
    }
    if let Some(t) = s.get("type").and_then(J::as_str) {
        let ok = match t {
            "object" => v.is_object(),
            "array" => v.is_array(),
            "string" => v.is_string(),
            "boolean" => v.is_boolean(),
            "integer" => v.is_u64() || v.is_i64(),
            _ => false,
        };
        if !ok {
            errors.push(format!("{at}: expected {t}, got {v}"));
            return;
        }
    }
    if let Some(e) = s.get("enum").and_then(J::as_array)
        && !e.contains(v)
    {
        errors.push(format!("{at}: {v} not in {e:?}"));
    }
    if let Some(p) = s.get("pattern").and_then(J::as_str) {
        assert_eq!(p, "^[0-9a-f]{64}$", "schema uses an unsupported pattern");
        let t = v.as_str().unwrap_or_default();
        if t.len() != 64
            || !t
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            errors.push(format!("{at}: {t:?} is not a SHA-256 hex digest"));
        }
    }
    if let (Some(m), Some(n)) = (s.get("minimum").and_then(J::as_i64), v.as_i64())
        && n < m
    {
        errors.push(format!("{at}: {n} < {m}"));
    }
    if let Some(o) = v.as_object() {
        let props = s.get("properties").and_then(J::as_object);
        for r in s
            .get("required")
            .and_then(J::as_array)
            .into_iter()
            .flatten()
        {
            let r = r.as_str().unwrap();
            if !o.contains_key(r) {
                errors.push(format!("{at}: missing {r}"));
            }
        }
        for (k, x) in o {
            match props.and_then(|p| p.get(k)) {
                Some(ps) => check(x, ps, root, &format!("{at}.{k}"), errors),
                None if s.get("additionalProperties") == Some(&J::Bool(false)) => {
                    errors.push(format!("{at}: unexpected member {k}"));
                }
                None => {}
            }
        }
    }
    if let (Some(a), Some(items)) = (v.as_array(), s.get("items")) {
        for (i, x) in a.iter().enumerate() {
            check(x, items, root, &format!("{at}[{i}]"), errors);
        }
    }
}

/// The stored form (`logicproof.trace/2`).
fn trace_json(r: &ImpactReport) -> serde_json::Value {
    serde_json::from_str(&lp_canon::to_canonical_string(&r.trace_value())).unwrap()
}

/// The expanded form (`logicproof.trace/1`, one full graph per function).
fn expanded_json(r: &ImpactReport) -> serde_json::Value {
    serde_json::from_str(&lp_canon::to_canonical_string(
        &r.trace.expanded_value(&r.hash()),
    ))
    .unwrap()
}

// ---------------------------------------------------------------- invariants

/// Every line of `hops` is covered exactly once, in order, by the steps; every step names an
/// element; consecutive steps are linked by an edge.
fn path_maps(
    f: &FunctionTrace,
    p: &TracePath,
    hops: &[String],
    on_path: bool,
) -> Result<(), String> {
    if p.hops != hops {
        return Err(format!("{}: hops differ from the report", f.id));
    }
    let lines: Vec<usize> = p
        .steps
        .iter()
        .flat_map(|s| s.lines.iter().copied())
        .collect();
    if lines != (0..hops.len()).collect::<Vec<_>>() {
        return Err(format!(
            "{}: lines {lines:?} do not cover 0..{}",
            f.id,
            hops.len()
        ));
    }
    for s in &p.steps {
        let Some(n) = f.node(&s.node) else {
            return Err(format!("{}: step {} is not a node", f.id, s.node));
        };
        if on_path && !n.on_path {
            return Err(format!(
                "{}: step {} is not marked on the path",
                f.id, s.node
            ));
        }
    }
    for w in p.steps.windows(2) {
        let Some(e) = f.edge(&w[0].node, &w[1].node) else {
            return Err(format!("{}: no edge {} -> {}", f.id, w[0].node, w[1].node));
        };
        if on_path && !e.on_path {
            return Err(format!("{}: edge {} -> {} not marked", f.id, e.from, e.to));
        }
    }
    Ok(())
}

/// The stored document matches the `/2` schema and its expansion the `/1` schema.
fn schemas_match(r: &ImpactReport) -> Result<(), String> {
    let mut errors = Vec::new();
    check(&trace_json(r), schema(true), schema(true), "$", &mut errors);
    check(
        &expanded_json(r),
        schema(false),
        schema(false),
        "$",
        &mut errors,
    );
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

/// The properties every traceability graph has (module documentation).
fn invariants(r: &ImpactReport) -> Result<(), String> {
    schemas_match(r)?;
    // The report's own JSON and hash do not contain or depend on the graph.
    let mut bare = r.clone();
    bare.trace = lp_impact::trace::TraceSet::default();
    if bare.hash() != r.hash() || r.to_json().contains("\"trace\"") {
        return Err("the impact report depends on the traceability graph".to_owned());
    }
    let ids: Vec<&str> = r.functions.iter().map(|f| f.id.as_str()).collect();
    let tids: Vec<&str> = r.trace.function_ids().collect();
    if ids != tids {
        return Err(format!("functions {ids:?} vs graphs {tids:?}"));
    }
    for fi in &r.functions {
        let f = r.trace.function(&fi.id).unwrap();
        if !f.notes.is_empty() && fi.rule != "V1 mapping" {
            return Err(format!("{}: notes {:?}", f.id, f.notes));
        }
        let mut seen = BTreeSet::new();
        for n in &f.nodes {
            if !seen.insert(n.id.as_str()) {
                return Err(format!("{}: duplicate node {}", f.id, n.id));
            }
            if (n.impact == Impact::None) != n.basis.is_none() {
                return Err(format!("{}: basis of {}", f.id, n.id));
            }
        }
        let mut pairs = BTreeSet::new();
        for e in &f.edges {
            if !seen.contains(e.from.as_str()) || !seen.contains(e.to.as_str()) || e.from == e.to {
                return Err(format!("{}: edge {} -> {}", f.id, e.from, e.to));
            }
            if !pairs.insert((e.from.as_str(), e.to.as_str())) {
                return Err(format!("{}: duplicate edge", f.id));
            }
            if e.kinds.is_empty() && !e.call {
                return Err(format!("{}: edge without kinds that is not a call", f.id));
            }
        }
        match (&fi.path, &f.path) {
            (None, None) => {}
            (Some((side, hops)), Some(p)) => {
                if *side != p.version {
                    return Err(format!("{}: path version", f.id));
                }
                path_maps(&f, p, hops, true)?;
                let want = match fi.verdict {
                    Verdict::Affected => Impact::Affected,
                    _ => Impact::Unknown,
                };
                for s in &p.steps {
                    if f.node(&s.node).unwrap().impact < want {
                        return Err(format!("{}: path step {} below {want:?}", f.id, s.node));
                    }
                }
            }
            _ => return Err(format!("{}: path presence differs", f.id)),
        }
        if fi.verdict == Verdict::NotAffected
            && (f.nodes.iter().any(|n| n.impact != Impact::None)
                || f.edges.iter().any(|e| e.impact != Impact::None))
        {
            return Err(format!(
                "{}: not affected, but an element is impacted",
                f.id
            ));
        }
    }
    // Every unchanged-but-affected unit is marked in each of its functions' graphs, and its
    // path maps onto exactly one of them.
    for u in &r.unchanged_affected {
        let id = format!("unit:{}", u.unit.as_str());
        for sf in &u.functions {
            let f = r.trace.function(sf).unwrap();
            if !f.node(&id).is_some_and(|n| n.unchanged_affected) {
                return Err(format!("{sf}: unchanged unit {} not marked", u.name));
            }
        }
        if let Some((side, hops)) = &u.path {
            let all: Vec<FunctionTrace> = r.trace.functions().collect();
            let found: Vec<_> = all
                .iter()
                .flat_map(|f| f.unchanged_paths.iter().map(move |p| (f, p)))
                .filter(|(_, p)| p.node == id)
                .collect();
            let [(f, p)] = found.as_slice() else {
                return Err(format!("{}: {} mapped paths", u.name, found.len()));
            };
            if p.path.version != *side {
                return Err(format!("{}: unchanged path version", u.name));
            }
            path_maps(f, &p.path, hops, false)?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- press golden

fn press_files(dir: &Path, prefix: &str, out: &mut Vec<(String, Vec<u8>)>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap())
        .collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        if e.file_type().unwrap().is_dir() {
            press_files(&e.path(), &rel, out);
        } else if name != "README.md" {
            out.push((rel, std::fs::read(e.path()).unwrap()));
        }
    }
}

fn ingest_mem(files: &[(String, Vec<u8>)], hints: &lp_safety::Hints, reverse: bool) -> Ingested {
    let mut m = MemSource::new();
    let mut fs: Vec<&(String, Vec<u8>)> = files.iter().collect();
    if reverse {
        fs.reverse();
    }
    for (p, b) in fs {
        m.file(p, b.clone());
    }
    let opts = IngestOptions {
        hints: hints.model_hints(),
        ..IngestOptions::default()
    };
    lp_intake::ingest(&m, &opts)
}

/// The press project before and after the edit the server tests use (`AND` → `OR` in the
/// safety program's release logic), with its hints and register.
fn press(reverse: bool) -> ImpactReport {
    let root = repo().join("crates/lp-safety/tests/projects/press");
    let data = repo().join("crates/lp-safety/tests/data");
    let mut old = Vec::new();
    press_files(&root, "", &mut old);
    let new: Vec<(String, Vec<u8>)> = old
        .iter()
        .map(|(p, b)| {
            let t = String::from_utf8_lossy(b).replace(
                "\"SafeData\".out := #Enable AND \"SafeData\".release;",
                "\"SafeData\".out := #Enable OR \"SafeData\".release;",
            );
            (p.clone(), t.into_bytes())
        })
        .collect();
    assert_ne!(old, new, "the press edit no longer applies");
    let hints =
        lp_safety::Hints::parse(&std::fs::read_to_string(data.join("press-hints.json")).unwrap())
            .unwrap();
    let reg = lp_safety::Register::parse(
        &std::fs::read_to_string(data.join("press-register.json")).unwrap(),
    )
    .unwrap();
    let o = ingest_mem(&old, &hints, reverse);
    let n = ingest_mem(&new, &hints, reverse);
    let cat = lp_catalog::Catalogue::builtin().unwrap();
    let cs = common::changes(&o, &n);
    impact(
        &o.model,
        &n.model,
        &cs,
        &reg,
        cat,
        &lp_impact::ImpactOptions::default(),
    )
    .unwrap()
}

/// Hash of the press traceability JSON (`logicproof.trace/2`, `analysis` kind). Re-pin only
/// together with an intended change of the graph form or of the analysis (`DESIGN_NOTES.md`
/// IM-23, IM-24), and re-bless `tests/golden/press-trace-v2.json` with it.
/// Re-pinned for `lp-analysis/5` (ADR-0054), `lp-analysis/6` (ADR-0057), `lp-analysis/7`
/// (ADR-0058) and `lp-analysis/8` (ADR-0061): only `analysis_version` and `impact_hash` differ.
const PRESS_TRACE_HASH: &str = "90222312a1e3b817740da0c086e13dc3bb89a6b3f8ce765980858298b774609d";

/// Compares `actual` (pretty JSON) with the golden file `name`; on a difference writes the
/// new form next to the test binary and fails.
fn golden(name: &str, actual: &serde_json::Value) {
    let pretty = serde_json::to_string_pretty(actual).unwrap() + "\n";
    let golden_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    let golden = std::fs::read_to_string(&golden_path).unwrap_or_default();
    if golden != pretty {
        let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        std::fs::write(&out, &pretty).unwrap();
        panic!(
            "traceability graph differs from {}; the new form is in {} (copy it over only for an intended change)",
            golden_path.display(),
            out.display()
        );
    }
}

#[test]
fn press_trace_matches_the_golden_files() {
    let r = press(false);
    invariants(&r).unwrap();
    // The stored form (ADR-0045).
    golden("press-trace-v2.json", &trace_json(&r));
    assert_eq!(r.trace.hash(&r.hash()), PRESS_TRACE_HASH);
    // Its expansion is byte for byte the first version's golden file (ADR-0039): the same
    // graph of every function.
    golden("press-trace.json", &expanded_json(&r));
    // Same graph for another file order (pure function of the inputs).
    let again = press(true);
    assert_eq!(
        lp_canon::to_canonical_string(&again.trace_value()),
        lp_canon::to_canonical_string(&r.trace_value())
    );
    // The functions share rows: the tables hold fewer rows than the functions together.
    let (tn, te) = r.trace.table_sizes();
    let (en, ee) = r.trace.expanded_sizes();
    assert!(tn < en && te < ee, "tables {tn}/{te}, expanded {en}/{ee}");
}

#[test]
fn press_graph_has_sensors_logic_and_actuators() {
    let r = press(false);
    let sf1 = r.trace.function("SF-01").unwrap();
    let labels = |k: ElementKind| -> BTreeSet<&str> {
        sf1.nodes
            .iter()
            .filter(|n| n.kind == k)
            .map(|n| n.label.as_str())
            .collect()
    };
    // The register outputs are the actuators, declared and labelled with their references.
    assert_eq!(
        labels(ElementKind::Actuator),
        BTreeSet::from(["\"valve_a\"", "\"valve_b\""])
    );
    assert!(
        sf1.nodes
            .iter()
            .filter(|n| n.kind == ElementKind::Actuator)
            .all(|n| n.declared)
    );
    assert!(
        labels(ElementKind::Sensor).contains("\"estop_ch\""),
        "{sf1:#?}"
    );
    assert!(!labels(ElementKind::FBlock).is_empty(), "{sf1:#?}");
    let sf3 = r.trace.function("SF-03").unwrap();
    assert_eq!(sf3.verdict, Verdict::Affected);
    let p = sf3.path.as_ref().unwrap();
    let last = sf3.node(&p.steps.last().unwrap().node).unwrap();
    assert_eq!(last.kind, ElementKind::Actuator, "{p:#?}");
    assert_eq!(last.impact, Impact::Affected);
    let changed: Vec<_> = sf3.nodes.iter().filter(|n| !n.changes.is_empty()).collect();
    assert!(
        changed
            .iter()
            .any(|n| n.label == "SafetyMain" && n.kind == ElementKind::FBlock),
        "{changed:#?}"
    );
}

// ---------------------------------------------------------------- focused cases

const CHAIN: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "F1"();
  "F2"();
  "F3"();
  "F4"();
  "Q_SF1" := "D".v4 AND "D".w;
END_ORGANIZATION_BLOCK
FUNCTION "F1" : Void
BEGIN
  "D".v1 := "i0";
END_FUNCTION
FUNCTION "F2" : Void
BEGIN
  "D".v2 := "D".v1;
END_FUNCTION
FUNCTION "F3" : Void
BEGIN
  "D".v3 := "D".v2;
END_FUNCTION
FUNCTION "F4" : Void
BEGIN
  "D".v4 := "D".v3;
  "D".w := "i1";
END_FUNCTION
DATA_BLOCK "D"
VAR v1 : Bool; v2 : Bool; v3 : Bool; v4 : Bool; w : Bool; END_VAR
BEGIN
END_DATA_BLOCK
"#;

const TAGS: [(&str, &str); 4] = [
    ("i0", "%I0.0"),
    ("i1", "%I0.1"),
    ("Q_SF1", "%Q0.0"),
    ("lamp", "%Q0.1"),
];

fn chain_report(new: &str) -> ImpactReport {
    let reg = register(&[("SF-1", &["\"Q_SF1\""])]);
    run(
        &ingest_scl(CHAIN, &TAGS),
        &ingest_scl(new, &TAGS),
        &reg,
        SliceMode::CiRefine,
    )
}

#[test]
fn a_plain_chain_collapses_and_the_change_path_stays_visible() {
    let new = CHAIN.replace("\"D\".w := \"i1\";", "\"D\".w := NOT \"i1\";");
    let r = chain_report(&new);
    invariants(&r).unwrap();
    let f = r.trace.function("SF-1").unwrap();
    let collapsed: Vec<_> = f
        .nodes
        .iter()
        .filter(|n| n.kind == ElementKind::Collapsed)
        .collect();
    assert_eq!(collapsed.len(), 1, "{f:#?}");
    assert_eq!(collapsed[0].members, ["F1", "F2", "F3"]);
    assert_eq!(collapsed[0].impact, Impact::None);
    // The path: F4 (changed) → Main → the actuator, all affected and marked.
    let steps: Vec<&str> = f
        .path
        .as_ref()
        .unwrap()
        .steps
        .iter()
        .map(|s| f.node(&s.node).unwrap().label.as_str())
        .collect();
    assert_eq!(steps, ["F4", "Main", "\"Q_SF1\""]);
    let f4 = f.nodes.iter().find(|n| n.label == "F4").unwrap();
    assert_eq!(f4.changes.len(), 1);
    assert_eq!(f4.impact, Impact::Affected);
    // Calls are glue: data passed through a call shows as an edge between blocks.
    let main = f.nodes.iter().find(|n| n.label == "Main").unwrap();
    assert!(f.edge(&f4.id, &main.id).is_some_and(|e| e.on_path));
    let call = f.edge(&main.id, &f4.id).unwrap();
    assert!(call.call && call.kinds.is_empty(), "{call:#?}");
}

#[test]
fn a_change_inside_the_chain_is_not_collapsed() {
    let new = CHAIN.replace("\"D\".v2 := \"D\".v1;", "\"D\".v2 := NOT \"D\".v1;");
    let r = chain_report(&new);
    invariants(&r).unwrap();
    let f = r.trace.function("SF-1").unwrap();
    assert!(
        f.nodes.iter().all(|n| n.kind != ElementKind::Collapsed),
        "{f:#?}"
    );
    let labels: Vec<&str> = f
        .path
        .as_ref()
        .unwrap()
        .steps
        .iter()
        .map(|s| f.node(&s.node).unwrap().label.as_str())
        .collect();
    assert_eq!(labels, ["F2", "F3", "F4", "Main", "\"Q_SF1\""]);
}

#[test]
fn a_widened_path_is_unknown_never_none() {
    let src = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Missing_FC"(x := "a");
  "Q_SF1" := "b";
END_ORGANIZATION_BLOCK
"#;
    let new = src.replace("(x := \"a\")", "(x := \"c\")");
    let tags = [
        ("a", "%I0.0"),
        ("b", "%I0.1"),
        ("c", "%I0.2"),
        ("Q_SF1", "%Q0.0"),
    ];
    let reg = register(&[("SF-1", &["\"Q_SF1\""])]);
    let r = run(
        &ingest_scl(src, &tags),
        &ingest_scl(&new, &tags),
        &reg,
        SliceMode::CiRefine,
    );
    invariants(&r).unwrap();
    let fi = r.function("SF-1").unwrap();
    assert_eq!(fi.verdict, Verdict::Unknown, "{}", r.render_text());
    let f = r.trace.function("SF-1").unwrap();
    assert!(
        f.nodes
            .iter()
            .any(|n| n.kind == ElementKind::UnknownCode && n.impact == Impact::Unknown),
        "{f:#?}"
    );
    let p = f.path.as_ref().unwrap();
    assert!(
        p.steps
            .iter()
            .all(|s| f.node(&s.node).unwrap().impact == Impact::Unknown)
    );
}

#[test]
fn a_function_without_a_graph_says_why() {
    // The output tag is deleted in the new version: V1, no slice.
    let reg = register(&[("SF-1", &["\"lamp\""])]);
    let tags_new = [("i0", "%I0.0"), ("i1", "%I0.1"), ("Q_SF1", "%Q0.0")];
    let src = CHAIN.replace(
        "\"Q_SF1\" := \"D\".v4 AND \"D\".w;",
        "\"lamp\" := \"D\".v4;",
    );
    let r = run(
        &ingest_scl(&src, &TAGS),
        &ingest_scl(
            &CHAIN.replace("\"Q_SF1\" := \"D\".v4 AND \"D\".w;", ""),
            &tags_new,
        ),
        &reg,
        SliceMode::CiRefine,
    );
    let f = r.trace.function("SF-1").unwrap();
    assert_eq!(r.function("SF-1").unwrap().rule, "V1 mapping");
    assert!(f.nodes.is_empty());
    assert_eq!(f.notes.len(), 1, "{f:#?}");
    assert!(f.notes[0].starts_with("no graph"));
    invariants(&r).unwrap();
}

// ---------------------------------------------------------------- properties

/// One block: `n` FCs writing globals, called by Main in a given order.
#[derive(Debug, Clone)]
struct Prog {
    fcs: Vec<Vec<(usize, usize, usize, bool)>>,
    calls: Vec<usize>,
}

fn operand(i: usize) -> String {
    if i < 5 {
        format!("\"D\".v{i}")
    } else {
        format!("\"i{}\"", i - 5)
    }
}

fn source(p: &Prog, flip: Option<(usize, usize)>) -> String {
    let mut s = String::from("ORGANIZATION_BLOCK \"Main\"\nBEGIN\n");
    for c in &p.calls {
        let _ = writeln!(s, "  \"FC{c}\"();");
    }
    s.push_str(
        "  \"Q_SF1\" := \"D\".v0;\n  \"lamp\" := \"D\".v4 OR \"D\".v3;\nEND_ORGANIZATION_BLOCK\n",
    );
    for (k, body) in p.fcs.iter().enumerate() {
        let _ = writeln!(s, "FUNCTION \"FC{k}\" : Void\nBEGIN");
        for (j, (dst, a, b, guard)) in body.iter().enumerate() {
            let neg = if flip == Some((k, j)) { "NOT " } else { "" };
            if *guard {
                let _ = writeln!(
                    s,
                    "  IF {} THEN \"D\".v{dst} := {neg}{}; END_IF;",
                    operand(*a),
                    operand(*b)
                );
            } else {
                let _ = writeln!(
                    s,
                    "  \"D\".v{dst} := {neg}{} AND {};",
                    operand(*a),
                    operand(*b)
                );
            }
        }
        s.push_str("END_FUNCTION\n");
    }
    s.push_str("DATA_BLOCK \"D\"\nVAR v0 : Bool; v1 : Bool; v2 : Bool; v3 : Bool; v4 : Bool; END_VAR\nBEGIN\nEND_DATA_BLOCK\n");
    s
}

fn prog() -> impl Strategy<Value = Prog> {
    let stmt = (0..5_usize, 0..8_usize, 0..8_usize, any::<bool>());
    prop::collection::vec(prop::collection::vec(stmt, 1..4), 1..6).prop_flat_map(|fcs| {
        let n = fcs.len();
        (Just(fcs), prop::collection::vec(0..n, 1..8)).prop_map(|(fcs, calls)| Prog { fcs, calls })
    })
}

fn ingest_prog(src: &str, reverse: bool) -> Ingested {
    let t = tags_xml(&[
        ("i0", "%I0.0"),
        ("i1", "%I0.1"),
        ("i2", "%I0.2"),
        ("Q_SF1", "%Q0.0"),
        ("lamp", "%Q0.1"),
    ]);
    let mut files = vec![("main.scl", src), ("PLC tags/IO.xml", t.as_str())];
    if reverse {
        files.reverse();
    }
    ingest_files(&files, &IngestOptions::default())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn traceability_graph_properties(p in prog(), pick in any::<prop::sample::Index>(), mode in 0..3_u8) {
        let slots: Vec<(usize, usize)> = p
            .fcs
            .iter()
            .enumerate()
            .flat_map(|(k, b)| (0..b.len()).map(move |j| (k, j)))
            .collect();
        let flip = slots[pick.index(slots.len())];
        let (a, b) = (source(&p, None), source(&p, Some(flip)));
        let mode = [SliceMode::CiRefine, SliceMode::Ci, SliceMode::Is][usize::from(mode)];
        let reg = register(&[("SF-1", &["\"Q_SF1\""]), ("SF-2", &["\"lamp\""])]);
        let r1 = run(&ingest_prog(&a, false), &ingest_prog(&b, false), &reg, mode);
        let r2 = run(&ingest_prog(&a, true), &ingest_prog(&b, true), &reg, mode);
        if let Err(e) = invariants(&r1) {
            prop_assert!(false, "{e}\n{}\n{}", r1.render_text(), b);
        }
        prop_assert_eq!(
            lp_canon::to_canonical_string(&r1.trace_value()),
            lp_canon::to_canonical_string(&r2.trace_value())
        );
        // An unchanged project: nothing impacted, no path.
        let same = run(&ingest_prog(&a, false), &ingest_prog(&a, false), &reg, mode);
        prop_assert!(invariants(&same).is_ok());
        for f in same.trace.functions() {
            prop_assert!(f.path.is_none());
            prop_assert!(f.nodes.iter().all(|n| n.impact == Impact::None && n.changes.is_empty()));
        }
    }
}
