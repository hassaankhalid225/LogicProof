//! Why a slice (or a whole project graph) holds elements only through missing information:
//! one deterministic summary of the widening sources (`ANALYSIS_SPEC.md` §b.2, §d.4, §d.5),
//! so a report can say "incomplete project: N unresolved calls, …" once instead of marking
//! every element "unknown" without a reason (ADR-0024 open condition 3a; `DESIGN_NOTES.md`
//! S-10).
//!
//! The summary explains; it never removes anything from a slice. Each [`Contributor`] is one
//! op (frame-independent, so `ci` and `is` agree) with the widening reason found on it:
//!
//! - widened code nodes: calls of missing blocks or non-code units, opaque ops and bodies,
//!   instructions with unknown or unverified semantics;
//! - `W` edges inside the node set that do not touch the `Top`/`Undef` hubs, attributed to
//!   their code end (source first): variable-index and unknown-address overlaps (with the
//!   location), pointer/unresolved-symbol accesses, unknown callers, undefined temps and the
//!   other reasons of the closed list.
//!
//! Edges at the `Top` hubs are not listed one by one (every read of the project would be a
//! contributor): [`Incompleteness::top`] says the hubs are in the set, and contributors that
//! write `Top` are marked [`Contributor::writes_top`].

use std::collections::BTreeSet;
use std::fmt::Write as _;

use lp_canon::{Object, Value};
use lp_graph::{BitSet, NodeKind, OpRef, ScanDg, WReason};

/// What kind of missing information a contributor is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContributorKind {
    /// A call of a block that is not in the project (or not code): unknown effects (`Top`).
    UnresolvedCall,
    /// An access through a variable array index (AN-05): every element may be meant.
    VariableIndex,
    /// An op whose semantics is not modelled: opaque statement or body, unknown or
    /// unverified instruction, protected or provisional content.
    Opaque,
    /// An access whose target is unknown: pointer, `ANY`/`VARIANT`, unresolved symbol.
    UnknownTarget,
    /// A read of a temp that may be undefined (§b.9).
    UndefinedTemp,
    /// Code entered from unknown code (no resolved caller and not a task).
    UnknownCaller,
    /// Any other reason of the closed `W` list (alias, unknown address, pin direction, …).
    Other,
}

impl ContributorKind {
    /// Every kind, in order.
    pub const ALL: [Self; 7] = [
        Self::UnresolvedCall,
        Self::VariableIndex,
        Self::Opaque,
        Self::UnknownTarget,
        Self::UndefinedTemp,
        Self::UnknownCaller,
        Self::Other,
    ];

    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UnresolvedCall => "unresolved-call",
            Self::VariableIndex => "variable-index",
            Self::Opaque => "opaque",
            Self::UnknownTarget => "unknown-target",
            Self::UndefinedTemp => "undefined-temp",
            Self::UnknownCaller => "unknown-caller",
            Self::Other => "other",
        }
    }

    const fn of_w(r: WReason) -> Self {
        match r {
            WReason::UnknownInstruction
            | WReason::UnverifiedSemantics
            | WReason::KnowHowProtected
            | WReason::SourceProtected
            | WReason::Stl
            | WReason::Graph
            | WReason::Sfc
            | WReason::L5xFbdUnsupported
            | WReason::ParseFailure
            | WReason::UnsupportedStatement
            | WReason::SdGraphicalProvisional
            | WReason::ProvisionalVersion
            | WReason::OpaqueOther
            | WReason::Unclassified => Self::Opaque,
            WReason::PointerTarget | WReason::UnresolvedSymbol => Self::UnknownTarget,
            WReason::VariableIndex => Self::VariableIndex,
            WReason::UndefinedTemp => Self::UndefinedTemp,
            WReason::UnknownCaller => Self::UnknownCaller,
            WReason::UnresolvedAlias
            | WReason::DirectionUnknownPin
            | WReason::UnknownAddress
            | WReason::PartialSlice
            | WReason::CollapsedArray => Self::Other,
        }
    }

    /// The kind of a widened node's reason (`lp-graph` spellings), `None` for hub reasons.
    fn of_widen_reason(r: &str) -> Option<Self> {
        if r.starts_with("unresolved-callee:") || r.starts_with("not-code:") {
            Some(Self::UnresolvedCall)
        } else if r == "top" || r == "undefined-temp" {
            None
        } else if r == "opaque:pointer-target" {
            Some(Self::UnknownTarget)
        } else if r == "unknown-caller" {
            Some(Self::UnknownCaller)
        } else if r == "not-scheduled" {
            // Code no declared task reaches (lp-graph G-19): visible, but whether it runs is
            // UNVERIFIED.
            Some(Self::Other)
        } else {
            Some(Self::Opaque)
        }
    }
}

