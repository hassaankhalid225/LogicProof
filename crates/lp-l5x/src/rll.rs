//! RLL rungs → `GraphL2` → guarded equations (`lp_lower::graph`, `DESIGN_NOTES.md` L5-08).
//!
//! A rung is a series of elements carrying the rung condition (power) from the left rail:
//! each instruction takes the current power on its power-in pin and, if it has one, passes
//! its power-out pin on. A parallel branch gives every leg the same incoming power; the
//! power after the branch is the OR of the legs' outgoing power (a junction node
//! [`BRANCH_OR`], `IR_SPEC.md` §13.8). Outputs inside a leg therefore see that leg's power.
//! The folding itself (contacts, coils, edges, timers, calls, unknown instructions) is
//! `lp_lower::graph::fold_graph`, shared with LAD.

use std::collections::{BTreeMap, BTreeSet};

use lp_canon::sha256;
use lp_ir::Endpoint;
use lp_ir::{
    Access, AccessScope, AccessSeg, CallParam, ContentStatus, Diagnostic, ExprId, ExprPool, Fact,
    GraphL2, Language, Literal, Location, Network, NetworkContent, NetworkOps, Node, NodeKey, Op,
    OpKind, OpOrder, OpaqueReason, PseudoKind, Severity, SourceRef, Unit, Wire,
};
use lp_lower::graph::{CatalogEntry, FoldInput, FoldLimits, InstructionCatalog, fold_graph};

use crate::catalog::{BRANCH_OR, Dir, L5xCatalog, Layout, Role, layout};
use crate::names::{Names, Resolved, Use, constant};
use crate::operand::{Operand, TagPath};
use crate::rung::{Elem, Instr};

/// What a rung needs from the reader.
pub(crate) struct RungCx<'a> {
    pub unit: &'a Unit,
    pub names: &'a Names<'a>,
    pub catalog: &'a L5xCatalog,
    pub limits: FoldLimits,
}

/// Power arriving at the next element.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Pw {
    Rail,
    Pin(NodeKey, String),
    Or(Vec<Pw>),
}

struct B<'x> {
    cx: &'x RungCx<'x>,
    rung: u32,
    next: u32,
    graph: GraphL2,
    refs: BTreeMap<NodeKey, SourceRef>,
    node_ref: SourceRef,
    diags: Vec<Diagnostic>,
    enums: BTreeSet<String>,
    aliases: BTreeSet<String>,
    /// The instruction being bound declares enumerated arguments (L5-14).
    enums_here: bool,
}

