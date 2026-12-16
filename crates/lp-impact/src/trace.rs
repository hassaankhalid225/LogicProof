//! Safety-function traceability graph (PRD FR-055, F-044; master prompt §10; ADR-0039;
//! `DESIGN_NOTES.md` IM-23).
//!
//! One graph per analysed safety function: **inputs** (sensors, external writes, start values,
//! clock) → **logic** (program blocks / POUs) → **actuators** (the register outputs). It is a
//! contraction of the function's backward slice (`Back_v(SF)`, every tier) in the graph the
//! verdict used, for each version, merged over both versions by stable keys (unit SIK and
//! canonical location, old names mapped through the matched renames):
//!
//! - every slice node that stands for code, or for a formal parameter of a frame, belongs to its
//!   unit; process-image inputs, external writers, start values, the clock, undefined
//!   temporaries and the `Top` hubs (unknown code) are input or logic elements; the end-of-scan
//!   value and process-image output of a register output belong to its actuator, the
//!   start-of-activation value of a register input to its sensor;
//! - every other node (start/end-of-activation values, cross-task hubs) is transparent: an
//!   edge `A → B` exists when a slice path leads from a node of `A` to a node of `B` through
//!   transparent nodes only. Edges carry the ScanDG edge kinds on that path (`ANALYSIS_SPEC.md`
//!   §b.2) and the locations they are about;
//! - impact marks come from the chop of the version's changes with the function's slice
//!   (`ANALYSIS_SPEC.md` §g.4): *affected* where a node is in `Fwd(Δ) ∩ Back(SF)` without
//!   widened paths, *unknown* where it is only in the widened chop, and (rule V4) where an
//!   invisible-content unit is in the slice. Unknown is never shown as "none" for an element on a
//!   widened change path;
//! - the explanation path of the report (and each "unchanged but affected" path) is mapped
//!   onto the graph line by line, so every hop of the report's path appears in the graph;
//! - chains of at least [`COLLAPSE_MIN`] plain logic elements (one predecessor, one successor,
//!   not on any change path, not changed) are collapsed into one "n elements" node that lists
//!   its members.
//!
//! Pure function of the analysis: no clock, no host data, sorted output. The graph is a view
//! of the evidence: it flags and explains, it decides nothing and changes no verdict.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use lp_canon::{HashKind, Object, Value, hash_value};
use lp_diff::{ChangeSet, Renames};
use lp_graph::{BitSet, EdgeKind, ExtClass, FrameInfo, NodeKind, ScanDg};
use lp_ir::{Body, ContentStatus, Form, Location, Sik, ToCanonical};
use lp_model::ProjectModel;
use lp_safety::refs::Resolver;
use lp_safety::register::SafetyFunction;
use lp_slice::Hop;

use crate::map::SeedMap;
use crate::{FunctionImpact, Side, Verdict};

/// Schema identifier of the traceability JSON.
pub const TRACE_SCHEMA: &str = "logicproof.trace/1";

/// Shortest chain of plain logic elements that is collapsed into one node.
pub const COLLAPSE_MIN: usize = 3;

/// Locations listed per edge; the rest are counted (`via_total`).
pub const VIA_MAX: usize = 8;

/// The column an element is drawn in (sensor → logic → actuator).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    /// Sensors and other value sources.
    Input,
    /// Program blocks.
    Logic,
    /// Actuators (register outputs).
    Output,
}

impl Role {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Logic => "logic",
            Self::Output => "output",
        }
    }
}

/// What an element is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ElementKind {
    /// A process-image input or a register input.
    Sensor,
    /// An external writer (HMI, communication) of a location.
    ExternalWrite,
    /// Start / retained values at restart (one element per graph; members listed).
    StartValues,
    /// The system clock.
    Clock,
    /// Undefined temporary values.
    UndefinedValues,
    /// An F-unit (safety program block).
    FBlock,
    /// A standard program block.
    StandardBlock,
    /// A block whose body is not modelled (know-how protected, encoded, STL ...).
    OpaqueBlock,
    /// Unknown code (`Top`: unresolved calls, invisible bodies).
    UnknownCode,
    /// A collapsed chain of plain logic elements.
    Collapsed,
    /// A register output.
    Actuator,
}

impl ElementKind {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sensor => "sensor",
            Self::ExternalWrite => "external-write",
            Self::StartValues => "start-values",
            Self::Clock => "clock",
            Self::UndefinedValues => "undefined-values",
            Self::FBlock => "f-block",
            Self::StandardBlock => "standard-block",
            Self::OpaqueBlock => "opaque-block",
            Self::UnknownCode => "unknown-code",
            Self::Collapsed => "collapsed",
            Self::Actuator => "actuator",
        }
    }

    /// The column.
    pub const fn role(self) -> Role {
        match self {
            Self::Sensor
            | Self::ExternalWrite
            | Self::StartValues
            | Self::Clock
            | Self::UndefinedValues => Role::Input,
            Self::FBlock
            | Self::StandardBlock
            | Self::OpaqueBlock
            | Self::UnknownCode
            | Self::Collapsed => Role::Logic,
            Self::Actuator => Role::Output,
        }
    }
}

/// Impact state of an element or edge. Ordered: `None < Unknown < Affected`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Impact {
    /// No change of this analysis reaches the function through it.
    None,
    /// Only on widened change paths, or content not visible (rule V4).
    Unknown,
    /// On a change path that is not widened.
    Affected,
}

impl Impact {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Unknown => "unknown",
            Self::Affected => "affected",
        }
    }
}

