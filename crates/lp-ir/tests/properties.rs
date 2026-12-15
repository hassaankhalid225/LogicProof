//! Property tests for canonical forms and semantic hashes:
//! - serialisation is canonical and survives a JSON parse/re-serialise round trip;
//! - graph networks: permuting the op list (with the order relation and `OpResult` references
//!   remapped), the expression-pool interning order, `Nary` operand order, and adding implied
//!   order pairs do not change `network.sem`;
//! - renumbered `UId`s/NIDs, ordinals, `doc_order`, provenance, titles and literal spelling do
//!   not change semantic hashes (but do change `network.pres`);
//! - renaming a unit does not change `unit.sem`; snapshot ids ignore artefact order;
//! - real changes (target, operand, order pair, literal) do change the hash.
#![allow(clippy::unwrap_used, reason = "test code")]

mod common;

use std::collections::BTreeSet;

use lp_canon::{Value, is_canonical, to_canonical_bytes};
use lp_ir::{
    ArtefactFormat, ArtefactPath, Body, Expr, ExprId, ExprPool, Fact, Language, Literal, Location,
    MultilingualText, NaryOp, Network, NetworkContent, NetworkOps, Op, OpKind, OpOrder, Sik,
    SourceRef, Unit, VendorKey, snapshot_id,
};
use proptest::prelude::*;

// ------------------------------------------------------------------------------ generators

/// A small expression language over a few variables; `Ref(k)` reads the output of the k-th
/// earlier op (mapped to an `OpResult`).
#[derive(Debug, Clone)]
enum E {
    Var(u8),
    Tag(u8),
    Const(bool),
    Int(i32),
    Not(Box<E>),
    And(Vec<E>),
    Or(Vec<E>),
    Sub(Box<E>, Box<E>),
    Ref(usize),
}

fn expr_strategy() -> impl Strategy<Value = E> {
    let leaf = prop_oneof![
        (0_u8..4).prop_map(E::Var),
        (0_u8..3).prop_map(E::Tag),
        any::<bool>().prop_map(E::Const),
        (-3_i32..300).prop_map(E::Int),
        (0_usize..8).prop_map(E::Ref),
    ];
    leaf.prop_recursive(3, 24, 4, |inner| {
        prop_oneof![
            inner.clone().prop_map(|e| E::Not(Box::new(e))),
            prop::collection::vec(inner.clone(), 2..4).prop_map(E::And),
            prop::collection::vec(inner.clone(), 2..4).prop_map(E::Or),
            (inner.clone(), inner).prop_map(|(a, b)| E::Sub(Box::new(a), Box::new(b))),
        ]
    })
}

#[derive(Debug, Clone)]
struct OpSpec {
    target: u8,
    value: E,
    guard: E,
}

#[derive(Debug, Clone)]
struct NetSpec {
    ops: Vec<OpSpec>,
    /// Pairs `(a, b)` with `a < b` (so the relation is acyclic).
    order: BTreeSet<(usize, usize)>,
}

fn net_strategy() -> impl Strategy<Value = NetSpec> {
    prop::collection::vec(
        (0_u8..4, expr_strategy(), expr_strategy()).prop_map(|(target, value, guard)| OpSpec {
            target,
            value,
            guard,
        }),
        1..7,
    )
    .prop_flat_map(|ops| {
        let n = ops.len();
        let pairs = prop::collection::btree_set((0..n, 0..n), 0..6).prop_map(|s| {
            s.into_iter()
                .filter(|(a, b)| a < b)
                .collect::<BTreeSet<_>>()
        });
        (Just(ops), pairs).prop_map(|(ops, order)| NetSpec { ops, order })
    })
}

/// How to build a network from a spec: `perm[i]` is the list position of spec op `i`.
struct Variant {
    perm: Vec<usize>,
    reverse_nary: bool,
    prefill_pool: Vec<E>,
}

struct Builder<'a> {
    pool: ExprPool,
    perm: &'a [usize],
    reverse_nary: bool,
    /// Spec index of the op being built (refs point only to earlier spec ops).
    current: usize,
}

