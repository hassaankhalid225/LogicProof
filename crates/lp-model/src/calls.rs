//! Call graph of the linked project (`IR_SPEC.md` §4.9 IR-11, §6.7; `DESIGN_NOTES.md` LM-06).
//!
//! Edges come from L3 `Call` ops with a resolved callee. Everything that might call code we
//! cannot see becomes an edge to *unknown* (`Top`, CR-3 / L-09 Q-L2): unresolved callees,
//! opaque bodies (know-how protection, STL, GRAPH, parse failures, unsupported versions,
//! conflicting definitions) and opaque ops that are not plain instructions. SD graphical
//! networks (IR-39) and graph networks made opaque by a blocking diagnostic keep their L2
//! graph; their `Call` nodes are resolved by name instead.

use std::collections::{BTreeMap, BTreeSet};

use lp_ir::{
    AccessScope, AccessSeg, Body, Callee, NetworkContent, Node, OpKind, OpaqueReason, Sik, Unit,
    UnitKind,
};

use crate::scope::{GlobalKind, GlobalScope};
use crate::types::TypeTable;

/// Where a call happens: unit, network ordinal and op index (or graph node index for L2
/// calls, see [`CallVia`]).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CallSite {
    /// Calling unit.
    pub unit: Sik,
    /// 1-based network ordinal (0 for a whole opaque body).
    pub network: u32,
    /// Op index in the network (L3) or node index in the graph (L2); 0 for a body.
    pub index: u32,
}

/// How an edge was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CallVia {
    /// An L3 `Call` op.
    Op,
    /// An L2 graph `Call` node of a network whose L3 is opaque.
    Graph,
    /// An opaque op that may hide a call.
    OpaqueOp,
    /// An opaque unit body.
    OpaqueBody,
}

impl CallVia {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Op => "op",
            Self::Graph => "graph",
            Self::OpaqueOp => "opaque-op",
            Self::OpaqueBody => "opaque-body",
        }
    }
}

/// The callee of an edge.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Target {
    /// A linked code unit.
    Unit(Sik),
    /// Unknown code (`Top`): may be any code unit of the device. The reason says why.
    Unknown(String),
}

/// One call edge.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CallEdge {
    /// Call site.
    pub site: CallSite,
    /// Callee.
    pub target: Target,
    /// How it was found.
    pub via: CallVia,
}

/// The call graph.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CallGraph {
    /// Every edge, sorted.
    pub edges: BTreeSet<CallEdge>,
    /// Resolved callees per caller.
    pub callees: BTreeMap<Sik, BTreeSet<Sik>>,
    /// Callers per resolved callee.
    pub callers: BTreeMap<Sik, BTreeSet<Sik>>,
    /// Units that may call unknown code, with the reasons.
    pub unknown: BTreeMap<Sik, BTreeSet<String>>,
    /// Strongly connected components with more than one unit, or a self-call (recursion,
    /// IR-11), each sorted.
    pub recursive: Vec<BTreeSet<Sik>>,
}

/// `true` for unit kinds that hold code and can be called or scheduled.
pub const fn is_code(kind: UnitKind) -> bool {
    matches!(
        kind,
        UnitKind::Ob
            | UnitKind::Fb
            | UnitKind::Fc
            | UnitKind::Function
            | UnitKind::Program
            | UnitKind::Routine
            | UnitKind::Aoi
    )
}

/// Whether an opaque op may hide a call of user code (and the reason if so). Instructions the
/// catalogue does not know are not block calls (G-11); pointer targets and pure calls whose
/// result is discarded call nothing.
/// The L2 graph of a network whose L3 is provisional or failed to parse (its `Call` nodes
/// stand for the calls), or `None`.
pub(crate) fn provisional_graph(net: &lp_ir::Network) -> Option<&lp_ir::GraphL2> {
    let NetworkContent::Graph(g) = &net.content else {
        return None;
    };
    net.ops
        .ops
        .iter()
        .any(|op| {
            matches!(
                &op.kind,
                OpKind::Opaque {
                    reason: OpaqueReason::SdGraphicalProvisional | OpaqueReason::ParseFailure,
                    ..
                }
            )
        })
        .then_some(g)
}

