//! Range facts for variable array indices (`DESIGN_NOTES.md` L-19, ADR-0054).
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
use proptest::prelude::*;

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

fn elems(v: impl IntoIterator<Item = i64>) -> Access {
    Access::Elems(v.into_iter().collect())
}

const DECLS: &str = "VAR\n arr : Array[0..3] of Int;\n s : Int;\n c : Bool;\n x : Int;\nEND_VAR\n\
VAR_TEMP\n i : Int;\n j : Int;\n u : USInt;\n q : SInt;\nEND_VAR\n\
VAR CONSTANT\n LAST : Int := 3;\nEND_VAR";

fn lower(body: &str) -> Lowered {
    Lowered::new(DECLS, body)
}

// ---------------------------------------------------------------------- positive

#[test]
fn for_loop_bounds_narrow_and_explain() {
    let l = lower("FOR #i := 0 TO 3 DO\n  #arr[#i] := 0;\nEND_FOR;");
    assert_eq!(l.writes(), elems(0..=3));
    let notes = l.range_notes();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].contains("`#i` in 0..3 (FOR loop bounds of i, line 18)"),
        "{notes:?}"
    );
}

#[test]
fn declared_constant_bounds_and_negative_step() {
    let l = lower("FOR #i := LAST TO 1 BY -1 DO\n  #arr[#i] := 0;\nEND_FOR;");
    assert_eq!(l.writes(), elems(1..=3));
}

#[test]
fn guard_conditions_narrow() {
    let l = lower("IF #i >= 1 AND #i <= 2 THEN\n  #arr[#i] := 0;\nEND_IF;");
    assert_eq!(l.writes(), elems(1..=2));
    let notes = l.range_notes();
    assert!(notes[0].contains("condition `i >= 1`"), "{notes:?}");
    assert!(notes[0].contains("condition `i <= 2`"), "{notes:?}");
}

#[test]
fn mirrored_and_strict_conditions() {
    let l = lower("IF 0 < #i AND 3 > #i THEN\n  #arr[#i] := 0;\nEND_IF;");
    assert_eq!(l.writes(), elems(1..=2));
}

#[test]
fn case_labels_narrow() {
    let l = lower("CASE #i OF\n  0..1: #arr[#i] := 0;\n  3: #arr[#i] := 1;\nEND_CASE;");
    assert_eq!(l.writes(), elems([0, 1, 3]));
}

#[test]
fn assignments_and_arithmetic_narrow() {
    let l = lower("#j := 1;\n#i := #j * 2 + 1;\n#arr[#i - 1] := 0;");
    assert_eq!(l.writes(), elems([2]));
    let notes = l.range_notes();
    assert!(notes[0].contains("assignment to j"), "{notes:?}");
    assert!(notes[0].contains("assignment to i"), "{notes:?}");
}

#[test]
fn while_condition_with_unsigned_type() {
    let l = lower("#u := 0;\nWHILE #u < 4 DO\n  #arr[#u] := 0;\n  #u := #u + 1;\nEND_WHILE;");
    assert_eq!(l.writes(), elems(0..=3));
}

#[test]
fn reads_become_guarded_choices() {
    let l = lower("FOR #i := 0 TO 3 DO\n  #x := #x + #arr[#i];\nEND_FOR;");
    let op = l
        .ops()
        .into_iter()
        .find(|o| matches!(&o.kind, OpKind::Assign { target, .. } if matches!(&target.root, Root::Local { name } if name == "x")))
        .unwrap();
    assert!(op.widening.is_empty(), "{:?}", op.widening);
    assert_eq!(l.range_notes().len(), 1);
}

#[test]
fn facts_survive_statements_that_do_not_write_them() {
    let l = lower("#i := 2;\n#x := 5;\nIF #c THEN #j := 1; END_IF;\n#arr[#i] := 0;");
    assert_eq!(l.writes(), elems([2]));
}

// ---------------------------------------------------------------------- negative

#[test]
fn loop_variable_written_in_body_widens() {
    let l = lower("FOR #i := 0 TO 3 DO\n  #arr[#i] := 0;\n  #i := #i + 0;\nEND_FOR;");
    assert_eq!(l.writes(), Access::Widened);
    assert!(l.range_notes().is_empty());
}

#[test]
fn range_outside_declared_bounds_widens() {
    let l = lower("FOR #i := 0 TO 4 DO\n  #arr[#i] := 0;\nEND_FOR;");
    assert_eq!(l.writes(), Access::Widened);
    let l = lower("IF #i <= 3 THEN\n  #arr[#i] := 0;\nEND_IF;");
    assert_eq!(l.writes(), Access::Widened);
}