impl Builder<'_> {
    fn build(&mut self, e: &E) -> ExprId {
        let expr = match e {
            E::Var(i) => Expr::Read(Location::local(format!("v{i}"), &[])),
            E::Tag(i) => Expr::Read(common::tag(&format!("t{i}"))),
            E::Const(b) => Expr::Const(Literal::bool(*b)),
            E::Int(i) => Expr::Const(Literal::int(i128::from(*i), Some("Int"))),
            E::Not(a) => Expr::Unary {
                op: lp_ir::UnaryOp::Not,
                arg: self.build(a),
            },
            E::And(xs) | E::Or(xs) => {
                let mut args: Vec<ExprId> = xs.iter().map(|x| self.build(x)).collect();
                if self.reverse_nary {
                    args.reverse();
                }
                let op = if matches!(e, E::And(_)) {
                    NaryOp::And
                } else {
                    NaryOp::Or
                };
                Expr::Nary { op, args }
            }
            E::Sub(a, b) => Expr::Binary {
                op: lp_ir::BinaryOp::Sub,
                lhs: self.build(a),
                rhs: self.build(b),
            },
            E::Ref(k) => {
                if self.current == 0 {
                    Expr::Const(Literal::bool(true))
                } else {
                    let target = k % self.current;
                    Expr::OpResult {
                        op: u32::try_from(self.perm[target]).unwrap(),
                        pin: "out".into(),
                    }
                }
            }
        };
        self.pool.intern(expr).unwrap()
    }
}

fn build_net(spec: &NetSpec, v: &Variant, extra_pairs: bool) -> NetworkOps {
    let mut b = Builder {
        pool: ExprPool::new(),
        perm: &v.perm,
        reverse_nary: v.reverse_nary,
        current: 0,
    };
    for e in &v.prefill_pool {
        b.build(e);
    }
    let mut slots: Vec<Option<Op>> = vec![None; spec.ops.len()];
    for (i, s) in spec.ops.iter().enumerate() {
        b.current = i;
        let value = b.build(&s.value);
        let guard = b.build(&s.guard);
        let mut op = Op::new(
            OpKind::Assign {
                target: Location::local(format!("v{}", s.target), &[]),
                value,
            },
            guard,
        );
        // Presentation-only noise that must not matter.
        op.doc_order = Some(u32::try_from(v.perm[i]).unwrap() * 7);
        slots[v.perm[i]] = Some(op);
    }
    let mut before: BTreeSet<(u32, u32)> = spec
        .order
        .iter()
        .map(|&(a, c)| {
            (
                u32::try_from(v.perm[a]).unwrap(),
                u32::try_from(v.perm[c]).unwrap(),
            )
        })
        .collect();
    if extra_pairs {
        // Add the transitive closure: implied pairs must not change the hash.
        let snapshot: Vec<(u32, u32)> = before.iter().copied().collect();
        loop {
            let mut added = false;
            for &(a, c) in &snapshot {
                for &(c2, d) in &before.clone() {
                    if c == c2 && before.insert((a, d)) {
                        added = true;
                    }
                }
            }
            if !added {
                break;
            }
        }
    }
    NetworkOps {
        exprs: b.pool,
        ops: slots.into_iter().map(Option::unwrap).collect(),
        order: OpOrder::Partial { before },
    }
}

fn network(ops: NetworkOps) -> Network {
    Network::new(
        1,
        Fact::exported(Language::Lad),
        NetworkContent::Graph(lp_ir::GraphL2::default()),
        ops,
    )
}

fn identity(n: usize) -> Vec<usize> {
    (0..n).collect()
}

fn spec_and_perm() -> impl Strategy<Value = (NetSpec, Vec<usize>, Vec<E>)> {
    net_strategy().prop_flat_map(|spec| {
        let n = spec.ops.len();
        (
            Just(spec),
            Just(identity(n)).prop_shuffle(),
            prop::collection::vec(expr_strategy(), 0..4),
        )
    })
}

