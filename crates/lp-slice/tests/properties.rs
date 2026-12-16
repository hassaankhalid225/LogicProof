//! Property tests over random synthetic SCL programs: adding an
//! unrelated statement never shrinks a slice, more edges (kills off) never shrink a slice, IS
//! is contained in CI (AN-03), tiers are nested, and output is deterministic.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

mod common;

use std::collections::BTreeSet;
use std::fmt::Write as _;

use common::{crit, ingest_scl, slice, slice_with};
use lp_graph::GraphOptions;
use lp_slice::{CriterionKind, SliceMode, SliceReport, Tier};
use proptest::prelude::*;

const VARS: usize = 6;
const INPUTS: usize = 4;

#[derive(Debug, Clone)]
enum Stmt {
    Assign {
        dst: usize,
        a: usize,
        b: usize,
        or: bool,
    },
    Guarded {
        cond: usize,
        dst: usize,
        a: usize,
    },
    Call {
        a: usize,
        b: usize,
        dst: usize,
    },
    FbCall {
        inst: usize,
        a: usize,
        dst: usize,
    },
}

fn operand(i: usize) -> String {
    if i < VARS {
        format!("\"D\".v{i}")
    } else {
        format!("\"i{}\"", i - VARS)
    }
}

fn stmt() -> impl Strategy<Value = Stmt> {
    let n = VARS + INPUTS;
    prop_oneof![
        (0..VARS, 0..n, 0..n, any::<bool>()).prop_map(|(dst, a, b, or)| Stmt::Assign {
            dst,
            a,
            b,
            or
        }),
        (0..n, 0..VARS, 0..n).prop_map(|(cond, dst, a)| Stmt::Guarded { cond, dst, a }),
        (0..n, 0..n, 0..VARS).prop_map(|(a, b, dst)| Stmt::Call { a, b, dst }),
        (0..3_usize, 0..n, 0..VARS).prop_map(|(inst, a, dst)| Stmt::FbCall { inst, a, dst }),
    ]
}

fn render_stmt(s: &Stmt, out: &mut String) {
    match s {
        Stmt::Assign { dst, a, b, or } => {
            let op = if *or { "OR" } else { "AND" };
            let _ = writeln!(
                out,
                "  \"D\".v{dst} := {} {op} {};",
                operand(*a),
                operand(*b)
            );
        }
        Stmt::Guarded { cond, dst, a } => {
            let _ = writeln!(
                out,
                "  IF {} THEN \"D\".v{dst} := {}; END_IF;",
                operand(*cond),
                operand(*a)
            );
        }
        Stmt::FbCall { inst, a, dst } => {
            let _ = writeln!(
                out,
                "  \"FbI{inst}\"(x := {}); \"D\".v{dst} := \"FbI{inst}\".q;",
                operand(*a)
            );
        }
        Stmt::Call { a, b, dst } => {
            let _ = writeln!(
                out,
                "  \"Fc\"(x := {}, y := {}, r => \"D\".v{dst});",
                operand(*a),
                operand(*b)
            );
        }
    }
}

/// A program: OB Main runs `main`, then `"Q_SF1" := "D".v0`; OB Cyc runs `cyc`. `extra`
/// appends an OB (at the end of the file, so no source position moves) that touches only
/// `"D".u` and `"lamp"`.
fn program(main: &[Stmt], cyc: &[Stmt], extra: bool) -> String {
    let mut s = String::from("ORGANIZATION_BLOCK \"Main\"\nBEGIN\n");
    for st in main {
        render_stmt(st, &mut s);
    }
    s.push_str("  \"Q_SF1\" := \"D\".v0;\n");
    s.push_str("END_ORGANIZATION_BLOCK\nORGANIZATION_BLOCK \"Cyc\"\nBEGIN\n");
    for st in cyc {
        render_stmt(st, &mut s);
    }
    s.push_str("  ;\nEND_ORGANIZATION_BLOCK\n");
    s.push_str("FUNCTION \"Fc\" : Void\nVAR_INPUT x : Bool; y : Bool; END_VAR\nVAR_OUTPUT r : Bool; END_VAR\nBEGIN\n  #r := #x AND NOT #y;\nEND_FUNCTION\n");
    s.push_str("FUNCTION_BLOCK \"Fb\"\nVAR_INPUT x : Bool; END_VAR\nVAR_OUTPUT q : Bool; END_VAR\nVAR st : Bool; END_VAR\nBEGIN\n  #q := #st;\n  #st := #x OR #st;\nEND_FUNCTION_BLOCK\n");
    for i in 0..3 {
        let _ = writeln!(s, "DATA_BLOCK \"FbI{i}\"\n\"Fb\"\nBEGIN\nEND_DATA_BLOCK");
    }
    s.push_str("DATA_BLOCK \"D\"\nVAR ");
    for i in 0..VARS {
        let _ = write!(s, "v{i} : Bool; ");
    }
    s.push_str("u : Bool; END_VAR\nBEGIN\nEND_DATA_BLOCK\n");
    if extra {
        s.push_str("ORGANIZATION_BLOCK \"Extra\"\nBEGIN\n  \"D\".u := \"i3\" AND \"D\".u;\n  \"lamp\" := \"D\".u;\nEND_ORGANIZATION_BLOCK\n");
    }
    s
}

