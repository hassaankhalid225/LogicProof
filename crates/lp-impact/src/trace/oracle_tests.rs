//! Oracle tests of the traceability builder (ADR-0045, IM-24): the first version's builder
//! (`legacy.rs`, `logicproof.trace/1`) builds every function's graph next to the new builder,
//! and every function of the new `logicproof.trace/2` set must expand to the byte-identical
//! `logicproof.trace/1` graph: the same elements, connections, impact states and bases, path
//! marks, collapsed chains, members, notes and order. The `/2` JSON is also expanded by an
//! independent reader of the runs and tables (as the server does) and compared.
//!
//! Inputs are SYNTHETIC: the press fixture of lp-safety, random multi-block SCL programs with
//! declared inputs and calls of missing blocks (unknown code), and random-size projects of
//! the S-03 generator (opaque blocks, variable indices, an F-runtime group). Self-authored,
//! not vendor exports.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests: helpers fail the test on unexpected input"
)]

#[path = "../../../lp-slice/tests/synth/mod.rs"]
mod synth;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use lp_canon::{Value, to_canonical_string};
use lp_intake::{IngestOptions, Ingested, MemSource};
use lp_slice::SliceMode;
use proptest::prelude::*;

use super::legacy;
use crate::common;
use crate::{ImpactOptions, ImpactReport, impact};

/// Runs `f` with the oracle recording; returns its result and the oracle's graphs.
fn with_oracle(f: impl FnOnce() -> ImpactReport) -> (ImpactReport, Vec<Value>) {
    legacy::start();
    let r = f();
    (r, legacy::take())
}

/// Expands function `i` of a `logicproof.trace/2` document from its JSON alone (tables, runs
/// and ids), as a reader of stored results does.
fn expand_json(doc: &serde_json::Value, i: usize) -> serde_json::Value {
    use serde_json::Value as J;
    let ids = doc["ids"].as_array().unwrap();
    let rows = |table: &str, runs: &J| -> Vec<J> {
        let t = doc[table].as_array().unwrap();
        let mut out = Vec::new();
        for r in runs.as_array().unwrap() {
            let (s, n) = (r[0].as_u64().unwrap(), r[1].as_u64().unwrap());
            for k in s..s + n {
                out.push(t[usize::try_from(k).unwrap()].clone());
            }
        }
        out
    };
    let id = |v: &J| ids[usize::try_from(v.as_u64().unwrap()).unwrap()].clone();
    let f = &doc["functions"][i];
    let mut o = f.as_object().unwrap().clone();
    let nodes: Vec<J> = rows("nodes", &f["nodes"])
        .into_iter()
        .map(|mut n| {
            n["id"] = id(&n["id"]);
            n
        })
        .collect();
    let edges: Vec<J> = rows("edges", &f["edges"])
        .into_iter()
        .map(|mut e| {
            e["from"] = id(&e["from"]);
            e["to"] = id(&e["to"]);
            e
        })
        .collect();
    assert_eq!(f["node_count"].as_u64(), Some(nodes.len() as u64));
    assert_eq!(f["edge_count"].as_u64(), Some(edges.len() as u64));
    o.remove("node_count");
    o.remove("edge_count");
    o.insert("nodes".into(), J::Array(nodes));
    o.insert("edges".into(), J::Array(edges));
    J::Object(o)
}

/// Every function of `r` equals the oracle's graph, through the typed expansion and through
/// the JSON reader. Returns (functions, elements, connections) compared.
fn agrees(r: &ImpactReport, oracle: &[Value]) -> Result<(usize, usize, usize), String> {
    let new: Vec<_> = r.trace.functions().collect();
    if new.len() != oracle.len() {
        return Err(format!("{} graphs, oracle {}", new.len(), oracle.len()));
    }
    let doc: serde_json::Value =
        serde_json::from_str(&to_canonical_string(&r.trace_value())).unwrap();
    let (mut nodes, mut edges) = (0, 0);
    for (i, (f, o)) in new.iter().zip(oracle).enumerate() {
        let (a, b) = (to_canonical_string(&f.to_value()), to_canonical_string(o));
        if a != b {
            let first = a
                .bytes()
                .zip(b.bytes())
                .position(|(x, y)| x != y)
                .unwrap_or(a.len().min(b.len()));
            let at = first.saturating_sub(200);
            return Err(format!(
                "{}: expanded graph differs from the oracle at byte {first}\nnew:    …{}\noracle: …{}",
                f.id,
                a.get(at..(first + 200).min(a.len())).unwrap_or(""),
                b.get(at..(first + 200).min(b.len())).unwrap_or("")
            ));
        }
        let j = expand_json(&doc, i);
        let oj: serde_json::Value = serde_json::from_str(&b).unwrap();
        if j != oj {
            return Err(format!("{}: JSON expansion differs from the oracle", f.id));
        }
        nodes += f.nodes.len();
        edges += f.edges.len();
    }
    Ok((new.len(), nodes, edges))
}