fn opaque_op_may_call(reason: &OpaqueReason, graph: bool) -> Option<String> {
    match reason {
        OpaqueReason::UnknownInstruction
        | OpaqueReason::PointerTarget
        | OpaqueReason::SdGraphicalProvisional => None,
        OpaqueReason::ParseFailure if graph => None,
        OpaqueReason::Other(s)
            if matches!(
                s.as_str(),
                "discarded-result" | "unknown-instruction" | "unverified-semantics"
            ) =>
        {
            None
        }
        other => Some(format!("opaque-op:{}", other.as_str())),
    }
}

/// Resolves a global block name to a callable unit: a code block, or the FB of an instance DB.
/// The namespace of a symbol registered under a qualified name (`N.X` → `N`).
fn sym_ns(registered: &str) -> Option<&str> {
    registered.rsplit_once('.').map(|(ns, _)| ns)
}

fn callable(scope: &GlobalScope, ns: Option<&str>, name: &str) -> Option<Sik> {
    let sym = scope.block_in(ns, name)?;
    match &sym.kind {
        GlobalKind::Block { kind, .. } if is_code(*kind) => Some(sym.sik.clone()),
        GlobalKind::DataBlock {
            based_on: Some(b), ..
        } => {
            let fb = scope.block_in(sym_ns(&sym.name), b)?;
            match fb.kind {
                GlobalKind::Block { kind, .. } if is_code(kind) => Some(fb.sik.clone()),
                _ => None,
            }
        }
        _ => None,
    }
}

fn first_field(path: &[AccessSeg]) -> Option<&str> {
    match path.first() {
        Some(AccessSeg::Field(n)) => Some(n),
        _ => None,
    }
}

/// Resolves an L2 `Call` node (`IR_SPEC.md` §4.11): by callee name, else through its
/// instance (instance DB → its FB, multi-instance → the member's FB type).
pub(crate) fn graph_call(
    unit: &Unit,
    node: &Node,
    scope: &GlobalScope,
    types: &TypeTable,
) -> Target {
    let Node::Call {
        callee_name,
        instance,
        ..
    } = node
    else {
        return Target::Unknown("not-a-call".to_owned());
    };
    if !callee_name.is_empty() {
        return callable(scope, unit.namespace.as_deref(), callee_name).map_or_else(
            || Target::Unknown(format!("graph-call-unresolved:{callee_name}")),
            Target::Unit,
        );
    }
    let Some(acc) = instance else {
        return Target::Unknown("graph-call-without-callee".to_owned());
    };
    let Some(root) = first_field(&acc.path) else {
        return Target::Unknown("graph-call-without-callee".to_owned());
    };
    let found = match acc.scope {
        AccessScope::GlobalVariable => callable(scope, unit.namespace.as_deref(), root),
        AccessScope::LocalVariable => unit
            .interface
            .iter()
            .find(|d| d.name == root)
            .and_then(|d| types.instance_fb(&d.ty))
            .cloned(),
        _ => None,
    };
    found.map_or_else(
        || Target::Unknown(format!("graph-call-unresolved:{root}")),
        Target::Unit,
    )
}

impl CallGraph {
    /// Builds the call graph of `units` (code units only; data units have no body).
    pub fn build(units: &BTreeMap<Sik, Unit>, scope: &GlobalScope, types: &TypeTable) -> Self {
        let mut g = Self::default();
        for (sik, unit) in units.iter().filter(|(_, u)| is_code(u.kind)) {
            match &unit.body {
                None => {
                    // A code unit without a body was not exported: its calls are unknown.
                    g.add(CallEdge {
                        site: CallSite {
                            unit: sik.clone(),
                            network: 0,
                            index: 0,
                        },
                        target: Target::Unknown("no-body".to_owned()),
                        via: CallVia::OpaqueBody,
                    });
                }
                Some(Body::Opaque(b)) => g.add(CallEdge {
                    site: CallSite {
                        unit: sik.clone(),
                        network: 0,
                        index: 0,
                    },
                    target: Target::Unknown(format!("opaque-body:{}", b.reason.as_str())),
                    via: CallVia::OpaqueBody,
                }),
                Some(Body::Networks(nets)) => {
                    for net in nets {
                        g.network(unit, net, scope, types, units);
                    }
                }
            }
        }
        g.recursive = recursion(&g.callees);
        g
    }