#[test]
fn jumps_disable_the_analysis() {
    let l = lower("FOR #i := 0 TO 3 DO\n  #arr[#i] := 0;\nEND_FOR;\nGOTO M1;\nM1: #x := 1;");
    assert_eq!(l.writes(), Access::Widened);
}

#[test]
fn static_index_variables_are_not_tracked() {
    // `s` is static: an HMI or another task may change it, and it is not a temporary.
    let l = lower("FOR #s := 0 TO 3 DO\n  #arr[#s] := 0;\nEND_FOR;");
    assert_eq!(l.writes(), Access::Widened);
}

#[test]
fn variable_step_widens() {
    let l = lower("FOR #i := 0 TO 3 BY #j DO\n  #arr[#i] := 0;\nEND_FOR;");
    assert_eq!(l.writes(), Access::Widened);
}

#[test]
fn possible_overflow_widens() {
    // q is SINT: after 127 the increment wraps around, so q may take any value.
    let d = "VAR\n arr : Array[120..127] of Int;\nEND_VAR\nVAR_TEMP\n q : SInt;\nEND_VAR";
    let l = Lowered::new(d, "FOR #q := 125 TO 127 DO\n  #arr[#q] := 0;\nEND_FOR;");
    assert_eq!(l.writes(), Access::Widened);
    let l = Lowered::new(d, "FOR #q := 124 TO 126 DO\n  #arr[#q] := 0;\nEND_FOR;");
    assert_eq!(l.writes(), elems(124..=126));
    // Arithmetic beyond the type range of an operand widens too.
    let l = lower("#q := 100;\n#arr[#q + #q - 197] := 0;");
    assert_eq!(l.writes(), Access::Widened);
}

#[test]
fn too_many_elements_widen() {
    let d = "VAR\n arr : Array[0..20] of Int;\nEND_VAR\nVAR_TEMP\n i : Int;\nEND_VAR";
    let l = Lowered::new(d, "FOR #i := 0 TO 16 DO\n  #arr[#i] := 0;\nEND_FOR;");
    assert_eq!(l.writes(), Access::Widened);
    let l = Lowered::new(d, "FOR #i := 0 TO 15 DO\n  #arr[#i] := 0;\nEND_FOR;");
    assert_eq!(l.writes(), elems(0..=15));
}

#[test]
fn calls_kill_the_facts_of_their_arguments() {
    let l = lower("#i := 1;\n\"FC_Any\"(x := #i);\n#arr[#i] := 0;");
    assert_eq!(l.writes(), Access::Widened);
    // A pure function does not write its arguments.
    let l = lower("#i := 1;\n#x := ABS(#i);\n#arr[#i] := 0;");
    assert_eq!(l.writes(), elems([1]));
}

#[test]
fn conditional_writes_kill_the_fact_after_the_statement() {
    let l = lower("#i := 1;\nIF #c THEN #i := 9; END_IF;\n#arr[#i] := 0;");
    assert_eq!(l.writes(), Access::Widened);
}

#[test]
fn loops_that_write_the_index_widen() {
    let l = lower("#i := 1;\nWHILE #c DO\n  #arr[#i] := 0;\n  #i := #i + 1;\nEND_WHILE;");
    assert_eq!(l.writes(), Access::Widened);
}