/// One source of missing information: an op and the reason found on it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Contributor {
    /// Kind.
    pub kind: ContributorKind,
    /// The reason as the graph spells it: a widened node's reason (`unresolved-callee:Name`,
    /// `opaque:stl`, `catalogue-widened`, …) or a `W` reason (`variable-index`, …).
    pub reason: String,
    /// The op.
    pub op: OpRef,
    /// The location concerned, for variable-index and unknown-address overlaps (display
    /// form); empty otherwise.
    pub location: String,
    /// Unit name of the op.
    pub unit_name: String,
    /// Source references of the op (`path:line:col`).
    pub source: Vec<String>,
    /// The op writes `Top`: its unknown effects may reach every read of the project.
    pub writes_top: bool,
}

/// Why elements are reached only through missing information. Deterministic: contributors
/// are sorted and unique, nothing depends on node numbering.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Incompleteness {
    /// The `Top` hubs are in the node set: an unknown write may reach any read (§d.5), so
    /// every element downstream is at best "unknown".
    pub top: bool,
    /// Contributors, sorted by kind, reason, op and location.
    pub contributors: Vec<Contributor>,
}

const fn w_with_location(r: WReason) -> bool {
    matches!(r, WReason::VariableIndex | WReason::UnknownAddress)
}

struct Collector<'g> {
    g: &'g ScanDg,
    top_in: Option<u32>,
    top_out: Option<u32>,
    top_writers: BitSet,
    out: BTreeSet<Contributor>,
}

impl<'g> Collector<'g> {
    fn new(g: &'g ScanDg) -> Self {
        let top_in = g.find(&NodeKind::TopIn);
        let top_out = g.find(&NodeKind::TopOut);
        let mut top_writers = BitSet::new(g.node_count());
        if let Some(h) = top_in {
            for &e in g.in_edges(h) {
                if let Some(edge) = g.edge(e) {
                    top_writers.insert(edge.src as usize);
                }
            }
        }
        Self {
            g,
            top_in,
            top_out,
            top_writers,
            out: BTreeSet::new(),
        }
    }

    fn hub(&self, n: u32) -> bool {
        Some(n) == self.top_in
            || Some(n) == self.top_out
            || matches!(self.g.node(n).map(|x| &x.kind), Some(NodeKind::Undef(_)))
    }

    /// Source references of the op of code node `n` (the op's primary node has them).
    fn source(&self, n: u32) -> Vec<String> {
        let g = self.g;
        let Some(info) = g.node(n) else {
            return Vec::new();
        };
        if !info.source().is_empty() {
            return info.source().to_vec();
        }
        let (frame, net, op) = match &info.kind {
            NodeKind::Param { frame, net, op, .. } | NodeKind::Link { frame, net, op, .. } => {
                (*frame, *net, *op)
            }
            _ => return Vec::new(),
        };
        [
            NodeKind::Op { frame, net, op },
            NodeKind::Br { frame, net, op },
        ]
        .iter()
        .find_map(|k| g.find(k))
        .and_then(|p| g.node(p))
        .map(|x| x.source().to_vec())
        .unwrap_or_default()
    }

    fn add(&mut self, n: u32, kind: ContributorKind, reason: String, location: String) {
        let g = self.g;
        let Some(op) = g.op_ref(n) else { return };
        let unit_name = g
            .frame_of(n)
            .map(|f| f.unit_name.clone())
            .unwrap_or_default();
        // The op's primary node writes `Top` for the whole op (parameter nodes do not).
        let primary = g.node(n).and_then(|x| x.kind.frame()).and_then(|frame| {
            g.find(&NodeKind::Op {
                frame,
                net: op.net,
                op: op.op,
            })
        });
        let writes_top = self.top_writers.contains(n as usize)
            || primary.is_some_and(|p| self.top_writers.contains(p as usize));
        let source = self.source(n);
        self.out.insert(Contributor {
            kind,
            reason,
            op,
            location,
            unit_name,
            source,
            writes_top,
        });
    }

    fn node(&mut self, n: u32) {
        let g = self.g;
        let Some(info) = g.node(n) else { return };
        if !info.widened || g.op_slot(n).is_none() {
            return;
        }
        for r in info.widen_reasons() {
            if let Some(kind) = ContributorKind::of_widen_reason(r) {
                self.add(n, kind, r.clone(), String::new());
            }
        }
    }

    fn edge(&mut self, e: u32) {
        let g = self.g;
        let Some(edge) = g.edge(e) else { return };
        let f = g.flags(edge.flags);
        if f.w == 0 || self.hub(edge.src) || self.hub(edge.dst) {
            return;
        }
        let at = if g.op_slot(edge.src).is_some() {
            edge.src
        } else if g.op_slot(edge.dst).is_some() {
            edge.dst
        } else {
            return;
        };
        // A widened op is listed with its own reason; its unknown effects need no second
        // entry per outgoing edge.
        let widened_at = g.is_widened(at);
        for r in f.w_reasons() {
            let kind = ContributorKind::of_w(r);
            if widened_at
                && matches!(
                    kind,
                    ContributorKind::Opaque | ContributorKind::UnknownTarget
                )
            {
                continue;
            }
            let location = if w_with_location(r) && edge.loc != u32::MAX {
                g.locs().display(edge.loc).to_owned()
            } else {
                String::new()
            };
            self.add(at, kind, r.as_str().to_owned(), location);
        }
    }