/// Why an element or edge carries its impact state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Basis {
    /// In the chop of the changes and the function's slice, not widened (§g.4).
    ChangePath,
    /// Only in the widened chop (§g.3 V3).
    WidenedChangePath,
    /// Invisible content whose unchanged status is not established (§g.3 V4).
    ContentNotVisible,
}

impl Basis {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ChangePath => "change-path",
            Self::WidenedChangePath => "widened-change-path",
            Self::ContentNotVisible => "content-not-visible",
        }
    }
}

/// One element of a traceability graph.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent JSON flags of the schema"
)]
pub struct TraceNode {
    /// Stable id (`unit:<SIK>`, `in:<location>`, `out:<location>`, ...).
    pub id: String,
    /// Kind (and so column).
    pub kind: ElementKind,
    /// Display label (block name, register reference, location).
    pub label: String,
    /// Extra text: unit kind, location, writability, content status.
    pub detail: Option<String>,
    /// Versions the element is in.
    pub versions: BTreeSet<Side>,
    /// Ids of the change records whose seeds lie in the element (and in the slice).
    pub changes: BTreeSet<String>,
    /// Impact state.
    pub impact: Impact,
    /// Why (present unless the impact is `None`).
    pub basis: Option<Basis>,
    /// On the report's explanation path.
    pub on_path: bool,
    /// Listed under "unchanged but affected" for this function (§g.4, FR-037).
    pub unchanged_affected: bool,
    /// A register input or output of the function.
    pub declared: bool,
    /// Some node of the element is widened (opaque op, unresolved call, `Top`).
    pub widened: bool,
    /// Members: start-value locations, or the labels of a collapsed chain in order.
    pub members: Vec<String>,
}

/// One edge of a traceability graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceEdge {
    /// Source element id.
    pub from: String,
    /// Target element id.
    pub to: String,
    /// ScanDG edge kinds on the contracted paths.
    pub kinds: BTreeSet<EdgeKind>,
    /// Locations the dependences are about (display form).
    pub via: BTreeSet<String>,
    /// The source block calls the target block (a resolved call in the slice). An edge with
    /// no kinds is a call only, without a dependence path between the two blocks.
    pub call: bool,
    /// Versions the edge is in.
    pub versions: BTreeSet<Side>,
    /// Impact state.
    pub impact: Impact,
    /// Why (present unless the impact is `None`).
    pub basis: Option<Basis>,
    /// On the report's explanation path.
    pub on_path: bool,
}

/// One step of a mapped path: an element and the report's path lines it covers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathStep {
    /// Element id.
    pub node: String,
    /// Indices into the report's rendered path lines.
    pub lines: Vec<usize>,
}

/// A report path mapped onto the graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TracePath {
    /// Version of the path.
    pub version: Side,
    /// Steps in data-flow order (change first, output last).
    pub steps: Vec<PathStep>,
    /// The report's rendered lines (as in the impact report).
    pub hops: Vec<String>,
}

/// An "unchanged but affected" path (§g.4) mapped onto the graph of the function it was
/// computed for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnchangedPath {
    /// Element id of the unchanged unit.
    pub node: String,
    /// The unit name.
    pub name: String,
    /// The path.
    pub path: TracePath,
}

/// The traceability graph of one safety function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionTrace {
    /// Function id.
    pub id: String,
    /// Function name.
    pub name: String,
    /// Verdict (copied from the report).
    pub verdict: Verdict,
    /// Rule (copied from the report).
    pub rule: String,
    /// Reason (copied from the report).
    pub reason: String,
    /// Graph mode per version.
    pub modes: BTreeMap<Side, &'static str>,
    /// Elements, sorted by column, kind, label and id.
    pub nodes: Vec<TraceNode>,
    /// Edges, sorted by source and target id.
    pub edges: Vec<TraceEdge>,
    /// The report's explanation path, mapped.
    pub path: Option<TracePath>,
    /// "Unchanged but affected" paths computed for this function, mapped.
    pub unchanged_paths: Vec<UnchangedPath>,
    /// Notes (why there is no graph, mapping gaps).
    pub notes: Vec<String>,
}

/// The traceability graphs of all analysed functions.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TraceSet {
    /// One per confirmed function, by id.
    pub functions: Vec<FunctionTrace>,
}

/// The node each line of `lp_slice::render(g, start, hops)` stands for: the start, then the
/// target of every hop whose target is not a hub (render shows hub paths as one hop).
pub fn line_nodes(g: &ScanDg, start: u32, hops: &[Hop]) -> Vec<u32> {
    std::iter::once(start)
        .chain(hops.iter().filter(|h| !g.is_hub(h.dst)).map(|h| h.dst))
        .collect()
}

// ---------------------------------------------------------------- building

/// One version of one function, as the verdict saw it.
pub(crate) struct SideInput<'a> {
    pub side: Side,
    pub g: &'a ScanDg,
    pub model: &'a ProjectModel,
    pub seeds: &'a SeedMap,
    /// `Back_v(SF)` at every tier.
    pub back_all: &'a BitSet,
    /// `Back_v(SF)` without widened paths.
    pub back_unwidened: &'a BitSet,
    /// `Fwd_v(Δ)` without widened paths.
    pub fwd_unwidened: &'a BitSet,
    /// `Fwd_v(Δ)` at every tier.
    pub fwd_all: &'a BitSet,
    /// Invisible units in the slice whose unchanged status is not established (V4).
    pub invisible: &'a BTreeSet<Sik>,
    /// Old → new renames (old version only).
    pub renames: Option<&'a Renames>,
}

