//! Seeded mutation generator (`EVALUATION_PLAN` §5, operators MO-01..MO-21).
//!
//! Generic operators work on the structure of a labelled element (expression, coils, timer,
//! call) and take their expected verdicts from the element's hand-written labels by the rules
//! of `EVALUATION_PLAN` §5.2. Operators that need project knowledge (rewire, call target, scan
//! order, task, new writers, rename, start values, dead code) are hand-written per project
//! (`Special`). Noise operators (MO-15, MO-16) change every file's comments or layout.

use std::collections::BTreeMap;

use crate::model::{
    Cmp, Coil, Expr, Layout, NetBody, Opd, SBody, Scope, SdNet, Timer, Unit, render,
};
use crate::project::{
    Apply, BodyMut, Class, ETag, Expect, Label, Placement, Project, SpecialExpect, V,
};
use crate::rng::{Rng, fnv};

/// Fixed generator seed (recorded in RESULTS.md).
pub(crate) const SEED: u64 = 0x4c50_2d4d_3521; // "LP-M5!"

/// At most this many variants per (element, operator).
const PER_SITE: usize = 3;

/// One generated mutation: a (v1, v2) pair plus its expectations.
#[derive(Clone, Debug)]
pub(crate) struct Mutation {
    pub id: String,
    pub project: &'static str,
    pub op: &'static str,
    pub variant: String,
    pub placement: Placement,
    pub element: String,
    pub desc: String,
    pub expected: Vec<Expect>,
    pub zero_changes: bool,
    pub qualifier: Option<&'static str>,
    pub hop: Option<&'static str>,
    pub files: BTreeMap<String, String>,
    pub holdout: bool,
}

/// How the expected verdicts follow from labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rule {
    /// R1/R7/R8/R9: behaviour-changing seed.
    Behaviour,
    /// R5: consistent rename.
    Rename,
    /// R6: equivalence-keeping refactor.
    Refactor,
    /// R4: comment/layout.
    Noise,
}

fn rank(l: Label) -> u8 {
    match l {
        Label::In => 3,
        Label::WidenIn => 2,
        Label::WidenOut => 1,
        Label::Out => 0,
    }
}

fn combined(p: &Project, els: &[String], sf: &str) -> Label {
    els.iter()
        .map(|e| p.element(e).label(sf))
        .max_by_key(|l| rank(*l))
        .unwrap_or(Label::Out)
}

fn expect_for(p: &Project, els: &[String], rule: Rule, why: &str) -> Vec<Expect> {
    p.sfs
        .iter()
        .map(|sf| {
            let lab = combined(p, els, &sf.id);
            let (verdict, acceptable, class) = match (rule, lab) {
                (Rule::Noise, _) => (V::NotAffected, vec![V::NotAffected], Class::NeutralNoise),
                (Rule::Behaviour, Label::In) => (
                    V::Affected,
                    vec![V::Affected, V::Unknown],
                    Class::SafetyRelevant,
                ),
                (Rule::Behaviour, Label::WidenIn) => (
                    V::Unknown,
                    vec![V::Unknown, V::Affected],
                    Class::WideningInduced,
                ),
                (Rule::Rename, Label::In) => (
                    V::NotAffected,
                    vec![V::NotAffected, V::Affected, V::Unknown],
                    Class::EquivalentOnPath,
                ),
                (Rule::Refactor, Label::In) => (
                    V::Affected,
                    vec![V::Affected, V::Unknown, V::NotAffected],
                    Class::EquivalentOnPath,
                ),
                (Rule::Refactor | Rule::Rename, Label::WidenIn) => (
                    V::NotAffected,
                    vec![V::NotAffected, V::Unknown, V::Affected],
                    Class::WideningInduced,
                ),
                (_, Label::WidenOut) => (
                    V::NotAffected,
                    vec![V::NotAffected, V::Unknown],
                    Class::WideningInduced,
                ),
                (_, Label::Out) => (V::NotAffected, vec![V::NotAffected], Class::NeutralOffPath),
            };
            let rule_txt = match (rule, lab) {
                (Rule::Noise, _) => "R4 comment/layout only",
                (Rule::Behaviour, Label::In) => "R1/R7/R8 seed on an `in` path",
                (Rule::Behaviour, Label::WidenIn) => {
                    "R3 true path only through a widened construct"
                }
                (Rule::Rename, Label::In) => "R5 rename on a path",
                (Rule::Refactor, Label::In) => "R6 equivalence-keeping refactor on a path",
                (_, Label::WidenOut) => "R3 no true path; widened construct may include it",
                (_, Label::WidenIn) => "R5/R6 on a widened path",
                (_, Label::Out) => "R2 seed on no path of this SF",
            };
            Expect {
                sf: sf.id.clone(),
                verdict,
                acceptable,
                class,
                rationale: format!("{rule_txt}: {why}"),
            }
        })
        .collect()
}

