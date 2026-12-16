use std::collections::{BTreeMap, BTreeSet};

use lp_ir::{
    Access, AccessScope, AccessSeg, Endpoint, Fact, GraphL2, Language, Network, NetworkContent,
    NetworkOps, Node, NodeKey, TextL2, Wire,
};
use proptest::prelude::*;

use super::*;

fn op(key: u64, name: &str) -> Node {
    Node::Operand {
        key: NodeKey::Uid(key),
        access: Access {
            scope: AccessScope::LocalVariable,
            path: vec![AccessSeg::Field(name.to_owned())],
            constant: None,
        },
    }
}

fn instr(key: u64, name: &str, negated: &[&str]) -> Node {
    Node::Instr {
        key: NodeKey::Uid(key),
        vendor_name: name.to_owned(),
        version: None,
        template_values: BTreeMap::new(),
        negated_pins: negated.iter().map(|s| (*s).to_owned()).collect(),
        instance: None,
        disabled_eno: false,
        automatic_typed: BTreeSet::new(),
    }
}

fn pin(node: u64, pin: &str) -> Endpoint {
    Endpoint::NameCon {
        node: NodeKey::Uid(node),
        pin: pin.to_owned(),
    }
}

fn wire(driver: Endpoint, sinks: Vec<Endpoint>) -> Wire {
    Wire {
        key: None,
        driver,
        sinks,
    }
}

/// `#q := #a AND [NOT] #b` as a LAD rung: rail → Contact a → Contact b → Coil q.
fn rung(b_negated: bool, b_name: &str) -> GraphL2 {
    let neg: &[&str] = if b_negated { &["operand"] } else { &[] };
    GraphL2 {
        nodes: vec![
            op(21, "a"),
            op(22, b_name),
            op(23, "q"),
            instr(25, "Contact", &[]),
            instr(24, "Contact", neg),
            instr(26, "Coil", &[]),
        ],
        wires: vec![
            wire(Endpoint::Powerrail, vec![pin(25, "in")]),
            wire(
                Endpoint::IdentCon(NodeKey::Uid(21)),
                vec![pin(25, "operand")],
            ),
            wire(pin(25, "out"), vec![pin(24, "in")]),
            wire(
                Endpoint::IdentCon(NodeKey::Uid(22)),
                vec![pin(24, "operand")],
            ),
            wire(pin(24, "out"), vec![pin(26, "in")]),
            wire(
                Endpoint::IdentCon(NodeKey::Uid(23)),
                vec![pin(26, "operand")],
            ),
        ],
    }
}

fn net(g: GraphL2) -> Network {
    Network::new(
        1,
        Fact::exported(Language::Lad),
        NetworkContent::Graph(g),
        NetworkOps::empty_graph(),
    )
}

fn text_net(t: &str) -> Network {
    Network::new(
        2,
        Fact::exported(Language::Scl),
        NetworkContent::Text(TextL2 {
            text: t.to_owned(),
            tokens: Vec::new(),
        }),
        NetworkOps::empty_graph(),
    )
}

#[test]
fn model_reads_operands_rail_and_links() {
    let m = Model::of(&rung(true, "b"));
    assert_eq!(m.elems.len(), 3);
    assert!(m.has_rail());
    assert_eq!(m.links.len(), 2);
    let b = &m.elems[1];
    assert_eq!(
        b.shape,
        graph::Shape::Contact {
            letter: None,
            closed: true
        }
    );
    assert!(b.inputs["operand"].operands.contains("#b"));
    let l = layout(&m);
    // Rail → contact → contact → coil: three columns, left to right.
    assert!(l.pos[0].0 < l.pos[1].0 && l.pos[1].0 < l.pos[2].0);
}