/// A path of the report: version, the node of each rendered line, the lines.
pub(crate) struct ReportPath {
    pub side: Side,
    pub line_nodes: Vec<u32>,
    pub lines: Vec<String>,
}

/// An unchanged-but-affected path of the report.
pub(crate) struct ReportUaPath {
    pub unit: Sik,
    pub name: String,
    pub path: ReportPath,
}

/// What the graph of one function is built from.
pub(crate) struct FunctionInput<'a> {
    pub sf: &'a SafetyFunction,
    pub impact: &'a FunctionImpact,
    pub sides: Vec<SideInput<'a>>,
    pub path: Option<ReportPath>,
    pub ua_units: BTreeSet<Sik>,
    pub ua_paths: Vec<ReportUaPath>,
    pub changes: &'a ChangeSet,
}

/// An element as one version sees it.
struct Elem {
    key: String,
    kind: ElementKind,
    label: String,
    detail: Option<String>,
    declared: bool,
    member: Option<String>,
}

/// Maps the nodes of one version's graph to elements.
struct Mapper<'a> {
    g: &'a ScanDg,
    model: &'a ProjectModel,
    renames: Option<&'a Renames>,
    /// Location id (overlap of a register output) → (actuator key, label, detail).
    outputs: BTreeMap<u32, (String, String, String)>,
    /// Location id (overlap of a register input) → (sensor key, label, detail).
    inputs: BTreeMap<u32, (String, String, String)>,
}

fn canonical_loc(renames: Option<&Renames>, l: &Location) -> String {
    let loc = renames.map_or_else(|| l.clone(), |r| r.loc(l, None));
    lp_canon::to_canonical_string(&loc.to_canonical(Form::Semantic))
}

impl<'a> Mapper<'a> {
    fn new(inp: &SideInput<'a>, sf: &SafetyFunction) -> Self {
        let mut m = Self {
            g: inp.g,
            model: inp.model,
            renames: inp.renames,
            outputs: BTreeMap::new(),
            inputs: BTreeMap::new(),
        };
        let r = Resolver::new(inp.model);
        for (signals, out) in [(&sf.outputs, true), (&sf.inputs, false)] {
            for s in signals {
                let Ok(x) = r.resolve_text(&s.reference) else {
                    continue;
                };
                let Some(l) = inp.g.global_loc(&x.location) else {
                    continue;
                };
                let key = format!(
                    "{}:{}",
                    if out { "out" } else { "in" },
                    canonical_loc(inp.renames, &x.location)
                );
                let detail = inp.g.locs().display(l).to_owned();
                let target = if out { &mut m.outputs } else { &mut m.inputs };
                for &(l2, _) in inp.g.overlaps().of(l) {
                    target
                        .entry(l2)
                        .or_insert_with(|| (key.clone(), s.reference.clone(), detail.clone()));
                }
            }
        }
        m
    }

    fn loc_key(&self, l: u32) -> String {
        match self.g.locs().key(l) {
            Some(k) if k.frame.is_none() => canonical_loc(self.renames, &k.loc),
            _ => format!("local:{}", self.g.locs().display(l)),
        }
    }

    fn display(&self, l: u32) -> String {
        self.g.locs().display(l).to_owned()
    }

    fn declared(&self, l: u32, out: bool) -> Option<Elem> {
        let map = if out { &self.outputs } else { &self.inputs };
        map.get(&l).map(|(key, label, detail)| Elem {
            key: key.clone(),
            kind: if out {
                ElementKind::Actuator
            } else {
                ElementKind::Sensor
            },
            label: label.clone(),
            detail: (detail != label).then(|| detail.clone()),
            declared: true,
            member: None,
        })
    }

    fn simple(key: &str, kind: ElementKind, label: String, detail: Option<String>) -> Elem {
        Elem {
            key: key.to_owned(),
            kind,
            label,
            detail,
            declared: false,
            member: None,
        }
    }

    /// The element of node `n`, or `None` for a transparent node.
    fn elem(&self, n: u32) -> Option<Elem> {
        let info = self.g.node(n)?;
        if self.is_call_glue(n) {
            return None;
        }
        self.unit_elem(n).or_else(|| self.other_elem(&info.kind))
    }

    /// Call linkage is glue between the caller and the callee, not code of either: the
    /// actual parameters and implicit globals of a call (`Ai`/`Ao`) and the resolved call op
    /// itself. They are transparent, so data passed through a call shows as an edge between
    /// the blocks that produce and use it, and a call shows as an edge only when the caller's
    /// code controls it (a conditional call) or computes an argument.
    fn is_call_glue(&self, n: u32) -> bool {
        match self.g.node(n).map(|x| &x.kind) {
            Some(NodeKind::Param { .. } | NodeKind::Link { .. }) => true,
            Some(NodeKind::Op { frame, net, op }) => self
                .g
                .frames()
                .get(*frame as usize)
                .is_some_and(|f| f.calls.contains_key(&(*net, *op))),
            _ => false,
        }
    }

    /// The calling frame and the callee frame (if resolved) of a call-glue node.
    fn call_of(&self, n: u32) -> Option<(u32, Option<u32>)> {
        let (frame, net, op) = match &self.g.node(n)?.kind {
            NodeKind::Param { frame, net, op, .. }
            | NodeKind::Link { frame, net, op, .. }
            | NodeKind::Op { frame, net, op } => (*frame, *net, *op),
            _ => return None,
        };
        let callee = self
            .g
            .frames()
            .get(frame as usize)?
            .calls
            .get(&(net, op))
            .copied();
        Some((frame, callee))
    }