fn placement(p: &Project, els: &[String], rule: Rule) -> Placement {
    if rule == Rule::Noise {
        return Placement::None;
    }
    let labs: Vec<Label> = p.sfs.iter().map(|sf| combined(p, els, &sf.id)).collect();
    if labs.contains(&Label::In) {
        Placement::OnPath
    } else if labs
        .iter()
        .any(|l| matches!(l, Label::WidenIn | Label::WidenOut))
    {
        Placement::Widened
    } else if els.iter().any(|e| p.element(e).tags.contains(&ETag::Decoy)) {
        Placement::Decoy
    } else {
        Placement::OffPath
    }
}

// ------------------------------------------------------------------ expression helpers

struct LeafInfo {
    opd: Opd,
    /// Parent is an `And` with this many children (0 if the parent is not an `And`).
    and_len: usize,
}

fn leaves(e: &Expr, parent_and: usize, out: &mut Vec<LeafInfo>) {
    match e {
        Expr::Leaf(o, _) => out.push(LeafInfo {
            opd: o.clone(),
            and_len: parent_and,
        }),
        Expr::And(v) => v.iter().for_each(|c| leaves(c, v.len(), out)),
        Expr::Or(v) => v.iter().for_each(|c| leaves(c, 0, out)),
        Expr::Cmp(..) => {}
        Expr::Not(x) => leaves(x, 0, out),
    }
}

fn cmps(e: &Expr, out: &mut Vec<(Cmp, Opd, Opd)>) {
    match e {
        Expr::Cmp(k, a, b) => out.push((*k, a.clone(), b.clone())),
        Expr::And(v) | Expr::Or(v) => v.iter().for_each(|c| cmps(c, out)),
        Expr::Not(x) => cmps(x, out),
        Expr::Leaf(..) => {}
    }
}

/// Rebuild `e`, applying `f` to the `k`-th leaf (pre-order).
fn map_leaf(
    e: &Expr,
    k: usize,
    n: &mut usize,
    f: &dyn Fn(&Opd, bool) -> Option<Expr>,
) -> Option<Expr> {
    match e {
        Expr::Leaf(o, neg) => {
            let i = *n;
            *n += 1;
            if i == k { f(o, *neg) } else { Some(e.clone()) }
        }
        Expr::And(v) | Expr::Or(v) => {
            let kids: Vec<Expr> = v.iter().filter_map(|c| map_leaf(c, k, n, f)).collect();
            Some(if matches!(e, Expr::And(_)) {
                Expr::And(kids)
            } else {
                Expr::Or(kids)
            })
        }
        Expr::Not(x) => map_leaf(x, k, n, f).map(|y| Expr::Not(Box::new(y))),
        Expr::Cmp(..) => Some(e.clone()),
    }
}

fn with_leaf(e: &Expr, k: usize, f: &dyn Fn(&Opd, bool) -> Option<Expr>) -> Expr {
    let mut n = 0;
    map_leaf(e, k, &mut n, f).expect("root kept")
}

fn map_cmp(e: &Expr, k: usize, n: &mut usize, f: &dyn Fn(Cmp, &Opd, &Opd) -> Expr) -> Expr {
    match e {
        Expr::Cmp(c, a, b) => {
            let i = *n;
            *n += 1;
            if i == k { f(*c, a, b) } else { e.clone() }
        }
        Expr::And(v) => Expr::And(v.iter().map(|c| map_cmp(c, k, n, f)).collect()),
        Expr::Or(v) => Expr::Or(v.iter().map(|c| map_cmp(c, k, n, f)).collect()),
        Expr::Not(x) => Expr::Not(Box::new(map_cmp(x, k, n, f))),
        Expr::Leaf(..) => e.clone(),
    }
}

