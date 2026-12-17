//! Lead adversarial checks of the index range facts (ADR-0054 merge review, 2026-12-17).
//! Each case states the indices the access can really take; a narrowing must cover them
//! all, otherwise the access must stay widened. Unknown never becomes "not affected".
//!
//! Positive tests: a provable range lowers `a[i]` to one guarded access per element and
//! explains the fact. Negative tests: every unproven or wrong bound widens to `a[*]`
//! (`W(variable-index)`), never narrows. Property tests compare against concrete execution.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::collections::BTreeSet;

use lp_ir::{ArtefactFormat, Body, OpKind, Root, Sel, Severity, Unit, Widening};
use lp_lower::{StOptions, TextOrigin};
use lp_st::Dialect;

/// What the lowering did with the writes to `arr`.
#[derive(Debug, PartialEq, Eq)]
enum Access {
    /// Narrowed to these element indices (first dimension).
    Elems(BTreeSet<i64>),
    /// Widened to every element.
    Widened,
}

struct Lowered {
    unit: Unit,
}

impl Lowered {
    fn new(decls: &str, body: &str) -> Self {
        let src = format!("FUNCTION_BLOCK \"FB_T\"\n{decls}\nBEGIN\n{body}\nEND_FUNCTION_BLOCK\n");
        let origin = TextOrigin::file("t.scl", src.as_bytes(), ArtefactFormat::SclSource);
        let f = lp_lower::lower_st_source(
            src.as_bytes(),
            &origin,
            &StOptions::new(Dialect::SiemensScl),
        );
        let unit = f.units.into_iter().find(|u| u.name == "FB_T").unwrap();
        Self { unit }
    }

    fn ops(&self) -> Vec<&lp_ir::Op> {
        let Some(Body::Networks(nets)) = &self.unit.body else {
            panic!("no body")
        };
        nets.iter().flat_map(|n| n.ops.ops.iter()).collect()
    }

    /// The writes to the root variable `arr`.
    fn writes(&self) -> Access {
        let mut elems = BTreeSet::new();
        let mut widened = false;
        for op in self.ops() {
            let OpKind::Assign { target, .. } = &op.kind else {
                continue;
            };
            if !matches!(&target.root, Root::Local { name } if name == "arr") {
                continue;
            }
            match target.path.first() {
                Some(Sel::Elem(v)) => {
                    assert!(
                        !op.widening.contains(&Widening::VariableIndex),
                        "narrowed write still carries W(variable-index)"
                    );
                    elems.insert(v[0]);
                }
                Some(Sel::AnyElem) => {
                    assert!(op.widening.contains(&Widening::VariableIndex));
                    widened = true;
                }
                other => panic!("unexpected path {other:?}"),
            }
        }
        if widened {
            assert!(elems.is_empty(), "mixed narrowed and widened writes");
            Access::Widened
        } else {
            Access::Elems(elems)
        }
    }

    fn range_notes(&self) -> Vec<String> {
        self.unit
            .diagnostics
            .iter()
            .filter(|d| d.code == "lower.index-range")
            .inspect(|d| assert_eq!(d.severity, Severity::Info))
            .map(|d| d.message.clone())
            .collect()
    }
}

const DECLS: &str = "VAR\n arr : Array[0..3] of Int;\n s : Int;\n c : Bool;\n x : Int;\nEND_VAR\n\
VAR_TEMP\n i : Int;\n j : Int;\n u : USInt;\n q : SInt;\nEND_VAR\n\
VAR CONSTANT\n LAST : Int := 3;\nEND_VAR";

fn lower(body: &str) -> Lowered {
    Lowered::new(DECLS, body)
}

/// Sound if widened, or if the narrowed set covers every index the access can take.
fn sound(body: &str, truth: impl IntoIterator<Item = i64>) {
    let l = lower(body);
    let truth: BTreeSet<i64> = truth.into_iter().collect();
    if let Access::Elems(got) = l.writes() {
        assert!(
            truth.is_subset(&got),
            "UNSOUND narrowing: got {got:?}, the access can take {truth:?}\n{body}\n{:?}",
            l.range_notes()
        );
    }
}