    /// The block element of a node that belongs to a frame (call glue included).
    fn unit_elem(&self, n: u32) -> Option<Elem> {
        Some(self.frame_elem(self.g.frame_of(n)?))
    }

    /// The block element of a frame.
    fn frame_elem(&self, fr: &FrameInfo) -> Elem {
        let sik = self
            .renames
            .map_or_else(|| fr.unit.clone(), |r| r.unit(&fr.unit));
        let unit = self
            .model
            .project
            .devices
            .get(&self.model.device)
            .and_then(|d| d.units.get(&fr.unit));
        let (kind, detail) = match unit.map(|u| (&u.body, u.kind)) {
            Some((Some(Body::Opaque(o)), k)) => (
                ElementKind::OpaqueBlock,
                Some(format!(
                    "{}, content {}",
                    k.as_str(),
                    match o.content_status {
                        ContentStatus::Visible => "visible",
                        ContentStatus::Invisible => "not visible",
                    }
                )),
            ),
            Some((_, k)) if fr.f_unit => (ElementKind::FBlock, Some(k.as_str().to_owned())),
            Some((_, k)) => (ElementKind::StandardBlock, Some(k.as_str().to_owned())),
            None if fr.f_unit => (ElementKind::FBlock, None),
            None => (ElementKind::StandardBlock, None),
        };
        Self::simple(
            &format!("unit:{}", sik.as_str()),
            kind,
            fr.unit_name.clone(),
            detail,
        )
    }

    /// The element of a node that belongs to no frame, or `None` (transparent).
    fn other_elem(&self, kind: &NodeKind) -> Option<Elem> {
        Some(match kind {
            NodeKind::In(l) => self.declared(*l, false).unwrap_or_else(|| {
                Self::simple(
                    &format!("in:{}", self.loc_key(*l)),
                    ElementKind::Sensor,
                    self.display(*l),
                    None,
                )
            }),
            // Declared-writable locations are one element each; locations whose writability
            // is not known (treated as writable, A-07) are listed in one element.
            NodeKind::Ext(l) => match self.g.locs().info(*l).map(|i| i.ext) {
                Some(ExtClass::Writable) => Self::simple(
                    &format!("ext:{}", self.loc_key(*l)),
                    ElementKind::ExternalWrite,
                    self.display(*l),
                    Some("writability writable".to_owned()),
                ),
                _ => Elem {
                    member: Some(self.display(*l)),
                    ..Self::simple(
                        "external-writes-unknown",
                        ElementKind::ExternalWrite,
                        String::new(),
                        Some("writability unknown".to_owned()),
                    )
                },
            },
            NodeKind::Init(l) => Elem {
                member: Some(self.display(*l)),
                ..Self::simple(
                    "start-values",
                    ElementKind::StartValues,
                    String::new(),
                    None,
                )
            },
            NodeKind::Clock => Self::simple("clock", ElementKind::Clock, String::new(), None),
            NodeKind::Undef(_) => Self::simple(
                "undefined-values",
                ElementKind::UndefinedValues,
                String::new(),
                None,
            ),
            NodeKind::TopIn | NodeKind::TopOut => Self::simple(
                "unknown-code",
                ElementKind::UnknownCode,
                String::new(),
                None,
            ),
            NodeKind::Out(l) => self.declared(*l, true).unwrap_or_else(|| {
                Self::simple(
                    &format!("out:{}", self.loc_key(*l)),
                    ElementKind::Actuator,
                    self.display(*l),
                    None,
                )
            }),
            NodeKind::Post { loc, .. } => return self.declared(*loc, true),
            NodeKind::Pre { loc, .. } => return self.declared(*loc, false),
            _ => return None,
        })
    }
}

/// The graph under construction (both versions).
#[derive(Default)]
struct Acc {
    nodes: BTreeMap<String, TraceNode>,
    edges: BTreeMap<(String, String), TraceEdge>,
    notes: BTreeSet<String>,
}

fn level_impact(level: u8) -> (Impact, Option<Basis>) {
    match level {
        2 => (Impact::Affected, Some(Basis::ChangePath)),
        1 => (Impact::Unknown, Some(Basis::WidenedChangePath)),
        _ => (Impact::None, None),
    }
}

impl Acc {
    fn node(&mut self, e: &Elem, side: Side) -> &mut TraceNode {
        let n = self
            .nodes
            .entry(e.key.clone())
            .or_insert_with(|| TraceNode {
                id: e.key.clone(),
                kind: e.kind,
                label: e.label.clone(),
                detail: e.detail.clone(),
                versions: BTreeSet::new(),
                changes: BTreeSet::new(),
                impact: Impact::None,
                basis: None,
                on_path: false,
                unchanged_affected: false,
                declared: e.declared,
                widened: false,
                members: Vec::new(),
            });
        // The new version names the element when both have it.
        if side == Side::New {
            n.label.clone_from(&e.label);
            n.detail.clone_from(&e.detail);
            n.kind = e.kind;
        }
        n.declared |= e.declared;
        n.versions.insert(side);
        if let Some(m) = &e.member
            && !n.members.contains(m)
        {
            n.members.push(m.clone());
        }
        n
    }

    fn edge(&mut self, from: &str, to: &str, side: Side) -> &mut TraceEdge {
        let e = self
            .edges
            .entry((from.to_owned(), to.to_owned()))
            .or_insert_with(|| TraceEdge {
                from: from.to_owned(),
                to: to.to_owned(),
                kinds: BTreeSet::new(),
                via: BTreeSet::new(),
                call: false,
                versions: BTreeSet::new(),
                impact: Impact::None,
                basis: None,
                on_path: false,
            });
        e.versions.insert(side);
        e
    }

