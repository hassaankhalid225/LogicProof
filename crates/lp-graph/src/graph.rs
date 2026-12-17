//! ScanDG data types: nodes, edges, flags, compact adjacency (`ANALYSIS_SPEC.md` §b.1, §b.2;
//! ARCHITECTURE §21).

use std::collections::BTreeMap;

use crate::bitset::BitSet;

/// Edge kinds (`ANALYSIS_SPEC.md` §b.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EdgeKind {
    /// `D`: data dependence, same activation.
    D,
    /// `DO`: data dependence between unordered ops of one network (IR-23).
    Do,
    /// `C`: control dependence (guard, branch, EN, zone).
    C,
    /// `P`: parameter passing / call linkage.
    P,
    /// `NS`: `Post(l) → Pre(l)` (same context).
    Ns,
    /// `X`: cross-task.
    X,
    /// `E`: external writer.
    E,
    /// `IO`: process image.
    Io,
    /// `R`: restart.
    R,
}

impl EdgeKind {
    /// Every kind, in order.
    pub const ALL: [Self; 9] = [
        Self::D,
        Self::Do,
        Self::C,
        Self::P,
        Self::Ns,
        Self::X,
        Self::E,
        Self::Io,
        Self::R,
    ];

    /// The spec spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::D => "D",
            Self::Do => "DO",
            Self::C => "C",
            Self::P => "P",
            Self::Ns => "NS",
            Self::X => "X",
            Self::E => "E",
            Self::Io => "IO",
            Self::R => "R",
        }
    }

    /// The English explanation label (`ANALYSIS_SPEC.md` §b.2).
    pub const fn label(self) -> &'static str {
        match self {
            Self::D => "same scan",
            Self::Do => "same or next scan (order not known)",
            Self::C => "same scan (controls)",
            Self::P => "via call",
            Self::Ns => "next scan",
            Self::X => "other task",
            Self::E => "external write (HMI/communication)",
            Self::Io => "input/output",
            Self::R => "on restart",
        }
    }
}

/// `W(reason)`: the closed list of widening reasons (`ANALYSIS_SPEC.md` §b.2, b.11 invariant
/// 3; `IR_SPEC.md` §6.10). Each value is one bit in [`Flags::w`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum WReason {
    /// Opaque op/body: `unknown-instruction` (CR-3).
    UnknownInstruction = 0,
    /// Catalogue `known-name-unverified` or `unverified-semantics` (CR-6).
    UnverifiedSemantics,
    /// Opaque: `know-how-protected`.
    KnowHowProtected,
    /// Opaque: `source-protected`.
    SourceProtected,
    /// Opaque: `stl`.
    Stl,
    /// Opaque: `graph`.
    Graph,
    /// Opaque: `sfc`.
    Sfc,
    /// Opaque: `l5x-fbd-unsupported`.
    L5xFbdUnsupported,
    /// Opaque: `parse-failure`.
    ParseFailure,
    /// Opaque: `unsupported-statement`.
    UnsupportedStatement,
    /// Opaque: `sd-graphical-provisional` (provisional SD semantics).
    SdGraphicalProvisional,
    /// `provisional-version` (IR-07).
    ProvisionalVersion,
    /// `Top`: pointer / ANY / VARIANT target, invisible body, unknown effects (§d.5).
    PointerTarget,
    /// `AnyElem`: variable array index (§d.4).
    VariableIndex,
    /// Unresolved alias or `AT` overlay.
    UnresolvedAlias,
    /// Unresolved symbol or callee (treated as `Top`, lp-ir D-05, Q-L2).
    UnresolvedSymbol,
    /// A pin whose direction is unknown (CR-2).
    DirectionUnknownPin,
    /// Absolute access overlapping symbolic locations of unknown address (IR-17).
    UnknownAddress,
    /// Undefined temp value (§b.9).
    UndefinedTemp,
    /// Byte/word slice written as the whole location (lp-lower L-08).
    PartialSlice,
    /// Code entered from unknown code (no resolved caller, not a task root).
    UnknownCaller,
    /// Collapsed array (reserved; arrays are not expanded in v0, see `DESIGN_NOTES.md` G-03).
    CollapsedArray,
    /// Any other opaque reason (e.g. `conflicting-definitions`); kept verbatim in coverage.
    OpaqueOther,
    /// A widening tag the graph does not classify; kept verbatim in coverage.
    Unclassified,
}