/// Collapse an `And`/`Or` with one child (after a leaf removal), except at FBD roots.
fn tidy(e: Expr) -> Expr {
    match e {
        Expr::And(v) | Expr::Or(v) if v.len() == 1 => tidy(v.into_iter().next().expect("one")),
        Expr::And(v) => Expr::And(v.into_iter().map(tidy).collect()),
        Expr::Or(v) => Expr::Or(v.into_iter().map(tidy).collect()),
        other => other,
    }
}

// ------------------------------------------------------------------ generic operators

#[derive(Clone, Debug)]
enum Gv {
    NegLeaf(usize),
    NegRhs,
    SwapLeaf(usize, Opd),
    SwapParam(usize, Opd),
    DropLeaf(usize),
    Insert(Opd),
    CmpOp(usize),
    CmpConst(usize, i64),
    Preset(String),
    TimerKind,
    SetReset,
    Bypass(Opd),
    Latch,
    Reorder,
    DoubleNot,
}

#[derive(Clone)]
enum View {
    Net(NetBody, bool),
    Stmt(SBody),
}

fn view(p: &mut Project, el: &str) -> Option<View> {
    match p.body_mut(el)? {
        BodyMut::Net(b, fbd) => Some(View::Net(b.clone(), fbd)),
        BodyMut::Stmt(b) => Some(View::Stmt(b.clone())),
    }
}

fn main_expr(v: &View) -> Option<&Expr> {
    match v {
        View::Net(NetBody::Logic { expr, .. }, _) => Some(expr),
        View::Net(NetBody::Timer { input, .. }, _) => Some(input),
        View::Net(NetBody::Call { en, .. }, _) => en.as_ref(),
        View::Stmt(SBody::Assign(_, e)) => Some(e),
        View::Stmt(SBody::Latch { cond, .. } | SBody::Timer { input: cond, .. }) => Some(cond),
        View::Stmt(SBody::Raw(_)) => None,
    }
}

#[allow(clippy::needless_pass_by_value)] // the view is consumed: it borrows the project mutably
fn set_main_expr(b: BodyMut<'_>, e: Expr) {
    match b {
        BodyMut::Net(NetBody::Logic { expr, .. }, _) => *expr = e,
        BodyMut::Net(NetBody::Timer { input, .. }, _) => *input = e,
        BodyMut::Net(NetBody::Call { en, .. }, _) => *en = Some(e),
        BodyMut::Stmt(
            SBody::Assign(_, x) | SBody::Latch { cond: x, .. } | SBody::Timer { input: x, .. },
        ) => {
            *x = e;
        }
        BodyMut::Stmt(SBody::Raw(_)) => panic!("no expression"),
    }
}

fn is_fbd(v: &View) -> bool {
    matches!(v, View::Net(_, true))
}

fn alt_for(p: &Project, used: &[Opd], rng: &mut Rng) -> Opd {
    let cands: Vec<&Opd> = p.pool.iter().filter(|o| !used.contains(o)).collect();
    cands[rng.below(cands.len())].clone()
}

