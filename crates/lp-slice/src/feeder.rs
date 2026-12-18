//! Standard-to-safety feeder trace (`ANALYSIS_SPEC.md` §c.3, §e; F-031, FR-031).
//!
//! `B` is the set of non-safety global locations read by ops of F-units. For each `b ∈ B`,
//! `Feed(b) = Back(G, K4(b))` with `K4(b)` the F-unit read ops of `b`, seeded at the
//! dependences that carry `b` into those ops (not at the ops' other operands; S-06). The trace lists the
//! upstream writers in standard units, external write paths (writable / writability unknown),
//! physical inputs and opaque contributors, with a witness path (§g.5) per writer and per
//! writable external path.
//!
//! **Parameter boundary (decision, `DESIGN_NOTES.md` S-07).** Standard data can also reach
//! safety code as an actual parameter of a call from a standard unit to an F-unit. When the
//! actual is a caller-local value (a temp, an FC formal), it has no global location, so it
//! cannot be a location of a [`crate::Criterion`]. The trace adds one entry per such call
//! parameter, seeded at the `Ai(c, p)` node itself; criteria stay frame-free.
//!
//! The RC-xx rule checks of §e.3 belong to `lp-rules` and are not computed here.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use lp_canon::{Object, Value};
use lp_graph::{ExtClass, NodeKind, ScanDg};

use crate::reach::{Direction, Seed, Tier, reach};
use crate::witness::{WitnessTree, render};

fn strs(v: &[String]) -> Value {
    Value::Array(v.iter().map(|s| Value::from(s.as_str())).collect())
}

/// An upstream writer of a boundary location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Writer {
    /// Node label.
    pub node: String,
    /// Unit name.
    pub unit: String,
    /// Contexts (tasks) that run it.
    pub contexts: Vec<String>,
    /// Witness path to the F-unit read (data-flow order).
    pub witness: Vec<String>,
}

/// The feeder trace of one boundary location (or call parameter).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeederEntry {
    /// Location display form, or `call parameter` label.
    pub boundary: String,
    /// `tag`, `db`, `instance`, `other` or `parameter`.
    pub class: &'static str,
    /// F-unit read ops.
    pub reads: Vec<String>,
    /// Writers in standard units.
    pub writers: Vec<Writer>,
    /// External write paths, declared writable (with witness).
    pub ext_writable: Vec<(String, Vec<String>)>,
    /// External write paths, writability unknown.
    pub ext_unknown: Vec<String>,
    /// Physical inputs.
    pub inputs: Vec<String>,
    /// Opaque contributors with reasons.
    pub opaque: Vec<(String, Vec<String>)>,
}

/// The feeder trace of a project.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FeederTrace {
    /// AN-02: reasons `B` is incomplete (F-unit reads of `Top`).
    pub incomplete: Vec<String>,
    /// One entry per boundary location, then per boundary call parameter.
    pub entries: Vec<FeederEntry>,
}

fn class_of(g: &ScanDg, l: u32) -> &'static str {
    let Some(k) = g.locs().key(l) else {
        return "other";
    };
    match &k.loc.root {
        lp_ir::Root::Decl { .. } => "tag",
        lp_ir::Root::Db { .. } => "db",
        lp_ir::Root::InstT { .. } | lp_ir::Root::Inst { .. } => "instance",
        _ => "other",
    }
}

fn entry(
    g: &ScanDg,
    boundary: String,
    class: &'static str,
    reads: &[u32],
    pairs: &[(u32, u32)],
) -> FeederEntry {
    let into_read: BTreeMap<u32, u32> = pairs.iter().map(|&(s, r)| (s, r)).rev().collect();
    let seeds: Vec<Seed> = pairs
        .iter()
        .map(|&(n, _)| Seed {
            node: n,
            tier: Tier::Fine,
        })
        .collect();
    let read_set: BTreeSet<u32> = reads.iter().copied().collect();
    let feed = reach(g, &seeds, Direction::Backward, Tier::All);
    let tree = WitnessTree::new(g, &seeds, Direction::Backward);
    let path = |n: u32| -> Vec<String> {
        let Some(h) = tree.path(g, n) else {
            return Vec::new();
        };
        let mut lines = render(g, n, &h);
        let last = h.last().map_or(n, |x| x.dst);
        if let Some(&r) = into_read.get(&last)
            && r != last
        {
            lines.push(format!("  --read--> {}", g.node_label(r)));
        }
        lines
    };
    let mut e = FeederEntry {
        boundary,
        class,
        reads: reads.iter().map(|&n| g.node_label(n)).collect(),
        writers: Vec::new(),
        ext_writable: Vec::new(),
        ext_unknown: Vec::new(),
        inputs: Vec::new(),
        opaque: Vec::new(),
    };
    for n in feed.iter() {
        let n = u32::try_from(n).unwrap_or(u32::MAX);
        let Some(info) = g.node(n) else { continue };
        if info.widened {
            e.opaque
                .push((g.node_label(n), info.widen_reasons().to_vec()));
        }
        match &info.kind {
            NodeKind::Op { .. } | NodeKind::Param { .. }
                if info.defines && !g.in_f_unit(n) && !read_set.contains(&n) =>
            {
                let fr = g.frame_of(n);
                e.writers.push(Writer {
                    node: g.node_label(n),
                    unit: fr.map(|f| f.unit_name.clone()).unwrap_or_default(),
                    contexts: fr
                        .map(|f| {
                            f.contexts
                                .iter()
                                .filter_map(|c| g.contexts().get(*c as usize))
                                .map(|c| c.sik.as_str().to_owned())
                                .collect()
                        })
                        .unwrap_or_default(),
                    witness: path(n),
                });
            }
            NodeKind::Ext(l) => {
                if g.locs()
                    .info(*l)
                    .is_some_and(|i| i.ext == ExtClass::Writable)
                {
                    e.ext_writable.push((g.node_label(n), path(n)));
                } else {
                    e.ext_unknown.push(g.node_label(n));
                }
            }
            NodeKind::In(_) => e.inputs.push(g.node_label(n)),
            _ => {}
        }
    }
    e
}

