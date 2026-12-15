//! Unit tests of the graph fold on hand-built (synthetic) graphs. Short names mirror the
//! ladder: `a`, `b`, `q` are operands, `g` the graph builder.
#![allow(
    clippy::many_single_char_names,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use lp_canon::Sha256Digest;
use lp_ir::{
    Access, AccessScope, AccessSeg, ArtefactFormat, CallParam, Declaration, Endpoint, GraphL2,
    Literal, Node, NodeKey, OpKind, OpOrder, Scope, Severity, Sik, SourceRef, Type, Unit, UnitKind,
    VendorKey, Wire,
};
use lp_model::scope::GlobalScope;

use super::{FoldInput, FoldLimits, FoldedNetwork, LpCatalog, fold_graph, graph_digest};
use crate::dump;

fn local(name: &str) -> Access {
    Access {
        scope: AccessScope::LocalVariable,
        path: vec![AccessSeg::Field(name.to_owned())],
        constant: None,
    }
}

fn global(path: &[&str]) -> Access {
    Access {
        scope: AccessScope::GlobalVariable,
        path: path
            .iter()
            .map(|p| AccessSeg::Field((*p).to_owned()))
            .collect(),
        constant: None,
    }
}

fn label(name: &str) -> Access {
    Access {
        scope: AccessScope::Label,
        path: vec![AccessSeg::Field(name.to_owned())],
        constant: None,
    }
}

fn int(v: i128) -> Access {
    Access {
        scope: AccessScope::LiteralConstant,
        path: Vec::new(),
        constant: Some(Literal::int(v, None)),
    }
}

/// A tiny graph builder: nodes get `UId`s in insertion order.
#[derive(Default)]
struct G {
    g: GraphL2,
    next: u64,
}

impl G {
    fn key(&mut self) -> NodeKey {
        self.next += 1;
        NodeKey::Uid(20 + self.next)
    }
    fn operand(&mut self, a: Access) -> NodeKey {
        let key = self.key();
        self.g.nodes.push(Node::Operand { key, access: a });
        key
    }
    fn part(&mut self, name: &str) -> NodeKey {
        self.part_with(name, &[], &[], None)
    }
    fn part_with(
        &mut self,
        name: &str,
        neg: &[&str],
        tpl: &[(&str, &str)],
        instance: Option<Access>,
    ) -> NodeKey {
        let key = self.key();
        self.g.nodes.push(Node::Instr {
            key,
            vendor_name: name.to_owned(),
            version: None,
            template_values: tpl
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
            negated_pins: neg.iter().map(|s| (*s).to_owned()).collect(),
            instance,
            disabled_eno: false,
            automatic_typed: BTreeSet::new(),
        });
        key
    }
    fn wire(&mut self, from: Endpoint, to: &[Endpoint]) {
        self.g.wires.push(Wire {
            key: None,
            driver: from,
            sinks: to.to_vec(),
        });
    }
    fn rail(&mut self, to: &[Endpoint]) {
        self.wire(Endpoint::Powerrail, to);
    }
    /// Operand `o` bound to pin `p` of node `n` (`IdentCon` first, as exported).
    fn bind(&mut self, o: NodeKey, n: NodeKey, p: &str) {
        self.wire(Endpoint::IdentCon(o), &[pin(n, p)]);
    }
    /// Pin `p` of `n` writes operand `o` (`NameCon` first).
    fn out(&mut self, n: NodeKey, p: &str, o: NodeKey) {
        self.wire(pin(n, p), &[Endpoint::IdentCon(o)]);
    }
}

fn pin(node: NodeKey, p: &str) -> Endpoint {
    Endpoint::NameCon {
        node,
        pin: p.to_owned(),
    }
}

fn unit() -> Unit {
    let dev = Sik::device("PLC_1");
    let mut u = Unit::new(Sik::siemens_unit(&dev, "", "Main"), UnitKind::Fc, "Main");
    for (n, s) in [
        ("a", Scope::Input),
        ("b", Scope::Input),
        ("c", Scope::Input),
        ("q", Scope::Output),
        ("r", Scope::Output),
        ("m", Scope::Static),
        ("n", Scope::Static),
    ] {
        u.interface
            .push(Declaration::new(n, s, Type::elementary("Bool")));
    }
    u.interface.push(Declaration::new(
        "i",
        Scope::Static,
        Type::elementary("Int"),
    ));
    u
}

