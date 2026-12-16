//! Safety-function traceability graph (PRD FR-055, F-044; master prompt §10; ADR-0039,
//! ADR-0045; `DESIGN_NOTES.md` IM-23, IM-24).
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
//! **Representation (ADR-0045, `logicproof.trace/2`).** The graphs of different functions share
//! most of their elements and connections (a project with unknown code has every block in every
//! function's widened slice). [`TraceSet`] therefore stores every distinct element and
//! connection once, in two shared tables, and each function as the sorted list of the table
//! rows it consists of (runs of row numbers in the JSON). A row holds everything the
//! `logicproof.trace/1` graph showed for that element in that function (impact, basis, path
//! marks ...), so expanding a function ([`TraceSet::function`]) gives exactly the
//! `logicproof.trace/1` graph of that function ([`FunctionTrace::to_value`]); nothing is
//! dropped or capped in the stored form. A display cap belongs to the viewer (the server
//! endpoint, `services/api` API-18), which says what it does not show.
//!
//! Pure function of the analysis: no clock, no host data, sorted output. The graph is a view
//! of the evidence: it flags and explains, it decides nothing and changes no verdict.

use std::collections::{BTreeMap, BTreeSet};

use lp_canon::{HashKind, Object, Value, hash_value};
use lp_diff::{ChangeSet, Renames};
use lp_graph::{BitSet, EdgeKind, Mode, ScanDg};
use lp_ir::Sik;
use lp_model::ProjectModel;
use lp_safety::register::SafetyFunction;
use lp_slice::Hop;

use crate::map::SeedMap;
use crate::{FunctionImpact, Side, Verdict};

mod build;
#[cfg(test)]
mod legacy;
#[cfg(test)]
mod oracle_tests;

pub(crate) use build::Builder;

/// Schema identifier of the traceability JSON this version writes (shared tables, ADR-0045).
pub const TRACE_SCHEMA: &str = "logicproof.trace/2";

/// Schema identifier of the first traceability JSON (one full graph per function, ADR-0039).
/// Results stored by earlier versions carry it; [`FunctionTrace::to_value`] still produces its
/// per-function shape (`$defs/function`), which is also what a function of
/// `logicproof.trace/2` expands to.
pub const TRACE_SCHEMA_V1: &str = "logicproof.trace/1";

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
    /// The first [`VIA_MAX`] locations the dependences are about (display form, sorted).
    pub via: Vec<String>,
    /// How many locations the dependences are about (`via` lists the first ones).
    pub via_total: usize,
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

/// The traceability graph of one safety function, expanded from the shared tables of a
/// [`TraceSet`] (the `logicproof.trace/1` graph of the function).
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

// ---------------------------------------------------------------- compact storage

/// No value (an absent string, element or description).
pub(crate) const NONE: u32 = u32::MAX;

/// A row of the shared element table: one element as one or more functions show it. Strings
/// are indices into [`TraceSet`]'s string table.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent JSON flags of the schema"
)]
pub(crate) struct NodeRow {
    pub id: u32,
    pub kind: ElementKind,
    pub label: u32,
    pub detail: Option<u32>,
    /// Bit 0: old, bit 1: new.
    pub versions: u8,
    /// Change record ids, sorted by text.
    pub changes: Vec<u32>,
    pub impact: Impact,
    pub basis: Option<Basis>,
    pub on_path: bool,
    pub unchanged_affected: bool,
    pub declared: bool,
    pub widened: bool,
    /// In output order.
    pub members: Vec<u32>,
}

/// A row of the shared connection table.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct EdgeRow {
    pub from: u32,
    pub to: u32,
    /// Bit `i`: `EdgeKind::ALL[i]`.
    pub kinds: u16,
    /// The first [`VIA_MAX`] locations, sorted by text.
    pub via: Vec<u32>,
    pub via_total: u32,
    pub call: bool,
    pub versions: u8,
    pub impact: Impact,
    pub basis: Option<Basis>,
    pub on_path: bool,
}

/// One function: its report fields and the rows its graph consists of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FunctionRow {
    pub id: String,
    pub name: String,
    pub verdict: Verdict,
    pub rule: String,
    pub reason: String,
    pub modes: BTreeMap<Side, &'static str>,
    /// Ascending row numbers of the element table (= the function's element order).
    pub nodes: Vec<u32>,
    /// Ascending row numbers of the connection table (= the function's connection order).
    pub edges: Vec<u32>,
    pub path: Option<TracePath>,
    pub unchanged_paths: Vec<UnchangedPath>,
    pub notes: Vec<String>,
}