fn roundtrip_ok(v: &Value) -> bool {
    let bytes = to_canonical_bytes(v);
    let parsed: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let back = Value::from_json(&parsed).unwrap();
    is_canonical(&bytes).unwrap() && back == *v && to_canonical_bytes(&back) == bytes
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn canonical_forms_round_trip((spec, perm, prefill) in spec_and_perm()) {
        let v = Variant { perm, reverse_nary: false, prefill_pool: prefill };
        let net = network(build_net(&spec, &v, false));
        prop_assert!(roundtrip_ok(&net.sem_value().unwrap()));
        prop_assert!(roundtrip_ok(&net.pres_value().unwrap()));
        prop_assert_eq!(net.sem_hash().unwrap(), net.clone().sem_hash().unwrap());
    }

    #[test]
    fn graph_network_hash_ignores_op_and_pool_order(
        (spec, perm, prefill) in spec_and_perm(),
        extra_pairs in any::<bool>(),
    ) {
        let n = spec.ops.len();
        let base = Variant { perm: identity(n), reverse_nary: false, prefill_pool: Vec::new() };
        let shuffled = Variant { perm, reverse_nary: true, prefill_pool: prefill };
        let a = network(build_net(&spec, &base, false));
        let b = network(build_net(&spec, &shuffled, extra_pairs));
        prop_assert_eq!(a.sem_hash().unwrap(), b.sem_hash().unwrap());
        // The multiset of op hashes is the same, only the list positions moved.
        let mut ha = a.ops.op_hashes().unwrap();
        let mut hb = b.ops.op_hashes().unwrap();
        ha.sort();
        hb.sort();
        prop_assert_eq!(ha, hb);
    }

    #[test]
    fn presentation_noise_does_not_change_semantic_hashes(
        (spec, perm, _p) in spec_and_perm(),
        uid_base in 0_u64..1_000_000,
        ordinal in 1_u32..500,
    ) {
        let n = spec.ops.len();
        let v = Variant { perm: identity(n), reverse_nary: false, prefill_pool: Vec::new() };
        let a = network(build_net(&spec, &v, false));
        let mut b = network(build_net(&spec, &Variant { perm, ..v }, false));
        b.ordinal = ordinal;
        b.content = NetworkContent::Graph(common::excerpt_a_l2(uid_base));
        b.title = MultilingualText([("en-US".to_owned(), "Renumbered".to_owned())].into());
        let mut r = SourceRef::artefact(common::artefact_hash("x"), "x.xml", ArtefactFormat::SimaticMl);
        r.vendor_key = VendorKey::Uid(uid_base);
        b.provenance = vec![r.clone()];
        for op in &mut b.ops.ops {
            op.provenance = vec![r.clone()];
        }
        prop_assert_eq!(a.sem_hash().unwrap(), b.sem_hash().unwrap());
        prop_assert_ne!(a.pres_hash().unwrap(), b.pres_hash().unwrap());
    }

    #[test]
    fn real_changes_change_the_hash((spec, _perm, _p) in spec_and_perm(), which in 0_usize..3) {
        let n = spec.ops.len();
        let v = Variant { perm: identity(n), reverse_nary: false, prefill_pool: Vec::new() };
        let a = network(build_net(&spec, &v, false));
        let mut b = a.clone();
        match which {
            0 => {
                // Retarget op 0 to a location no generated op writes.
                if let OpKind::Assign { target, .. } = &mut b.ops.ops[0].kind {
                    *target = Location::local("other", &[]);
                }
            }
            1 => {
                // Replace op 0's value by a constant the generator never produces.
                let c = b.ops.exprs.constant(Literal::int(-99, Some("Int"))).unwrap();
                if let OpKind::Assign { value, .. } = &mut b.ops.ops[0].kind {
                    *value = c;
                }
            }
            _ => {
                // Add an extra op.
                let t = b.ops.exprs.true_().unwrap();
                b.ops.ops.push(Op::new(
                    OpKind::Assign { target: Location::local("extra", &[]), value: t },
                    t,
                ));
            }
        }
        prop_assert_ne!(a.sem_hash().unwrap(), b.sem_hash().unwrap());
    }

    #[test]
    fn snapshot_id_ignores_artefact_order(
        names in prop::collection::btree_set("[a-z]{1,6}(/[a-z]{1,6})?\\.xml", 1..8)
            .prop_map(|s| s.into_iter().collect::<Vec<_>>())
            .prop_flat_map(|v| (Just(v.clone()), Just(v).prop_shuffle())),
    ) {
        let (a, b) = names;
        let entries = |names: &[String]| {
            names
                .iter()
                .map(|n| (ArtefactPath::new(n).unwrap(), common::artefact_hash(n)))
                .collect::<Vec<_>>()
        };
        let ea = entries(&a);
        let eb = entries(&b);
        prop_assert_eq!(
            snapshot_id(ea.iter().map(|(p, h)| (p, h))).unwrap(),
            snapshot_id(eb.iter().map(|(p, h)| (p, h))).unwrap()
        );
    }
}