fn fold(g: &GraphL2) -> FoldedNetwork {
    let u = unit();
    let globals = GlobalScope::new();
    let catalog = LpCatalog::builtin();
    let net = SourceRef::artefact(
        Sha256Digest::from_bytes([0; 32]),
        "synthetic.xml",
        ArtefactFormat::SimaticMl,
    );
    let mut refs = BTreeMap::new();
    for n in &g.nodes {
        let k = super::node_key(n);
        if let NodeKey::Uid(u) = k {
            let mut r = net.clone();
            r.vendor_key = VendorKey::Uid(u);
            refs.insert(k, r);
        }
    }
    fold_graph(&FoldInput {
        graph: g,
        unit: &u,
        globals: &globals,
        catalog: &catalog,
        node_refs: &refs,
        network_ref: &net,
        limits: FoldLimits::default(),
    })
}

fn render(f: &FoldedNetwork) -> String {
    let mut s = String::new();
    for (i, o) in f.ops.ops.iter().enumerate() {
        let _ = writeln!(s, "op{i}: {}", dump::op(&f.ops, o));
    }
    if let OpOrder::Partial { before } = &f.ops.order {
        for (a, b) in before {
            let _ = writeln!(s, "op{a}<op{b}");
        }
    }
    for d in &f.diagnostics {
        let _ = writeln!(s, "diag {} {}", d.severity.as_str(), d.code);
    }
    s
}

/// `a AND NOT b → q` in LAD.
fn contact_coil(negate_b: bool) -> GraphL2 {
    let mut g = G::default();
    let a = g.operand(local("a"));
    let b = g.operand(local("b"));
    let q = g.operand(local("q"));
    let c1 = g.part("Contact");
    let c2 = if negate_b {
        g.part_with("Contact", &["operand"], &[], None)
    } else {
        g.part("Contact")
    };
    let coil = g.part("Coil");
    g.rail(&[pin(c1, "in")]);
    g.bind(a, c1, "operand");
    g.wire(pin(c1, "out"), &[pin(c2, "in")]);
    g.bind(b, c2, "operand");
    g.wire(pin(c2, "out"), &[pin(coil, "in")]);
    g.bind(q, coil, "operand");
    g.g
}

#[test]
fn contact_series_into_coil() {
    let f = fold(&contact_coil(true));
    assert!(!f.opaque);
    assert_eq!(
        render(&f),
        "op0: #q := and(#a, not(#b)) uid[26,21,22,23,24,25]\n"
    );
}

#[test]
fn changed_contact_negation_changes_the_equation() {
    let a = render(&fold(&contact_coil(true)));
    let b = render(&fold(&contact_coil(false)));
    assert_ne!(a, b);
    assert!(b.contains("and(#a, #b)"));
}

#[test]
fn parallel_branch_is_or() {
    // (a OR b) AND c -> S q ; parallel branch via an O box as exported in LAD.
    let mut g = G::default();
    let a = g.operand(local("a"));
    let b = g.operand(local("b"));
    let c = g.operand(local("c"));
    let q = g.operand(local("q"));
    let ca = g.part("Contact");
    let cb = g.part("Contact");
    let o = g.part_with("O", &[], &[("Card", "2")], None);
    let cc = g.part("Contact");
    let s = g.part("SCoil");
    g.rail(&[pin(ca, "in"), pin(cb, "in")]);
    g.bind(a, ca, "operand");
    g.bind(b, cb, "operand");
    g.wire(pin(ca, "out"), &[pin(o, "in1")]);
    g.wire(pin(cb, "out"), &[pin(o, "in2")]);
    g.wire(pin(o, "out"), &[pin(cc, "in")]);
    g.bind(c, cc, "operand");
    g.wire(pin(cc, "out"), &[pin(s, "in")]);
    g.bind(q, s, "operand");
    let r = render(&fold(&g.g));
    assert!(
        r.contains("#q := BOOL#TRUE when and(or(#a, #b), #c)"),
        "{r}"
    );
}