/// Candidate generic variants for an element: (operator, variant name, description, edit).
fn candidates(
    p: &Project,
    v: &View,
    el: &str,
    tags: &[ETag],
) -> Vec<(&'static str, String, String, Gv)> {
    let mut out: Vec<(&'static str, String, String, Gv)> = Vec::new();
    let muting = tags
        .iter()
        .any(|t| matches!(t, ETag::Muting | ETag::MuteLamp));
    let fbd = is_fbd(v);
    let expr = main_expr(v).cloned();
    let mut used = Vec::new();
    if let Some(e) = &expr {
        e.operands(&mut used);
    }
    if let View::Net(NetBody::Call { params, .. }, _) = v {
        used.extend(params.iter().map(|q| q.opd.clone()));
    }
    let mut rng = Rng::new(SEED, &format!("{}:{el}:alts", p.id));
    if let Some(e) = &expr {
        let mut ls = Vec::new();
        leaves(e, 0, &mut ls);
        let top_and = matches!(e, Expr::And(_));
        for (k, li) in ls.iter().enumerate() {
            out.push((
                "MO-01",
                format!("neg{k}"),
                format!("negate operand {}", li.opd.scl()),
                Gv::NegLeaf(k),
            ));
            if li.opd.is_var() && li.opd.ty == "Bool" {
                let alt = alt_for(p, &used, &mut rng);
                out.push((
                    if muting { "MO-14" } else { "MO-02" },
                    format!("swap{k}"),
                    format!("replace operand {} by {}", li.opd.scl(), alt.scl()),
                    Gv::SwapLeaf(k, alt),
                ));
            }
            let min = if fbd { 3 } else { 2 };
            if li.and_len >= min {
                out.push((
                    if muting { "MO-14" } else { "MO-03" },
                    format!("drop{k}"),
                    format!("remove series term {}", li.opd.scl()),
                    Gv::DropLeaf(k),
                ));
            }
        }
        if !ls.is_empty() || top_and {
            let alt = alt_for(p, &used, &mut rng);
            out.push((
                "MO-03",
                "ins".into(),
                format!("insert series term {}", alt.scl()),
                Gv::Insert(alt),
            ));
        }
        let mut cs = Vec::new();
        cmps(e, &mut cs);
        for (k, (c, a, b)) in cs.iter().enumerate() {
            out.push((
                "MO-04",
                format!("cmp{k}"),
                format!(
                    "comparison {} {:?} {} -> {:?}",
                    a.scl(),
                    c,
                    b.scl(),
                    c.mutated()
                ),
                Gv::CmpOp(k),
            ));
            if let Some(lit) = [a, b].into_iter().find(|o| o.scope == Scope::Lit) {
                let old: i64 = lit.path[0].parse().unwrap_or(0);
                let deltas = [1, 10, -1, 50];
                let new = old + deltas[rng.below(deltas.len())];
                out.push((
                    "MO-05",
                    format!("const{k}"),
                    format!("constant {old} -> {new}"),
                    Gv::CmpConst(k, new),
                ));
            }
        }
        out.push((
            "MO-08",
            "bypass".into(),
            format!("add bypass OR {}", p.bypass.scl()),
            Gv::Bypass(p.bypass.clone()),
        ));
        if matches!(e, Expr::And(v) | Expr::Or(v) if v.len() >= 2) {
            out.push((
                "MO-18",
                "comm".into(),
                "swap the first two commutative terms".into(),
                Gv::Reorder,
            ));
        }
    } else if let View::Net(NetBody::Call { .. }, _) = v {
        let alt = alt_for(p, &used, &mut rng);
        out.push((
            "MO-03",
            "ins".into(),
            format!("insert EN condition {}", alt.scl()),
            Gv::Insert(alt),
        ));
    }
    if let View::Net(NetBody::Call { params, .. }, _) = v {
        for (i, q) in params.iter().enumerate() {
            if !q.output && q.opd.is_var() && q.opd.ty == "Bool" {
                let alt = alt_for(p, &used, &mut rng);
                out.push((
                    "MO-02",
                    format!("param{i}"),
                    format!("actual {} := {} -> {}", q.name, q.opd.scl(), alt.scl()),
                    Gv::SwapParam(i, alt),
                ));
            }
        }
    }
    match v {
        View::Net(NetBody::Timer { pt, .. }, _) | View::Stmt(SBody::Timer { pt, .. }) => {
            let op = if muting { "MO-14" } else { "MO-06" };
            if pt.scope == Scope::TypedLit {
                let opts = ["T#250ms", "T#1s", "T#3s", "T#6s", "T#10s"];
                let mut new = opts[rng.below(opts.len())];
                if new.eq_ignore_ascii_case(&pt.path[0]) {
                    new = "T#7s";
                }
                out.push((
                    op,
                    "pt".into(),
                    format!("timer preset {} -> {new}", pt.path[0]),
                    Gv::Preset(new.into()),
                ));
            }
            if matches!(v, View::Net(..)) {
                out.push((op, "kind".into(), "swap TON <-> TOF".into(), Gv::TimerKind));
            }
        }
        _ => {}
    }
    match v {
        View::Net(NetBody::Logic { coils, .. }, _) => {
            if coils
                .iter()
                .any(|c| matches!(c, Coil::Set(_) | Coil::Reset(_)))
            {
                out.push((
                    "MO-07",
                    "sr".into(),
                    "swap set and reset coil".into(),
                    Gv::SetReset,
                ));
            }
            if coils.len() == 1 && matches!(coils[0], Coil::Coil(_)) {
                out.push((
                    "MO-11",
                    "latch".into(),
                    "replace the coil by a set coil (latch across scans)".into(),
                    Gv::Latch,
                ));
            }
        }
        View::Stmt(SBody::Latch { .. }) => {
            out.push((
                "MO-07",
                "sr".into(),
                "swap TRUE/FALSE of the set/reset assignments".into(),
                Gv::SetReset,
            ));
        }
        View::Stmt(SBody::Assign(t, e)) if t.ty == "Bool" => {
            if !matches!(e, Expr::Leaf(..)) {
                out.push((
                    "MO-01",
                    "negrhs".into(),
                    "negate the right-hand side".into(),
                    Gv::NegRhs,
                ));
            }
            out.push((
                "MO-11",
                "latch".into(),
                "turn the assignment into a set-only latch (IF .. THEN x := TRUE)".into(),
                Gv::Latch,
            ));
            out.push((
                "MO-18",
                "dneg".into(),
                "double negation NOT (NOT (..))".into(),
                Gv::DoubleNot,
            ));
        }
        _ => {}
    }
    out
}

fn apply_gv(p: &mut Project, el: &str, gv: &Gv) {
    let v = view(p, el).expect("element");
    let fbd = is_fbd(&v);
    let e = main_expr(&v).cloned();
    let b = p.body_mut(el).expect("element");
    match gv {
        Gv::NegLeaf(k) => {
            let e2 = with_leaf(e.as_ref().expect("expr"), *k, &|o, n| {
                Some(Expr::Leaf(o.clone(), !n))
            });
            set_main_expr(b, e2);
        }
        Gv::SwapLeaf(k, alt) => {
            let e2 = with_leaf(e.as_ref().expect("expr"), *k, &|_, n| {
                Some(Expr::Leaf(alt.clone(), n))
            });
            set_main_expr(b, e2);
        }
        Gv::DropLeaf(k) => {
            let e2 = with_leaf(e.as_ref().expect("expr"), *k, &|_, _| None);
            set_main_expr(b, if fbd { e2 } else { tidy(e2) });
        }
        Gv::Insert(alt) => {
            let leaf = Expr::Leaf(alt.clone(), false);
            let e2 = match e {
                Some(Expr::And(mut v)) => {
                    v.push(leaf);
                    Expr::And(v)
                }
                Some(other) => Expr::And(vec![other, leaf]),
                None => {
                    if fbd {
                        Expr::And(vec![leaf.clone(), leaf])
                    } else {
                        leaf
                    }
                }
            };
            set_main_expr(b, e2);
        }
        Gv::Bypass(by) => {
            let leaf = Expr::Leaf(by.clone(), false);
            let e2 = match e.expect("expr") {
                Expr::Or(mut v) => {
                    v.push(leaf);
                    Expr::Or(v)
                }
                other => Expr::Or(vec![other, leaf]),
            };
            set_main_expr(b, e2);
        }
        Gv::CmpOp(k) => {
            let mut n = 0;
            let e2 = map_cmp(e.as_ref().expect("expr"), *k, &mut n, &|c, a, bb| {
                Expr::Cmp(c.mutated(), a.clone(), bb.clone())
            });
            set_main_expr(b, e2);
        }
        Gv::CmpConst(k, new) => {
            let mut n = 0;
            let e2 = map_cmp(e.as_ref().expect("expr"), *k, &mut n, &|c, a, bb| {
                let fix = |o: &Opd| {
                    if o.scope == Scope::Lit {
                        crate::model::int(*new)
                    } else {
                        o.clone()
                    }
                };
                Expr::Cmp(c, fix(a), fix(bb))
            });
            set_main_expr(b, e2);
        }
        Gv::Reorder => {
            let e2 = match e.expect("expr") {
                Expr::And(mut v) => {
                    v.swap(0, 1);
                    Expr::And(v)
                }
                Expr::Or(mut v) => {
                    v.swap(0, 1);
                    Expr::Or(v)
                }
                _ => unreachable!(),
            };
            set_main_expr(b, e2);
        }
        Gv::NegRhs => set_main_expr(b, Expr::Not(Box::new(e.expect("expr")))),
        Gv::DoubleNot => {
            set_main_expr(
                b,
                Expr::Not(Box::new(Expr::Not(Box::new(e.expect("expr"))))),
            );
        }
        Gv::Preset(new) => match b {
            BodyMut::Net(NetBody::Timer { pt, .. }, _) | BodyMut::Stmt(SBody::Timer { pt, .. }) => {
                *pt = crate::model::time(new);
            }
            _ => unreachable!(),
        },
        Gv::TimerKind => match b {
            BodyMut::Net(NetBody::Timer { kind, .. }, _) => {
                *kind = if *kind == Timer::Ton {
                    Timer::Tof
                } else {
                    Timer::Ton
                };
            }
            _ => unreachable!(),
        },
        Gv::SetReset => match b {
            BodyMut::Net(NetBody::Logic { coils, .. }, _) => {
                for c in coils.iter_mut() {
                    *c = match c.clone() {
                        Coil::Set(o) => Coil::Reset(o),
                        Coil::Reset(o) => Coil::Set(o),
                        other @ Coil::Coil(_) => other,
                    };
                }
            }
            BodyMut::Stmt(SBody::Latch { sets, .. }) => {
                for s in sets.iter_mut() {
                    s.1 = !s.1;
                }
            }
            _ => unreachable!(),
        },
        Gv::Latch => match b {
            BodyMut::Net(NetBody::Logic { coils, .. }, _) => {
                if let Coil::Coil(o) = coils[0].clone() {
                    coils[0] = Coil::Set(o);
                }
            }
            BodyMut::Stmt(body) => {
                if let SBody::Assign(t, x) = body.clone() {
                    *body = SBody::Latch {
                        cond: x,
                        sets: vec![(t, true)],
                    };
                }
            }
            BodyMut::Net(..) => unreachable!(),
        },
        Gv::SwapParam(i, alt) => match b {
            BodyMut::Net(NetBody::Call { params, .. }, _) => params[*i].opd = alt.clone(),
            _ => unreachable!(),
        },
    }
}

// ------------------------------------------------------------------ noise operators

type NoiseFn = fn(&mut Project, &str) -> Option<(Layout, &'static str)>;

fn noise_ops() -> Vec<(&'static str, &'static str, &'static str, NoiseFn)> {
    vec![
        ("MO-16", "uid", "renumber UIds", |p, path| {
            matches!(p.unit_mut(path), Unit::Flg(_)).then(|| {
                (
                    Layout {
                        uid_base: 101,
                        ..Layout::default()
                    },
                    "UId renumbering",
                )
            })
        }),
        ("MO-16", "sinks", "reorder wire sinks", |p, path| {
            matches!(p.unit_mut(path), Unit::Flg(_)).then(|| {
                (
                    Layout {
                        reverse_sinks: true,
                        ..Layout::default()
                    },
                    "wire sink order reversed (driver kept first)",
                )
            })
        }),
        ("MO-16", "ws", "pretty-print FlgNet", |p, path| {
            matches!(p.unit_mut(path), Unit::Flg(_)).then(|| {
                (
                    Layout {
                        pretty: true,
                        ..Layout::default()
                    },
                    "whitespace inside FlgNet",
                )
            })
        }),
        ("MO-16", "ids", "re-export metadata", |p, path| {
            matches!(p.unit_mut(path), Unit::Flg(_) | Unit::Db(_) | Unit::Tags(_)).then(|| {
                (
                    Layout {
                        id_base: 0x31,
                        created: "2027-01-05T14:30:00.0000000Z".into(),
                        ..Layout::default()
                    },
                    "DocumentInfo Created and object IDs changed",
                )
            })
        }),
        ("MO-16", "indent", "re-indent", |p, path| {
            matches!(p.unit_mut(path), Unit::Scl(_) | Unit::Sd(_)).then(|| {
                (
                    Layout {
                        indent: "  ".into(),
                        blank_lines: true,
                        ..Layout::default()
                    },
                    "indentation and blank lines",
                )
            })
        }),
        ("MO-16", "trail", "trailing whitespace", |p, path| {
            matches!(p.unit_mut(path), Unit::Scl(_) | Unit::Sd(_)).then(|| {
                (
                    Layout {
                        trailing_ws: true,
                        ..Layout::default()
                    },
                    "trailing whitespace",
                )
            })
        }),
        (
            "MO-16",
            "rawws",
            "blank lines in a text file",
            |p, path| match p.unit_mut(path) {
                Unit::Raw { text, path } if !path.ends_with(".s7res") => {
                    *text = text
                        .replace("BEGIN\n", "BEGIN\n\n")
                        .replace("VERSION : 0.1\n", "VERSION : 0.1\n\n");
                    Some((Layout::default(), "blank lines"))
                }
                _ => None,
            },
        ),
        ("MO-15", "culture", "second-culture texts", |p, path| {
            matches!(p.unit_mut(path), Unit::Flg(_) | Unit::Db(_)).then(|| {
                (
                    Layout {
                        second_culture: true,
                        ..Layout::default()
                    },
                    "de-DE text items added",
                )
            })
        }),
        (
            "MO-15",
            "titles",
            "network titles and comments",
            |p, path| match p.unit_mut(path) {
                Unit::Flg(f) => {
                    for n in &mut f.nets {
                        n.title.push_str(" (rev. B)");
                        n.comment = Some(format!("Reviewed network {}", n.el));
                    }
                    f.comment = Some("Block comment changed in review".into());
                    Some((
                        Layout::default(),
                        "network titles (markers kept), network and block comments",
                    ))
                }
                Unit::Db(d) => {
                    d.comment = Some("DB comment changed in review".into());
                    Some((Layout::default(), "block comment"))
                }
                _ => None,
            },
        ),
        (
            "MO-15",
            "comments",
            "statement comments",
            |p, path| match p.unit_mut(path) {
                Unit::Scl(s) => {
                    for st in &mut s.stmts {
                        st.comment = Some(format!("reviewed {} (comment only)", st.el));
                    }
                    s.head = format!("(* block comment added in review *)\n{}", s.head);
                    Some((Layout::default(), "line comments and a block comment"))
                }
                Unit::Sd(s) => {
                    for n in &mut s.nets {
                        if let SdNet::Scl(st) = n {
                            st.comment = Some(format!("reviewed {} (comment only)", st.el));
                        }
                    }
                    Some((Layout::default(), "line comments in SCL networks"))
                }
                Unit::Raw { text, path } if path.ends_with(".s7res") => {
                    *text = text.replace("en-US: ", "en-US: Reviewed - ");
                    Some((Layout::default(), "multilingual texts in .s7res"))
                }
                Unit::Raw { text, path } if path.ends_with(".db") || path.ends_with(".s7dcl") => {
                    *text = format!("// comment added in review\n{text}");
                    Some((Layout::default(), "line comment"))
                }
                _ => None,
            },
        ),
    ]
}

// ------------------------------------------------------------------ generation

fn finish(
    p: &Project,
    base_files: &BTreeMap<String, String>,
    mutant: &Project,
    files_override: Option<BTreeMap<String, String>>,
) -> BTreeMap<String, String> {
    let files = files_override.unwrap_or_else(|| mutant.render());
    assert_ne!(&files, base_files, "{}: mutation changed nothing", p.id);
    files
}

fn short(el: &str) -> &str {
    el.split_once('-').map_or(el, |(_, b)| b)
}

/// Generate every mutation of a project (open and hold-out), sorted by id.
pub(crate) fn generate(p: &Project) -> Vec<Mutation> {
    p.check();
    let base = p.render();
    let mut out = Vec::new();
    // Generic operators per element.
    for el in &p.elements {
        let mut probe = p.clone();
        let Some(v) = view(&mut probe, &el.id) else {
            continue;
        };
        let cands = candidates(p, &v, &el.id, &el.tags);
        let mut by_op: BTreeMap<&str, Vec<(String, String, Gv)>> = BTreeMap::new();
        for (op, name, desc, gv) in cands {
            by_op.entry(op).or_default().push((name, desc, gv));
        }
        for (op, mut vs) in by_op {
            let mut rng = Rng::new(SEED, &format!("{}:{}:{op}", p.id, el.id));
            rng.shuffle(&mut vs);
            for (name, desc, gv) in vs.into_iter().take(PER_SITE) {
                let mut m = p.clone();
                apply_gv(&mut m, &el.id, &gv);
                let rule = if op == "MO-18" {
                    Rule::Refactor
                } else {
                    Rule::Behaviour
                };
                let els = vec![el.id.clone()];
                let files = finish(p, &base, &m, None);
                let qualifier = match (op, &gv) {
                    ("MO-06" | "MO-14", Gv::Preset(_)) => Some("timing"),
                    _ => None,
                };
                let hop = None;
                out.push(Mutation {
                    id: format!("{}-{}-{}-{name}", p.id, op.replace('-', ""), short(&el.id)),
                    project: p.id,
                    op,
                    variant: name,
                    placement: placement(p, &els, rule),
                    element: el.id.clone(),
                    desc: format!("{} {}: {desc}", el.unit, el.id),
                    expected: expect_for(p, &els, rule, &el.rationale),
                    zero_changes: false,
                    qualifier,
                    hop,
                    files,
                    holdout: false,
                });
            }
        }
    }
    // Hand-written operators.
    for s in &p.specials {
        let mut m = p.clone();
        let files = match &s.apply {
            Apply::Model(f) => {
                f(&mut m);
                finish(p, &base, &m, None)
            }
            Apply::Files(f) => {
                let mut fs = base.clone();
                f(&mut fs);
                finish(p, &base, &m, Some(fs))
            }
        };
        let (els, rule, extra): (Vec<String>, Rule, Option<Project>) = match &s.expect {
            SpecialExpect::Like(v) => (v.clone(), Rule::Behaviour, None),
            SpecialExpect::Rename => (vec![s.element.clone()], Rule::Rename, None),
            SpecialExpect::Labels(l) => {
                let mut q = p.clone();
                q.elements.push(crate::project::ElDef {
                    id: format!("NEW:{}", s.element),
                    unit: String::new(),
                    kind: "new",
                    desc: s.desc.clone(),
                    labels: crate::project::labels(l),
                    rationale: s.rationale.clone(),
                    tags: Vec::new(),
                });
                (vec![format!("NEW:{}", s.element)], Rule::Behaviour, Some(q))
            }
        };
        let q = extra.as_ref().unwrap_or(p);
        out.push(Mutation {
            id: format!(
                "{}-{}-{}-{}",
                p.id,
                s.op.replace('-', ""),
                short(&s.element),
                s.variant
            ),
            project: p.id,
            op: s.op,
            variant: s.variant.to_owned(),
            placement: placement(q, &els, rule),
            element: s.element.clone(),
            desc: s.desc.clone(),
            expected: expect_for(q, &els, rule, &s.rationale),
            zero_changes: rule == Rule::Noise,
            qualifier: s.qualifier,
            hop: s.hop,
            files,
            holdout: false,
        });
    }
    // Noise operators per file.
    let paths: Vec<String> = p.units.iter().map(|u| u.path().to_owned()).collect();
    for path in &paths {
        let mut cands = Vec::new();
        for (op, name, _title, f) in noise_ops() {
            let mut m = p.clone();
            if let Some((lay, what)) = f(&mut m, path) {
                let mut files = m.render();
                let u = m.units.iter().find(|u| u.path() == path).expect("unit");
                files.insert(path.clone(), render(u, &lay));
                if files != base {
                    cands.push((op, name, what, files));
                }
            }
        }
        let mut rng = Rng::new(SEED, &format!("{}:{path}:noise", p.id));
        rng.shuffle(&mut cands);
        for (op, name, what, files) in cands.into_iter().take(3) {
            let id_path = path.replace(['/', ' ', '.'], "_");
            out.push(Mutation {
                id: format!("{}-{}-{id_path}-{name}", p.id, op.replace('-', "")),
                project: p.id,
                op,
                variant: name.to_owned(),
                placement: Placement::None,
                element: path.clone(),
                desc: format!("{path}: {what}"),
                expected: expect_for(p, &[], Rule::Noise, "comment or layout only (FR-032)"),
                zero_changes: true,
                qualifier: None,
                hop: None,
                files,
                holdout: false,
            });
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    for w in out.windows(2) {
        assert_ne!(w[0].id, w[1].id, "duplicate mutation id");
    }
    for m in &mut out {
        m.holdout = fnv(SEED, &format!("holdout:{}", m.id)).is_multiple_of(5);
    }
    out
}

/// Replace identifier `old` by `new` where it is not part of a longer identifier.
pub(crate) fn replace_ident(text: &str, old: &str, new: &str) -> String {
    let is_id = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(old) {
        let before = rest[..i].chars().next_back();
        let after = rest[i + old.len()..].chars().next();
        out.push_str(&rest[..i]);
        if before.is_some_and(is_id) || after.is_some_and(is_id) {
            out.push_str(old);
        } else {
            out.push_str(new);
        }
        rest = &rest[i + old.len()..];
    }
    out.push_str(rest);
    out
}

/// Rename an identifier in every file (MO-17); panics if nothing changed.
pub(crate) fn rename_all(files: &mut BTreeMap<String, String>, old: &str, new: &str) {
    let mut n = 0;
    for t in files.values_mut() {
        let r = replace_ident(t, old, new);
        if r != *t {
            n += 1;
            *t = r;
        }
    }
    assert!(n > 0, "rename {old}: no occurrence");
}
