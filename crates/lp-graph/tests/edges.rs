//! ScanDG construction tests: edge kinds, flags, invariants and determinism
//! (`ANALYSIS_SPEC.md` §b; oracles O-01..O-37 where they apply to the graph alone).
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

mod common;

use lp_graph::{EdgeKind, Mode, NodeKind, ScanDg};

fn has_edge(g: &ScanDg, src: &str, dst: &str, kind: EdgeKind) -> bool {
    g.edges().iter().any(|e| {
        e.kind == kind && g.node_label(e.src).contains(src) && g.node_label(e.dst).contains(dst)
    })
}

fn edge_flags(g: &ScanDg, src: &str, dst: &str) -> Vec<String> {
    g.edges()
        .iter()
        .filter(|e| g.node_label(e.src).contains(src) && g.node_label(e.dst).contains(dst))
        .map(|e| g.flags(e.flags).text())
        .collect()
}

const BASIC: &str = r#"
ORGANIZATION_BLOCK "Main"
VAR_TEMP
  t : Bool;
END_VAR
BEGIN
  #t := "Data".a AND "Data".b;
  IF #t THEN
    "Data".q := TRUE;
  END_IF;
  "Data".cnt := "Data".cnt + 1;
  "Data".x := "Data".arr["Data".i];
END_ORGANIZATION_BLOCK
DATA_BLOCK "Data"
VAR
  a : Bool; b : Bool; q : Bool; cnt : Int; x : Bool; i : Int; arr : Array[0..9] of Bool;
END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn data_control_next_scan_and_restart_edges() {
    let ing = common::ingest_scl(BASIC);
    let g = common::graph(&ing, Mode::Ci);
    // D: #t := a AND b  →  IF #t (Br)
    assert!(has_edge(
        &g,
        "Op Main n1/op0",
        "Br Main n1/op1",
        EdgeKind::D
    ));
    // C: Br → "Data".q := TRUE
    assert!(has_edge(
        &g,
        "Br Main n1/op1",
        "Op Main n1/op2",
        EdgeKind::C
    ));
    // Entry values and exit values.
    assert!(has_edge(
        &g,
        "Pre [\"Data\".a]",
        "Op Main n1/op0",
        EdgeKind::D
    ));
    assert!(has_edge(
        &g,
        "Op Main n1/op2",
        "Post [\"Data\".q]",
        EdgeKind::D
    ));
    // NS self-dependence of a counter: Post(cnt) → Pre(cnt) → op.
    assert!(has_edge(
        &g,
        "Post [\"Data\".cnt]",
        "Pre [\"Data\".cnt]",
        EdgeKind::Ns
    ));
    assert!(has_edge(
        &g,
        "Pre [\"Data\".cnt]",
        "Op Main n1/op3",
        EdgeKind::D
    ));
    // R: Init → Pre.
    assert!(has_edge(
        &g,
        "Init [\"Data\".cnt]",
        "Pre [\"Data\".cnt]",
        EdgeKind::R
    ));
    // E: unknown writability (frontends record no HMI facts) → Ext edges.
    assert!(has_edge(
        &g,
        "Ext [\"Data\".a]",
        "Op Main n1/op0",
        EdgeKind::E
    ));
    // Variable index: the read of arr[*] is the only access; no flag needed on its own
    // entry edge; the index is a data use.
    assert!(has_edge(
        &g,
        "Pre [\"Data\".i]",
        "Op Main n1/op4",
        EdgeKind::D
    ));
}

#[test]
fn invariants_hold_and_build_is_deterministic() {
    let ing = common::ingest_scl(BASIC);
    let a = common::graph(&ing, Mode::Ci);
    let b = common::graph(&common::ingest_scl(BASIC), Mode::Ci);
    assert_eq!(a.dump(), b.dump());
    assert_eq!(a.digest(), b.digest());
    // Invariant 1: every op node has a source reference.
    for n in a.nodes() {
        if matches!(n.kind, NodeKind::Op { .. } | NodeKind::Br { .. }) {
            assert!(!n.source().is_empty(), "{:?}", n.kind);
        }
    }
    // Invariant 2 (checked in construction) + every edge has a rule: by type.
    assert!(a.edge_count() > 0);
}

const TWO_DOORS: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Door1"(closed := "Data".a);
  "Door2"(closed := "Data".b);
  "Data".q1 := "Door1".ok;
  "Data".q2 := "Door2".ok;
END_ORGANIZATION_BLOCK
FUNCTION_BLOCK "Door"
VAR_INPUT closed : Bool; END_VAR
VAR_OUTPUT ok : Bool; END_VAR
BEGIN
  #ok := #closed;
END_FUNCTION_BLOCK
DATA_BLOCK "Door1"
"Door"
BEGIN
END_DATA_BLOCK
DATA_BLOCK "Door2"
"Door"
BEGIN
END_DATA_BLOCK
DATA_BLOCK "Data"
VAR a : Bool; b : Bool; q1 : Bool; q2 : Bool; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn ci_merges_instances_with_m_flags_and_is_separates_them() {
    let ing = common::ingest_scl(TWO_DOORS);
    let ci = common::graph(&ing, Mode::Ci);
    // P edges into the shared Door frame carry M(shared-call-sites).
    let p: Vec<String> = ci
        .edges()
        .iter()
        .filter(|e| e.kind == EdgeKind::P)
        .map(|e| ci.flags(e.flags).text())
        .collect();
    assert!(!p.is_empty());
    assert!(
        p.iter().all(|f| f.contains("M(shared-call-sites)")),
        "{p:?}"
    );
    // The read of "Door1".ok overlaps InstT(Door).ok with M(merged-instances).
    // The second call's copy-out of shared storage is a weak update: the first call's value
    // flows through it (flagged M(merged-instances)), so it still reaches the read.
    assert!(
        edge_flags(
            &ci,
            "Ao Main n1/op0 [InstT(Door).ok]",
            "Ao Main n1/op1 [InstT(Door).ok]"
        )
        .iter()
        .any(|f| f.contains("M(merged-instances)"))
    );
    assert!(
        edge_flags(&ci, "Ao Main n1/op1 [InstT(Door).ok]", "Op Main n1/op2")
            .iter()
            .any(|f| f.contains("M(merged-instances)"))
    );
    let is = common::graph(&ing, Mode::Is);
    assert!(is.edges().iter().all(|e| is.flags(e.flags).m == 0));
    assert!(has_edge(
        &is,
        "Ao Main@f0 n1/op0 [\"Door1\".ok]",
        "Op Main@f0 n1/op2",
        EdgeKind::D
    ));
    assert!(!has_edge(
        &is,
        "Ao Main@f0 n1/op1 [\"Door2\".ok]",
        "Op Main@f0 n1/op2",
        EdgeKind::D
    ));
}

/// `ScanDg::find` searches the nodes, which are in canonical order with every kind once
/// (G-21: no separate index): every node is found at its own index, a kind that is not in the
/// graph is not found.
#[test]
fn find_returns_every_node_and_nothing_else() {
    let ing = common::ingest_scl(BASIC);
    for mode in [Mode::Ci, Mode::Is] {
        let g = common::graph(&ing, mode);
        assert!(g.node_count() > 10);
        assert!(g.nodes().windows(2).all(|w| w[0].kind < w[1].kind));
        for (i, n) in g.nodes().iter().enumerate() {
            assert_eq!(g.find(&n.kind), Some(u32::try_from(i).unwrap()));
        }
        let missing = NodeKind::Op {
            frame: u32::MAX,
            net: 0,
            op: 0,
        };
        assert_eq!(g.find(&missing), None);
    }
}