// ------------------------------------------------------------------------------ fixed cases

#[test]
fn order_pairs_matter_for_graph_networks() {
    // IR-23: an order pair is semantic (it decides kill vs. no kill).
    let mut a = common::excerpt_a_ops();
    let h = network(a.clone()).sem_hash().unwrap();
    if let OpOrder::Partial { before } = &mut a.order {
        before.insert((1, 3));
    }
    assert_ne!(network(a).sem_hash().unwrap(), h);
}

#[test]
fn sequential_order_matters() {
    let u = common::unit_scale();
    let Some(Body::Networks(nets)) = &u.body else {
        unreachable!()
    };
    let mut swapped = nets[0].clone();
    swapped.ops.ops.swap(0, 2);
    assert_ne!(
        swapped.sem_hash().unwrap(),
        nets[0].sem_hash().unwrap(),
        "statement order is semantic in text bodies (IR-22)"
    );
}

#[test]
fn renaming_a_unit_keeps_unit_sem() {
    let a = common::unit_main_safety();
    let mut b = a.clone();
    b.name = "Main_Safety_Renamed".into();
    b.namespace = Some("Lib".into());
    b.sik = Sik::siemens_unit(&common::dev(), "Lib", "Main_Safety_Renamed");
    b.title = MultilingualText([("de-DE".to_owned(), "Titel".to_owned())].into());
    assert_eq!(a.sem_hash().unwrap(), b.sem_hash().unwrap());
    assert_ne!(a.pres_value().unwrap(), b.pres_value().unwrap());
}

#[test]
fn literal_spelling_is_presentation() {
    let mut a = common::unit_scale();
    let h = a.sem_hash().unwrap();
    let Some(Body::Networks(nets)) = &mut a.body else {
        unreachable!()
    };
    // Re-spell 0.5 as 5.0E-1 in a fresh pool: same bits, other spelling.
    let ops = &mut nets[0].ops;
    let new_half = ops
        .exprs
        .constant(Literal::real32_from_decimal("5.0E-1", Some("Real")).unwrap())
        .unwrap();
    let in1 = ops.exprs.read(Location::local("in1", &[])).unwrap();
    let mul = ops
        .exprs
        .intern(Expr::Binary {
            op: lp_ir::BinaryOp::Mul,
            lhs: in1,
            rhs: new_half,
        })
        .unwrap();
    if let OpKind::Assign { value, .. } = &mut ops.ops[0].kind {
        *value = mul;
    }
    assert_eq!(a.sem_hash().unwrap(), h);
}

#[test]
fn absent_and_unknown_are_distinct_from_defaults() {
    // IR-31 / IR-06: absent start value, unknown start value and an explicit FALSE differ.
    let base = common::unit_db();
    let mut absent = base.clone();
    absent.interface[0].start_value = None;
    let mut unknown = base.clone();
    unknown.interface[0].start_value = Some(Fact::unknown("unparsed"));
    let hashes: BTreeSet<_> = [&base, &absent, &unknown]
        .iter()
        .map(|u: &&Unit| u.sem_hash().unwrap())
        .collect();
    assert_eq!(hashes.len(), 3);
}

#[test]
fn fact_source_is_semantic_but_source_ref_is_not() {
    let a = common::unit_db();
    let mut b = a.clone();
    b.interface[0].retentive =
        Fact::exported(false).with_ref(common::src("DB.xml", "DataToSafety", None, Some(7)));
    assert_eq!(a.sem_hash().unwrap(), b.sem_hash().unwrap());
    let mut c = a.clone();
    c.interface[0].retentive = Fact::known(false, lp_ir::FactSource::User);
    assert_ne!(a.sem_hash().unwrap(), c.sem_hash().unwrap());
}