impl WReason {
    /// Every reason, in bit order.
    pub const ALL: [Self; 24] = [
        Self::UnknownInstruction,
        Self::UnverifiedSemantics,
        Self::KnowHowProtected,
        Self::SourceProtected,
        Self::Stl,
        Self::Graph,
        Self::Sfc,
        Self::L5xFbdUnsupported,
        Self::ParseFailure,
        Self::UnsupportedStatement,
        Self::SdGraphicalProvisional,
        Self::ProvisionalVersion,
        Self::PointerTarget,
        Self::VariableIndex,
        Self::UnresolvedAlias,
        Self::UnresolvedSymbol,
        Self::DirectionUnknownPin,
        Self::UnknownAddress,
        Self::UndefinedTemp,
        Self::PartialSlice,
        Self::UnknownCaller,
        Self::CollapsedArray,
        Self::OpaqueOther,
        Self::Unclassified,
    ];

    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UnknownInstruction => "unknown-instruction",
            Self::UnverifiedSemantics => "unverified-semantics",
            Self::KnowHowProtected => "know-how-protected",
            Self::SourceProtected => "source-protected",
            Self::Stl => "stl",
            Self::Graph => "graph",
            Self::Sfc => "sfc",
            Self::L5xFbdUnsupported => "l5x-fbd-unsupported",
            Self::ParseFailure => "parse-failure",
            Self::UnsupportedStatement => "unsupported-statement",
            Self::SdGraphicalProvisional => "sd-graphical-provisional",
            Self::ProvisionalVersion => "provisional-version",
            Self::PointerTarget => "pointer-target",
            Self::VariableIndex => "variable-index",
            Self::UnresolvedAlias => "unresolved-alias",
            Self::UnresolvedSymbol => "unresolved-symbol",
            Self::DirectionUnknownPin => "direction-unknown-pin",
            Self::UnknownAddress => "unknown-address",
            Self::UndefinedTemp => "undefined-temp",
            Self::PartialSlice => "partial-slice",
            Self::UnknownCaller => "unknown-caller",
            Self::CollapsedArray => "collapsed-array",
            Self::OpaqueOther => "opaque-other",
            Self::Unclassified => "unclassified-widening",
        }
    }

    /// The bit of this reason in [`Flags::w`].
    pub const fn bit(self) -> u32 {
        1 << (self as u8)
    }
}

/// `M(reason)`: context merging in context-insensitive mode (`ANALYSIS_SPEC.md` §b.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum MReason {
    /// A unit with more than one call site (`P` edges).
    SharedCallSites = 0,
    /// A formal bound at more than one call site (IR-19 aliasing).
    SharedFormal,
    /// Different FB instances merged in `InstT(F)`.
    MergedInstances,
}

impl MReason {
    /// Every reason, in bit order.
    pub const ALL: [Self; 3] = [
        Self::SharedCallSites,
        Self::SharedFormal,
        Self::MergedInstances,
    ];

    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SharedCallSites => "shared-call-sites",
            Self::SharedFormal => "shared-formal",
            Self::MergedInstances => "merged-instances",
        }
    }

    /// The bit of this reason in [`Flags::m`].
    pub const fn bit(self) -> u8 {
        1 << (self as u8)
    }
}

/// The flags of one edge: `W` reasons, `M` reasons and `K` catalogue entries
/// (`ANALYSIS_SPEC.md` §b.2).
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Flags {
    /// `W` bits ([`WReason::bit`]).
    pub w: u32,
    /// `M` bits ([`MReason::bit`]).
    pub m: u8,
    /// `K(entry)`: catalogue entry ids (sorted, unique).
    pub k: Vec<String>,
}

