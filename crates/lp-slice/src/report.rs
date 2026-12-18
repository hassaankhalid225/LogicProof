//! The result of slicing one criterion, in a canonical, graph-independent form.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use lp_canon::{Object, Value};
use lp_graph::{BitSet, ExtClass, NodeKind, OpRef, ScanDg};

use crate::criterion::Criterion;
use crate::incomplete::Incompleteness;
use crate::reach::{Direction, Tier, tiers};
use crate::witness::{Cost, WitnessTree, render};
use crate::{direction, seeds};

fn int(n: usize) -> Value {
    Value::from(u32::try_from(n).unwrap_or(u32::MAX))
}

fn strs(v: &[String]) -> Value {
    Value::Array(v.iter().map(|s| Value::from(s.as_str())).collect())
}

/// One op of a slice (all its frames and parameter nodes folded).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpLine {
    /// The op.
    pub op: OpRef,
    /// Unit name.
    pub unit_name: String,
    /// Best tier on which any node of the op is reached.
    pub tier: Tier,
    /// The op is in an F-unit.
    pub f_unit: bool,
    /// Source references.
    pub source: Vec<String>,
}

/// Node counts per tier (cumulative: a node reached on `fine` counts in every tier).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TierCounts {
    /// Every node in the slice.
    pub all: usize,
    /// Without `W` edges and widened nodes.
    pub unwidened: usize,
    /// Also without `M`.
    pub unmerged: usize,
    /// Also without `K`.
    pub fine: usize,
}

/// Value sources in a slice.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Sources {
    /// Process-image inputs (`In`).
    pub inputs: Vec<String>,
    /// External writers, declared writable.
    pub ext_writable: Vec<String>,
    /// External writers, writability unknown.
    pub ext_unknown: Vec<String>,
    /// Undefined temp sources.
    pub undefined: Vec<String>,
    /// `Top` hubs (pointer/unknown accesses).
    pub top: Vec<String>,
    /// Timers read `Clock`.
    pub clock: bool,
    /// Process-image outputs (`Out`) in the slice.
    pub outputs: Vec<String>,
}

/// A witness path to one node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WitnessLine {
    /// Target node label.
    pub target: String,
    /// Path cost (§g.5).
    pub cost: Cost,
    /// Rendered path (data-flow order).
    pub path: Vec<String>,
}

/// `ci+refine` outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refine {
    /// The `ci` slice depended on an `M` edge, so the `is` graph was used.
    pub triggered: bool,
    /// Ops in the `ci` slice.
    pub ci_ops: usize,
    /// Ops in the `is` slice (projected).
    pub is_ops: usize,
    /// AN-03 held (`π(is) ⊆ ci`). If not, the `ci` slice is reported.
    pub projection_ok: bool,
    /// The `is` graph was refused as too large (`analysis.max_counted_nodes`, ADR-0059), so the
    /// `ci` slice is reported. Written to JSON only when set.
    pub is_refused: bool,
}

/// The slice of one criterion.
#[derive(Debug, Clone)]
pub struct SliceReport {
    /// The criterion.
    pub criterion: Criterion,
    /// Requested mode (`ci`, `is`, `ci+refine`).
    pub requested_mode: String,
    /// Graph mode used.
    pub graph_mode: &'static str,
    /// Direction.
    pub direction: Direction,
    /// Number of seed nodes.
    pub seeds: usize,
    /// Criterion locations with no seed.
    pub unmatched: Vec<String>,
    /// Node counts per tier.
    pub tiers: TierCounts,
    /// Ops in the slice, sorted.
    pub ops: Vec<OpLine>,
    /// Flags on edges inside the slice: `W(..)`/`M(..)`/`K(..)` → count.
    pub flags: BTreeMap<String, usize>,
    /// Widened nodes in the slice with reasons.
    pub widened: Vec<(String, Vec<String>)>,
    /// Value sources.
    pub sources: Sources,
    /// Witness paths: backward to inputs, writable external writers and widened nodes;
    /// forward to outputs and widened nodes.
    pub witnesses: Vec<WitnessLine>,
    /// `ci+refine` outcome.
    pub refine: Option<Refine>,
    /// Why parts of the slice are reached only through missing information (unresolved
    /// calls, variable indices, opaque ops, `Top`), said once for the slice.
    pub incompleteness: Incompleteness,
    nodes: BitSet,
}