#[test]
fn repeat_condition_reached_by_continue_uses_only_invariant_facts() {
    let l = lower(
        "REPEAT\n  IF #c THEN CONTINUE; END_IF;\n  #i := 1;\n  #arr[#i] := 0;\nUNTIL #c END_REPEAT;",
    );
    // Inside the body after `#i := 1` the fact holds.
    assert_eq!(l.writes(), elems([1]));
    let l =
        lower("REPEAT\n  IF #c THEN CONTINUE; END_IF;\n  #i := 1;\nUNTIL #arr[#i] > 0 END_REPEAT;");
    let notes = l.range_notes();
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn unknown_array_bounds_widen() {
    let d = "VAR_IN_OUT\n arr : Array[*] of Int;\nEND_VAR\nVAR_TEMP\n i : Int;\nEND_VAR";
    let l = Lowered::new(d, "FOR #i := 0 TO 3 DO\n  #arr[#i] := 0;\nEND_FOR;");
    assert_eq!(l.writes(), Access::Widened);
}

#[test]
fn compound_assignment_and_unknown_values_widen() {
    let l = lower("#i := 1;\n#i += 1;\n#arr[#i] := 0;");
    assert_eq!(l.writes(), Access::Widened);
    let l = lower("#i := #x;\n#arr[#i] := 0;");
    assert_eq!(l.writes(), Access::Widened);
}

#[test]
fn conditions_with_calls_do_not_refine() {
    let l =
        lower("IF #i >= 0 AND #i <= 3 AND \"FC_Bool\"(io := #i) THEN\n  #arr[#i] := 0;\nEND_IF;");
    assert_eq!(l.writes(), Access::Widened);
}

#[test]
fn or_conditions_do_not_refine() {
    let l = lower("IF #i >= 0 OR #i <= 3 THEN\n  #arr[#i] := 0;\nEND_IF;");
    assert_eq!(l.writes(), Access::Widened);
}

// ---------------------------------------------------------------------- properties

/// Values a `FOR v := lo TO hi BY step` loop gives `v` in its body (no wrap-around: the
/// caller keeps the bounds small).
fn for_values(lo: i64, hi: i64, step: i64) -> Vec<i64> {
    let mut out = Vec::new();
    let mut v = lo;
    for _ in 0..200 {
        if (step > 0 && v > hi) || (step < 0 && v < hi) {
            break;
        }
        out.push(v);
        v += step;
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    /// A narrowed FOR loop access covers every index the loop really uses, and only
    /// indices inside the declared bounds; disturbing the loop widens.
    #[test]
    fn for_narrowing_is_sound(
        lo in -6_i64..12,
        hi in -6_i64..12,
        step in prop::sample::select(vec![1_i64, 2, -1, -2]),
        alo in -4_i64..4,
        alen in 1_i64..12,
        disturb in 0_u8..4,
    ) {
        let ahi = alo + alen - 1;
        let d = format!(
            "VAR\n arr : Array[{alo}..{ahi}] of Int;\n c : Bool;\nEND_VAR\nVAR_TEMP\n i : Int;\nEND_VAR"
        );
        let extra = match disturb {
            0 => "",
            1 => "  #i := #i;\n",
            2 => "  \"FC_Any\"(x := #i);\n",
            _ => "  IF #c THEN #i := 0; END_IF;\n",
        };
        let body = format!("FOR #i := {lo} TO {hi} BY {step} DO\n  #arr[#i] := 1;\n{extra}END_FOR;");
        let l = Lowered::new(&d, &body);
        let used = for_values(lo, hi, step);
        match l.writes() {
            Access::Elems(set) => {
                prop_assert_eq!(disturb, 0, "a disturbed loop was narrowed");
                for v in &used {
                    prop_assert!(set.contains(v), "{} used but not in {:?}", v, set);
                }
                for v in &set {
                    prop_assert!((alo..=ahi).contains(v), "{} outside the declared bounds", v);
                }
                prop_assert!(i64::try_from(set.len()).unwrap() <= 16);
            }
            Access::Widened => {
                // Widening is always sound; it is also expected exactly when the bound
                // interval of the loop is empty, leaves the declared bounds, or the loop is
                // disturbed.
                let (a, b) = if step > 0 { (lo, hi) } else { (hi, lo) };
                let provable = disturb == 0 && a <= b && alo <= a && b <= ahi;
                prop_assert!(!provable, "a provable loop was not narrowed: {}..{}", a, b);
            }
        }
    }

    /// A narrowed guarded access covers every value that satisfies the guard.
    #[test]
    fn guard_narrowing_is_sound(
        op1 in prop::sample::select(vec!["<", "<=", ">", ">=", "="]),
        c1 in -6_i64..10,
        op2 in prop::sample::select(vec!["<", "<=", ">", ">=", "="]),
        c2 in -6_i64..10,
        mirrored in any::<bool>(),
    ) {
        let d = "VAR\n arr : Array[-4..7] of Int;\nEND_VAR\nVAR_TEMP\n i : Int;\nEND_VAR";
        let first = if mirrored {
            let m = match op1 { "<" => ">", "<=" => ">=", ">" => "<", ">=" => "<=", x => x };
            format!("{c1} {m} #i")
        } else {
            format!("#i {op1} {c1}")
        };
        let body = format!("IF {first} AND #i {op2} {c2} THEN\n  #arr[#i] := 1;\nEND_IF;");
        let l = Lowered::new(d, &body);
        let holds = |op: &str, v: i64, c: i64| match op {
            "<" => v < c,
            "<=" => v <= c,
            ">" => v > c,
            ">=" => v >= c,
            _ => v == c,
        };
        if let Access::Elems(set) = l.writes() {
            for v in -32_768_i64..=32_767 {
                if holds(op1, v, c1) && holds(op2, v, c2) {
                    prop_assert!(set.contains(&v), "{} satisfies the guard but is not in {:?}", v, set);
                }
            }
            for v in &set {
                prop_assert!((-4..=7).contains(v));
            }
        }
    }
}