impl Flags {
    /// No flags.
    pub const NONE: Self = Self {
        w: 0,
        m: 0,
        k: Vec::new(),
    };

    /// One `W` reason.
    pub fn w(r: WReason) -> Self {
        Self {
            w: r.bit(),
            ..Self::default()
        }
    }

    /// One `M` reason.
    pub fn m(r: MReason) -> Self {
        Self {
            m: r.bit(),
            ..Self::default()
        }
    }

    /// One `K` entry.
    pub fn k(entry: &str) -> Self {
        Self {
            k: vec![entry.to_owned()],
            ..Self::default()
        }
    }

    /// The union of two flag sets.
    #[must_use]
    pub fn union(&self, other: &Self) -> Self {
        let mut k = self.k.clone();
        for e in &other.k {
            if !k.contains(e) {
                k.push(e.clone());
            }
        }
        k.sort();
        Self {
            w: self.w | other.w,
            m: self.m | other.m,
            k,
        }
    }

    /// `true` if no flag is set.
    pub fn is_empty(&self) -> bool {
        self.w == 0 && self.m == 0 && self.k.is_empty()
    }

    /// The `W` reasons.
    pub fn w_reasons(&self) -> impl Iterator<Item = WReason> + '_ {
        WReason::ALL.into_iter().filter(|r| self.w & r.bit() != 0)
    }

    /// The `M` reasons.
    pub fn m_reasons(&self) -> impl Iterator<Item = MReason> + '_ {
        MReason::ALL.into_iter().filter(|r| self.m & r.bit() != 0)
    }

    /// Text form, e.g. `W(variable-index) M(merged-instances) K(siemens.ton)`.
    pub fn text(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        parts.extend(self.w_reasons().map(|r| format!("W({})", r.as_str())));
        parts.extend(self.m_reasons().map(|r| format!("M({})", r.as_str())));
        parts.extend(self.k.iter().map(|e| format!("K({e})")));
        parts.join(" ")
    }
}

/// Why an edge exists: the construction rule, with its spec section (b.11 invariant 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Rule {
    /// §b.4: a reaching definition of a used location.
    ReachingDef,
    /// §b.4: an entry value (`Pre`, `Fi`, `Undef`) reaching a use.
    EntryValue,
    /// §b.4: a definition reaching the exit (`Post`, `Fo`).
    ExitValue,
    /// §b.4/§b.9: the entry value reaching the exit of a task root (`Pre → Post`).
    PassThrough,
    /// IR §7.2: the value of another op's output pin (`OpResult`).
    OpResult,
    /// §b.5: post-dominator control dependence.
    ControlDep,
    /// §b.5: the call op controls its parameter nodes (EN).
    CallControl,
    /// §b.5: a zone controls the ops inside it.
    Zone,
    /// §b.6: parameter passing (`Ai → Fi`, `Fo → Ao`).
    Param,
    /// §b.6: implicit global linkage (`REF`/`MOD`).
    Link,
    /// §b.8: `Post → Pre`.
    NextScan,
    /// §b.8: `Init → Pre`.
    Restart,
    /// §b.8: a startup task's exit values.
    StartupExit,
    /// §b.8: `In → Pre`, `Post → Out`.
    ProcessImage,
    /// §b.8/A-05: immediate (peripheral) access at the op.
    Immediate,
    /// §b.8: `Clock` read by a timed op.
    Clock,
    /// §b.7: cross-task hub edges (AN-01).
    CrossTask,
    /// §b.9: external writer.
    External,
    /// §b.9: undefined temp.
    Undefined,
    /// §d.5: `Top` hub (writes to / reads of `Top`).
    Top,
}