    fn raise(impact: &mut Impact, basis: &mut Option<Basis>, level: u8) {
        let (i, b) = level_impact(level);
        if i > *impact {
            *impact = i;
            *basis = b;
        }
    }
}

const KIND_COUNT: usize = EdgeKind::ALL.len();

fn kind_bit(k: EdgeKind) -> u16 {
    let i = EdgeKind::ALL.iter().position(|x| *x == k).unwrap_or(0);
    1_u16 << i
}

fn kinds_of(mask: u16) -> BTreeSet<EdgeKind> {
    (0..KIND_COUNT)
        .filter(|i| mask & (1 << i) != 0)
        .filter_map(|i| EdgeKind::ALL.get(i).copied())
        .collect()
}

/// Adds one version's contraction of the function's slice to `acc`. Returns the mapper for
/// the path mapping.
#[allow(
    clippy::too_many_lines,
    reason = "one pass over the slice; splitting hides the order"
)]
fn add_side<'a>(acc: &mut Acc, inp: &SideInput<'a>, f: &FunctionInput<'_>) -> Mapper<'a> {
    let m = Mapper::new(inp, f.sf);
    let g = inp.g;
    let level = |n: u32| -> u8 {
        let i = n as usize;
        if inp.fwd_unwidened.contains(i) && inp.back_unwidened.contains(i) {
            2
        } else {
            u8::from(inp.fwd_all.contains(i) && inp.back_all.contains(i))
        }
    };
    // Element of every slice node (key index), computed once.
    let mut elem_of: BTreeMap<u32, String> = BTreeMap::new();
    for n in inp.back_all.iter().filter_map(|n| u32::try_from(n).ok()) {
        let glue = m.is_call_glue(n);
        // Call glue counts for the calling block (impact, changes: §g.4 counts the parameter
        // nodes of a call as the caller's code) but stays transparent for the edges; the call
        // itself is a call edge from the caller to the callee.
        let e = if glue { m.unit_elem(n) } else { m.elem(n) };
        let Some(e) = e else { continue };
        if glue
            && let Some((_, Some(callee))) = m.call_of(n)
            && let Some(ce) = g.frames().get(callee as usize).map(|fr| m.frame_elem(fr))
            && ce.key != e.key
        {
            acc.node(&ce, inp.side);
            let edge = acc.edge(&e.key, &ce.key, inp.side);
            edge.call = true;
            Acc::raise(&mut edge.impact, &mut edge.basis, level(n));
        }
        let node = acc.node(&e, inp.side);
        let lv = level(n);
        Acc::raise(&mut node.impact, &mut node.basis, lv);
        node.widened |= g.is_widened(n);
        if let Some(recs) = inp.seeds.nodes.get(&n) {
            for i in recs {
                if let Some(r) = f.changes.records.get(*i) {
                    node.changes.insert(r.id.clone());
                }
            }
        }
        if !glue {
            elem_of.insert(n, e.key);
        }
    }
    // Register outputs and inputs are shown even when no slice node maps to them (an output
    // not written by analysed code, an input that reaches no output).
    let declared: Vec<Elem> = m
        .outputs
        .keys()
        .filter_map(|l| m.declared(*l, true))
        .chain(m.inputs.keys().filter_map(|l| m.declared(*l, false)))
        .collect();
    for e in &declared {
        acc.node(e, inp.side);
    }
    // V4: invisible units in the slice.
    if f.impact.rule.starts_with("V4") {
        for n in inp.back_all.iter().filter_map(|n| u32::try_from(n).ok()) {
            let Some(fr) = g.frame_of(n) else { continue };
            if !inp.invisible.contains(&fr.unit) {
                continue;
            }
            if let Some(key) = elem_of.get(&n)
                && let Some(node) = acc.nodes.get_mut(key)
                && node.impact == Impact::None
            {
                node.impact = Impact::Unknown;
                node.basis = Some(Basis::ContentNotVisible);
            }
        }
    }
    // Contraction: from every element node through transparent nodes to the next elements.
    for (&a, ka) in &elem_of {
        let la = level(a);
        let mut seen: BTreeMap<u32, u8> = BTreeMap::new();
        let mut work: VecDeque<(u32, u8, u16, Vec<u32>)> = VecDeque::new();
        let push_out = |work: &mut VecDeque<(u32, u8, u16, Vec<u32>)>,
                        n: u32,
                        lv: u8,
                        mask: u16,
                        via: &[u32]| {
            for &ei in g.out_edges(n) {
                let Some(e) = g.edge(ei) else { continue };
                if !inp.back_all.contains(e.dst as usize) {
                    continue;
                }
                let mut v = via.to_vec();
                if e.loc != u32::MAX && !v.contains(&e.loc) {
                    v.push(e.loc);
                }
                work.push_back((e.dst, lv.min(level(e.dst)), mask | kind_bit(e.kind), v));
            }
        };
        push_out(&mut work, a, la, 0, &[]);
        while let Some((b, lv, mask, via)) = work.pop_front() {
            if let Some(kb) = elem_of.get(&b) {
                if kb == ka {
                    continue;
                }
                let edge = acc.edge(ka, kb, inp.side);
                edge.kinds.extend(kinds_of(mask));
                edge.via.extend(via.iter().map(|l| m.display(*l)));
                Acc::raise(&mut edge.impact, &mut edge.basis, lv);
                continue;
            }
            if seen.get(&b).is_some_and(|s| *s >= lv) {
                continue;
            }
            seen.insert(b, lv);
            push_out(&mut work, b, lv, mask, &via);
        }
    }
    m
}