    fn network(
        &mut self,
        unit: &Unit,
        net: &lp_ir::Network,
        scope: &GlobalScope,
        types: &TypeTable,
        units: &BTreeMap<Sik, Unit>,
    ) {
        let graph = match &net.content {
            NetworkContent::Graph(g) => Some(g),
            _ => None,
        };
        let mut use_l2 = false;
        for (i, op) in (0_u32..).zip(net.ops.ops.iter()) {
            let site = CallSite {
                unit: unit.sik.clone(),
                network: net.ordinal,
                index: i,
            };
            match &op.kind {
                OpKind::Call { callee, .. } => {
                    let target = match callee {
                        Callee::Unit(s) if units.get(s).is_some_and(|u| is_code(u.kind)) => {
                            Target::Unit(s.clone())
                        }
                        Callee::Unit(s) => {
                            Target::Unknown(format!("callee-not-linked:{}", s.as_str()))
                        }
                        Callee::Unresolved(n) => Target::Unknown(format!("unresolved-callee:{n}")),
                    };
                    self.add(CallEdge {
                        site,
                        target,
                        via: CallVia::Op,
                    });
                }
                OpKind::Opaque { reason, .. } => {
                    if matches!(
                        reason,
                        OpaqueReason::SdGraphicalProvisional | OpaqueReason::ParseFailure
                    ) && graph.is_some()
                    {
                        use_l2 = true;
                    }
                    if let Some(r) = opaque_op_may_call(reason, graph.is_some()) {
                        self.add(CallEdge {
                            site,
                            target: Target::Unknown(r),
                            via: CallVia::OpaqueOp,
                        });
                    }
                }
                _ => {}
            }
        }
        if let (true, Some(g)) = (use_l2, graph) {
            for (i, node) in (0_u32..).zip(g.nodes.iter()) {
                if matches!(node, Node::Call { .. }) {
                    let target = graph_call(unit, node, scope, types);
                    self.add(CallEdge {
                        site: CallSite {
                            unit: unit.sik.clone(),
                            network: net.ordinal,
                            index: i,
                        },
                        target,
                        via: CallVia::Graph,
                    });
                }
            }
        }
    }

    fn add(&mut self, e: CallEdge) {
        match &e.target {
            Target::Unit(callee) => {
                self.callees
                    .entry(e.site.unit.clone())
                    .or_default()
                    .insert(callee.clone());
                self.callers
                    .entry(callee.clone())
                    .or_default()
                    .insert(e.site.unit.clone());
            }
            Target::Unknown(r) => {
                self.unknown
                    .entry(e.site.unit.clone())
                    .or_default()
                    .insert(r.clone());
            }
        }
        self.edges.insert(e);
    }

    /// Units reachable from `roots` (roots included), and whether any of them may call unknown
    /// code.
    pub fn reach<'a>(&self, roots: impl IntoIterator<Item = &'a Sik>) -> (BTreeSet<Sik>, bool) {
        self.reach_until(roots, &BTreeSet::new())
    }

    /// Like [`reach`](Self::reach), but units in `stop` are never entered (a root in `stop` is
    /// still entered). Used for calls of F-runtime group main blocks, which run as their own
    /// task (A-03, `DESIGN_NOTES.md` LM-17).
    pub fn reach_until<'a>(
        &self,
        roots: impl IntoIterator<Item = &'a Sik>,
        stop: &BTreeSet<Sik>,
    ) -> (BTreeSet<Sik>, bool) {
        let mut seen: BTreeSet<Sik> = BTreeSet::new();
        let mut stack: Vec<Sik> = roots.into_iter().cloned().collect();
        let mut unknown = false;
        while let Some(s) = stack.pop() {
            if !seen.insert(s.clone()) {
                continue;
            }
            if self.unknown.contains_key(&s) {
                unknown = true;
            }
            if let Some(cs) = self.callees.get(&s) {
                stack.extend(
                    cs.iter()
                        .filter(|c| !seen.contains(*c) && !stop.contains(*c))
                        .cloned(),
                );
            }
        }
        (seen, unknown)
    }
}