#[test]
fn edge_contact_feeds_coil_with_order() {
    // P_TRIG box: a -> PBox(bit m) -> coil q.
    let mut g = G::default();
    let a = g.operand(local("a"));
    let m = g.operand(local("m"));
    let q = g.operand(local("q"));
    let ca = g.part("Contact");
    let p = g.part("PBox");
    let coil = g.part("Coil");
    g.rail(&[pin(ca, "in")]);
    g.bind(a, ca, "operand");
    g.wire(pin(ca, "out"), &[pin(p, "in")]);
    g.bind(m, p, "bit");
    g.wire(pin(p, "out"), &[pin(coil, "in")]);
    g.bind(q, coil, "operand");
    let r = render(&fold(&g.g));
    assert!(r.contains("op0: edge rising #a mem=#m"), "{r}");
    assert!(r.contains("op1: #q := op0.out"), "{r}");
    assert!(r.contains("op0<op1"), "{r}");
}

#[test]
fn timer_is_stateful_with_instance() {
    let mut g = G::default();
    let a = g.operand(local("a"));
    let pt = g.operand(Access {
        scope: AccessScope::TypedConstant,
        path: Vec::new(),
        constant: Some(Literal::duration_ns(2_000_000_000, Some("Time"))),
    });
    let q = g.operand(local("q"));
    let t = g.part_with("TON", &[], &[("time_type", "Time")], Some(global(&["T1"])));
    let ca = g.part("Contact");
    g.rail(&[pin(ca, "in")]);
    g.bind(a, ca, "operand");
    g.wire(pin(ca, "out"), &[pin(t, "IN")]);
    g.bind(pt, t, "PT");
    g.out(t, "Q", q);
    let f = fold(&g.g);
    let r = render(&f);
    assert!(r.contains("op0: stateful siemens.ton"), "{r}");
    assert!(r.contains("IN := #a"), "{r}");
    assert!(r.contains("Q => #q"), "{r}");
    // Unresolved global instance: a pseudo location and a widening, never silently dropped.
    assert!(r.contains("unresolved-symbol"), "{r}");
}

#[test]
fn unknown_instruction_is_opaque_not_identity() {
    let mut g = G::default();
    let a = g.operand(local("a"));
    let q = g.operand(local("q"));
    let x = g.part("MyVendorThing");
    let coil = g.part("Coil");
    g.rail(&[pin(x, "in")]);
    g.bind(a, x, "operand");
    g.wire(pin(x, "out"), &[pin(coil, "in")]);
    g.bind(q, coil, "operand");
    let f = fold(&g.g);
    let r = render(&f);
    assert!(r.contains("op0: opaque unknown-instruction"), "{r}");
    // The coil depends on the opaque op's output, never on #a directly (no identity).
    assert!(r.contains("op1: #q := op0.out"), "{r}");
    assert!(r.contains("op0<op1"), "{r}");
    // The operand pin's direction is unknown: it is read and written.
    let OpKind::Opaque { reads, writes, .. } = &f.ops.ops[0].kind else {
        panic!("not opaque")
    };
    assert_eq!(reads, writes);
    assert!(
        f.diagnostics
            .iter()
            .any(|d| d.code == "graph.unknown-instruction")
    );
}

#[test]
fn multi_driver_pin_is_blocking() {
    let mut g = G::default();
    let a = g.operand(local("a"));
    let b = g.operand(local("b"));
    let coil = g.part("Coil");
    let ca = g.part("Contact");
    g.rail(&[pin(ca, "in")]);
    g.bind(a, ca, "operand");
    g.wire(pin(ca, "out"), &[pin(coil, "in")]);
    g.rail(&[pin(coil, "in")]);
    g.bind(b, coil, "operand");
    let f = fold(&g.g);
    assert!(f.opaque);
    assert_eq!(f.ops.ops.len(), 1);
    assert!(
        f.diagnostics
            .iter()
            .any(|d| d.code == "graph.multi-driver-pin" && d.severity == Severity::Blocking)
    );
}

#[test]
fn duplicate_uid_and_cycle_are_blocking() {
    let mut g = contact_coil(false);
    let dup = g.nodes[0].clone();
    g.nodes.push(dup);
    let f = fold(&g);
    assert!(f.opaque);
    assert!(
        f.diagnostics
            .iter()
            .any(|d| d.code == "graph.duplicate-uid")
    );

    let mut c = G::default();
    let n1 = c.part("Not");
    let n2 = c.part("Not");
    c.wire(pin(n1, "out"), &[pin(n2, "in")]);
    c.wire(pin(n2, "out"), &[pin(n1, "in")]);
    let f = fold(&c.g);
    assert!(f.opaque);
    assert!(f.diagnostics.iter().any(|d| d.code == "graph.cycle"));
}