/// Maps a report path onto element steps: each line goes to the element of its node; lines of
/// transparent nodes go to the next element (the last element at the end).
fn steps_of(m: &Mapper<'_>, p: &ReportPath) -> Vec<PathStep> {
    let mut steps: Vec<PathStep> = Vec::new();
    let mut pending: Vec<usize> = Vec::new();
    for (i, n) in p.line_nodes.iter().enumerate() {
        pending.push(i);
        // A path that starts at a changed call starts in the calling block.
        let e = if i == 0 && m.is_call_glue(*n) {
            m.unit_elem(*n)
        } else {
            m.elem(*n)
        };
        let Some(e) = e else { continue };
        match steps.last_mut() {
            Some(s) if s.node == e.key => s.lines.append(&mut pending),
            _ => steps.push(PathStep {
                node: e.key,
                lines: std::mem::take(&mut pending),
            }),
        }
    }
    if let Some(s) = steps.last_mut() {
        s.lines.append(&mut pending);
    }
    // A path ends at a criterion node: a definition of the output inside a block, or the
    // output itself. In the first case the actuator the definition writes is added as the
    // last step (no report line of its own).
    let last_is_actuator = steps.last().is_some_and(|s| s.node.starts_with("out:"));
    if !last_is_actuator && let Some(&n) = p.line_nodes.last() {
        let written = m.g.out_edges(n).iter().find_map(|&ei| {
            let e = m.g.edge(ei)?;
            m.outputs.get(&e.loc).map(|o| o.0.clone()).or_else(|| {
                m.elem(e.dst)
                    .filter(|x| x.kind == ElementKind::Actuator)
                    .map(|x| x.key)
            })
        });
        if let Some(key) = written {
            steps.push(PathStep {
                node: key,
                lines: Vec::new(),
            });
        }
    }
    steps
}

/// Maps `p` and checks that its elements and their links are in the graph; marks them when
/// `mark` is set. Missing pieces are noted (they never happen for a consistent report).
fn map_path(acc: &mut Acc, m: &Mapper<'_>, p: &ReportPath, mark: bool) -> TracePath {
    let steps = steps_of(m, p);
    if p.line_nodes.len() != p.lines.len() || steps.is_empty() {
        acc.notes
            .insert("a path of the report could not be mapped onto the graph".to_owned());
    }
    for s in &steps {
        match acc.nodes.get_mut(&s.node) {
            Some(n) => n.on_path |= mark,
            None => {
                acc.notes
                    .insert(format!("path element {} is not in the graph", s.node));
            }
        }
    }
    for w in steps.windows(2) {
        let (Some(a), Some(b)) = (w.first(), w.get(1)) else {
            continue;
        };
        match acc.edges.get_mut(&(a.node.clone(), b.node.clone())) {
            Some(e) => e.on_path |= mark,
            None => {
                acc.notes.insert(format!(
                    "path link {} → {} is not in the graph",
                    a.node, b.node
                ));
            }
        }
    }
    TracePath {
        version: p.side,
        steps,
        hops: p.lines.clone(),
    }
}

/// `true` for an element that may be hidden in a collapsed chain.
fn plain(n: &TraceNode) -> bool {
    matches!(n.kind, ElementKind::StandardBlock | ElementKind::FBlock)
        && n.impact == Impact::None
        && !n.on_path
        && !n.unchanged_affected
        && !n.declared
        && n.changes.is_empty()
        && !n.widened
}

/// Aggregated value sources (start values, clock, undefined values, external writes of
/// unknown writability) feed many blocks; they do not count for chains and their edges into a
/// collapsed chain are redirected to the collapsed node.
fn aux_source(id: &str) -> bool {
    matches!(
        id,
        "start-values" | "clock" | "undefined-values" | "external-writes-unknown"
    )
}

/// Edges that do not count for chains: from an aggregated value source, or a call without a
/// dependence path. Collapsing redirects them to the collapsed node.
fn structural(e: &TraceEdge) -> bool {
    aux_source(&e.from) || e.kinds.is_empty()
}