#[test]
fn network_svg_is_accessible_and_deterministic() {
    let n = net(rung(false, "b"));
    let v = render_network(&n, "Fc", Lang::En, "n1").unwrap();
    assert!(v.svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" role=\"img\" aria-labelledby=\"n1-title n1-desc\""), "{}", v.svg);
    assert!(
        v.svg
            .contains("<title id=\"n1-title\">Fc, network 1 (LAD)</title>")
    );
    assert!(
        v.svg
            .contains("<desc id=\"n1-desc\">Elements in the diagram: 3.</desc>")
    );
    assert!(v.svg.contains(">#a</text>") && v.svg.contains(">#q</text>"));
    assert_eq!(v.rows.len(), 3);
    assert!(v.rows.iter().all(|r| r.mark == Mark::Unchanged));
    assert_eq!(v, render_network(&n.clone(), "Fc", Lang::En, "n1").unwrap());
    assert!(!v.svg_inline().contains("http"));
    let de = render_network(&n, "Fc", Lang::De, "n1").unwrap();
    assert!(de.svg.contains("Fc, Netzwerk 1 (LAD)"));
    assert!(de.rows[0].kind.contains("Schließer"));
}

#[test]
fn diff_marks_by_shape_and_text() {
    let old = net(rung(false, "b"));
    let new = net(rung(true, "b"));
    let v = render_network_diff(Some(&old), Some(&new), "Fc", 1, Lang::En, "d").unwrap();
    let changed: Vec<&Row> = v.rows.iter().filter(|r| r.mark == Mark::Changed).collect();
    assert_eq!(changed.len(), 2, "{:?}", v.rows);
    assert!(changed.iter().any(|r| r.side == Some(Side::Old)));
    assert!(changed.iter().any(|r| r.side == Some(Side::New)));
    // Shape (diamond polygon, dashed frame) and text label, not colour alone.
    assert!(v.svg.contains("<polygon"));
    assert!(v.svg.contains("stroke-dasharray=\"7 4\""));
    assert!(v.svg.contains(">changed</text>"));
    assert!(
        v.desc.contains("1 changed") || v.desc.contains("2 changed"),
        "{}",
        v.desc
    );
    assert!(v.note.is_none());
    // An unchanged network: no marks and a note that the analysis is authoritative.
    let same = render_network_diff(Some(&old), Some(&old), "Fc", 1, Lang::En, "d").unwrap();
    assert!(same.rows.iter().all(|r| r.mark == Mark::Unchanged));
    assert!(same.note.is_some());
}

#[test]
fn diff_of_added_and_removed_elements_and_networks() {
    let mut g = rung(false, "b");
    g.nodes.push(op(40, "c"));
    g.nodes.push(instr(41, "Contact", &[]));
    g.wires[4] = wire(pin(24, "out"), vec![pin(41, "in")]);
    g.wires.push(wire(
        Endpoint::IdentCon(NodeKey::Uid(40)),
        vec![pin(41, "operand")],
    ));
    g.wires.push(wire(pin(41, "out"), vec![pin(26, "in")]));
    let old = net(rung(false, "b"));
    let new = net(g);
    let v = render_network_diff(Some(&old), Some(&new), "Fc", 1, Lang::En, "d").unwrap();
    assert!(v.rows.iter().any(|r| r.mark == Mark::Added));
    assert!(v.svg.contains(">added</text>"));
    let r = render_network_diff(Some(&new), Some(&old), "Fc", 1, Lang::De, "d").unwrap();
    assert!(r.rows.iter().any(|r| r.mark == Mark::Removed));
    assert!(r.svg.contains(">entfernt</text>"));
    let gone = render_network_diff(Some(&old), None, "Fc", 1, Lang::En, "d").unwrap();
    assert!(gone.svg.contains("Not present in this version."));
    assert!(gone.rows.iter().all(|r| r.mark == Mark::Removed));
}

#[test]
fn text_networks_get_a_line_diff() {
    let old = text_net("IF #a THEN\n  #q := #b AND #c;\nEND_IF;\n");
    let new = text_net("IF #a THEN\n  #q := #b OR #c;\nEND_IF;\n");
    let v = render_network_diff(Some(&old), Some(&new), "Fb", 2, Lang::En, "t").unwrap();
    assert!(v.svg.contains("text-decoration=\"line-through\""));
    assert!(v.svg.contains("text-decoration=\"underline\""));
    assert!(v.svg.contains(">−</text>") && v.svg.contains(">+</text>"));
    let changed: Vec<&Row> = v.rows.iter().filter(|r| r.mark == Mark::Changed).collect();
    assert_eq!(changed.len(), 2);
    assert!(
        changed[0].detail.contains("[-AND-]"),
        "{}",
        changed[0].detail
    );
    assert!(
        changed[1].detail.contains("{+OR+}"),
        "{}",
        changed[1].detail
    );
    let single = render_network(&old, "Fb", Lang::En, "s").unwrap();
    assert!(single.desc.contains("Lines of text: 3"));
    let t = render_text_diff("a\n", "b\n", "value", Lang::En, "x y").unwrap();
    assert!(t.svg.contains("aria-labelledby=\"x-y-title x-y-desc\""));
}