impl B<'_> {
    fn key(&mut self) -> NodeKey {
        let k = NodeKey::Element {
            rung: self.rung,
            index: self.next,
        };
        self.next += 1;
        self.refs.insert(k, self.node_ref.clone());
        k
    }

    fn wire(&mut self, driver: Endpoint, sink: Endpoint) {
        self.graph.wires.push(Wire {
            key: None,
            driver,
            sinks: vec![sink],
        });
    }

    fn diag(&mut self, code: &str, severity: Severity, message: impl Into<String>) {
        self.diags.push(Diagnostic {
            code: code.to_owned(),
            severity,
            message: message.into(),
            source: Some(self.node_ref.clone()),
        });
    }

    /// The endpoint carrying `pw` (an OR junction node is created for a branch).
    fn endpoint(&mut self, pw: &Pw) -> Endpoint {
        match pw {
            Pw::Rail => Endpoint::Powerrail,
            Pw::Pin(k, p) => Endpoint::NameCon {
                node: *k,
                pin: p.clone(),
            },
            Pw::Or(legs) => {
                let k = self.key();
                self.graph
                    .nodes
                    .push(instr_node(k, BRANCH_OR, BTreeSet::new(), None));
                for (i, leg) in legs.iter().enumerate() {
                    let e = self.endpoint(leg);
                    self.wire(
                        e,
                        Endpoint::NameCon {
                            node: k,
                            pin: format!("in{}", i + 1),
                        },
                    );
                }
                Endpoint::NameCon {
                    node: k,
                    pin: "out".to_owned(),
                }
            }
        }
    }

    /// A branch's power as a single pin (so that legs share one junction).
    fn settle(&mut self, pw: Pw) -> Pw {
        match pw {
            Pw::Or(_) => match self.endpoint(&pw) {
                Endpoint::NameCon { node, pin } => Pw::Pin(node, pin),
                _ => Pw::Rail,
            },
            p => p,
        }
    }

    fn power_to(&mut self, pw: &Pw, node: NodeKey, pin: &str) {
        let e = self.endpoint(pw);
        self.wire(
            e,
            Endpoint::NameCon {
                node,
                pin: pin.to_owned(),
            },
        );
    }

    fn seq(&mut self, elems: &[Elem], mut pw: Pw) -> Pw {
        for e in elems {
            pw = match e {
                Elem::Instr(i) => self.instr(i, pw),
                Elem::Branch(legs) => {
                    let start = self.settle(pw);
                    let outs: Vec<Pw> = legs.iter().map(|l| self.seq(l, start.clone())).collect();
                    let mut uniq: Vec<Pw> = Vec::new();
                    for o in outs {
                        if !uniq.contains(&o) {
                            uniq.push(o);
                        }
                    }
                    if uniq.len() == 1 {
                        uniq.pop().unwrap_or(Pw::Rail)
                    } else {
                        Pw::Or(uniq)
                    }
                }
            };
        }
        pw
    }

    /// An operand node for `access`, returned by key.
    fn operand_node(&mut self, access: Access) -> NodeKey {
        let k = self.key();
        self.graph.nodes.push(Node::Operand { key: k, access });
        k
    }

    /// The access of an operand path in this rung, or a constant for an enumeration value.
    /// `write` marks a definite write (an output pin, an instance): never an enumeration
    /// value, so an undeclared name there is unresolved and widened (L5-14).
    fn access_of(&mut self, p: &TagPath, whole_root: bool, write: bool) -> Access {
        if self.cx.names.is_alias(&p.root) {
            self.aliases.insert(p.root.clone());
        }
        let usage = if self.enums_here && !write {
            Use::Enum
        } else {
            Use::Access
        };
        match self.cx.names.resolve(p, whole_root, usage) {
            Resolved::Access(a) => a,
            Resolved::Enum(e) => {
                self.enums.insert(e.clone());
                constant(Literal::raw(e, None))
            }
        }
    }

    /// Binds operand text to pin `pin` of node `k` with direction `dir`. Returns `false` if
    /// nothing was bound (`?`, empty).
    fn bind(&mut self, k: NodeKey, pin: &str, dir: Dir, text: &str, whole: bool) {
        let to_pin = Endpoint::NameCon {
            node: k,
            pin: pin.to_owned(),
        };
        match crate::operand::parse(text) {
            Operand::Unspecified => {}
            Operand::Literal(l) => {
                let o = self.operand_node(constant(l));
                self.wire(Endpoint::IdentCon(o), to_pin);
            }
            Operand::Path(p) => {
                let whole_root = whole && p.has_index();
                let a = self.access_of(&p, whole_root, dir == Dir::Out);
                let is_var = !matches!(a.scope, AccessScope::LiteralConstant);
                let o = self.operand_node(a);
                match dir {
                    Dir::Out if is_var => self.wire(to_pin, Endpoint::IdentCon(o)),
                    // Inputs, and literal "outputs" (read only).
                    Dir::In | Dir::Out => self.wire(Endpoint::IdentCon(o), to_pin),
                    Dir::InOut => {
                        self.wire(Endpoint::IdentCon(o), to_pin.clone());
                        if is_var {
                            self.wire(to_pin, Endpoint::IdentCon(o));
                        }
                    }
                }
                if !whole_root {
                    for extra in crate::names::extra_index_reads(&p) {
                        self.extra_read(k, &extra);
                    }
                }
            }
            Operand::Expr(ps) => {
                // An expression where a single operand is expected: every tag it reads is
                // an input; nothing is written through it.
                for p in ps {
                    self.extra_read(k, &p);
                }
            }
        }
    }

    /// A read of `p` on a fresh `x<N>` pin of `k`.
    fn extra_read(&mut self, key: NodeKey, path: &TagPath) {
        let access = self.access_of(path, false, false);
        let operand = self.operand_node(access);
        let used = self
            .graph
            .wires
            .iter()
            .flat_map(|w| w.sinks.iter())
            .filter(|s| matches!(s, Endpoint::NameCon { node, pin } if *node == key && pin.starts_with('x')))
            .count();
        self.wire(
            Endpoint::IdentCon(operand),
            Endpoint::NameCon {
                node: key,
                pin: format!("x{}", used + 1),
            },
        );
    }

    #[allow(clippy::too_many_lines)] // one arm per instruction family
    fn instr(&mut self, i: &Instr, pw: Pw) -> Pw {
        let names = self.cx.names;
        let folded = lp_model::scope::fold_key(&i.mnemonic);
        self.enums_here = false;
        if i.mnemonic == "LBL" {
            let k = self.key();
            let name = i.args.first().cloned().unwrap_or_default();
            self.graph.nodes.push(Node::Label { key: k, name });
            return pw;
        }
        if let Some(sig) = names.aois.get(&folded) {
            return self.aoi_call(i, &pw, &sig.name.clone(), &sig.required.clone());
        }
        if matches!(i.mnemonic.as_str(), "JSR" | "FOR") {
            return self.routine_call(i, &pw);
        }
        if names
            .globals
            .blocks
            .lookup(&i.mnemonic)
            .found()
            .is_some_and(|b| {
                matches!(
                    b.kind,
                    lp_model::scope::GlobalKind::Block {
                        kind: lp_ir::UnitKind::Aoi,
                        ..
                    }
                )
            })
        {
            // An AOI from another file: parameters are not known; every operand after the
            // instance has an unknown direction.
            return self.aoi_call(i, &pw, &i.mnemonic.clone(), &[]);
        }
        let entry: Option<CatalogEntry> = self.cx.catalog.lookup(&i.mnemonic, None);
        self.enums_here = self.cx.catalog.declares_enumerations(&i.mnemonic);
        let lay: Layout = layout(entry.as_ref());
        if entry.is_none() {
            self.diag(
                "l5x.unknown-instruction",
                Severity::Warning,
                format!(
                    "'{}' is neither in the catalogue nor an AOI of this export; modelled as \
                     opaque (reads and may-writes its operands)",
                    i.mnemonic
                ),
            );
        }
        let k = self.key();
        let mut negated = BTreeSet::new();
        if let Some(n) = lay.negated {
            negated.insert(n.to_owned());
        }
        // The instance operand (timers, counters, safety backing tags).
        let mut instance = None;
        for (pos, a) in i.args.iter().enumerate() {
            if lay.role(pos) == Role::Instance
                && let Operand::Path(p) = crate::operand::parse(a)
            {
                let acc = self.access_of(&p, false, true);
                if !matches!(acc.scope, AccessScope::LiteralConstant) {
                    instance = Some(acc);
                }
            }
        }
        self.graph
            .nodes
            .push(instr_node(k, &i.mnemonic, negated, instance));
        self.power_to(&pw, k, lay.power_in);
        if let Some(c) = lay.constant {
            let o = self.operand_node(constant(Literal::bool(c)));
            self.wire(
                Endpoint::IdentCon(o),
                Endpoint::NameCon {
                    node: k,
                    pin: "operand".to_owned(),
                },
            );
        }
        if let Some(label) = lay.synthetic_label {
            let o = self.operand_node(Access {
                scope: AccessScope::Label,
                path: vec![AccessSeg::Field(label.to_owned())],
                constant: None,
            });
            self.wire(
                Endpoint::IdentCon(o),
                Endpoint::NameCon {
                    node: k,
                    pin: "label".to_owned(),
                },
            );
            if !i.args.is_empty() {
                self.diag(
                    "l5x.control-operands",
                    Severity::Warning,
                    format!(
                        "{} with operands: the operands are not modelled (return values of \
                         subroutines are not linked)",
                        i.mnemonic
                    ),
                );
            }
        }
        for (pos, a) in i.args.iter().enumerate() {
            match lay.role(pos) {
                Role::Pin(pin, dir) => self.bind(k, pin, dir, a, lay.whole_root_when_indexed),
                Role::Rest(dir) => {
                    if lay.synthetic_label.is_some() {
                        continue;
                    }
                    // Read-only operands get pins the catalogue entry lists as inputs.
                    let pin = if dir == Dir::In {
                        format!("{}{pos}", crate::catalog::SRC_PREFIX)
                    } else {
                        format!("arg{pos}")
                    };
                    self.bind(k, &pin, dir, a, lay.whole_root_when_indexed);
                }
                Role::Instance => {}
                Role::Label => {
                    let o = self.operand_node(Access {
                        scope: AccessScope::Label,
                        path: vec![AccessSeg::Field(a.clone())],
                        constant: None,
                    });
                    self.wire(
                        Endpoint::IdentCon(o),
                        Endpoint::NameCon {
                            node: k,
                            pin: "label".to_owned(),
                        },
                    );
                }
                Role::Exprs => match crate::operand::parse(a) {
                    Operand::Path(p) => self.extra_read(k, &p),
                    Operand::Expr(ps) => ps.iter().for_each(|p| self.extra_read(k, p)),
                    Operand::Literal(l) => {
                        let o = self.operand_node(constant(l));
                        self.wire(
                            Endpoint::IdentCon(o),
                            Endpoint::NameCon {
                                node: k,
                                pin: "x0".to_owned(),
                            },
                        );
                    }
                    Operand::Unspecified => {}
                },
            }
        }
        match lay.power_out {
            Some(p) => Pw::Pin(k, p.to_owned()),
            None => pw,
        }
    }

    /// `JSR(routine, n, inputs..., returns...)` and `FOR(routine, ...)`: a call of a routine
    /// of the same program; the other operands have an unknown direction.
    fn routine_call(&mut self, i: &Instr, pw: &Pw) -> Pw {
        let k = self.key();
        let callee = i.args.first().cloned().unwrap_or_default();
        self.graph.nodes.push(Node::Call {
            key: k,
            callee_name: callee,
            block_type: i.mnemonic.clone(),
            instance: None,
            params: Vec::new(),
        });
        self.power_to(pw, k, "en");
        for (pos, a) in i.args.iter().enumerate().skip(1) {
            if i.mnemonic == "JSR" && pos == 1 {
                // The number of input parameters (a constant).
                continue;
            }
            // Direction unknown (input or return parameter): read and written; a literal is
            // only read.
            let dir = if matches!(crate::operand::parse(a), Operand::Literal(_)) {
                Dir::In
            } else {
                Dir::InOut
            };
            self.bind(k, &format!("arg{pos}"), dir, a, true);
        }
        Pw::Pin(k, "eno".to_owned())
    }

    /// `Aoi(instance, required...)`.
    fn aoi_call(
        &mut self,
        i: &Instr,
        pw: &Pw,
        name: &str,
        required: &[(String, &'static str)],
    ) -> Pw {
        let k = self.key();
        let operands = i.args.len().saturating_sub(1);
        let matched = !required.is_empty() && operands == required.len();
        let instance = i.args.first().and_then(|a| match crate::operand::parse(a) {
            Operand::Path(p) => Some(self.access_of(&p, false, true)),
            _ => None,
        });
        let params: Vec<CallParam> = if matched {
            required
                .iter()
                .map(|(n, s)| CallParam {
                    name: n.clone(),
                    section: (*s).to_owned(),
                    ty: String::new(),
                })
                .collect()
        } else {
            Vec::new()
        };
        if !matched && operands > 0 {
            self.diag(
                "l5x.aoi-operands",
                Severity::Warning,
                format!(
                    "call of AOI '{name}': {operands} operand(s) after the instance, {} required \
                     parameter(s) known; operands bound with unknown direction",
                    required.len()
                ),
            );
        }
        self.graph.nodes.push(Node::Call {
            key: k,
            callee_name: name.to_owned(),
            block_type: "AOI".to_owned(),
            instance,
            params,
        });
        self.power_to(pw, k, "en");
        for (pos, a) in i.args.iter().enumerate().skip(1) {
            if matched {
                let (n, s) = &required[pos - 1];
                let dir = match *s {
                    "Input" => Dir::In,
                    "Output" => Dir::Out,
                    _ => Dir::InOut,
                };
                // In/out parameters pass a reference: the operand location itself.
                self.bind(k, &n.clone(), dir, a, false);
            } else {
                // Direction unknown (input or return parameter): read and written; a literal is
                // only read.
                let dir = if matches!(crate::operand::parse(a), Operand::Literal(_)) {
                    Dir::In
                } else {
                    Dir::InOut
                };
                self.bind(k, &format!("arg{pos}"), dir, a, true);
            }
        }
        Pw::Pin(k, "eno".to_owned())
    }
}

fn instr_node(
    key: NodeKey,
    name: &str,
    negated_pins: BTreeSet<String>,
    instance: Option<Access>,
) -> Node {
    Node::Instr {
        key,
        vendor_name: name.to_owned(),
        version: None,
        template_values: BTreeMap::new(),
        negated_pins,
        instance,
        disabled_eno: false,
        automatic_typed: BTreeSet::new(),
    }
}

/// A rung that could not be parsed or folded: one opaque op reading and writing `Top`, with
/// fresh state keyed by the rung text (IR-21, IR-40).
pub(crate) fn opaque_network(
    ordinal: u32,
    lang: Language,
    reason: OpaqueReason,
    content: &str,
    source: SourceRef,
) -> Network {
    let mut pool = ExprPool::new();
    let t = pool.true_().unwrap_or(ExprId(0));
    let top = BTreeSet::from([Location::top()]);
    let d = sha256(content.as_bytes()).to_hex();
    let mut op = Op::new(
        OpKind::Opaque {
            reason: reason.clone(),
            reads: top.clone(),
            writes: top,
            state: Location::pseudo(
                PseudoKind::State,
                format!("network:{}", d.get(..16).unwrap_or(&d)),
            ),
            content_status: ContentStatus::Visible,
        },
        t,
    );
    op.provenance = vec![source.clone()];
    let mut n = Network::new(
        ordinal,
        Fact::exported(lang),
        NetworkContent::Opaque { reason },
        NetworkOps {
            exprs: pool,
            ops: vec![op],
            order: OpOrder::Partial {
                before: BTreeSet::new(),
            },
        },
    );
    n.provenance = vec![source];
    n
}

/// Result of one rung.
pub(crate) struct RungOut {
    pub network: Network,
    pub diagnostics: Vec<Diagnostic>,
    /// Enumeration values met (constants).
    pub enums: BTreeSet<String>,
    /// Alias tags named by an operand of the rung, as written (L5-21).
    pub aliases: BTreeSet<String>,
}

/// Lowers one rung text.
pub(crate) fn rung(cx: &RungCx<'_>, text: &str, ordinal: u32, rung_ref: &SourceRef) -> RungOut {
    let lang = Language::Rll;
    let parsed = match crate::rung::parse(text) {
        Ok(r) => r,
        Err(e) => {
            return RungOut {
                network: opaque_network(
                    ordinal,
                    lang,
                    OpaqueReason::ParseFailure,
                    text,
                    rung_ref.clone(),
                ),
                diagnostics: vec![Diagnostic {
                    code: "l5x.rung-parse".to_owned(),
                    severity: Severity::Blocking,
                    message: format!(
                        "rung text not parsed at character {}: {}; the rung is kept as one \
                         opaque op",
                        e.at, e.message
                    ),
                    source: Some(rung_ref.clone()),
                }],
                enums: BTreeSet::new(),
                aliases: BTreeSet::new(),
            };
        }
    };
    let mut b = B {
        cx,
        rung: ordinal,
        next: 0,
        graph: GraphL2::default(),
        refs: BTreeMap::new(),
        node_ref: rung_ref.clone(),
        diags: Vec::new(),
        enums: BTreeSet::new(),
        aliases: BTreeSet::new(),
        enums_here: false,
    };
    if !parsed.terminated {
        b.diag(
            "l5x.rung-unterminated",
            Severity::Info,
            "rung text does not end with ';'",
        );
    }
    let _ = b.seq(&parsed.elems, Pw::Rail);
    let folded = fold_graph(&FoldInput {
        graph: &b.graph,
        unit: cx.unit,
        globals: cx.names.globals,
        catalog: cx.catalog,
        node_refs: &b.refs,
        network_ref: rung_ref,
        limits: cx.limits,
    });
    let mut diagnostics = b.diags;
    diagnostics.extend(folded.diagnostics);
    let mut n = Network::new(
        ordinal,
        Fact::exported(lang),
        NetworkContent::Graph(b.graph),
        folded.ops,
    );
    n.labels = folded.labels;
    n.provenance = vec![rung_ref.clone()];
    RungOut {
        network: n,
        diagnostics,
        enums: b.enums,
        aliases: b.aliases,
    }
}
