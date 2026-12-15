//! `FlgNet` (LAD/FBD) → `GraphL2` (`IR_SPEC.md` §4.11, research/08 §1.2).

use std::collections::{BTreeMap, BTreeSet};

use lp_ir::{CallParam, Endpoint, GraphL2, Node, NodeKey, SourceRef, Wire};

use crate::access::access;
use crate::src::Src;
use crate::xml::El;

/// Why a graph could not be built (blocking for the network).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GraphError {
    pub code: &'static str,
    pub message: String,
    pub at: u64,
}

fn err(code: &'static str, message: impl Into<String>, el: &El) -> GraphError {
    GraphError {
        code,
        message: message.into(),
        at: el.start,
    }
}

fn uid(el: &El) -> Result<NodeKey, GraphError> {
    el.attr("UId")
        .and_then(|u| u.trim().parse::<u64>().ok())
        .map(NodeKey::Uid)
        .ok_or_else(|| {
            err(
                "simaticml.bad-uid",
                format!("<{}> without a valid UId", el.name),
                el,
            )
        })
}

/// A built graph and the provenance of each node.
pub(crate) struct Built {
    pub graph: GraphL2,
    pub refs: BTreeMap<NodeKey, SourceRef>,
    /// Instruction element names that are not `Part`/`Call`/`Access` (kept as unknown
    /// instructions).
    pub unknown_elements: Vec<(String, u64)>,
}

/// Builds the graph of a `FlgNet` element.
#[allow(clippy::too_many_lines)] // labels, parts, wires in document order
pub(crate) fn build(
    flg: &El,
    src: &Src<'_>,
    unit: &lp_ir::Sik,
    ordinal: u32,
) -> Result<Built, GraphError> {
    let mut g = GraphL2::default();
    let mut refs = BTreeMap::new();
    let mut unknown_elements = Vec::new();
    let add_ref = |refs: &mut BTreeMap<NodeKey, SourceRef>, k: NodeKey, el: &El| {
        let NodeKey::Uid(u) = k else { return };
        refs.insert(
            k,
            src.sref(el.start, el.end, Some(unit), Some(ordinal), Some(u)),
        );
    };
    if let Some(labels) = flg.child("Labels") {
        for l in labels.elems() {
            let key = uid(l)?;
            let name = l
                .child("Label")
                .and_then(|x| x.attr("Name"))
                .ok_or_else(|| {
                    err(
                        "simaticml.bad-label",
                        "label declaration without Label Name",
                        l,
                    )
                })?;
            add_ref(&mut refs, key, l);
            g.nodes.push(Node::Label {
                key,
                name: name.to_owned(),
            });
        }
    }
    if let Some(parts) = flg.child("Parts") {
        for p in parts.elems() {
            let key = uid(p)?;
            add_ref(&mut refs, key, p);
            let node = match p.name.as_str() {
                "Access" => Node::Operand {
                    key,
                    access: access(p, 0).map_err(|m| err("simaticml.bad-access", m, p))?,
                },
                "Part" => part(p, key)?,
                "Call" => call(p, key)?,
                other => {
                    // Not a known parts element: an unknown instruction (IR-36), never dropped.
                    unknown_elements.push((other.to_owned(), p.start));
                    Node::Instr {
                        key,
                        vendor_name: format!("<{other}>"),
                        version: None,
                        template_values: BTreeMap::new(),
                        negated_pins: BTreeSet::new(),
                        instance: None,
                        disabled_eno: false,
                        automatic_typed: BTreeSet::new(),
                    }
                }
            };
            g.nodes.push(node);
        }
    }
    if let Some(wires) = flg.child("Wires") {
        for w in wires.children("Wire") {
            let mut eps = Vec::new();
            for e in w.elems() {
                eps.push(match e.name.as_str() {
                    "Powerrail" => Endpoint::Powerrail,
                    "IdentCon" => Endpoint::IdentCon(uid(e)?),
                    "OpenCon" => Endpoint::OpenCon(uid(e)?),
                    "NameCon" => Endpoint::NameCon {
                        node: uid(e)?,
                        pin: e
                            .attr("Name")
                            .ok_or_else(|| err("simaticml.bad-wire", "NameCon without Name", e))?
                            .to_owned(),
                    },
                    other => {
                        return Err(err(
                            "simaticml.bad-wire",
                            format!("unknown wire endpoint <{other}>"),
                            e,
                        ));
                    }
                });
            }
            let mut it = eps.into_iter();
            let Some(driver) = it.next() else {
                return Err(err("simaticml.bad-wire", "wire without endpoints", w));
            };
            g.wires.push(Wire {
                key: w.attr("UId").and_then(|u| u.parse().ok()).map(NodeKey::Uid),
                driver,
                sinks: it.collect(),
            });
        }
    }
    for other in flg.elems() {
        if !matches!(other.name.as_str(), "Labels" | "Parts" | "Wires") {
            return Err(err(
                "simaticml.unknown-element",
                format!("unknown FlgNet element <{}>", other.name),
                other,
            ));
        }
    }
    Ok(Built {
        graph: g,
        refs,
        unknown_elements,
    })
}

fn part(p: &El, key: NodeKey) -> Result<Node, GraphError> {
    let name = p
        .attr("Name")
        .ok_or_else(|| err("simaticml.bad-part", "Part without Name", p))?;
    let mut template_values = BTreeMap::new();
    let mut negated_pins = BTreeSet::new();
    let mut automatic_typed = BTreeSet::new();
    let mut instance = None;
    for c in p.elems() {
        match c.name.as_str() {
            "TemplateValue" => {
                template_values.insert(
                    c.attr("Name").unwrap_or_default().to_owned(),
                    c.text().trim().to_owned(),
                );
            }
            "Negated" => {
                negated_pins.insert(c.attr("Name").unwrap_or_default().to_owned());
            }
            "AutomaticTyped" => {
                automatic_typed.insert(c.attr("Name").unwrap_or_default().to_owned());
            }
            "Instance" => {
                instance = Some(access(c, 0).map_err(|m| err("simaticml.bad-access", m, c))?);
            }
            other => {
                // Unknown Part children are kept as template values, so they reach the hash
                // (`DESIGN_NOTES.md` SM-05).
                template_values.insert(format!("<{other}>"), format!("{}", c.digest()));
            }
        }
    }
    Ok(Node::Instr {
        key,
        vendor_name: name.to_owned(),
        version: p.attr("Version").map(str::to_owned),
        template_values,
        negated_pins,
        instance,
        disabled_eno: p.attr("DisabledENO") == Some("true"),
        automatic_typed,
    })
}

fn call(c: &El, key: NodeKey) -> Result<Node, GraphError> {
    let info = c
        .child("CallInfo")
        .ok_or_else(|| err("simaticml.bad-call", "Call without CallInfo", c))?;
    let mut params = Vec::new();
    let mut instance = None;
    for x in info.elems() {
        match x.name.as_str() {
            "Instance" => {
                instance = Some(access(x, 0).map_err(|m| err("simaticml.bad-access", m, x))?);
            }
            "Parameter" => params.push(CallParam {
                name: x.attr("Name").unwrap_or_default().to_owned(),
                section: x.attr("Section").unwrap_or_default().to_owned(),
                ty: x.attr("Type").unwrap_or_default().to_owned(),
            }),
            _ => {}
        }
    }
    Ok(Node::Call {
        key,
        callee_name: info.attr("Name").unwrap_or_default().to_owned(),
        block_type: info.attr("BlockType").unwrap_or_default().to_owned(),
        instance,
        params,
    })
}