/// The traceability graphs of all analysed functions, stored once per distinct element and
/// connection (ADR-0045).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TraceSet {
    /// Interned strings.
    pub(crate) strings: Vec<String>,
    /// Element ids (string indices), sorted by text: the `ids` table of the JSON.
    pub(crate) ids: Vec<u32>,
    /// Shared element table, sorted by column, kind, label, id and content.
    pub(crate) nodes: Vec<NodeRow>,
    /// Shared connection table, sorted by source id, target id and content.
    pub(crate) edges: Vec<EdgeRow>,
    /// One per confirmed function, in report order.
    pub(crate) functions: Vec<FunctionRow>,
}

/// The node each line of `lp_slice::render(g, start, hops)` stands for: the start, then the
/// target of every hop whose target is not a hub (render shows hub paths as one hop).
pub fn line_nodes(g: &ScanDg, start: u32, hops: &[Hop]) -> Vec<u32> {
    std::iter::once(start)
        .chain(hops.iter().filter(|h| !g.is_hub(h.dst)).map(|h| h.dst))
        .collect()
}

// ---------------------------------------------------------------- builder inputs

/// One version of one function, as the verdict saw it.
pub(crate) struct SideInput<'a> {
    pub side: Side,
    /// The graph mode (with `side`, the key of the graph `g`).
    pub mode: Mode,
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

// ---------------------------------------------------------------- expansion

pub(crate) const fn side_bit(s: Side) -> u8 {
    match s {
        Side::Old => 1,
        Side::New => 2,
    }
}

fn sides_of(bits: u8) -> BTreeSet<Side> {
    [Side::Old, Side::New]
        .into_iter()
        .filter(|s| bits & side_bit(*s) != 0)
        .collect()
}

pub(crate) fn kind_bit(k: EdgeKind) -> u16 {
    let i = EdgeKind::ALL.iter().position(|x| *x == k).unwrap_or(0);
    1_u16 << i
}

pub(crate) fn kinds_of(mask: u16) -> BTreeSet<EdgeKind> {
    EdgeKind::ALL
        .iter()
        .enumerate()
        .filter(|(i, _)| mask & (1 << i) != 0)
        .map(|(_, k)| *k)
        .collect()
}

impl TraceSet {
    fn s(&self, i: u32) -> &str {
        self.strings.get(i as usize).map_or("", String::as_str)
    }

    fn node(&self, r: &NodeRow) -> TraceNode {
        TraceNode {
            id: self.s(r.id).to_owned(),
            kind: r.kind,
            label: self.s(r.label).to_owned(),
            detail: r.detail.map(|d| self.s(d).to_owned()),
            versions: sides_of(r.versions),
            changes: r.changes.iter().map(|c| self.s(*c).to_owned()).collect(),
            impact: r.impact,
            basis: r.basis,
            on_path: r.on_path,
            unchanged_affected: r.unchanged_affected,
            declared: r.declared,
            widened: r.widened,
            members: r.members.iter().map(|m| self.s(*m).to_owned()).collect(),
        }
    }

    fn edge(&self, r: &EdgeRow) -> TraceEdge {
        TraceEdge {
            from: self.s(r.from).to_owned(),
            to: self.s(r.to).to_owned(),
            kinds: kinds_of(r.kinds),
            via: r.via.iter().map(|v| self.s(*v).to_owned()).collect(),
            via_total: r.via_total as usize,
            call: r.call,
            versions: sides_of(r.versions),
            impact: r.impact,
            basis: r.basis,
            on_path: r.on_path,
        }
    }

    fn expand(&self, f: &FunctionRow) -> FunctionTrace {
        FunctionTrace {
            id: f.id.clone(),
            name: f.name.clone(),
            verdict: f.verdict,
            rule: f.rule.clone(),
            reason: f.reason.clone(),
            modes: f.modes.clone(),
            nodes: f
                .nodes
                .iter()
                .filter_map(|i| self.nodes.get(*i as usize))
                .map(|r| self.node(r))
                .collect(),
            edges: f
                .edges
                .iter()
                .filter_map(|i| self.edges.get(*i as usize))
                .map(|r| self.edge(r))
                .collect(),
            path: f.path.clone(),
            unchanged_paths: f.unchanged_paths.clone(),
            notes: f.notes.clone(),
        }
    }