impl Rule {
    /// The canonical spelling with the spec section.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReachingDef => "b.4 reaching-def",
            Self::EntryValue => "b.4 entry-value",
            Self::ExitValue => "b.4 exit-value",
            Self::PassThrough => "b.4 pass-through",
            Self::OpResult => "ir.7.2 op-result",
            Self::ControlDep => "b.5 control-dependence",
            Self::CallControl => "b.5 call-en",
            Self::Zone => "b.5 zone",
            Self::Param => "b.6 parameter",
            Self::Link => "b.6 implicit-global",
            Self::NextScan => "b.8 next-scan",
            Self::Restart => "b.8 restart",
            Self::StartupExit => "b.8 startup-exit",
            Self::ProcessImage => "b.8 process-image",
            Self::Immediate => "b.8 immediate-access",
            Self::Clock => "b.8 clock",
            Self::CrossTask => "b.7 cross-task",
            Self::External => "b.9 external-writer",
            Self::Undefined => "b.9 undefined-temp",
            Self::Top => "d.5 top",
        }
    }
}

/// Graph node kinds (`ANALYSIS_SPEC.md` §b.1). `frame` indexes [`ScanDg::frames`]; `loc`
/// indexes the location table; `ctx` indexes [`ScanDg::contexts`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NodeKind {
    /// `Op(o, κ)`: an L3 op in a frame. `net` is the 1-based network ordinal (0 for the
    /// synthetic op of an opaque body); `op` the op index.
    Op {
        /// Frame.
        frame: u32,
        /// Network ordinal.
        net: u32,
        /// Op index.
        op: u32,
    },
    /// `Br(o, κ)`: the condition of a jump, return, zone or text-body branch.
    Br {
        /// Frame.
        frame: u32,
        /// Network ordinal.
        net: u32,
        /// Op index.
        op: u32,
    },
    /// `Ai(c, p)` / `Ao(c, p)` for a named parameter `p` of call op `c` (`input` = `Ai`).
    Param {
        /// Calling frame.
        frame: u32,
        /// Network ordinal.
        net: u32,
        /// Call op index.
        op: u32,
        /// Formal parameter name.
        pin: String,
        /// `true` for `Ai` (copy-in), `false` for `Ao` (copy-out).
        input: bool,
    },
    /// `Ai(c, g)` / `Ao(c, g)` for an implicit global `g` of the callee (`REF`/`MOD`).
    Link {
        /// Calling frame.
        frame: u32,
        /// Network ordinal.
        net: u32,
        /// Call op index.
        op: u32,
        /// The global location.
        loc: u32,
        /// `true` for `Ai`, `false` for `Ao`.
        input: bool,
    },
    /// `Fi(u, p)`: formal-in (entry value) of a frame.
    Fi {
        /// Frame.
        frame: u32,
        /// Location.
        loc: u32,
    },
    /// `Fo(u, p)`: formal-out (exit value) of a frame.
    Fo {
        /// Frame.
        frame: u32,
        /// Location.
        loc: u32,
    },
    /// `Pre(l)`: value of `l` at the start of an activation of context `ctx`.
    Pre {
        /// Location.
        loc: u32,
        /// Context.
        ctx: u32,
    },
    /// `Post(l)`: value of `l` at the end of an activation of context `ctx`.
    Post {
        /// Location.
        loc: u32,
        /// Context.
        ctx: u32,
    },
    /// `In(l)`: process-image input source.
    In(u32),
    /// `Out(l)`: process-image output sink.
    Out(u32),
    /// `Ext(l)`: external writer source.
    Ext(u32),
    /// `Init(l)`: start / retained value at restart.
    Init(u32),
    /// `Hub(l, t, dir)`: cross-task hub (`out` = written in `ctx`).
    Hub {
        /// Location.
        loc: u32,
        /// Context.
        ctx: u32,
        /// `true` for the writing side.
        out: bool,
    },
    /// `Undef(t)`: undefined temp values of context `t`.
    Undef(u32),
    /// `Clock`.
    Clock,
    /// Hub for writes to `Top` (a may-definition of every location, §d.5).
    TopIn,
    /// Hub for reads of `Top` (every definition reaches them, §d.5).
    TopOut,
}

impl NodeKind {
    /// The node's frame, for nodes that belong to one.
    pub const fn frame(&self) -> Option<u32> {
        match self {
            Self::Op { frame, .. }
            | Self::Br { frame, .. }
            | Self::Param { frame, .. }
            | Self::Link { frame, .. }
            | Self::Fi { frame, .. }
            | Self::Fo { frame, .. } => Some(*frame),
            _ => None,
        }
    }

