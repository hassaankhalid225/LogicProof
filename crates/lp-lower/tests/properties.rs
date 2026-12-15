//! Property tests of the ST/SCL lowering (`IR_SPEC.md` IR-22, IR-32; `DESIGN_NOTES.md` L-16):
//! - layout, comments, keyword case, literal spelling, the case of references and the unit
//!   name do not change `unit.sem`;
//! - swapping two independent statements changes `unit.sem` (statement order is semantic in a
//!   text body) but not the multiset of op hashes;
//! - changing an operator changes `unit.sem`;
//! - lowering is deterministic and never panics on arbitrary input.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::fmt::Write as _;

use lp_ir::{ArtefactFormat, Body, Sha256Digest, Unit};
use lp_lower::{StOptions, TextOrigin};
use lp_st::Dialect;
use proptest::prelude::*;

const VARS: [&str; 6] = ["speed", "Level", "count", "limit", "t1", "mode"];

/// One statement as tokens. `Kw` tokens are keywords (case may vary), `Int` integer literals
/// (spelling may vary), `Var` variable references (case may vary).
#[derive(Debug, Clone)]
enum Tok {
    Kw(&'static str),
    Sym(&'static str),
    Var(usize),
    Int(u16),
}

#[derive(Debug, Clone)]
enum Stmt {
    Assign {
        target: usize,
        lhs: usize,
        op: &'static str,
        rhs: u16,
    },
    If {
        cond: usize,
        target: usize,
        value: u16,
    },
    While {
        var: usize,
    },
}

impl Stmt {
    fn tokens(&self) -> Vec<Tok> {
        match self {
            Stmt::Assign {
                target,
                lhs,
                op,
                rhs,
            } => vec![
                Tok::Var(*target),
                Tok::Sym(":="),
                Tok::Var(*lhs),
                Tok::Sym(op),
                Tok::Int(*rhs),
                Tok::Sym(";"),
            ],
            Stmt::If {
                cond,
                target,
                value,
            } => vec![
                Tok::Kw("IF"),
                Tok::Var(*cond),
                Tok::Sym(">"),
                Tok::Int(0),
                Tok::Kw("THEN"),
                Tok::Var(*target),
                Tok::Sym(":="),
                Tok::Int(*value),
                Tok::Sym(";"),
                Tok::Kw("END_IF"),
                Tok::Sym(";"),
            ],
            Stmt::While { var } => vec![
                Tok::Kw("WHILE"),
                Tok::Var(*var),
                Tok::Sym(">"),
                Tok::Int(0),
                Tok::Kw("DO"),
                Tok::Var(*var),
                Tok::Sym(":="),
                Tok::Var(*var),
                Tok::Sym("-"),
                Tok::Int(1),
                Tok::Sym(";"),
                Tok::Kw("END_WHILE"),
                Tok::Sym(";"),
            ],
        }
    }
}

fn stmt() -> impl Strategy<Value = Stmt> {
    prop_oneof![
        (
            0..VARS.len(),
            0..VARS.len(),
            prop::sample::select(vec!["+", "-", "*", "AND", "OR"]),
            any::<u16>()
        )
            .prop_map(|(target, lhs, op, rhs)| Stmt::Assign {
                target,
                lhs,
                op,
                rhs
            }),
        (0..VARS.len(), 0..VARS.len(), any::<u16>()).prop_map(|(cond, target, value)| Stmt::If {
            cond,
            target,
            value
        }),
        (0..VARS.len()).prop_map(|var| Stmt::While { var }),
    ]
}

/// How a program is written down.
#[derive(Debug, Clone)]
struct Style {
    /// Separator choice per token (cycled).
    seps: Vec<u8>,
    /// Keyword case per token (cycled): 0 upper, 1 lower, 2 mixed.
    kw_case: Vec<u8>,
    /// Integer spelling per token (cycled): 0 decimal, 1 hex, 2 with `_`, 3 `INT#`.
    int_style: Vec<u8>,
    /// Upper-case the first letter of references.
    var_case: Vec<bool>,
    unit_name: String,
}

fn style() -> impl Strategy<Value = Style> {
    (
        prop::collection::vec(0u8..6, 1..8),
        prop::collection::vec(0u8..3, 1..5),
        prop::collection::vec(0u8..4, 1..5),
        prop::collection::vec(any::<bool>(), 1..5),
        "[A-Z][A-Za-z0-9_]{0,10}",
    )
        .prop_map(|(seps, kw_case, int_style, var_case, unit_name)| Style {
            seps,
            kw_case,
            int_style,
            var_case,
            unit_name,
        })
}

fn plain() -> Style {
    Style {
        seps: vec![0],
        kw_case: vec![0],
        int_style: vec![0],
        var_case: vec![false],
        unit_name: "FB_Prop".to_owned(),
    }
}

fn pick<T: Copy>(v: &[T], i: usize) -> T {
    v[i % v.len()]
}

fn render(stmts: &[Stmt], s: &Style) -> String {
    let mut out = format!("FUNCTION_BLOCK \"{}\"\nVAR\n", s.unit_name);
    for v in VARS {
        let _ = writeln!(out, "  {v} : Int;");
    }
    out.push_str("END_VAR\nBEGIN\n");
    let mut i = 0usize;
    for st in stmts {
        for t in st.tokens() {
            i += 1;
            let text = match t {
                Tok::Kw(k) => match pick(&s.kw_case, i) {
                    0 => k.to_owned(),
                    1 => k.to_ascii_lowercase(),
                    _ => k
                        .chars()
                        .enumerate()
                        .map(|(j, c)| {
                            if j % 2 == 0 {
                                c
                            } else {
                                c.to_ascii_lowercase()
                            }
                        })
                        .collect(),
                },
                Tok::Sym(x) => x.to_owned(),
                Tok::Var(v) => {
                    let name = VARS[v];
                    if pick(&s.var_case, i) {
                        format!("#{}", name.to_ascii_uppercase())
                    } else {
                        format!("#{name}")
                    }
                }
                Tok::Int(n) => match pick(&s.int_style, i) {
                    1 => format!("16#{n:X}"),
                    2 if n >= 10 => {
                        let d = n.to_string();
                        format!("{}_{}", &d[..1], &d[1..])
                    }
                    _ => n.to_string(),
                },
            };
            out.push_str(&text);
            out.push_str(match pick(&s.seps, i) {
                0 => " ",
                1 => "\n",
                2 => "\t",
                3 => " (* note *) ",
                4 => " // note\n",
                _ => "   ",
            });
        }
        out.push('\n');
    }
    out.push_str("END_FUNCTION_BLOCK\n");
    out
}

fn lower(text: &str) -> Unit {
    let origin = TextOrigin::file("prop.scl", text.as_bytes(), ArtefactFormat::SclSource);
    let f = lp_lower::lower_st_source(
        text.as_bytes(),
        &origin,
        &StOptions::new(Dialect::SiemensScl),
    );
    assert!(
        !f.has_blocking(),
        "generated program must lower cleanly:\n{text}\n{f:?}"
    );
    assert_eq!(f.units.len(), 1);
    f.units.into_iter().next().unwrap()
}

fn sem(u: &Unit) -> Sha256Digest {
    u.sem_hash().unwrap()
}

fn op_hash_multiset(u: &Unit) -> Vec<Sha256Digest> {
    let Some(Body::Networks(nets)) = &u.body else {
        return Vec::new();
    };
    let mut v: Vec<Sha256Digest> = nets
        .iter()
        .flat_map(|n| n.ops.op_hashes().unwrap())
        .collect();
    v.sort();
    v
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 128, ..ProptestConfig::default() })]

    #[test]
    fn presentation_changes_keep_unit_sem(stmts in prop::collection::vec(stmt(), 1..8), s in style()) {
        let a = lower(&render(&stmts, &plain()));
        let b = lower(&render(&stmts, &s));
        prop_assert_eq!(sem(&a), sem(&b));
    }

    #[test]
    fn lowering_is_deterministic(stmts in prop::collection::vec(stmt(), 0..8), s in style()) {
        let text = render(&stmts, &s);
        let a = lower(&text);
        let b = lower(&text);
        prop_assert_eq!(&a, &b);
        prop_assert_eq!(sem(&a), sem(&b));
    }

    #[test]
    fn swapping_independent_statements_changes_order_only(
        prefix in prop::collection::vec(stmt(), 0..4),
        x in 0u16..1000,
        y in 1000u16..2000,
    ) {
        // `#speed := #Level + x;` and `#count := #limit + y;` share no variable.
        let s1 = Stmt::Assign { target: 0, lhs: 1, op: "+", rhs: x };
        let s2 = Stmt::Assign { target: 2, lhs: 3, op: "+", rhs: y };
        let mut p = prefix.clone();
        p.extend([s1.clone(), s2.clone()]);
        let mut q = prefix;
        q.extend([s2, s1]);
        let a = lower(&render(&p, &plain()));
        let b = lower(&render(&q, &plain()));
        prop_assert_ne!(sem(&a), sem(&b));
        prop_assert_eq!(op_hash_multiset(&a), op_hash_multiset(&b));
    }

    #[test]
    fn changing_an_operator_changes_unit_sem(
        stmts in prop::collection::vec(stmt(), 0..6),
        target in 0..VARS.len(),
        lhs in 0..VARS.len(),
        rhs in any::<u16>(),
        ops in prop::sample::subsequence(vec!["+", "-", "*", "AND", "OR"], 2),
    ) {
        let mut a = stmts.clone();
        a.push(Stmt::Assign { target, lhs, op: ops[0], rhs });
        let mut b = stmts;
        b.push(Stmt::Assign { target, lhs, op: ops[1], rhs });
        prop_assert_ne!(sem(&lower(&render(&a, &plain()))), sem(&lower(&render(&b, &plain()))));
    }

    #[test]
    fn arbitrary_text_never_panics(text in "\\PC{0,200}", scl in any::<bool>()) {
        let dialect = if scl { Dialect::SiemensScl } else { Dialect::Iec61131 };
        let origin = TextOrigin::file("any.scl", text.as_bytes(), ArtefactFormat::SclSource);
        let a = lp_lower::lower_st_source(text.as_bytes(), &origin, &StOptions::new(dialect));
        let b = lp_lower::lower_st_source(text.as_bytes(), &origin, &StOptions::new(dialect));
        prop_assert_eq!(&a, &b);
        for u in &a.units {
            prop_assert!(u.sem_hash().is_ok());
        }
    }
}