    /// The graph of function `id`, expanded (`None` if the function has none).
    pub fn function(&self, id: &str) -> Option<FunctionTrace> {
        self.functions
            .iter()
            .find(|f| f.id == id)
            .map(|f| self.expand(f))
    }

    /// Every function's graph, expanded, in report order.
    pub fn functions(&self) -> impl Iterator<Item = FunctionTrace> + '_ {
        self.functions.iter().map(|f| self.expand(f))
    }

    /// The function ids, in report order.
    pub fn function_ids(&self) -> impl Iterator<Item = &str> {
        self.functions.iter().map(|f| f.id.as_str())
    }

    /// Number of functions.
    pub fn len(&self) -> usize {
        self.functions.len()
    }

    /// `true` when no function has a graph.
    pub fn is_empty(&self) -> bool {
        self.functions.is_empty()
    }

    /// Rows of the shared element and connection tables (sizes of the stored form).
    pub fn table_sizes(&self) -> (usize, usize) {
        (self.nodes.len(), self.edges.len())
    }

    /// Elements and connections summed over all functions (sizes of the expanded form).
    pub fn expanded_sizes(&self) -> (usize, usize) {
        self.functions
            .iter()
            .fold((0, 0), |(n, e), f| (n + f.nodes.len(), e + f.edges.len()))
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

/// The members of an element object shared by both schemas (all but `id`).
fn node_members(o: &mut Object, n: &TraceNode) {
    o.insert("kind", n.kind.as_str());
    o.insert("role", n.kind.role().as_str());
    o.insert("label", n.label.as_str());
    if let Some(d) = &n.detail {
        o.insert("detail", d.as_str());
    }
    o.insert("versions", versions_value(&n.versions));
    o.insert("changes", strs(&n.changes));
    o.insert("impact", n.impact.as_str());
    if let Some(b) = n.basis {
        o.insert("basis", b.as_str());
    }
    o.insert("on_path", n.on_path);
    o.insert("unchanged_affected", n.unchanged_affected);
    o.insert("declared", n.declared);
    o.insert("widened", n.widened);
    o.insert("members", strs(&n.members));
}

/// The members of a connection object shared by both schemas (all but `from` and `to`).
fn edge_members(o: &mut Object, e: &TraceEdge) {
    o.insert(
        "kinds",
        Value::Array(e.kinds.iter().map(|k| Value::from(k.as_str())).collect()),
    );
    o.insert("via", strs(e.via.iter().take(VIA_MAX)));
    o.insert("via_total", count(e.via_total));
    o.insert("call", e.call);
    o.insert("versions", versions_value(&e.versions));
    o.insert("impact", e.impact.as_str());
    if let Some(b) = e.basis {
        o.insert("basis", b.as_str());
    }
    o.insert("on_path", e.on_path);
}

impl TraceNode {
    /// Canonical JSON form (`logicproof.trace/1` element).
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("id", self.id.as_str());
        node_members(&mut o, self);
        Value::Object(o)
    }
}