    fn finish(self, top: bool) -> Incompleteness {
        Incompleteness {
            top,
            contributors: self.out.into_iter().collect(),
        }
    }
}

impl Incompleteness {
    /// Every source of missing information in the graph (the project-level summary: what
    /// limits any slice of this project).
    pub fn of_graph(g: &ScanDg) -> Self {
        let mut c = Collector::new(g);
        for n in 0..g.node_count() {
            c.node(u32::try_from(n).unwrap_or(u32::MAX));
        }
        for e in 0..g.edge_count() {
            c.edge(u32::try_from(e).unwrap_or(u32::MAX));
        }
        let top = c.top_in.is_some() || c.top_out.is_some();
        c.finish(top)
    }

    /// The sources of missing information inside the node set `nodes` of `g` (a slice):
    /// widened code nodes in the set and `W` edges with both ends in the set.
    pub fn of_nodes(g: &ScanDg, nodes: &BitSet) -> Self {
        Self::of_nodes_in(g, nodes, &Self::w_edges(g))
    }

    /// The indices of the edges of `g` with a `W` flag, ascending: the edges
    /// [`Incompleteness::of_nodes`] looks at. Computed once per graph for
    /// [`Incompleteness::of_nodes_in`].
    pub fn w_edges(g: &ScanDg) -> Vec<u32> {
        (0_u32..)
            .zip(g.edges())
            .filter(|(_, e)| g.flags(e.flags).w != 0)
            .map(|(i, _)| i)
            .collect()
    }

    /// [`Incompleteness::of_nodes`] with the `W`-flagged edges of `g` given
    /// ([`Incompleteness::w_edges`]); the same result.
    pub fn of_nodes_in(g: &ScanDg, nodes: &BitSet, w_edges: &[u32]) -> Self {
        let mut c = Collector::new(g);
        for n in nodes.iter() {
            c.node(u32::try_from(n).unwrap_or(u32::MAX));
        }
        for &i in w_edges {
            let Some(e) = g.edge(i) else { continue };
            if nodes.contains(e.src as usize) && nodes.contains(e.dst as usize) {
                c.edge(i);
            }
        }
        let top = [c.top_in, c.top_out]
            .into_iter()
            .flatten()
            .any(|h| nodes.contains(h as usize));
        c.finish(top)
    }

    /// `true` if nothing is missing.
    pub fn is_complete(&self) -> bool {
        !self.top && self.contributors.is_empty()
    }

    /// Contributors of one kind.
    pub fn of_kind(&self, kind: ContributorKind) -> impl Iterator<Item = &Contributor> {
        self.contributors.iter().filter(move |c| c.kind == kind)
    }

    /// Number of distinct ops per kind (an op with several reasons of one kind counts once).
    pub fn counts(&self) -> Vec<(ContributorKind, usize)> {
        ContributorKind::ALL
            .into_iter()
            .map(|k| {
                let ops: BTreeSet<&OpRef> = self.of_kind(k).map(|c| &c.op).collect();
                (k, ops.len())
            })
            .filter(|(_, n)| *n > 0)
            .collect()
    }

    /// One line, e.g. `incomplete: reaches Top; unresolved-call 3, variable-index 4`, or
    /// `complete` (deterministic).
    pub fn headline(&self) -> String {
        if self.is_complete() {
            return "complete".to_owned();
        }
        let mut parts: Vec<String> = Vec::new();
        if self.top {
            parts.push("reaches Top (unknown writes may reach every read)".to_owned());
        }
        let counts: Vec<String> = self
            .counts()
            .into_iter()
            .map(|(k, n)| format!("{} {n}", k.as_str()))
            .collect();
        if !counts.is_empty() {
            parts.push(counts.join(", "));
        }
        format!("incomplete: {}", parts.join("; "))
    }

