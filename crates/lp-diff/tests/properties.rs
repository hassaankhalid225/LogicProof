//! Property tests over random synthetic SCL programs: `diff(a, a)` is empty, noise-only
//! edits give no records (FR-032), a real edit is never lost, and the change set is
//! byte-identical across runs and file orders (determinism, O-35).
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

mod common;

use std::fmt::Write as _;

use common::{diff_of, ingest_files, tags_xml};
use proptest::prelude::*;

const VARS: usize = 5;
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
    ]
}

/// Renders a program; `noise` adds comments and blank lines and swaps commutative operands.
fn program(main: &[Stmt], noise: bool, negate: bool) -> String {
    let mut s = String::from("ORGANIZATION_BLOCK \"Main\"\nBEGIN\n");
    for (k, st) in main.iter().enumerate() {
        if noise {
            let _ = writeln!(s, "  // statement {k}\n");
        }
        match st {
            Stmt::Assign { dst, a, b, or } => {
                let op = if *or { "OR" } else { "AND" };
                let (x, y) = if noise { (*b, *a) } else { (*a, *b) };
                let _ = writeln!(s, "  \"D\".v{dst} := {} {op} {};", operand(x), operand(y));
            }
            Stmt::Guarded { cond, dst, a } => {
                let _ = writeln!(
                    s,
                    "  IF {} THEN{}\"D\".v{dst} := {}; END_IF;",
                    operand(*cond),
                    if noise { "\n      " } else { " " },
                    operand(*a)
                );
            }
            Stmt::Call { a, b, dst } => {
                let _ = writeln!(
                    s,
                    "  \"Fc\"(x := {}, y := {}, r => \"D\".v{dst});{}",
                    operand(*a),
                    operand(*b),
                    if noise { " (* call *)" } else { "" }
                );
            }
        }
    }
    let _ = writeln!(
        s,
        "  \"Q_SF1\" := {}\"D\".v0;",
        if negate { "NOT " } else { "" }
    );
    s.push_str("END_ORGANIZATION_BLOCK\n");
    s.push_str("FUNCTION \"Fc\" : Void\nVAR_INPUT x : Bool; y : Bool; END_VAR\nVAR_OUTPUT r : Bool; END_VAR\nBEGIN\n  #r := #x AND NOT #y;\nEND_FUNCTION\n");
    s.push_str("DATA_BLOCK \"D\"\nVAR ");
    for i in 0..VARS {
        let _ = write!(s, "v{i} : Bool; ");
    }
    s.push_str("END_VAR\nBEGIN\nEND_DATA_BLOCK\n");
    s
}

const TAGS: [(&str, &str); 5] = [
    ("i0", "%I0.0"),
    ("i1", "%I0.1"),
    ("i2", "%I0.2"),
    ("i3", "%I0.3"),
    ("Q_SF1", "%Q0.0"),
];

fn ingest(src: &str, reverse: bool) -> lp_intake::Ingested {
    let t = tags_xml(&TAGS);
    let mut files = vec![("main.scl", src), ("PLC tags/IO.xml", t.as_str())];
    if reverse {
        files.reverse();
    }
    ingest_files(&files)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn diff_of_a_project_with_itself_is_empty(main in prop::collection::vec(stmt(), 0..8)) {
        let p = ingest(&program(&main, false, false), false);
        let cs = diff_of(&p, &p);
        prop_assert!(cs.records.is_empty(), "{}", cs.render_text());
    }

    #[test]
    fn noise_only_edits_give_no_records(main in prop::collection::vec(stmt(), 0..8)) {
        let a = ingest(&program(&main, false, false), false);
        let b = ingest(&program(&main, true, false), true);
        let cs = diff_of(&a, &b);
        prop_assert!(cs.records.is_empty(), "{}", cs.render_text());
    }

    #[test]
    fn a_real_edit_is_never_lost_and_output_is_deterministic(
        main in prop::collection::vec(stmt(), 0..8),
    ) {
        let src_a = program(&main, false, false);
        let src_b = program(&main, false, true);
        let cs1 = diff_of(&ingest(&src_a, false), &ingest(&src_b, false));
        let cs2 = diff_of(&ingest(&src_a, true), &ingest(&src_b, true));
        prop_assert!(!cs1.is_empty());
        prop_assert_eq!(cs1.to_json(), cs2.to_json());
        prop_assert_eq!(cs1.hash(), cs2.hash());
        prop_assert_eq!(cs1.render_text(), cs2.render_text());
    }
}