#[test]
fn renaming_a_local_changes_unit_sem() {
    let text = render(
        &[Stmt::Assign {
            target: 0,
            lhs: 1,
            op: "+",
            rhs: 1,
        }],
        &plain(),
    );
    let renamed = text.replace("speed", "velocity");
    assert_ne!(sem(&lower(&text)), sem(&lower(&renamed)));
}

#[test]
fn changing_a_literal_value_changes_unit_sem() {
    let a = "FUNCTION_BLOCK \"F\"\nVAR x : Int; END_VAR\nBEGIN\n#x := 10;\nEND_FUNCTION_BLOCK\n";
    let b = a.replace("10;", "11;");
    let c = a.replace("10;", "16#A;");
    assert_ne!(sem(&lower(a)), sem(&lower(&b)));
    assert_eq!(sem(&lower(a)), sem(&lower(&c)));
}

#[test]
fn invalid_utf8_is_one_unparsed_region() {
    // Regression input found by the st_lower fuzz target (diagnostic past an empty tree).
    let mut bytes = b"#x := 1;\nFUNCTION_BLOCK \"F\"\nBEGIN\nEND_FUNCTIO".to_vec();
    bytes.extend([0xa8, 0xa0]);
    bytes.extend(b"BLOCK\n");
    let origin = TextOrigin::file("bad.scl", &bytes, ArtefactFormat::SclSource);
    let f = lp_lower::lower_st_source(&bytes, &origin, &StOptions::new(Dialect::SiemensScl));
    assert!(f.has_blocking());
    assert!(f.units.is_empty());
    assert_eq!(f.unparsed.len(), 1);
}