#[test]
fn jumps_and_labels() {
    let mut g = G::default();
    let a = g.operand(local("a"));
    let l = g.operand(label("L1"));
    let ca = g.part("Contact");
    let j = g.part("Jump");
    g.rail(&[pin(ca, "in")]);
    g.bind(a, ca, "operand");
    g.wire(pin(ca, "out"), &[pin(j, "in")]);
    g.bind(l, j, "label");
    let r = render(&fold(&g.g));
    assert!(r.contains("jump L1"), "{r}");
    assert!(r.contains("#a"), "{r}");
}

#[test]
fn set_reset_flip_flop() {
    let mut g = G::default();
    let a = g.operand(local("a"));
    let b = g.operand(local("b"));
    let m = g.operand(local("m"));
    let q = g.operand(local("q"));
    let sr = g.part("Sr");
    g.bind(a, sr, "s");
    g.bind(b, sr, "r1");
    g.bind(m, sr, "operand");
    g.out(sr, "q", q);
    let r = render(&fold(&g.g));
    assert!(r.contains("op0: setreset #m"), "{r}");
    assert!(r.contains("op1: #q := op0.q"), "{r}");
}

#[test]
fn compare_move_and_call() {
    let mut g = G::default();
    let i = g.operand(local("i"));
    let five = g.operand(int(5));
    let q = g.operand(local("q"));
    let cmp = g.part_with("Gt", &[], &[("SrcType", "Int")], None);
    let coil = g.part("Coil");
    g.rail(&[pin(cmp, "pre")]);
    g.bind(i, cmp, "in1");
    g.bind(five, cmp, "in2");
    g.wire(pin(cmp, "out"), &[pin(coil, "in")]);
    g.bind(q, coil, "operand");
    let r = render(&fold(&g.g));
    assert!(r.contains("lp.tpl:SrcType=Int[gt(#i, 5)]"), "{r}");

    let mut g = G::default();
    let a = g.operand(local("a"));
    let r_ = g.operand(local("r"));
    let key = g.key();
    g.g.nodes.push(Node::Call {
        key,
        callee_name: "Motor".to_owned(),
        block_type: "FB".to_owned(),
        instance: Some(global(&["Motor_DB"])),
        params: vec![
            CallParam {
                name: "start".to_owned(),
                section: "Input".to_owned(),
                ty: "Bool".to_owned(),
            },
            CallParam {
                name: "run".to_owned(),
                section: "Output".to_owned(),
                ty: "Bool".to_owned(),
            },
        ],
    });
    g.rail(&[pin(key, "en")]);
    g.bind(a, key, "start");
    g.out(key, "run", r_);
    let r = render(&fold(&g.g));
    assert!(r.contains("call ?Motor"), "{r}");
    assert!(r.contains("start := #a"), "{r}");
    assert!(r.contains("run => #r"), "{r}");
}

#[test]
fn digest_ignores_uids_and_wire_order() {
    let g1 = contact_coil(true);
    let mut g2 = g1.clone();
    g2.wires.reverse();
    // Renumber every UId by +1000.
    let shift = |k: &NodeKey| match k {
        NodeKey::Uid(u) => NodeKey::Uid(u + 1000),
        other @ NodeKey::Element { .. } => *other,
    };
    for n in &mut g2.nodes {
        match n {
            Node::Operand { key, .. }
            | Node::Instr { key, .. }
            | Node::Call { key, .. }
            | Node::Rail { key }
            | Node::Label { key, .. } => *key = shift(key),
        }
    }
    for w in &mut g2.wires {
        let fix = |e: &mut Endpoint| match e {
            Endpoint::IdentCon(k) | Endpoint::OpenCon(k) | Endpoint::NameCon { node: k, .. } => {
                *k = shift(k);
            }
            Endpoint::Powerrail => {}
        };
        fix(&mut w.driver);
        w.sinks.iter_mut().for_each(fix);
    }
    assert_eq!(graph_digest(&g1), graph_digest(&g2));
    assert_ne!(graph_digest(&g1), graph_digest(&contact_coil(false)));
    // Folding the renumbered graph yields the same ops up to provenance.
    let a = fold(&g1);
    let b = fold(&g2);
    assert_eq!(a.ops.exprs, b.ops.exprs);
    let kinds = |f: &FoldedNetwork| f.ops.ops.iter().map(|o| o.kind.clone()).collect::<Vec<_>>();
    assert_eq!(kinds(&a), kinds(&b));
}