const TAGS: [(&str, &str); 6] = [
    ("i0", "%I0.0"),
    ("i1", "%I0.1"),
    ("i2", "%I0.2"),
    ("i3", "%I0.3"),
    ("Q_SF1", "%Q0.0"),
    ("lamp", "%Q0.1"),
];

/// Source positions of the ops of a slice at or above `tier`.
fn srcs(r: &SliceReport, tier: Tier) -> BTreeSet<String> {
    r.ops
        .iter()
        .filter(|o| o.tier >= tier)
        .flat_map(|o| o.source.iter().cloned())
        .collect()
}

fn run(src: &str, mode: SliceMode) -> SliceReport {
    let ing = ingest_scl(src, &TAGS);
    slice(
        &ing,
        &crit(&ing, CriterionKind::SafetyOutput, &["\"Q_SF1\""]),
        mode,
    )
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

    #[test]
    fn unrelated_statement_never_shrinks(main in prop::collection::vec(stmt(), 0..8), cyc in prop::collection::vec(stmt(), 0..4)) {
        let a = run(&program(&main, &cyc, false), SliceMode::Ci);
        let b = run(&program(&main, &cyc, true), SliceMode::Ci);
        for t in [Tier::All, Tier::Unwidened, Tier::Unmerged, Tier::Fine] {
            prop_assert!(srcs(&a, t).is_subset(&srcs(&b, t)), "{t:?}");
        }
        prop_assert!(!b.ops.iter().any(|o| o.unit_name == "Extra"), "unrelated statement in the slice");
    }

    #[test]
    fn more_edges_never_shrink_and_is_within_ci(main in prop::collection::vec(stmt(), 0..8), cyc in prop::collection::vec(stmt(), 0..4)) {
        let src = program(&main, &cyc, false);
        let ing = ingest_scl(&src, &TAGS);
        let c = crit(&ing, CriterionKind::SafetyOutput, &["\"Q_SF1\""]);
        let on = slice(&ing, &c, SliceMode::Ci);
        let off = slice_with(&ing, &c, SliceMode::Ci, &GraphOptions { kills: false, ..GraphOptions::default() });
        prop_assert!(srcs(&on, Tier::All).is_subset(&srcs(&off, Tier::All)));
        let is = slice(&ing, &c, SliceMode::Is);
        prop_assert!(is.ops_at(Tier::All).is_subset(&on.ops_at(Tier::All)), "AN-03");
        // Every merge is flagged: what ci reaches without flags, is reaches too.
        prop_assert!(on.ops_at(Tier::Fine).is_subset(&is.ops_at(Tier::All)), "unflagged merge in ci");
        // Tiers are nested.
        let mut prev = on.ops_at(Tier::All);
        for t in [Tier::Unwidened, Tier::Unmerged, Tier::Fine] {
            let cur = on.ops_at(t);
            prop_assert!(cur.is_subset(&prev));
            prev = cur;
        }
        let rf = slice(&ing, &c, SliceMode::CiRefine);
        let info = rf.refine.expect("refine info");
        prop_assert!(info.projection_ok);
        prop_assert!(rf.ops_at(Tier::All).is_subset(&on.ops_at(Tier::All)));
    }

    #[test]
    fn deterministic(main in prop::collection::vec(stmt(), 0..8), cyc in prop::collection::vec(stmt(), 0..4)) {
        let src = program(&main, &cyc, false);
        let a = lp_canon::to_canonical_string(&run(&src, SliceMode::CiRefine).to_value());
        let b = lp_canon::to_canonical_string(&run(&src, SliceMode::CiRefine).to_value());
        prop_assert_eq!(a, b);
        let ing = ingest_scl(&src, &TAGS);
        let g1 = common::graph(&ing, lp_graph::Mode::Ci, &[]);
        let g2 = common::graph(&ing, lp_graph::Mode::Ci, &[]);
        prop_assert_eq!(g1.digest(), g2.digest());
    }
}