impl TraceEdge {
    /// Canonical JSON form (`logicproof.trace/1` connection).
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("from", self.from.as_str());
        o.insert("to", self.to.as_str());
        edge_members(&mut o, self);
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

/// The members of a function object shared by both schemas: everything but the elements and
/// connections.
fn function_head(
    o: &mut Object,
    id: &str,
    name: &str,
    verdict: Verdict,
    rule: &str,
    reason: &str,
    modes: &BTreeMap<Side, &'static str>,
) {
    o.insert("id", id);
    o.insert("name", name);
    o.insert("verdict", verdict.as_str());
    o.insert("rule", rule);
    o.insert("reason", reason);
    let mut m = Object::new();
    for (s, v) in modes {
        m.insert(s.as_str(), *v);
    }
    o.insert("modes", Value::Object(m));
}

fn function_tail(
    o: &mut Object,
    path: Option<&TracePath>,
    unchanged: &[UnchangedPath],
    notes: &[String],
) {
    if let Some(p) = path {
        o.insert("path", p.to_value());
    }
    o.insert(
        "unchanged_paths",
        Value::Array(
            unchanged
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
    o.insert("notes", strs(notes));
}

impl FunctionTrace {
    /// Canonical JSON form: the `logicproof.trace/1` graph of the function
    /// (`$defs/function` of `schemas/trace/logicproof.trace-1.schema.json`), which is also what
    /// a function of `logicproof.trace/2` expands to.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        function_head(
            &mut o,
            &self.id,
            &self.name,
            self.verdict,
            &self.rule,
            &self.reason,
            &self.modes,
        );
        o.insert(
            "nodes",
            Value::Array(self.nodes.iter().map(TraceNode::to_value).collect()),
        );
        o.insert(
            "edges",
            Value::Array(self.edges.iter().map(TraceEdge::to_value).collect()),
        );
        function_tail(
            &mut o,
            self.path.as_ref(),
            &self.unchanged_paths,
            &self.notes,
        );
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

/// Ascending row numbers as runs `[first, count]`.
fn runs(rows: &[u32]) -> Value {
    let mut out: Vec<Value> = Vec::new();
    let mut cur: Option<(u32, u32)> = None;
    for &r in rows {
        cur = match cur {
            Some((s, n)) if s.checked_add(n) == Some(r) => Some((s, n + 1)),
            Some((s, n)) => {
                out.push(Value::Array(vec![Value::from(s), Value::from(n)]));
                Some((r, 1))
            }
            None => Some((r, 1)),
        };
    }
    if let Some((s, n)) = cur {
        out.push(Value::Array(vec![Value::from(s), Value::from(n)]));
    }
    Value::Array(out)
}

impl TraceSet {
    /// Canonical JSON form (`logicproof.trace/2`): the schema, the analysis version, the hash
    /// of the impact report the graphs were derived from, the shared tables (`ids`, `nodes`,
    /// `edges`) and one entry per function that lists its table rows as runs.
    pub fn to_value(&self, impact_hash: &str) -> Value {
        let id_ix: BTreeMap<u32, u32> = self
            .ids
            .iter()
            .enumerate()
            .map(|(i, s)| (*s, u32::try_from(i).unwrap_or(u32::MAX)))
            .collect();
        let ix = |s: u32| Value::from(id_ix.get(&s).copied().unwrap_or(u32::MAX));
        let mut o = Object::new();
        o.insert("schema", TRACE_SCHEMA);
        o.insert("analysis_version", lp_ir::ANALYSIS_VERSION);
        o.insert("impact_hash", impact_hash);
        o.insert(
            "ids",
            Value::Array(self.ids.iter().map(|s| Value::from(self.s(*s))).collect()),
        );
        o.insert(
            "nodes",
            Value::Array(
                self.nodes
                    .iter()
                    .map(|r| {
                        let mut x = Object::new();
                        x.insert("id", ix(r.id));
                        node_members(&mut x, &self.node(r));
                        Value::Object(x)
                    })
                    .collect(),
            ),
        );
        o.insert(
            "edges",
            Value::Array(
                self.edges
                    .iter()
                    .map(|r| {
                        let mut x = Object::new();
                        x.insert("from", ix(r.from));
                        x.insert("to", ix(r.to));
                        edge_members(&mut x, &self.edge(r));
                        Value::Object(x)
                    })
                    .collect(),
            ),
        );
        o.insert(
            "functions",
            Value::Array(
                self.functions
                    .iter()
                    .map(|f| {
                        let mut x = Object::new();
                        function_head(
                            &mut x, &f.id, &f.name, f.verdict, &f.rule, &f.reason, &f.modes,
                        );
                        x.insert("node_count", count(f.nodes.len()));
                        x.insert("edge_count", count(f.edges.len()));
                        x.insert("nodes", runs(&f.nodes));
                        x.insert("edges", runs(&f.edges));
                        function_tail(&mut x, f.path.as_ref(), &f.unchanged_paths, &f.notes);
                        Value::Object(x)
                    })
                    .collect(),
            ),
        );
        Value::Object(o)
    }

    /// The expanded form: a `logicproof.trace/1` document with every function's graph in
    /// full, as earlier versions stored it. Each function equals what a reader of the
    /// `logicproof.trace/2` form expands (ADR-0045); it is a view, not the stored form, and
    /// its size grows with functions × graph size.
    pub fn expanded_value(&self, impact_hash: &str) -> Value {
        let mut o = Object::new();
        o.insert("schema", TRACE_SCHEMA_V1);
        o.insert("analysis_version", lp_ir::ANALYSIS_VERSION);
        o.insert("impact_hash", impact_hash);
        o.insert(
            "functions",
            Value::Array(self.functions().map(|f| f.to_value()).collect()),
        );
        Value::Object(o)
    }

    /// The analysis hash of [`TraceSet::to_value`] (hex).
    pub fn hash(&self, impact_hash: &str) -> String {
        hash_value(HashKind::Analysis, &self.to_value(impact_hash)).to_hex()
    }
}
