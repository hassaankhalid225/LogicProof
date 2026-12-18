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
//!
//! An access of a variable-index location `W` also accesses each element location of `W` the
//! program uses (its *pieces*, lp-graph G-23), and every edge of a piece is flagged
//! `W(variable-index)`. The pieces an op reaches through its own access of `W` are listed in
//! one contributor for `W` ([`Contributor::elements`]) instead of one contributor per element
//! (`DESIGN_NOTES.md` S-15, ADR-0061).

use std::collections::{BTreeMap, BTreeSet};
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
    /// form); empty otherwise. For element locations reached through the op's own access of
    /// a variable-index location `W`, this is `W` and the elements are in
    /// [`Contributor::elements`].
    pub location: String,
    /// Unit name of the op.
    pub unit_name: String,
    /// Source references of the op (`path:line:col`).
    pub source: Vec<String>,
    /// The op writes `Top`: its unknown effects may reach every read of the project.
    pub writes_top: bool,
    /// The element locations (pieces, lp-graph G-23) of the variable-index location
    /// [`Contributor::location`] whose flagged edges are in the set, in location order
    /// (display form); empty for every other contributor.
    pub elements: Vec<String>,
}

impl Contributor {
    /// One line of text: `[kind] unit nN/opM reason location (N elements: …) (writes Top)
    /// @source`.
    pub fn render_line(&self) -> String {
        let mut s = format!(
            "[{}] {} n{}/op{} {}",
            self.kind.as_str(),
            self.unit_name,
            self.op.net,
            self.op.op,
            self.reason
        );
        if !self.location.is_empty() {
            let _ = write!(s, " {}", self.location);
        }
        if !self.elements.is_empty() {
            let _ = write!(
                s,
                " ({} element{}: {})",
                self.elements.len(),
                if self.elements.len() == 1 { "" } else { "s" },
                self.elements.join(", ")
            );
        }
        if self.writes_top {
            s.push_str(" (writes Top)");
        }
        if !self.source.is_empty() {
            let _ = write!(s, " @{}", self.source.join(";"));
        }
        s
    }
}

/// A contributor without its elements: the key the collector groups elements under.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    kind: ContributorKind,
    reason: String,
    op: OpRef,
    location: String,
    unit_name: String,
    source: Vec<String>,
    writes_top: bool,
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
    /// Piece → the expanded variable-index locations it is a piece of (lp-graph G-23); empty
    /// when elements are not grouped (the per-element form, a test oracle).
    owners: BTreeMap<u32, Vec<u32>>,
    /// Contributors with the pieces grouped under each.
    out: BTreeMap<Key, BTreeSet<u32>>,
}

impl<'g> Collector<'g> {
    fn new(g: &'g ScanDg) -> Self {
        Self::with_grouping(g, true)
    }

    /// `group = false`: one contributor per element location, as before S-15.
    fn with_grouping(g: &'g ScanDg, group: bool) -> Self {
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
        let mut owners: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for (&w, cs) in g.pieces().iter().filter(|_| group) {
            for &c in cs {
                owners.entry(c).or_default().push(w);
            }
        }
        // Several owners: the one with the smallest display form is taken first (mode-free).
        for ws in owners.values_mut() {
            ws.sort_by(|a, b| {
                g.locs()
                    .display(*a)
                    .cmp(g.locs().display(*b))
                    .then(a.cmp(b))
            });
        }
        Self {
            g,
            top_in,
            top_out,
            top_writers,
            owners,
            out: BTreeMap::new(),
        }
    }