// ---------------------------------------------------------------- press fixture

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn files_of(dir: &Path, prefix: &str, out: &mut Vec<(String, Vec<u8>)>) {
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
            files_of(&e.path(), &rel, out);
        } else if name != "README.md" {
            out.push((rel, std::fs::read(e.path()).unwrap()));
        }
    }
}

fn ingest_mem(files: &[(String, Vec<u8>)], hints: Option<&lp_safety::Hints>) -> Ingested {
    let mut m = MemSource::new();
    for (p, b) in files {
        m.file(p, b.clone());
    }
    let opts = IngestOptions {
        hints: hints.map(lp_safety::Hints::model_hints).unwrap_or_default(),
        ..IngestOptions::default()
    };
    lp_intake::ingest(&m, &opts)
}

fn assess(
    old: &Ingested,
    new: &Ingested,
    reg: &lp_safety::Register,
    mode: SliceMode,
) -> ImpactReport {
    let cat = lp_catalog::Catalogue::builtin().unwrap();
    let cs = common::changes(old, new);
    let opts = ImpactOptions {
        mode,
        ..ImpactOptions::default()
    };
    impact(&old.model, &new.model, &cs, reg, cat, &opts).unwrap()
}

#[test]
fn the_press_graphs_equal_the_first_version() {
    let root = repo().join("crates/lp-safety/tests/projects/press");
    let data = repo().join("crates/lp-safety/tests/data");
    let mut old = Vec::new();
    files_of(&root, "", &mut old);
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
    let hints =
        lp_safety::Hints::parse(&std::fs::read_to_string(data.join("press-hints.json")).unwrap())
            .unwrap();
    let reg = lp_safety::Register::parse(
        &std::fs::read_to_string(data.join("press-register.json")).unwrap(),
    )
    .unwrap();
    let (o, n) = (
        ingest_mem(&old, Some(&hints)),
        ingest_mem(&new, Some(&hints)),
    );
    for mode in [SliceMode::CiRefine, SliceMode::Ci, SliceMode::Is] {
        let (r, oracle) = with_oracle(|| assess(&o, &n, &reg, mode));
        let (fs, nodes, _) = agrees(&r, &oracle).unwrap();
        assert!(fs >= 2 && nodes > 0, "{fs} functions, {nodes} elements");
    }
}

// ---------------------------------------------------------------- random SCL programs