impl SliceReport {
    /// Slices `c` in `g`.
    #[allow(
        clippy::too_many_lines,
        clippy::many_single_char_names,
        reason = "assembles every section of the report; names follow the spec notation"
    )]
    pub fn compute(g: &ScanDg, c: &Criterion, requested: &str) -> Self {
        let s = seeds(g, c);
        let best = tiers(g, &s.seeds, direction(c.kind));
        Self::from_tiers(g, c, requested, s, &best)
    }

    /// The report of `c` in `g` from its seeds and node tiers (as [`seeds`] and
    /// [`crate::tiers`] compute them), so a caller that already has them does not slice twice.
    #[allow(
        clippy::too_many_lines,
        clippy::many_single_char_names,
        reason = "assembles every section of the report; names follow the spec notation"
    )]
    pub(crate) fn from_tiers(
        g: &ScanDg,
        c: &Criterion,
        requested: &str,
        s: crate::Seeds,
        best: &[Option<Tier>],
    ) -> Self {
        let dir = direction(c.kind);
        let mut nodes = BitSet::new(g.node_count());
        let mut counts = TierCounts::default();
        for (i, t) in best.iter().enumerate() {
            let Some(t) = t else { continue };
            nodes.insert(i);
            counts.all += 1;
            if *t >= Tier::Unwidened {
                counts.unwidened += 1;
            }
            if *t >= Tier::Unmerged {
                counts.unmerged += 1;
            }
            if *t >= Tier::Fine {
                counts.fine += 1;
            }
        }
        // Ops (keyed by `(unit rank, network, op)`: the order of `OpRef`).
        let mut ops: BTreeMap<(u32, u32, u32), (OpLine, BTreeSet<&str>)> = BTreeMap::new();
        for n in nodes.iter() {
            let n32 = u32::try_from(n).unwrap_or(u32::MAX);
            let Some(slot) = g.op_slot(n32) else { continue };
            let Some(unit) = g.op_unit(slot.0) else {
                continue;
            };
            let tier = best[n].unwrap_or(Tier::All);
            let (line, src) = ops.entry(slot).or_insert_with(|| {
                let fr = g.frame_of(n32);
                (
                    OpLine {
                        op: OpRef {
                            unit: unit.clone(),
                            net: slot.1,
                            op: slot.2,
                        },
                        unit_name: fr.map(|f| f.unit_name.clone()).unwrap_or_default(),
                        tier,
                        f_unit: fr.is_some_and(|f| f.f_unit),
                        source: Vec::new(),
                    },
                    BTreeSet::new(),
                )
            });
            if tier > line.tier {
                line.tier = tier;
            }
            if let Some(x) = g.node(n32) {
                src.extend(x.source().iter().map(String::as_str));
            }
        }
        let ops: Vec<OpLine> = ops
            .into_values()
            .map(|(mut line, src)| {
                line.source = src.into_iter().map(str::to_owned).collect();
                line
            })
            .collect();
        // Flags on edges inside the slice: counted per interned flag set, then spelled.
        let mut per_set: Vec<usize> = vec![0; g.flag_sets().len()];
        for e in g.edges() {
            if !nodes.contains(e.src as usize) || !nodes.contains(e.dst as usize) {
                continue;
            }
            if let Some(c) = per_set.get_mut(e.flags as usize) {
                *c += 1;
            }
        }
        let mut flags: BTreeMap<String, usize> = BTreeMap::new();
        for (i, &count) in per_set.iter().enumerate() {
            if count == 0 {
                continue;
            }
            let f = g.flags(u32::try_from(i).unwrap_or(u32::MAX));
            for r in f.w_reasons() {
                *flags.entry(format!("W({})", r.as_str())).or_default() += count;
            }
            for r in f.m_reasons() {
                *flags.entry(format!("M({})", r.as_str())).or_default() += count;
            }
            for k in &f.k {
                *flags.entry(format!("K({k})")).or_default() += count;
            }
        }
        // Widened nodes, sources and witnesses.
        let mut widened = Vec::new();
        let mut sources = Sources::default();
        let mut wit_targets: BTreeSet<u32> = BTreeSet::new();
        for n in nodes.iter() {
            let n32 = u32::try_from(n).unwrap_or(u32::MAX);
            let Some(info) = g.node(n32) else { continue };
            if info.widened {
                widened.push((g.node_label(n32), info.widen_reasons().to_vec()));
                wit_targets.insert(n32);
            }
            match &info.kind {
                NodeKind::In(_) => {
                    sources.inputs.push(g.node_label(n32));
                    if dir == Direction::Backward {
                        wit_targets.insert(n32);
                    }
                }
                NodeKind::Out(_) => {
                    sources.outputs.push(g.node_label(n32));
                    if dir == Direction::Forward {
                        wit_targets.insert(n32);
                    }
                }
                NodeKind::Ext(l) => {
                    let w = g.locs().info(*l).map_or(ExtClass::Unknown, |i| i.ext);
                    // Witnesses only for writable external writers: without HMI facts every
                    // global is "writability unknown", and a path per such source made
                    // reports of large slices cost gigabytes (S-03 scale run). Unknown ones
                    // are listed; a path to any node is available from `WitnessTree`.
                    if w == ExtClass::Writable {
                        sources.ext_writable.push(g.node_label(n32));
                        if dir == Direction::Backward {
                            wit_targets.insert(n32);
                        }
                    } else {
                        sources.ext_unknown.push(g.node_label(n32));
                    }
                }
                NodeKind::Undef(_) => sources.undefined.push(g.node_label(n32)),
                NodeKind::TopIn | NodeKind::TopOut => sources.top.push(g.node_label(n32)),
                NodeKind::Clock => sources.clock = true,
                _ => {}
            }
        }
        // The shortest-path search stops once every target is settled: their paths are the
        // ones a full search gives (`WitnessTree::new_for`).
        let tree = WitnessTree::new_for(g, &s.seeds, dir, &wit_targets);
        let mut witnesses = Vec::new();
        for t in wit_targets {
            let (Some(cost), Some(hops)) = (tree.cost(t), tree.path(g, t)) else {
                continue;
            };
            let start = match dir {
                Direction::Backward => t,
                Direction::Forward => hops.first().map_or(t, |h| h.src),
            };
            witnesses.push(WitnessLine {
                target: g.node_label(t),
                cost,
                path: render(g, start, &hops),
            });
        }
        let incompleteness = Incompleteness::of_nodes(g, &nodes);
        Self {
            criterion: c.clone(),
            requested_mode: requested.to_owned(),
            graph_mode: g.mode().as_str(),
            direction: dir,
            seeds: s.seeds.len(),
            unmatched: s.unmatched,
            tiers: counts,
            ops,
            flags,
            widened,
            sources,
            witnesses,
            refine: None,
            incompleteness,
            nodes,
        }
    }

    /// The node set (indices of the graph it was computed on).
    pub const fn node_set(&self) -> &BitSet {
        &self.nodes
    }

    /// Ops reached on at least `tier`.
    pub fn ops_at(&self, tier: Tier) -> BTreeSet<OpRef> {
        self.ops
            .iter()
            .filter(|o| o.tier >= tier)
            .map(|o| o.op.clone())
            .collect()
    }

    /// Canonical JSON form (deterministic; no times, no paths of this machine).
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("criterion", self.criterion.to_value());
        o.insert("mode", self.requested_mode.as_str());
        o.insert("graph_mode", self.graph_mode);
        o.insert("direction", self.direction.as_str());
        o.insert("seeds", int(self.seeds));
        o.insert("unmatched", strs(&self.unmatched));
        let mut t = Object::new();
        t.insert("all", int(self.tiers.all));
        t.insert("unwidened", int(self.tiers.unwidened));
        t.insert("unmerged", int(self.tiers.unmerged));
        t.insert("fine", int(self.tiers.fine));
        o.insert("tiers", Value::Object(t));
        o.insert(
            "ops",
            Value::Array(
                self.ops
                    .iter()
                    .map(|l| {
                        let mut x = Object::new();
                        x.insert("unit", l.op.unit.as_str());
                        x.insert("unit_name", l.unit_name.as_str());
                        x.insert("network", l.op.net);
                        x.insert("op", l.op.op);
                        x.insert("tier", l.tier.as_str());
                        x.insert("f_unit", l.f_unit);
                        x.insert("source", strs(&l.source));
                        Value::Object(x)
                    })
                    .collect(),
            ),
        );
        let mut fl = Object::new();
        for (k, v) in &self.flags {
            fl.insert(k.as_str(), int(*v));
        }
        o.insert("flags", Value::Object(fl));
        o.insert(
            "widened",
            Value::Array(
                self.widened
                    .iter()
                    .map(|(n, r)| {
                        let mut x = Object::new();
                        x.insert("node", n.as_str());
                        x.insert("reasons", strs(r));
                        Value::Object(x)
                    })
                    .collect(),
            ),
        );
        let mut s = Object::new();
        s.insert("inputs", strs(&self.sources.inputs));
        s.insert("ext_writable", strs(&self.sources.ext_writable));
        s.insert("ext_writability_unknown", strs(&self.sources.ext_unknown));
        s.insert("undefined", strs(&self.sources.undefined));
        s.insert("top", strs(&self.sources.top));
        s.insert("clock", self.sources.clock);
        s.insert("outputs", strs(&self.sources.outputs));
        o.insert("sources", Value::Object(s));
        o.insert(
            "witnesses",
            Value::Array(
                self.witnesses
                    .iter()
                    .map(|w| {
                        let mut x = Object::new();
                        x.insert("target", w.target.as_str());
                        x.insert(
                            "cost",
                            Value::Array(w.cost.iter().map(|c| Value::from(*c)).collect()),
                        );
                        x.insert("path", strs(&w.path));
                        Value::Object(x)
                    })
                    .collect(),
            ),
        );
        o.insert("incompleteness", self.incompleteness.to_value());
        if let Some(r) = &self.refine {
            let mut x = Object::new();
            x.insert("triggered", r.triggered);
            x.insert("ci_ops", int(r.ci_ops));
            x.insert("is_ops", int(r.is_ops));
            x.insert("projection_ok", r.projection_ok);
            if r.is_refused {
                x.insert("is_refused", true);
            }
            o.insert("refine", Value::Object(x));
        }
        Value::Object(o)
    }

    /// Human-readable text (deterministic).
    pub fn render_text(&self, with_witnesses: bool) -> String {
        let mut s = String::new();
        let locs: Vec<String> = self
            .criterion
            .locations
            .iter()
            .map(lp_model::model::fmt_location)
            .collect();
        let _ = writeln!(
            s,
            "criterion {} ({}) {}: {}",
            self.criterion.id,
            self.criterion.kind.as_str(),
            self.direction.as_str(),
            locs.join(", ")
        );
        let _ = writeln!(
            s,
            "  mode {} (graph {}), seeds {}, nodes {} (unwidened {}, unmerged {}, precise {})",
            self.requested_mode,
            self.graph_mode,
            self.seeds,
            self.tiers.all,
            self.tiers.unwidened,
            self.tiers.unmerged,
            self.tiers.fine
        );
        if let Some(r) = &self.refine {
            let _ = writeln!(
                s,
                "  refine: {} (ci ops {}, is ops {}{})",
                if r.triggered { "is used" } else { "not needed" },
                r.ci_ops,
                r.is_ops,
                if r.is_refused {
                    "; is graph over the size limit (analysis.max_counted_nodes), ci slice kept"
                } else if r.projection_ok {
                    ""
                } else {
                    "; AN-03 failed, ci slice kept"
                }
            );
        }
        for u in &self.unmatched {
            let _ = writeln!(s, "  NOTE no node for criterion location {u}");
        }
        if !self.incompleteness.is_complete() {
            s.push_str(&self.incompleteness.render_text("  "));
        }
        let _ = writeln!(s, "  ops ({}):", self.ops.len());
        for l in &self.ops {
            let _ = writeln!(
                s,
                "    [{}] {}{} n{}/op{} {}",
                l.tier.as_str(),
                l.unit_name,
                if l.f_unit { " (F)" } else { "" },
                l.op.net,
                l.op.op,
                l.source.join(";")
            );
        }
        if !self.flags.is_empty() {
            let f: Vec<String> = self.flags.iter().map(|(k, v)| format!("{k}={v}")).collect();
            let _ = writeln!(s, "  edge flags: {}", f.join(" "));
        }
        for (n, r) in &self.widened {
            let _ = writeln!(s, "  widened: {n} ({})", r.join(", "));
        }
        let src = &self.sources;
        for (title, v) in [
            ("input", &src.inputs),
            ("external writer (writable)", &src.ext_writable),
            ("external writer (writability unknown)", &src.ext_unknown),
            ("undefined temp", &src.undefined),
            ("unknown access (Top)", &src.top),
            ("output", &src.outputs),
        ] {
            if !v.is_empty() {
                let _ = writeln!(s, "  {title}: {}", v.join(", "));
            }
        }
        if with_witnesses {
            for w in &self.witnesses {
                let _ = writeln!(s, "  witness for {}:", w.target);
                for p in &w.path {
                    let _ = writeln!(s, "    {p}");
                }
            }
        }
        s
    }
}