/// One boundary of the trace, before its entry is computed.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Boundary {
    /// A non-safety global location read in F-units, with its F-unit read nodes.
    Location { loc: u32, reads: Vec<u32> },
    /// An `Ai` parameter node of a call from a standard unit to an F-unit.
    Parameter(u32),
}

/// The feeder trace before its entries are computed (`DESIGN_NOTES.md` S-14): the AN-02
/// reasons and the list of boundaries, both cheap. [`Feeders::entries`] computes the entries
/// one at a time, in trace order, so a caller can write each entry and drop it; collecting
/// them gives exactly [`trace`]. Holds no reference to the graph: pass the same graph to
/// [`Feeders::entries`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Feeders {
    incomplete: Vec<String>,
    boundaries: Vec<Boundary>,
}

impl Feeders {
    /// The boundaries of `g` and the AN-02 reasons.
    pub fn new(g: &ScanDg) -> Self {
        let mut out = Self::default();
        // AN-02.
        for (i, n) in (0_u32..).zip(g.nodes()) {
            if n.reads_top && g.in_f_unit(i) {
                out.incomplete.push(format!(
                    "{} reads an unknown location (Top); B may be incomplete",
                    g.node_label(i)
                ));
            }
        }
        // B: non-safety global locations read in F-units.
        for (l, key) in g.locs().iter() {
            if key.frame.is_some() {
                continue;
            }
            let Some(info) = g.locs().info(l) else {
                continue;
            };
            if info.safety == lp_ir::SafetyClass::Safety
                || matches!(key.loc.root, lp_ir::Root::Pseudo { .. })
            {
                continue;
            }
            let reads: Vec<u32> = g
                .uses_of(l)
                .iter()
                .copied()
                .filter(|&n| g.in_f_unit(n))
                .collect();
            if reads.is_empty() {
                continue;
            }
            out.boundaries.push(Boundary::Location { loc: l, reads });
        }
        // Boundary call parameters: standard caller → F-unit callee.
        let mut params: BTreeSet<u32> = BTreeSet::new();
        for (i, n) in (0_u32..).zip(g.nodes()) {
            if let NodeKind::Param {
                frame,
                net,
                op,
                input: true,
                ..
            } = &n.kind
            {
                let Some(fr) = g.frames().get(*frame as usize) else {
                    continue;
                };
                let callee_f = fr
                    .calls
                    .get(&(*net, *op))
                    .and_then(|t| g.frames().get(*t as usize))
                    .is_some_and(|t| t.f_unit);
                if !fr.f_unit && callee_f {
                    params.insert(i);
                }
            }
        }
        out.boundaries
            .extend(params.into_iter().map(Boundary::Parameter));
        out.incomplete.sort();
        out.incomplete.dedup();
        out
    }

    /// AN-02: reasons `B` is incomplete (sorted, unique), as [`FeederTrace::incomplete`].
    pub fn incomplete(&self) -> &[String] {
        &self.incomplete
    }

    /// The number of entries [`Feeders::entries`] yields.
    pub fn len(&self) -> usize {
        self.boundaries.len()
    }

    /// `true` if there is no boundary.
    pub fn is_empty(&self) -> bool {
        self.boundaries.is_empty()
    }