    /// The node's location, for location nodes.
    pub const fn loc(&self) -> Option<u32> {
        match self {
            Self::Link { loc, .. }
            | Self::Fi { loc, .. }
            | Self::Fo { loc, .. }
            | Self::Hub { loc, .. }
            | Self::Pre { loc, .. }
            | Self::Post { loc, .. }
            | Self::In(loc)
            | Self::Out(loc)
            | Self::Ext(loc)
            | Self::Init(loc) => Some(*loc),
            _ => None,
        }
    }

    /// The kind name used in dumps (`Op`, `Br`, `Ai`, `Ao`, `Fi` ...).
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Op { .. } => "Op",
            Self::Br { .. } => "Br",
            Self::Param { input: true, .. } | Self::Link { input: true, .. } => "Ai",
            Self::Param { input: false, .. } | Self::Link { input: false, .. } => "Ao",
            Self::Fi { .. } => "Fi",
            Self::Fo { .. } => "Fo",
            Self::Pre { .. } => "Pre",
            Self::Post { .. } => "Post",
            Self::In(_) => "In",
            Self::Out(_) => "Out",
            Self::Ext(_) => "Ext",
            Self::Init(_) => "Init",
            Self::Hub { .. } => "Hub",
            Self::Undef(_) => "Undef",
            Self::Clock => "Clock",
            Self::TopIn => "TopIn",
            Self::TopOut => "TopOut",
        }
    }

    /// `true` for nodes that stand for code (ops, branches and their parameter nodes).
    pub const fn is_code(&self) -> bool {
        matches!(
            self,
            Self::Op { .. } | Self::Br { .. } | Self::Param { .. } | Self::Link { .. }
        )
    }
}

/// One edge (`ANALYSIS_SPEC.md` §b.2): `(src, dst, kind, flags, provenance)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Edge {
    /// Source node.
    pub src: u32,
    /// Destination node.
    pub dst: u32,
    /// Kind.
    pub kind: EdgeKind,
    /// Index into [`ScanDg::flag_sets`] (0 = no flag).
    pub flags: u32,
    /// The rule that created the edge.
    pub rule: Rule,
    /// The location the dependence is about (`u32::MAX` if none).
    pub loc: u32,
}

/// Compressed adjacency (CSR): `targets[offsets[n]..offsets[n + 1]]` are the edge indices of
/// node `n`, sorted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Csr {
    offsets: Vec<u32>,
    edges: Vec<u32>,
}

impl Csr {
    /// Builds the adjacency of `n` nodes keyed by `key(edge)`.
    pub(crate) fn build(n: usize, edges: &[Edge], key: impl Fn(&Edge) -> u32) -> Self {
        let mut counts = vec![0_u32; n + 1];
        for e in edges {
            if let Some(c) = counts.get_mut(key(e) as usize + 1) {
                *c += 1;
            }
        }
        for i in 1..counts.len() {
            counts[i] += counts[i - 1];
        }
        let mut fill = counts.clone();
        let mut out = vec![0_u32; edges.len()];
        for (i, e) in (0_u32..).zip(edges) {
            let slot = &mut fill[key(e) as usize];
            out[*slot as usize] = i;
            *slot += 1;
        }
        Self {
            offsets: counts,
            edges: out,
        }
    }

    /// The edge indices of node `n`.
    pub fn of(&self, n: u32) -> &[u32] {
        let n = n as usize;
        match (self.offsets.get(n), self.offsets.get(n + 1)) {
            (Some(&a), Some(&b)) => self.edges.get(a as usize..b as usize).unwrap_or(&[]),
            _ => &[],
        }
    }
}