    /// The variable-index location whose expansion at node `at` gave the access of piece `c`
    /// (lp-graph G-23) at the edge's end `at` (`def`: `at` is the edge's source, so the access
    /// there is a definition; else a use): an owner of `c` that `at` itself accesses on that
    /// side (the same step node defines, or uses, the owner, for an op, branch or parameter
    /// node: the expansion added the piece access to that step; the linkage node of the owner
    /// at the same call, for a linkage node). `None` if `c` is no piece or `at` accesses no
    /// owner of it on that side: then the edge's end at `at` is a plain access of the element
    /// (for example `arr[2] := arr[#j]`, whose write of `arr[2]` reaches another op's
    /// variable-index read), listed with its own location.
    fn owner_at(&self, at: u32, c: u32, def: bool) -> Option<u32> {
        let g = self.g;
        let ws = self.owners.get(&c)?;
        let kind = &g.node(at)?.kind;
        ws.iter().copied().find(|&w| match kind {
            NodeKind::Link {
                frame,
                net,
                op,
                input,
                ..
            } => g
                .find(&NodeKind::Link {
                    frame: *frame,
                    net: *net,
                    op: *op,
                    loc: w,
                    input: *input,
                })
                .is_some(),
            _ => if def { g.defs_of(w) } else { g.uses_of(w) }
                .binary_search(&at)
                .is_ok(),
        })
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

    fn add(
        &mut self,
        n: u32,
        kind: ContributorKind,
        reason: String,
        location: String,
        element: Option<u32>,
    ) {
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
        let elements = self
            .out
            .entry(Key {
                kind,
                reason,
                op,
                location,
                unit_name,
                source,
                writes_top,
            })
            .or_default();
        if let Some(c) = element {
            elements.insert(c);
        }
    }

    fn node(&mut self, n: u32) {
        let g = self.g;
        let Some(info) = g.node(n) else { return };
        if !info.widened || g.op_slot(n).is_none() {
            return;
        }
        for r in info.widen_reasons() {
            if let Some(kind) = ContributorKind::of_widen_reason(r) {
                self.add(n, kind, r.clone(), String::new(), None);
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
            let (location, element) = if w_with_location(r) && edge.loc != u32::MAX {
                // S-15: an element reached through the op's own access of `W` is listed
                // under `W`.
                let owner = if r == WReason::VariableIndex {
                    self.owner_at(at, edge.loc, at == edge.src)
                } else {
                    None
                };
                match owner {
                    Some(w) => (g.locs().display(w).to_owned(), Some(edge.loc)),
                    None => (g.locs().display(edge.loc).to_owned(), None),
                }
            } else {
                (String::new(), None)
            };
            self.add(at, kind, r.as_str().to_owned(), location, element);
        }
    }

    fn finish(self, top: bool) -> Incompleteness {
        let g = self.g;
        // Elements in location order (frame-free, so `ci` and `is` agree), then display form.
        let order = |a: &u32, b: &u32| {
            let key = |l: u32| g.locs().key(l).map(|k| &k.loc);
            key(*a)
                .cmp(&key(*b))
                .then_with(|| g.locs().display(*a).cmp(g.locs().display(*b)))
        };
        let contributors = self
            .out
            .into_iter()
            .map(|(k, els)| {
                let mut els: Vec<u32> = els.into_iter().collect();
                els.sort_by(order);
                let mut elements: Vec<String> = els
                    .iter()
                    .map(|&l| g.locs().display(l).to_owned())
                    .collect();
                elements.dedup();
                Contributor {
                    kind: k.kind,
                    reason: k.reason,
                    op: k.op,
                    location: k.location,
                    unit_name: k.unit_name,
                    source: k.source,
                    writes_top: k.writes_top,
                    elements,
                }
            })
            .collect();
        Incompleteness { top, contributors }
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
                        // Only on grouped contributors (S-15), so the others keep their form.
                        if !c.elements.is_empty() {
                            x.insert(
                                "elements",
                                Value::Array(
                                    c.elements.iter().map(|s| Value::from(s.as_str())).collect(),
                                ),
                            );
                        }
                        Value::Object(x)
                    })
                    .collect(),
            ),
        );
        Value::Object(o)
    }

    /// Text: the headline, then one line per contributor ([`Contributor::render_line`]),
    /// indented by `indent`.
    pub fn render_text(&self, indent: &str) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "{indent}{}", self.headline());
        for c in &self.contributors {
            let _ = writeln!(s, "{indent}  {}", c.render_line());
        }
        s
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::many_single_char_names, reason = "tests")]

    use lp_graph::{BitSet, GraphOptions, Mode, ScanDg};
    use lp_intake::{IngestOptions, MemSource};

    use std::collections::BTreeSet;

    use super::{Collector, Contributor, Incompleteness};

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

    /// The per-element form (before S-15) of `of_nodes`.
    fn per_element(g: &ScanDg, nodes: &BitSet) -> Incompleteness {
        let mut c = Collector::with_grouping(g, false);
        for n in nodes.iter() {
            c.node(u32::try_from(n).unwrap_or(u32::MAX));
        }
        for i in Incompleteness::w_edges(g) {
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

    fn same_except_location(a: &Contributor, b: &Contributor) -> bool {
        a.kind == b.kind
            && a.reason == b.reason
            && a.op == b.op
            && a.unit_name == b.unit_name
            && a.source == b.source
            && a.writes_top == b.writes_top
    }

    /// S-15: grouping loses and adds nothing. Every per-element contributor is in the grouped
    /// list, as itself, as the location of a grouped contributor (the access of `W` itself),
    /// or as one of its elements; every grouped contributor's location and elements come from
    /// per-element contributors of the same op and reason, except the location `W` of a
    /// group; `top`, counts and headline are equal.
    fn assert_grouping_is_lossless(grouped: &Incompleteness, flat: &Incompleteness) {
        assert_eq!(grouped.top, flat.top);
        assert_eq!(grouped.counts(), flat.counts());
        assert_eq!(grouped.headline(), flat.headline());
        let sorted = grouped.contributors.windows(2).all(|w| w[0] < w[1]);
        assert!(sorted, "sorted and unique");
        for f in &flat.contributors {
            let found = grouped.contributors.iter().any(|c| {
                same_except_location(c, f)
                    && (c.location == f.location || c.elements.contains(&f.location))
            });
            assert!(found, "lost: {}", f.render_line());
        }
        for c in &grouped.contributors {
            let line = c.render_line();
            if c.elements.is_empty() {
                assert!(flat.contributors.contains(c), "added: {line}");
                continue;
            }
            let mut els = c.elements.clone();
            els.sort();
            els.dedup();
            assert_eq!(els.len(), c.elements.len(), "unique elements: {line}");
            for e in &c.elements {
                let from = flat
                    .contributors
                    .iter()
                    .any(|f| same_except_location(c, f) && &f.location == e);
                assert!(from, "element without a flat contributor: {line}");
            }
        }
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

    // SYNTHETIC program for S-15: variable-index writes and reads (in a block and in a called
    // function, so linkage nodes carry pieces too), plain element accesses, a struct array.
    const PIECES: &str = "ORGANIZATION_BLOCK \"Main\"\nBEGIN\n  \"ARR\".a[\"D\".idx] := \"D\".a;\n  \"ARR\".a[2] := \"D\".b;\n  \"D\".q := \"ARR\".a[2] AND \"ARR\".a[10] AND \"ARR\".a[\"D\".j];\n  \"Fill\"();\n  \"D\".c := \"ARR\".a[3] OR \"ARR\".s[1].x;\n  \"ARR\".s[\"D\".j].x := \"D\".c;\n  \"D\".m := \"ARR\".s[4].x AND \"ARR\".s[\"D\".idx].y;\n  \"Vendor_DB\"(inp := \"D\".q);\nEND_ORGANIZATION_BLOCK\nFUNCTION \"Fill\" : Void\nBEGIN\n  \"ARR\".a[\"D\".k] := \"D\".b;\nEND_FUNCTION\nDATA_BLOCK \"D\"\nVAR a : Bool; b : Bool; c : Bool; m : Bool; q : Bool; idx : Int; j : Int; k : Int; END_VAR\nBEGIN\nEND_DATA_BLOCK\nTYPE \"P\"\nSTRUCT x : Bool; y : Bool; END_STRUCT\nEND_TYPE\nDATA_BLOCK \"ARR\"\nVAR a : Array[0..15] of Bool; s : Array[0..7] of \"P\"; END_VAR\nBEGIN\nEND_DATA_BLOCK\n";

    /// S-15 property: for many node sets in both modes, the grouped summary equals the
    /// per-element one up to grouping (nothing lost, nothing added), and it groups something.
    #[test]
    fn grouping_elements_loses_nothing() {
        let mut m = MemSource::new();
        m.file("main.scl", PIECES.as_bytes().to_vec());
        let ing = lp_intake::ingest(&m, &IngestOptions::default());
        let cat = lp_catalog::Catalogue::builtin().unwrap();
        for mode in [Mode::Ci, Mode::Is] {
            let opts = GraphOptions {
                mode,
                ..GraphOptions::default()
            };
            let g = ScanDg::build(&ing.model, cat, &opts, &[]).unwrap();
            assert!(!g.pieces().is_empty(), "the program has expanded locations");
            let n = g.node_count();
            let mut grouped_some = BTreeSet::new();
            let mut seed = 0x2545_f491_u64;
            for k in 0..64 {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                let nodes = match k {
                    0 => BitSet::new(n),
                    1 => {
                        let mut b = BitSet::new(n);
                        b.fill();
                        b
                    }
                    _ => BitSet::from_fn(n, |i| (seed >> (i % 59)) & 1 == 1),
                };
                let grouped = Incompleteness::of_nodes(&g, &nodes);
                assert_grouping_is_lossless(&grouped, &per_element(&g, &nodes));
                for c in grouped
                    .contributors
                    .iter()
                    .filter(|c| !c.elements.is_empty())
                {
                    grouped_some.insert(c.location.clone());
                }
            }
            assert!(
                grouped_some.len() >= 2,
                "{mode:?}: grouped locations {grouped_some:?}"
            );
            let all = Incompleteness::of_graph(&g);
            let mut full = BitSet::new(n);
            full.fill();
            assert_grouping_is_lossless(&all, &per_element(&g, &full));
        }
    }
}