    /// The entries in trace order, each computed when it is asked for. `g` must be the
    /// graph given to [`Feeders::new`].
    pub fn entries<'a>(&'a self, g: &'a ScanDg) -> impl Iterator<Item = FeederEntry> + 'a {
        self.boundaries.iter().map(move |b| match b {
            Boundary::Location { loc, reads } => {
                let pairs = crate::value_sources_at_reads(g, *loc, *loc);
                let display = g
                    .locs()
                    .info(*loc)
                    .map(|i| i.display.clone())
                    .unwrap_or_default();
                entry(g, display, class_of(g, *loc), reads, &pairs)
            }
            Boundary::Parameter(p) => entry(
                g,
                format!("call parameter {}", g.node_label(*p)),
                "parameter",
                &[*p],
                &[(*p, *p)],
            ),
        })
    }

    /// Every entry collected: the whole trace in memory (tests and small projects; the CLI
    /// streams [`Feeders::entries`] instead).
    pub fn collect(&self, g: &ScanDg) -> FeederTrace {
        FeederTrace {
            incomplete: self.incomplete.clone(),
            entries: self.entries(g).collect(),
        }
    }
}

/// Computes the feeder trace of every boundary location and boundary call parameter.
pub fn trace(g: &ScanDg) -> FeederTrace {
    Feeders::new(g).collect(g)
}

fn writer_value(w: &Writer) -> Value {
    let mut y = Object::new();
    y.insert("node", w.node.as_str());
    y.insert("unit", w.unit.as_str());
    y.insert("contexts", strs(&w.contexts));
    y.insert("witness", strs(&w.witness));
    Value::Object(y)
}

impl FeederEntry {
    /// Canonical JSON form of one entry (an element of `entries` in [`FeederTrace::to_value`]).
    pub fn to_value(&self) -> Value {
        let mut x = Object::new();
        x.insert("boundary", self.boundary.as_str());
        x.insert("class", self.class);
        x.insert("reads", strs(&self.reads));
        x.insert(
            "writers",
            Value::Array(self.writers.iter().map(writer_value).collect()),
        );
        x.insert(
            "ext_writable",
            Value::Array(
                self.ext_writable
                    .iter()
                    .map(|(n, w)| {
                        let mut y = Object::new();
                        y.insert("node", n.as_str());
                        y.insert("witness", strs(w));
                        Value::Object(y)
                    })
                    .collect(),
            ),
        );
        x.insert("ext_writability_unknown", strs(&self.ext_unknown));
        x.insert("inputs", strs(&self.inputs));
        x.insert(
            "opaque",
            Value::Array(
                self.opaque
                    .iter()
                    .map(|(n, r)| {
                        let mut y = Object::new();
                        y.insert("node", n.as_str());
                        y.insert("reasons", strs(r));
                        Value::Object(y)
                    })
                    .collect(),
            ),
        );
        Value::Object(x)
    }

    /// The text of one entry (part of [`FeederTrace::render_text`]).
    pub fn render_text(&self, with_witnesses: bool) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "{} [{}]", self.boundary, self.class);
        for r in &self.reads {
            let _ = writeln!(s, "  read by {r}");
        }
        for w in &self.writers {
            let _ = writeln!(
                s,
                "  writer {} (unit {}; {})",
                w.node,
                w.unit,
                w.contexts.join(", ")
            );
            if with_witnesses {
                for p in &w.witness {
                    let _ = writeln!(s, "      {p}");
                }
            }
        }
        for (n, w) in &self.ext_writable {
            let _ = writeln!(s, "  external write path (writable) {n}");
            if with_witnesses {
                for p in w {
                    let _ = writeln!(s, "      {p}");
                }
            }
        }
        if !self.ext_unknown.is_empty() {
            let _ = writeln!(
                s,
                "  external write paths (writability unknown): {}",
                self.ext_unknown.len()
            );
        }
        for i in &self.inputs {
            let _ = writeln!(s, "  physical input {i}");
        }
        for (n, r) in &self.opaque {
            let _ = writeln!(s, "  opaque contributor {n} ({})", r.join(", "));
        }
        s
    }
}

/// The text before the entries of [`FeederTrace::render_text`]: the entry count and the
/// AN-02 reasons.
pub fn render_text_head(entries: usize, incomplete: &[String]) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "feeder trace: {entries} boundary entries");
    for i in incomplete {
        let _ = writeln!(s, "  INCOMPLETE {i}");
    }
    s
}

impl FeederTrace {
    /// Canonical JSON form.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("incomplete", strs(&self.incomplete));
        o.insert(
            "entries",
            Value::Array(self.entries.iter().map(FeederEntry::to_value).collect()),
        );
        Value::Object(o)
    }

    /// Human-readable text (deterministic).
    pub fn render_text(&self, with_witnesses: bool) -> String {
        let mut s = render_text_head(self.entries.len(), &self.incomplete);
        for e in &self.entries {
            s.push_str(&e.render_text(with_witnesses));
        }
        s
    }
}