    /// Canonical JSON form.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("top", self.top);
        let mut counts = Object::new();
        for (k, n) in self.counts() {
            counts.insert(
                k.as_str(),
                Value::from(u32::try_from(n).unwrap_or(u32::MAX)),
            );
        }
        o.insert("counts", Value::Object(counts));
        o.insert(
            "contributors",
            Value::Array(
                self.contributors
                    .iter()
                    .map(|c| {
                        let mut x = Object::new();
                        x.insert("kind", c.kind.as_str());
                        x.insert("reason", c.reason.as_str());
                        x.insert("unit", c.op.unit.as_str());
                        x.insert("unit_name", c.unit_name.as_str());
                        x.insert("network", c.op.net);
                        x.insert("op", c.op.op);
                        x.insert("location", c.location.as_str());
                        x.insert(
                            "source",
                            Value::Array(
                                c.source.iter().map(|s| Value::from(s.as_str())).collect(),
                            ),
                        );
                        x.insert("writes_top", c.writes_top);
                        Value::Object(x)
                    })
                    .collect(),
            ),
        );
        Value::Object(o)
    }

    /// Text: the headline, then one line per contributor, indented by `indent`.
    pub fn render_text(&self, indent: &str) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "{indent}{}", self.headline());
        for c in &self.contributors {
            let _ = writeln!(
                s,
                "{indent}  [{}] {} n{}/op{} {}{}{}{}",
                c.kind.as_str(),
                c.unit_name,
                c.op.net,
                c.op.op,
                c.reason,
                if c.location.is_empty() {
                    String::new()
                } else {
                    format!(" {}", c.location)
                },
                if c.writes_top { " (writes Top)" } else { "" },
                if c.source.is_empty() {
                    String::new()
                } else {
                    format!(" @{}", c.source.join(";"))
                },
            );
        }
        s
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::many_single_char_names, reason = "tests")]

    use lp_graph::{BitSet, GraphOptions, Mode, ScanDg};
    use lp_intake::{IngestOptions, MemSource};

    use super::{Collector, Incompleteness};

    /// The first version of `Incompleteness::of_nodes`: every edge of the graph looked at.
    fn of_nodes_all_edges(g: &ScanDg, nodes: &BitSet) -> Incompleteness {
        let mut c = Collector::new(g);
        for n in nodes.iter() {
            c.node(u32::try_from(n).unwrap_or(u32::MAX));
        }
        for (i, e) in g.edges().iter().enumerate() {
            if g.flags(e.flags).w != 0
                && nodes.contains(e.src as usize)
                && nodes.contains(e.dst as usize)
            {
                c.edge(u32::try_from(i).unwrap_or(u32::MAX));
            }
        }
        let top = [c.top_in, c.top_out]
            .into_iter()
            .flatten()
            .any(|h| nodes.contains(h as usize));
        c.finish(top)
    }

    // SYNTHETIC program: a missing block (unknown code) and a variable-index write.
    const SRC: &str = "ORGANIZATION_BLOCK \"Main\"\nBEGIN\n  \"D\".a := \"D\".b;\n  \"Vendor_DB\"(inp := \"D\".a, outp => \"D\".m);\n  \"ARR\".a[\"D\".idx] := \"D\".a;\n  \"D\".q := \"D\".m AND \"ARR\".a[3];\n  \"D\".c := \"D\".b OR \"D\".q;\nEND_ORGANIZATION_BLOCK\nDATA_BLOCK \"D\"\nVAR a : Bool; b : Bool; c : Bool; m : Bool; q : Bool; idx : Int; END_VAR\nBEGIN\nEND_DATA_BLOCK\nDATA_BLOCK \"ARR\"\nVAR a : Array[0..7] of Bool; END_VAR\nBEGIN\nEND_DATA_BLOCK\n";

    /// `of_nodes` with the precomputed `W` edges equals the scan of every edge, for many node
    /// sets (IM-25 in lp-impact computes the `W` edges once per graph).
    #[test]
    fn of_nodes_in_equals_the_scan_of_every_edge() {
        let mut m = MemSource::new();
        m.file("main.scl", SRC.as_bytes().to_vec());
        let ing = lp_intake::ingest(&m, &IngestOptions::default());
        let cat = lp_catalog::Catalogue::builtin().unwrap();
        for mode in [Mode::Ci, Mode::Is] {
            let opts = GraphOptions {
                mode,
                ..GraphOptions::default()
            };
            let g = ScanDg::build(&ing.model, cat, &opts, &[]).unwrap();
            let w = Incompleteness::w_edges(&g);
            assert!(!w.is_empty(), "the program has widened edges");
            let n = g.node_count();
            let mut seed = 0x9e37_79b9_u64;
            for k in 0..64 {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                let nodes = match k {
                    0 => BitSet::new(n),
                    1 => {
                        let mut b = BitSet::new(n);
                        b.fill();
                        b
                    }
                    _ => BitSet::from_fn(n, |i| (seed >> (i % 61)) & 1 == 1),
                };
                assert_eq!(
                    Incompleteness::of_nodes_in(&g, &nodes, &w),
                    of_nodes_all_edges(&g, &nodes)
                );
                assert_eq!(
                    Incompleteness::of_nodes(&g, &nodes),
                    of_nodes_all_edges(&g, &nodes)
                );
            }
        }
    }
}