/// A frame: one analysed copy of a unit body (`Op(o, κ)`'s `κ`, §d.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameInfo {
    /// The unit.
    pub unit: lp_ir::Sik,
    /// The unit's name (display).
    pub unit_name: String,
    /// `true` for the context-insensitive copy (one per unit, all call sites merged).
    pub shared: bool,
    /// Instance-sensitive clones: the call path from the task root, as
    /// `(unit SIK, network ordinal, op index)` per call.
    pub path: Vec<(lp_ir::Sik, u32, u32)>,
    /// The concrete instance storage of an FB clone (display form), if known.
    pub instance: Option<String>,
    /// Contexts (indices into [`ScanDg::contexts`]) that may execute the frame.
    pub contexts: Vec<u32>,
    /// Contexts whose root this frame is.
    pub root_of: Vec<u32>,
    /// Number of call sites linked to the frame.
    pub call_sites: u32,
    /// Callee frame of each resolved call op `(network ordinal, op index)`.
    pub calls: BTreeMap<(u32, u32), u32>,
    /// The unit is an F-unit (`ANALYSIS_SPEC.md` §c.1).
    pub f_unit: bool,
    /// Entered from unknown code: no resolved caller and not a context root.
    pub external_unknown: bool,
}

/// One execution context (task, F-runtime group or `$unscheduled`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextInfo {
    /// SIK.
    pub sik: lp_ir::Sik,
    /// `task`, `runtime-group` or `unscheduled`.
    pub kind: &'static str,
    /// Startup task (restart edges only).
    pub restart_only: bool,
}

/// The empty flag set (static, for references).
pub(crate) static NO_FLAGS: Flags = Flags::NONE;

/// Interning table for flag sets (id 0 is the empty set).
#[derive(Debug, Clone, Default)]
pub(crate) struct FlagTable {
    pub(crate) sets: Vec<Flags>,
    index: BTreeMap<Flags, u32>,
}

impl FlagTable {
    pub(crate) fn new() -> Self {
        let mut t = Self::default();
        t.intern(&Flags::NONE);
        t
    }

    pub(crate) fn intern(&mut self, f: &Flags) -> u32 {
        if let Some(i) = self.index.get(f) {
            return *i;
        }
        let i = u32::try_from(self.sets.len()).unwrap_or(u32::MAX);
        self.sets.push(f.clone());
        self.index.insert(f.clone(), i);
        i
    }

    pub(crate) fn get(&self, i: u32) -> &Flags {
        self.sets.get(i as usize).unwrap_or(&NO_FLAGS)
    }

    pub(crate) fn union(&mut self, a: u32, b: u32) -> u32 {
        if a == 0 {
            return b;
        }
        if b == 0 || a == b {
            return a;
        }
        let u = self.get(a).union(self.get(b));
        self.intern(&u)
    }
}

/// A node with its display label and the facts slicing needs.
#[derive(Clone)]
pub struct NodeInfo {
    /// Kind.
    pub kind: NodeKind,
    /// The node is widened (`ANALYSIS_SPEC.md` §b.2): an opaque op, an unresolved call,
    /// `Top`/`Undef` hubs. Paths that pass through or start at it count as widened.
    pub widened: bool,
    /// The node defines a location (for feeder traces: "writer").
    pub defines: bool,
    /// The node reads `Top`.
    pub reads_top: bool,
    /// Widen reasons and source references, boxed because most nodes have neither (memory:
    /// 56 instead of 96 bytes per node, `DESIGN_NOTES.md` G-22, ADR-0050).
    extra: Option<Box<NodeExtra>>,
}

/// The rarely present lists of a node.
#[derive(Debug, Clone, Default)]
struct NodeExtra {
    widen_reasons: Vec<String>,
    source: Vec<String>,
}

impl NodeInfo {
    /// A node of `kind` with no facts yet.
    pub(crate) const fn new(kind: NodeKind) -> Self {
        Self {
            kind,
            widened: false,
            defines: false,
            reads_top: false,
            extra: None,
        }
    }

    /// Why it is widened (sorted, unique; raw reasons for coverage).
    pub fn widen_reasons(&self) -> &[String] {
        self.extra
            .as_ref()
            .map_or(&[], |x| x.widen_reasons.as_slice())
    }