#[test]
fn opaque_networks_get_a_message() {
    let n = Network::new(
        1,
        Fact::exported(Language::Stl),
        NetworkContent::Empty,
        NetworkOps::empty_graph(),
    );
    let v = render_network(&n, "Fc", Lang::En, "o").unwrap();
    assert!(v.desc.contains("not drawn as a diagram"), "{}", v.desc);
}

#[test]
fn text_is_escaped() {
    let mut g = rung(false, "b<script>");
    g.nodes[1] = op(22, "x\"&<y>");
    let v = render_network(&net(g), "<Fc>", Lang::En, "e").unwrap();
    assert!(!v.svg.contains("<script"));
    assert!(v.svg.contains("#x&quot;&amp;&lt;y&gt;"));
    assert!(v.svg.contains("&lt;Fc&gt;"));
}

fn arb_graph() -> impl Strategy<Value = GraphL2> {
    let names = prop::sample::select(vec!["Contact", "Coil", "SCoil", "Add", "TON", "XIO"]);
    (
        prop::collection::vec((names, any::<bool>()), 1..8),
        prop::collection::vec((0usize..8, 0usize..8, 0u8..3), 0..12),
    )
        .prop_map(|(elems, links)| {
            let mut nodes = Vec::new();
            let mut wires = Vec::new();
            for (i, (name, neg)) in elems.iter().enumerate() {
                let k = 100 + i as u64;
                let n: &[&str] = if *neg { &["operand"] } else { &[] };
                nodes.push(instr(k, name, n));
                nodes.push(op(200 + i as u64, &format!("v{i}")));
                wires.push(wire(
                    Endpoint::IdentCon(NodeKey::Uid(200 + i as u64)),
                    vec![pin(k, "operand")],
                ));
            }
            let n = elems.len();
            for (a, b, kind) in links {
                let (a, b) = (a % n, b % n);
                match kind {
                    0 => wires.push(wire(Endpoint::Powerrail, vec![pin(100 + b as u64, "in")])),
                    1 => wires.push(wire(
                        pin(100 + a as u64, "out"),
                        vec![pin(100 + b as u64, "in")],
                    )),
                    _ => wires.push(wire(
                        pin(100 + a as u64, "q"),
                        vec![pin(100 + b as u64, "en")],
                    )),
                }
            }
            GraphL2 { nodes, wires }
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn rendering_is_a_pure_function_of_its_input(a in arb_graph(), b in arb_graph(), de in any::<bool>()) {
        let lang = if de { Lang::De } else { Lang::En };
        let (na, nb) = (net(a), net(b));
        let v1 = render_network_diff(Some(&na), Some(&nb), "U", 1, lang, "p").unwrap();
        let v2 = render_network_diff(Some(&na.clone()), Some(&nb.clone()), "U", 1, lang, "p").unwrap();
        prop_assert_eq!(&v1, &v2);
        prop_assert_eq!(v1.svg.matches("<g").count(), v1.svg.matches("</g>").count());
        prop_assert!(v1.svg.ends_with("</svg>\n"));
        // Every element appears once per side in the table alternative.
        let elems = |n: &Network| match &n.content {
            NetworkContent::Graph(g) => Model::of(g).elems.len(),
            _ => 0,
        };
        prop_assert_eq!(v1.rows.len(), elems(&na) + elems(&nb));
        let single = render_network(&na, "U", lang, "s").unwrap();
        prop_assert_eq!(single, render_network(&na, "U", lang, "s").unwrap());
    }

    #[test]
    fn text_diff_is_pure_and_complete(a in "[ab\n]{0,40}", b in "[ab\n]{0,40}") {
        let d1 = TextDiff::new(&a, &b);
        prop_assert_eq!(&d1, &TextDiff::new(&a, &b));
        prop_assert_eq!(d1.same + d1.removed, a.lines().count());
        prop_assert_eq!(d1.same + d1.added, b.lines().count());
    }
}