/// FCs writing globals (`(dst, a, b, guard)` statements), called by Main in a given order,
/// some calls of a missing block (unknown code), and which register inputs are declared.
#[derive(Debug, Clone)]
struct Prog {
    fcs: Vec<Vec<(usize, usize, usize, bool)>>,
    calls: Vec<usize>,
    missing: Vec<usize>,
    inputs: Vec<bool>,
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
    for (k, c) in p.calls.iter().enumerate() {
        let _ = writeln!(s, "  \"FC{c}\"();");
        if p.missing.contains(&k) {
            let _ = writeln!(s, "  \"Missing_FC\"(x := \"D\".v{});", k % 5);
        }
    }
    s.push_str(
        "  \"Q_SF1\" := \"D\".v0;\n  \"lamp\" := \"D\".v4 OR \"D\".v3;\n  \"Q_SF3\" := \"D\".v2 AND \"i2\";\nEND_ORGANIZATION_BLOCK\n",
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
    prop::collection::vec(prop::collection::vec(stmt, 1..4), 1..7).prop_flat_map(|fcs| {
        let n = fcs.len();
        (
            Just(fcs),
            prop::collection::vec(0..n, 1..9),
            prop::collection::vec(0..9_usize, 0..3),
            prop::collection::vec(any::<bool>(), 3),
        )
            .prop_map(|(fcs, calls, missing, inputs)| Prog {
                fcs,
                calls,
                missing,
                inputs,
            })
    })
}

fn register_json(sfs: &[(&str, &str, Option<&str>)]) -> lp_safety::Register {
    let mut reg = String::from("{\"schema\":\"logicproof.sf-register/1\",\"safety_functions\":[");
    for (i, (id, out, inp)) in sfs.iter().enumerate() {
        if i > 0 {
            reg.push(',');
        }
        let inputs = inp.map_or(String::new(), |x| {
            format!(",\"inputs\":[{{\"ref\":\"\\\"{x}\\\"\"}}]")
        });
        let _ = write!(
            reg,
            "{{\"id\":\"{id}\",\"name\":\"{id}\",\"outputs\":[{{\"ref\":\"\\\"{out}\\\"\"}}]{inputs},\"status\":\"confirmed\",\"confirmed_by\":\"test\",\"confirmed_at\":\"2026-12-16\"}}"
        );
    }
    reg.push_str("]}");
    lp_safety::Register::parse(&reg).unwrap()
}

fn ingest_prog(src: &str) -> Ingested {
    let t = common::tags_xml(&[
        ("i0", "%I0.0"),
        ("i1", "%I0.1"),
        ("i2", "%I0.2"),
        ("Q_SF1", "%Q0.0"),
        ("lamp", "%Q0.1"),
        ("Q_SF3", "%Q0.2"),
    ]);
    common::ingest_files(
        &[("main.scl", src), ("PLC tags/IO.xml", t.as_str())],
        &IngestOptions::default(),
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Random programs, every graph mode: the new graphs answer every question the first
    /// version's answered, in the same words (elements, connections, states, bases, paths).
    #[test]
    fn random_programs_agree_with_the_first_version(
        p in prog(),
        pick in any::<prop::sample::Index>(),
        mode in 0..3_u8,
        unchanged in any::<bool>(),
    ) {
        let slots: Vec<(usize, usize)> = p
            .fcs
            .iter()
            .enumerate()
            .flat_map(|(k, b)| (0..b.len()).map(move |j| (k, j)))
            .collect();
        let flip = (!unchanged).then(|| slots[pick.index(slots.len())]);
        let (a, b) = (source(&p, None), source(&p, flip));
        let mode = [SliceMode::CiRefine, SliceMode::Ci, SliceMode::Is][usize::from(mode)];
        let ins = |k: usize, x: &'static str| p.inputs[k].then_some(x);
        let reg = register_json(&[
            ("SF-1", "Q_SF1", ins(0, "i0")),
            ("SF-2", "lamp", ins(1, "i1")),
            ("SF-3", "Q_SF3", ins(2, "i2")),
        ]);
        let (o, n) = (ingest_prog(&a), ingest_prog(&b));
        let (r, oracle) = with_oracle(|| assess(&o, &n, &reg, mode));
        if let Err(e) = agrees(&r, &oracle) {
            prop_assert!(false, "{e}\n{b}");
        }
    }
}

// ---------------------------------------------------------------- chains, protected blocks

/// Know-how-protected FB (content not visible), as in the impact oracles (O27): SYNTHETIC,
/// hand-written to the documented structure, not a TIA Portal export.
const KHP_FB: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<!-- SYNTHETIC LogicProof test fixture (lp-impact). Not a TIA Portal export. -->
<Document>
  <Engineering version="V19" />
  <SW.Blocks.FB ID="0">
    <AttributeList>
      <Interface>
        <Sections xmlns="http://www.siemens.com/automation/Openness/SW/Interface/v5">
          <Section Name="Input"><Member Name="a" Datatype="Bool" /></Section>
          <Section Name="Output"><Member Name="q" Datatype="Bool" /></Section>
        </Sections>
      </Interface>
      <IsKnowHowProtected>true</IsKnowHowProtected>
      <MemoryLayout>Optimized</MemoryLayout>
      <Name>FB_Lib</Name>
      <Number>105</Number>
      <ProgrammingLanguage>LAD</ProgrammingLanguage>
    </AttributeList>
  </SW.Blocks.FB>
</Document>
"#;

/// A chain of FCs (`v{k+1} := v{k}`, plain blocks that collapse), called in a given order,
/// with a protected FB instance on a second function's path, and an edit: a logic change in
/// one FC, a comment only (V4 for the protected block), a renamed FC, or nothing.
#[derive(Debug, Clone)]
struct Chain {
    len: usize,
    order: Vec<usize>,
    extra: Vec<Option<usize>>,
    lib_reads: usize,
    /// The protected FB is called (its unknown body may write anything: no chain collapses).
    lib: bool,
    edit: (u8, usize),
}

fn chain() -> impl Strategy<Value = Chain> {
    (3..10_usize).prop_flat_map(|len| {
        (
            Just(len),
            Just((0..len).collect::<Vec<_>>()).prop_shuffle(),
            prop::collection::vec(prop::option::weighted(0.25, 0..3_usize), len),
            0..=len,
            prop::bool::weighted(0.4),
            (0..4_u8, 0..len),
        )
            .prop_map(|(len, order, extra, lib_reads, lib, edit)| Chain {
                len,
                order,
                extra,
                lib_reads,
                lib,
                edit,
            })
    })
}

fn chain_source(c: &Chain, new: bool) -> String {
    let (kind, at) = c.edit;
    let name = |k: usize| {
        if new && kind == 2 && k == at {
            format!("FC{k}_renamed")
        } else {
            format!("FC{k}")
        }
    };
    let mut s = String::from("ORGANIZATION_BLOCK \"Main\"\nBEGIN\n");
    for k in &c.order {
        let _ = writeln!(s, "  \"{}\"();", name(*k));
    }
    if c.lib {
        let _ = writeln!(s, "  \"Lib_DB\"(a := \"D\".v{});", c.lib_reads);
        s.push_str("  \"Q_SF2\" := \"Lib_DB\".q;\n");
    } else {
        let _ = writeln!(s, "  \"Q_SF2\" := \"D\".v{};", c.lib_reads);
    }
    let _ = writeln!(s, "  \"Q_SF1\" := \"D\".v{} AND \"D\".w;", c.len);
    if new && kind == 1 {
        s.push_str("  // comment only\n");
    }
    s.push_str("END_ORGANIZATION_BLOCK\n");
    for k in 0..c.len {
        let _ = writeln!(s, "FUNCTION \"{}\" : Void\nBEGIN", name(k));
        let neg = if new && kind == 0 && k == at {
            "NOT "
        } else {
            ""
        };
        let src = if k == 0 {
            "\"i0\"".to_owned()
        } else {
            format!("\"D\".v{k}")
        };
        match c.extra.get(k).copied().flatten() {
            Some(x) => {
                let _ = writeln!(s, "  \"D\".v{} := {neg}{src} OR \"i{x}\";", k + 1);
            }
            None => {
                let _ = writeln!(s, "  \"D\".v{} := {neg}{src};", k + 1);
            }
        }
        if k + 1 == c.len {
            s.push_str("  \"D\".w := \"i1\";\n");
        }
        s.push_str("END_FUNCTION\n");
    }
    if c.lib {
        s.push_str("DATA_BLOCK \"Lib_DB\"\n\"FB_Lib\"\nBEGIN\nEND_DATA_BLOCK\n");
    }
    s.push_str("DATA_BLOCK \"D\"\nVAR w : Bool;");
    for k in 0..=c.len {
        let _ = write!(s, " v{k} : Bool;");
    }
    s.push_str(" END_VAR\nBEGIN\nEND_DATA_BLOCK\n");
    s
}

fn ingest_chain(src: &str, lib: bool) -> Ingested {
    let t = common::tags_xml(&[
        ("i0", "%I0.0"),
        ("i1", "%I0.1"),
        ("i2", "%I0.2"),
        ("Q_SF1", "%Q0.0"),
        ("Q_SF2", "%Q0.1"),
    ]);
    let mut files = vec![("main.scl", src), ("PLC tags/IO.xml", t.as_str())];
    if lib {
        files.push(("lib/FB_Lib.xml", KHP_FB));
    }
    common::ingest_files(&files, &IngestOptions::default())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Chains that collapse, protected content (V3/V4), renamed blocks (old ids through the
    /// renames), comment-only edits.
    #[test]
    fn chains_and_protected_blocks_agree_with_the_first_version(
        c in chain(),
        mode in 0..3_u8,
        inputs in any::<bool>(),
    ) {
        let mode = [SliceMode::CiRefine, SliceMode::Ci, SliceMode::Is][usize::from(mode)];
        let reg = register_json(&[
            ("SF-1", "Q_SF1", inputs.then_some("i0")),
            ("SF-2", "Q_SF2", inputs.then_some("i2")),
        ]);
        let (o, n) = (
            ingest_chain(&chain_source(&c, false), c.lib),
            ingest_chain(&chain_source(&c, true), c.lib),
        );
        let (r, oracle) = with_oracle(|| assess(&o, &n, &reg, mode));
        if let Err(e) = agrees(&r, &oracle) {
            prop_assert!(false, "{e}\n{}", chain_source(&c, true));
        }
    }
}

// ---------------------------------------------------------------- S-03 generator

/// A random edit of a generated project: the `k`-th `AND` of file `f` becomes `OR`.
fn edit(files: &[(String, String)], f: usize, k: usize) -> Vec<(String, String)> {
    let mut out = files.to_vec();
    let n = out.len();
    for d in 0..n {
        let (_, text) = &mut out[(f + d) % n];
        let hits: Vec<usize> = text.match_indices(" AND ").map(|(i, _)| i).collect();
        if let Some(&at) = hits.get(k % hits.len().max(1)) {
            text.replace_range(at..at + 5, " OR ");
            return out;
        }
    }
    out
}

fn ingest_generated(files: &[(String, String)], hints: &lp_safety::Hints) -> Ingested {
    let bytes: Vec<(String, Vec<u8>)> = files
        .iter()
        .map(|(p, t)| (p.clone(), t.clone().into_bytes()))
        .collect();
    ingest_mem(&bytes, Some(hints))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    /// Random sizes of the S-03 benchmark generator (opaque blocks, variable indices, an
    /// F-runtime group, shared FB types) with a random edit and declared inputs.
    #[test]
    fn generated_projects_agree_with_the_first_version(
        modules in 6..24_usize,
        sfs in 1..5_usize,
        reps in 0..2_usize,
        opaque_every in 0..6_usize,
        varidx_every in 0..5_usize,
        file in 0..64_usize,
        k in 0..16_usize,
        inputs in any::<bool>(),
        mode in 0..3_u8,
    ) {
        let p = synth::generate(synth::Params {
            modules,
            fb_types: 3,
            sfs,
            reps,
            opaque_every,
            varidx_every,
        });
        let new = edit(&p.files, file, k);
        let names: Vec<(String, String, Option<String>)> = (0..sfs)
            .map(|i| (format!("SF-{i:02}"), format!("Q_SF_{i}"), inputs.then(|| format!("sfin_{i}"))))
            .collect();
        let refs: Vec<(&str, &str, Option<&str>)> = names
            .iter()
            .map(|(a, b, c)| (a.as_str(), b.as_str(), c.as_deref()))
            .collect();
        let reg = register_json(&refs);
        let hints = lp_safety::Hints::parse(
            "{\"schema\":\"logicproof.model-hints/1\",\"runtime_groups\":[{\"id\":\"RTG1\",\"main_block\":\"F_Main\",\"calling_ob\":\"CycF\"}]}",
        )
        .unwrap();
        let mode = [SliceMode::CiRefine, SliceMode::Ci, SliceMode::Is][usize::from(mode)];
        let (o, n) = (ingest_generated(&p.files, &hints), ingest_generated(&new, &hints));
        let (r, oracle) = with_oracle(|| assess(&o, &n, &reg, mode));
        if let Err(e) = agrees(&r, &oracle) {
            prop_assert!(false, "{e}");
        }
    }
}

// ---------------------------------------------------------------- scale (ignored)

/// The S-03 benchmark shape at scale (`LP_TRACE_MODULES`, default 600; `LP_TRACE_REPS`,
/// default 4; 50 confirmed functions, one input statement of chain 0 changed, as
/// `lp-pipeline/tests/bench_gen.rs`): every graph equals the first version's, and the shared
/// tables stay far below the expanded size. Prints the times of a run without and with the
/// oracle (the difference is roughly the first version's builder).
///
/// Run: `cargo test -p lp-impact --release --lib scale -- --ignored --nocapture`.
///
/// Recorded 2026-12-16 (release, 4-core shared machine, load about 5; ADR-0045
/// §Measurements): 600 modules (646 POUs, REPS=4), 50 functions all equal to the oracle;
/// tables 930 elements / 11,406 connections, expanded 43,250 / 563,950; trace/2 4,440,875
/// bytes, trace/1 functions 245,951,575 bytes; impact 61.3 s without the oracle, 233.2 s with
/// it (the first builder about 172 s). `impact --json` at 2,000 POUs (default modules):
/// tables 2,284 / 35,905, expanded 110,950 / 1,788,900.
#[test]
#[ignore = "scale: minutes in release; cargo test -p lp-impact --release --lib scale -- --ignored --nocapture"]
#[allow(
    clippy::disallowed_methods,
    clippy::print_stderr,
    reason = "scale test: parameters from the environment, wall times printed for the record"
)]
fn the_s03_benchmark_agrees_with_the_first_version_at_scale() {
    let num = |k: &str, d: usize| {
        std::env::var(k)
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(d)
    };
    let (modules, reps, sfs) = (num("LP_TRACE_MODULES", 600), num("LP_TRACE_REPS", 4), 50);
    let p = synth::generate(synth::Params {
        modules,
        fb_types: 40,
        sfs,
        reps,
        opaque_every: 97,
        varidx_every: 50,
    });
    let from = "\"CH\".c0_0 := \"sfin_0\" AND NOT \"rst_0\";";
    let new: Vec<(String, String)> = p
        .files
        .iter()
        .map(|(f, t)| {
            (
                f.clone(),
                t.replace(
                    from,
                    "\"CH\".c0_0 := \"sfin_0\" AND NOT \"rst_0\" AND \"din_1\";",
                ),
            )
        })
        .collect();
    assert_ne!(new, p.files, "the edit must change one file");
    let names: Vec<(String, String)> = (0..sfs)
        .map(|i| (format!("SF-{i:02}"), format!("Q_SF_{i}")))
        .collect();
    let sf_refs: Vec<(&str, &str, Option<&str>)> = names
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str(), None))
        .collect();
    let reg = register_json(&sf_refs);
    let hints = lp_safety::Hints::parse(
        "{\"schema\":\"logicproof.model-hints/1\",\"runtime_groups\":[{\"id\":\"RTG1\",\"main_block\":\"F_Main\",\"calling_ob\":\"CycF\"}]}",
    )
    .unwrap();
    let (o, n) = (
        ingest_generated(&p.files, &hints),
        ingest_generated(&new, &hints),
    );

    let t = std::time::Instant::now();
    let plain = assess(&o, &n, &reg, SliceMode::CiRefine);
    let without = t.elapsed();
    let t = std::time::Instant::now();
    let (r, oracle) = with_oracle(|| assess(&o, &n, &reg, SliceMode::CiRefine));
    let with = t.elapsed();

    let (functions, nodes, edges) = agrees(&r, &oracle).unwrap();
    assert_eq!(functions, sfs);
    assert_eq!(r.trace.expanded_sizes(), (nodes, edges));
    let (tn, te) = r.trace.table_sizes();
    assert!(
        tn * 10 < nodes && te * 10 < edges,
        "tables {tn}/{te}, expanded {nodes}/{edges}"
    );
    let v2 = to_canonical_string(&r.trace_value()).len();
    let v1: usize = oracle.iter().map(|f| to_canonical_string(f).len()).sum();
    assert!(
        v2 * 10 < v1,
        "trace/2 {v2} bytes, trace/1 functions {v1} bytes"
    );
    // The trace does not touch the rest of the report.
    assert_eq!(
        to_canonical_string(&plain.to_value()),
        to_canonical_string(&r.to_value())
    );
    eprintln!(
        "scale: {} POUs, {functions} functions; tables {tn} elements / {te} connections, \
         expanded {nodes} / {edges}; trace/2 {v2} bytes, trace/1 functions {v1} bytes; \
         impact {without:.1?} without oracle, {with:.1?} with",
        p.params.pous()
    );
}