    /// Source references (op nodes: the IR op's provenance, rendered `path:line:col`).
    pub fn source(&self) -> &[String] {
        self.extra.as_ref().map_or(&[], |x| x.source.as_slice())
    }

    fn extra_mut(&mut self) -> &mut NodeExtra {
        self.extra.get_or_insert_with(Box::default)
    }

    /// Adds `reason` to the sorted, unique widen reasons.
    pub(crate) fn add_widen_reason(&mut self, reason: &str) {
        if !self.widen_reasons().iter().any(|r| r == reason) {
            let x = self.extra_mut();
            x.widen_reasons.push(reason.to_owned());
            x.widen_reasons.sort();
        }
    }

    /// Replaces the source references (nothing is stored for an empty list).
    pub(crate) fn set_source(&mut self, source: Vec<String>) {
        if source.is_empty() {
            if let Some(x) = &mut self.extra {
                x.source = source;
            }
        } else {
            self.extra_mut().source = source;
        }
    }

    /// Sorts and deduplicates the source references.
    pub(crate) fn normalise_source(&mut self) {
        if let Some(x) = &mut self.extra {
            x.source.sort();
            x.source.dedup();
        }
    }
}

// Equality and the debug form are those of the former plain struct (every field in the
// former order), so no test or dump depends on how the lists are stored.
impl PartialEq for NodeInfo {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.widened == other.widened
            && self.widen_reasons() == other.widen_reasons()
            && self.source() == other.source()
            && self.defines == other.defines
            && self.reads_top == other.reads_top
    }
}

impl Eq for NodeInfo {}

#[allow(
    clippy::missing_fields_in_debug,
    reason = "`extra` is shown as the two lists it holds, in the former field order"
)]
impl std::fmt::Debug for NodeInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NodeInfo")
            .field("kind", &self.kind)
            .field("widened", &self.widened)
            .field("widen_reasons", &self.widen_reasons())
            .field("source", &self.source())
            .field("defines", &self.defines)
            .field("reads_top", &self.reads_top)
            .finish()
    }
}

/// Set of nodes (bitset over node indices).
pub type NodeSet = BitSet;

#[cfg(test)]
mod node_info_tests {
    use super::{NodeInfo, NodeKind};

    #[test]
    fn a_node_without_lists_stores_nothing_and_reads_empty() {
        let mut n = NodeInfo::new(NodeKind::Clock);
        n.set_source(Vec::new());
        n.normalise_source();
        assert!(n.extra.is_none());
        assert!(n.source().is_empty() && n.widen_reasons().is_empty());
        assert_eq!(size_of::<NodeInfo>(), 56, "G-22");
    }

    #[test]
    fn widen_reasons_stay_sorted_and_unique() {
        let mut n = NodeInfo::new(NodeKind::TopIn);
        for r in ["unresolved-call", "pointer-target", "unresolved-call", "a"] {
            n.add_widen_reason(r);
        }
        assert_eq!(
            n.widen_reasons(),
            ["a", "pointer-target", "unresolved-call"]
        );
        assert!(n.source().is_empty());
    }

    #[test]
    fn equality_and_debug_ignore_how_the_lists_are_stored() {
        let plain = NodeInfo::new(NodeKind::Clock);
        let mut emptied = NodeInfo::new(NodeKind::Clock);
        emptied.set_source(vec!["a.scl:1:1".to_owned()]);
        emptied.set_source(Vec::new());
        assert!(emptied.extra.is_some());
        assert_eq!(plain, emptied);
        assert_eq!(format!("{plain:?}"), format!("{emptied:?}"));
        assert_eq!(
            format!("{plain:?}"),
            "NodeInfo { kind: Clock, widened: false, widen_reasons: [], source: [], \
             defines: false, reads_top: false }"
        );
        let mut s = NodeInfo::new(NodeKind::Clock);
        s.set_source(vec![
            "b:2:1".to_owned(),
            "a:1:1".to_owned(),
            "b:2:1".to_owned(),
        ]);
        s.normalise_source();
        assert_eq!(s.source(), ["a:1:1", "b:2:1"]);
        assert_ne!(s, plain);
    }
}