#[test]
fn presentation_attributes_do_not_change_unit_sem_but_unknown_ones_do() {
    let a = common::unit_main_safety();
    let mut b = a.clone();
    b.attributes
        .insert("HeaderVersion", "0.2", lp_ir::AttrClass::Presentation);
    assert_eq!(a.sem_hash().unwrap(), b.sem_hash().unwrap());
    let mut c = a.clone();
    c.attributes
        .insert("SomethingNew", "1", lp_ir::AttrClass::Unknown);
    assert_ne!(a.sem_hash().unwrap(), c.sem_hash().unwrap(), "IR-08");
}

#[test]
fn opaque_inputs_and_reads_are_sets() {
    let mut x = ExprPool::new();
    let a = x.read(Location::local("a", &[])).unwrap();
    let b = x.read(Location::local("b", &[])).unwrap();
    let o1 = x
        .intern(Expr::Opaque {
            reason: "eno-ok".into(),
            inputs: vec![a, b, a],
        })
        .unwrap();
    let o2 = x
        .intern(Expr::Opaque {
            reason: "eno-ok".into(),
            inputs: vec![b, a],
        })
        .unwrap();
    let t = x.true_().unwrap();
    let mk = |v| NetworkOps {
        exprs: x.clone(),
        ops: vec![Op::new(
            OpKind::Assign {
                target: Location::local("y", &[]),
                value: v,
            },
            t,
        )],
        order: OpOrder::Sequential,
    };
    assert_eq!(mk(o1).op_hashes().unwrap(), mk(o2).op_hashes().unwrap());
}

#[test]
fn structural_errors_are_reported() {
    let mut x = ExprPool::new();
    let self_ref = x
        .intern(Expr::OpResult {
            op: 0,
            pin: "out".into(),
        })
        .unwrap();
    let dangling = x
        .intern(Expr::OpResult {
            op: 9,
            pin: "out".into(),
        })
        .unwrap();
    let mk = |guard| NetworkOps {
        exprs: x.clone(),
        ops: vec![Op::new(OpKind::Label { name: "L1".into() }, guard)],
        order: OpOrder::Sequential,
    };
    assert_eq!(mk(self_ref).op_hashes(), Err(lp_ir::IrError::OpRefCycle(0)));
    assert!(matches!(
        mk(dangling).op_hashes(),
        Err(lp_ir::IrError::DanglingOpRef { target: 9, .. })
    ));
    let mut cfg = mk(x.clone().true_().unwrap());
    cfg.exprs = {
        let mut p = ExprPool::new();
        p.true_().unwrap();
        p
    };
    cfg.ops[0].guard = ExprId(0);
    cfg.order = OpOrder::Cfg {
        entry: 0,
        blocks: vec![lp_ir::CfgBlock {
            ops: vec![0],
            succs: vec![3],
        }],
    };
    let net = network(cfg);
    assert!(matches!(
        net.sem_hash(),
        Err(lp_ir::IrError::CfgIndex { what: "block", .. })
    ));
}

#[test]
fn project_sem_depends_on_units_tasks_and_groups_only() {
    let base = common::project();
    let h = base.sem_hash().unwrap();
    let mut q = base.clone();
    q.engineering_version = Fact::exported("V20".into());
    q.installed_products.push("STEP 7 Safety".into());
    assert_eq!(q.sem_hash().unwrap(), h, "presentation fields");
    let dev = common::dev();
    let mut r = base.clone();
    let rtg = r
        .devices
        .get_mut(&dev)
        .unwrap()
        .runtime_groups
        .values_mut()
        .next()
        .unwrap();
    rtg.main_block = Fact::unknown("not-confirmed");
    assert_ne!(r.sem_hash().unwrap(), h);
    let mut s = base;
    let unit = s
        .devices
        .get_mut(&dev)
        .unwrap()
        .units
        .get_mut(&common::unit_sik("DataToSafety"))
        .unwrap();
    unit.interface[0].retentive = Fact::exported(true);
    assert_ne!(s.sem_hash().unwrap(), h);
}