/// Recursive components (Tarjan, iterative): SCCs with more than one unit, or a self-call.
fn recursion(callees: &BTreeMap<Sik, BTreeSet<Sik>>) -> Vec<BTreeSet<Sik>> {
    let nodes: BTreeSet<&Sik> = callees
        .iter()
        .flat_map(|(k, vs)| std::iter::once(k).chain(vs.iter()))
        .collect();
    let index_of: BTreeMap<&Sik, usize> = nodes.iter().enumerate().map(|(i, s)| (*s, i)).collect();
    let names: Vec<&Sik> = nodes.iter().copied().collect();
    let succ: Vec<Vec<usize>> = names
        .iter()
        .map(|s| {
            callees
                .get(*s)
                .map(|vs| vs.iter().filter_map(|v| index_of.get(v).copied()).collect())
                .unwrap_or_default()
        })
        .collect();
    let n = names.len();
    let mut index = vec![usize::MAX; n];
    let mut low = vec![0usize; n];
    let mut on_stack = vec![false; n];
    let mut stack: Vec<usize> = Vec::new();
    let mut next = 0usize;
    let mut out = Vec::new();
    for start in 0..n {
        if index[start] != usize::MAX {
            continue;
        }
        // (node, next successor position)
        let mut work: Vec<(usize, usize)> = vec![(start, 0)];
        while let Some(&mut (v, ref mut pos)) = work.last_mut() {
            if *pos == 0 && index[v] == usize::MAX {
                index[v] = next;
                low[v] = next;
                next += 1;
                stack.push(v);
                on_stack[v] = true;
            }
            if let Some(&w) = succ[v].get(*pos) {
                *pos += 1;
                if index[w] == usize::MAX {
                    work.push((w, 0));
                } else if on_stack[w] {
                    low[v] = low[v].min(index[w]);
                }
                continue;
            }
            work.pop();
            if let Some(&(parent, _)) = work.last() {
                low[parent] = low[parent].min(low[v]);
            }
            if low[v] == index[v] {
                let mut comp = BTreeSet::new();
                while let Some(w) = stack.pop() {
                    on_stack[w] = false;
                    comp.insert(names[w].clone());
                    if w == v {
                        break;
                    }
                }
                let self_loop = succ[v].contains(&v);
                if comp.len() > 1 || self_loop {
                    out.push(comp);
                }
            }
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(n: &str) -> Sik {
        Sik::siemens_unit(&Sik::device("cpu0"), "", n)
    }

    #[test]
    fn tarjan_finds_cycles_and_self_loops() {
        let mut c: BTreeMap<Sik, BTreeSet<Sik>> = BTreeMap::new();
        c.entry(s("a")).or_default().insert(s("b"));
        c.entry(s("b")).or_default().insert(s("c"));
        c.entry(s("c")).or_default().insert(s("a"));
        c.entry(s("c")).or_default().insert(s("d"));
        c.entry(s("d")).or_default().insert(s("d"));
        c.entry(s("e")).or_default().insert(s("a"));
        let r = recursion(&c);
        assert_eq!(r.len(), 2);
        assert!(r.contains(&[s("a"), s("b"), s("c")].into_iter().collect()));
        assert!(r.contains(&[s("d")].into_iter().collect()));
    }

    #[test]
    fn deep_chains_do_not_recurse() {
        let mut c: BTreeMap<Sik, BTreeSet<Sik>> = BTreeMap::new();
        for i in 0..20_000 {
            c.entry(s(&format!("u{i}")))
                .or_default()
                .insert(s(&format!("u{}", i + 1)));
        }
        assert!(recursion(&c).is_empty());
    }
}