/// Collapses maximal chains of at least [`COLLAPSE_MIN`] plain elements of one kind and one
/// version set, each with exactly one predecessor and one successor over plain edges (edges
/// from aggregated value sources not counted).
#[allow(
    clippy::too_many_lines,
    reason = "find chains, then rewrite; one invariant"
)]
fn collapse(acc: &mut Acc) {
    let mut preds: BTreeMap<String, Vec<TraceEdge>> = BTreeMap::new();
    let mut succs: BTreeMap<String, Vec<TraceEdge>> = BTreeMap::new();
    for e in acc.edges.values().filter(|e| !structural(e)) {
        succs.entry(e.from.clone()).or_default().push(e.clone());
        preds.entry(e.to.clone()).or_default().push(e.clone());
    }
    let one = |m: &BTreeMap<String, Vec<TraceEdge>>, id: &str| -> Option<TraceEdge> {
        match m.get(id).map(Vec::as_slice) {
            Some([e]) if e.impact == Impact::None && !e.on_path => Some(e.clone()),
            _ => None,
        }
    };
    let inner = |id: &str| -> bool {
        acc.nodes.get(id).is_some_and(plain)
            && one(&preds, id).is_some()
            && one(&succs, id).is_some()
    };
    let same = |a: &str, b: &str| {
        matches!(
            (acc.nodes.get(a), acc.nodes.get(b)),
            (Some(x), Some(y)) if x.kind == y.kind && x.versions == y.versions
        )
    };
    let mut used: BTreeSet<String> = BTreeSet::new();
    let mut chains: Vec<(Vec<String>, TraceEdge, TraceEdge)> = Vec::new();
    for id in acc.nodes.keys() {
        if used.contains(id) || !inner(id) {
            continue;
        }
        // Start of a chain: the predecessor is not an inner node of the same kind.
        let Some(pe) = one(&preds, id) else { continue };
        if inner(&pe.from) && same(&pe.from, id) {
            continue;
        }
        let mut chain = vec![id.clone()];
        let mut cur = id.clone();
        while let Some(se) = one(&succs, &cur) {
            if !inner(&se.to) || !same(&se.to, &cur) || chain.contains(&se.to) {
                break;
            }
            chain.push(se.to.clone());
            cur = se.to;
        }
        let Some(se) = one(&succs, &cur) else {
            continue;
        };
        // Neighbouring chains are not collapsed into each other's ends.
        if chain.len() >= COLLAPSE_MIN
            && !used.contains(&pe.from)
            && !used.contains(&se.to)
            && !chain.contains(&pe.from)
            && !chain.contains(&se.to)
        {
            used.extend(chain.iter().cloned());
            chains.push((chain, pe, se));
        }
    }
    for (chain, pe, se) in chains {
        if used.contains(&pe.from) || used.contains(&se.to) {
            continue;
        }
        let Some(first) = chain.first() else { continue };
        let Some(proto) = acc.nodes.get(first).cloned() else {
            continue;
        };
        let id = format!("collapsed:{first}");
        let members: Vec<String> = chain
            .iter()
            .filter_map(|c| acc.nodes.get(c).map(|n| n.label.clone()))
            .collect();
        for c in &chain {
            acc.nodes.remove(c);
        }
        let ids: BTreeSet<&String> = chain.iter().collect();
        let mut aux: Vec<TraceEdge> = Vec::new();
        acc.edges.retain(|(a, b), e| {
            let touches = ids.contains(a) || ids.contains(b);
            if touches && structural(e) && !(ids.contains(a) && ids.contains(b)) {
                aux.push(e.clone());
            }
            !touches
        });
        acc.nodes.insert(
            id.clone(),
            TraceNode {
                id: id.clone(),
                kind: ElementKind::Collapsed,
                label: String::new(),
                detail: Some(proto.kind.as_str().to_owned()),
                members,
                ..proto
            },
        );
        for e in aux {
            let (from, to) = if ids.contains(&e.from) {
                (id.clone(), e.to.clone())
            } else {
                (e.from.clone(), id.clone())
            };
            let x = acc
                .edges
                .entry((from.clone(), to.clone()))
                .or_insert_with(|| TraceEdge {
                    from,
                    to,
                    kinds: BTreeSet::new(),
                    via: BTreeSet::new(),
                    versions: BTreeSet::new(),
                    ..e.clone()
                });
            x.kinds.extend(e.kinds);
            x.via.extend(e.via);
            x.versions.extend(e.versions);
            x.call |= e.call;
            Acc::raise(
                &mut x.impact,
                &mut x.basis,
                match e.impact {
                    Impact::Affected => 2,
                    Impact::Unknown => 1,
                    Impact::None => 0,
                },
            );
        }
        acc.edges.insert(
            (pe.from.clone(), id.clone()),
            TraceEdge {
                to: id.clone(),
                ..pe
            },
        );
        acc.edges
            .insert((id.clone(), se.to.clone()), TraceEdge { from: id, ..se });
    }
}

/// Builds the graph of one function.
pub(crate) fn function_trace(f: &FunctionInput<'_>) -> FunctionTrace {
    let mut acc = Acc::default();
    let mut mappers: BTreeMap<Side, Mapper<'_>> = BTreeMap::new();
    for s in &f.sides {
        let m = add_side(&mut acc, s, f);
        mappers.insert(s.side, m);
    }
    for u in &f.ua_units {
        match acc.nodes.get_mut(&format!("unit:{}", u.as_str())) {
            Some(n) => n.unchanged_affected = true,
            None => {
                acc.notes.insert(format!(
                    "unchanged but affected unit {} is not in the graph",
                    lp_diff::sik_name(u.as_str())
                ));
            }
        }
    }
    let path = f
        .path
        .as_ref()
        .and_then(|p| mappers.get(&p.side).map(|m| map_path(&mut acc, m, p, true)));
    let unchanged_paths = f
        .ua_paths
        .iter()
        .filter_map(|u| {
            let m = mappers.get(&u.path.side)?;
            Some(UnchangedPath {
                node: format!("unit:{}", u.unit.as_str()),
                name: u.name.clone(),
                path: map_path(&mut acc, m, &u.path, false),
            })
        })
        .collect();
    if f.sides.is_empty() {
        acc.notes.insert(format!(
            "no graph: the function was not sliced ({})",
            f.impact.rule
        ));
    }
    collapse(&mut acc);
    let mut nodes: Vec<TraceNode> = acc.nodes.into_values().collect();
    for n in &mut nodes {
        // Collapsed chains list their members in chain order; every other list is sorted.
        if n.kind != ElementKind::Collapsed {
            n.members.sort();
        }
    }
    nodes.sort_by(|a, b| {
        (a.kind.role(), a.kind, &a.label, &a.id).cmp(&(b.kind.role(), b.kind, &b.label, &b.id))
    });
    FunctionTrace {
        id: f.impact.id.clone(),
        name: f.impact.name.clone(),
        verdict: f.impact.verdict,
        rule: f.impact.rule.clone(),
        reason: f.impact.reason.clone(),
        modes: f.impact.modes.clone(),
        nodes,
        edges: acc.edges.into_values().collect(),
        path,
        unchanged_paths,
        notes: acc.notes.into_iter().collect(),
    }
}