const ALL: std::ops::RangeInclusive<i64> = 0..=3;

#[test]
fn a_guard_fact_does_not_leak_past_end_if() {
    sound(
        "IF #j >= 1 AND #j <= 2 THEN\n  #x := 1;\nEND_IF;\n#arr[#j] := 0;",
        ALL,
    );
}

#[test]
fn the_for_variable_after_the_loop() {
    sound(
        "FOR #i := 0 TO 2 DO\n  #x := #i;\nEND_FOR;\n#arr[#i] := 0;",
        ALL,
    );
}

#[test]
fn a_while_loop_that_steps_the_index() {
    sound(
        "#j := 0;\nWHILE #j < 4 DO\n  #arr[#j] := 0;\n  #j := #j + 1;\nEND_WHILE;",
        ALL,
    );
}

#[test]
fn a_repeat_loop_that_steps_the_index() {
    sound(
        "#j := 0;\nREPEAT\n  #arr[#j] := 0;\n  #j := #j + 1;\nUNTIL #j > 3\nEND_REPEAT;",
        ALL,
    );
}

#[test]
fn a_for_loop_that_steps_another_index() {
    sound(
        "#j := 0;\nFOR #i := 0 TO 3 DO\n  #arr[#j] := 0;\n  #j := #j + 1;\nEND_FOR;",
        ALL,
    );
}

#[test]
fn a_guard_on_another_variable_does_not_bound_the_index() {
    sound(
        "IF #j >= 1 AND #i <= 2 THEN\n  #arr[#j] := 0;\nEND_IF;",
        1..=3,
    );
}

#[test]
fn an_unknown_write_inside_the_guard() {
    sound(
        "IF #j >= 1 AND #j <= 2 THEN\n  #j := #j + #x;\n  #arr[#j] := 0;\nEND_IF;",
        ALL,
    );
}

#[test]
fn a_value_from_a_static_variable() {
    sound("#j := #s;\n#arr[#j] := 0;", ALL);
}

#[test]
fn case_else_takes_every_other_value() {
    sound(
        "CASE #j OF\n  1: #x := 0;\nELSE\n  #arr[#j] := 0;\nEND_CASE;",
        [0, 2, 3],
    );
}

#[test]
fn a_case_fact_does_not_leak_past_end_case() {
    sound(
        "CASE #j OF\n  1..2: #x := 0;\nEND_CASE;\n#arr[#j] := 0;",
        ALL,
    );
}

#[test]
fn nested_for_loops() {
    sound(
        "FOR #i := 0 TO 1 DO\n  FOR #j := #i TO #i + 2 DO\n    #arr[#j] := 0;\n  END_FOR;\nEND_FOR;",
        ALL,
    );
}

#[test]
fn elsif_after_a_failed_condition() {
    sound(
        "IF #j < 1 THEN\n  #x := 0;\nELSIF #j <= 2 THEN\n  #arr[#j] := 0;\nEND_IF;",
        1..=2,
    );
}

#[test]
fn a_return_guard_before_the_access() {
    sound("IF #j < 0 THEN\n  RETURN;\nEND_IF;\n#arr[#j] := 0;", ALL);
}

#[test]
fn a_while_condition_then_a_step_before_the_access() {
    sound(
        "WHILE #j >= 1 AND #j <= 2 DO\n  #j := #j + 1;\n  #arr[#j] := 0;\nEND_WHILE;",
        2..=3,
    );
}

#[test]
fn a_loop_that_exits_early_keeps_the_later_access_widened() {
    sound(
        "FOR #i := 0 TO 3 DO\n  IF #c THEN\n    EXIT;\n  END_IF;\nEND_FOR;\n#arr[#i] := 0;",
        ALL,
    );
}

#[test]
fn a_guard_inside_a_loop_that_changes_the_index_later() {
    sound(
        "#j := 1;\nWHILE #c DO\n  IF #j <= 2 THEN\n    #arr[#j] := 0;\n  END_IF;\n  #j := #j - 1;\nEND_WHILE;",
        0..=2,
    );
}