// ---------------------------------------------------------------- JSON

fn versions_value(v: &BTreeSet<Side>) -> Value {
    Value::Array(v.iter().map(|s| Value::from(s.as_str())).collect())
}

fn strs<'a>(v: impl IntoIterator<Item = &'a String>) -> Value {
    Value::Array(v.into_iter().map(|s| Value::from(s.as_str())).collect())
}

fn count(n: usize) -> Value {
    Value::from(u32::try_from(n).unwrap_or(u32::MAX))
}

impl TraceNode {
    fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("id", self.id.as_str());
        o.insert("kind", self.kind.as_str());
        o.insert("role", self.kind.role().as_str());
        o.insert("label", self.label.as_str());
        if let Some(d) = &self.detail {
            o.insert("detail", d.as_str());
        }
        o.insert("versions", versions_value(&self.versions));
        o.insert("changes", strs(&self.changes));
        o.insert("impact", self.impact.as_str());
        if let Some(b) = self.basis {
            o.insert("basis", b.as_str());
        }
        o.insert("on_path", self.on_path);
        o.insert("unchanged_affected", self.unchanged_affected);
        o.insert("declared", self.declared);
        o.insert("widened", self.widened);
        o.insert("members", strs(&self.members));
        Value::Object(o)
    }
}

impl TraceEdge {
    fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("from", self.from.as_str());
        o.insert("to", self.to.as_str());
        o.insert(
            "kinds",
            Value::Array(self.kinds.iter().map(|k| Value::from(k.as_str())).collect()),
        );
        o.insert("via", strs(self.via.iter().take(VIA_MAX)));
        o.insert("via_total", count(self.via.len()));
        o.insert("call", self.call);
        o.insert("versions", versions_value(&self.versions));
        o.insert("impact", self.impact.as_str());
        if let Some(b) = self.basis {
            o.insert("basis", b.as_str());
        }
        o.insert("on_path", self.on_path);
        Value::Object(o)
    }
}

impl TracePath {
    fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("version", self.version.as_str());
        o.insert(
            "steps",
            Value::Array(
                self.steps
                    .iter()
                    .map(|s| {
                        let mut x = Object::new();
                        x.insert("node", s.node.as_str());
                        x.insert(
                            "lines",
                            Value::Array(s.lines.iter().map(|i| count(*i)).collect()),
                        );
                        Value::Object(x)
                    })
                    .collect(),
            ),
        );
        o.insert("hops", strs(&self.hops));
        Value::Object(o)
    }
}

impl FunctionTrace {
    /// Canonical JSON form.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("id", self.id.as_str());
        o.insert("name", self.name.as_str());
        o.insert("verdict", self.verdict.as_str());
        o.insert("rule", self.rule.as_str());
        o.insert("reason", self.reason.as_str());
        let mut m = Object::new();
        for (s, v) in &self.modes {
            m.insert(s.as_str(), *v);
        }
        o.insert("modes", Value::Object(m));
        o.insert(
            "nodes",
            Value::Array(self.nodes.iter().map(TraceNode::to_value).collect()),
        );
        o.insert(
            "edges",
            Value::Array(self.edges.iter().map(TraceEdge::to_value).collect()),
        );
        if let Some(p) = &self.path {
            o.insert("path", p.to_value());
        }
        o.insert(
            "unchanged_paths",
            Value::Array(
                self.unchanged_paths
                    .iter()
                    .map(|u| {
                        let mut x = Object::new();
                        x.insert("node", u.node.as_str());
                        x.insert("name", u.name.as_str());
                        x.insert("path", u.path.to_value());
                        Value::Object(x)
                    })
                    .collect(),
            ),
        );
        o.insert("notes", strs(&self.notes));
        Value::Object(o)
    }

    /// The element with id `id`.
    pub fn node(&self, id: &str) -> Option<&TraceNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// The edge `from → to`.
    pub fn edge(&self, from: &str, to: &str) -> Option<&TraceEdge> {
        self.edges.iter().find(|e| e.from == from && e.to == to)
    }
}

impl TraceSet {
    /// Canonical JSON form (`logicproof.trace/1`): the schema, the analysis version, the hash
    /// of the impact report the graphs were derived from, and one graph per function.
    pub fn to_value(&self, impact_hash: &str) -> Value {
        let mut o = Object::new();
        o.insert("schema", TRACE_SCHEMA);
        o.insert("analysis_version", lp_ir::ANALYSIS_VERSION);
        o.insert("impact_hash", impact_hash);
        o.insert(
            "functions",
            Value::Array(self.functions.iter().map(FunctionTrace::to_value).collect()),
        );
        Value::Object(o)
    }

    /// The analysis hash of [`TraceSet::to_value`] (hex).
    pub fn hash(&self, impact_hash: &str) -> String {
        hash_value(HashKind::Analysis, &self.to_value(impact_hash)).to_hex()
    }

    /// The graph of function `id`.
    pub fn function(&self, id: &str) -> Option<&FunctionTrace> {
        self.functions.iter().find(|f| f.id == id)
    }
}
