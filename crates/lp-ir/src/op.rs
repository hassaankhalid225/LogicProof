//! Normalised operations (L3, `IR_SPEC.md` §6).

use std::collections::{BTreeMap, BTreeSet};

use crate::expr::{ExprId, ExprPool};
use crate::fact::Fact;
use crate::ident::Sik;
use crate::location::Location;
use crate::provenance::SourceRef;

/// Reasons for opaque ops, bodies and networks (`IR_SPEC.md` §6.10).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OpaqueReason {
    /// `unknown-instruction` (IR-36).
    UnknownInstruction,
    /// `know-how-protected`.
    KnowHowProtected,
    /// `source-protected` (L5X `EncodedData`).
    SourceProtected,
    /// `stl`.
    Stl,
    /// `graph`.
    Graph,
    /// `sfc`.
    Sfc,
    /// `l5x-fbd-unsupported`.
    L5xFbdUnsupported,
    /// `parse-failure` (blocking diagnostic, IR-40).
    ParseFailure,
    /// `unsupported-statement`.
    UnsupportedStatement,
    /// `sd-graphical-provisional` (IR-39).
    SdGraphicalProvisional,
    /// `provisional-version` (IR-07).
    ProvisionalVersion,
    /// `pointer-target`.
    PointerTarget,
    /// A reason not in the spec list (kept verbatim, never dropped).
    Other(String),
}

impl OpaqueReason {
    /// The canonical spelling.
    pub fn as_str(&self) -> &str {
        match self {
            Self::UnknownInstruction => "unknown-instruction",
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
            Self::Other(s) => s,
        }
    }
}

/// Whether a change inside an opaque element can be detected (`IR_SPEC.md` §6.10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContentStatus {
    /// Content visible (STL, GRAPH ...): changes are detectable.
    Visible,
    /// Content invisible (know-how protection, encoded AOI): changes are not detectable.
    Invisible,
}

impl ContentStatus {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Visible => "visible",
            Self::Invisible => "invisible",
        }
    }
}

/// Why an op is not precise. An op's widening set is non-empty iff a conservative rule was
/// used (`IR_SPEC.md` §14 invariant 5).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Widening {
    /// Non-constant array index (`AnyElem`, IR-17).
    VariableIndex,
    /// Pointer/ANY/VARIANT target resolved to `Top` (IR-17).
    PointerTarget,
    /// Unresolved alias or `AT` overlay (IR-17).
    UnresolvedAlias,
    /// Unresolved symbol (`Pseudo(Unresolved)`).
    UnresolvedSymbol,
    /// A pin whose direction is unknown (treated as input and output, §7.1 step 2).
    DirectionUnknownPin,
    /// Element parsed with `parser.try_nearest_version` (IR-07).
    ProvisionalVersion,
    /// Conservative catalogue default (e.g. "every output depends on every input", §6.6).
    CatalogueDefault,
    /// Absolute access overlapping symbolic locations with unknown address (IR-17).
    UnknownAddress,
    /// Another reason, kept verbatim.
    Other(String),
}

impl Widening {
    /// The canonical spelling.
    pub fn as_str(&self) -> &str {
        match self {
            Self::VariableIndex => "variable-index",
            Self::PointerTarget => "pointer-target",
            Self::UnresolvedAlias => "unresolved-alias",
            Self::UnresolvedSymbol => "unresolved-symbol",
            Self::DirectionUnknownPin => "direction-unknown-pin",
            Self::ProvisionalVersion => "provisional-version",
            Self::CatalogueDefault => "catalogue-default",
            Self::UnknownAddress => "unknown-address",
            Self::Other(s) => s,
        }
    }
}

/// Edge kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EdgeKind {
    /// Rising edge.
    Rising,
    /// Falling edge.
    Falling,
}

/// Set/reset dominance (`IR_SPEC.md` §6.4). `Unknown` until verified.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Dominance {
    /// Set dominates.
    Set,
    /// Reset dominates.
    Reset,
    /// Not known.
    Unknown,
}

/// Zone kinds (`IR_SPEC.md` §6.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ZoneKind {
    /// L5X `MCR`.
    Mcr,
    /// L5X `AFI`-like.
    AfiLike,
    /// L5X `TND`.
    Tnd,
}

/// An input-pin binding.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PinIn {
    /// Supplied with this value.
    Expr(ExprId),
    /// Not supplied (`OpenCon`, empty actual). The previous value is kept (§6.7).
    NotSupplied,
}

/// An output or in/out pin binding.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PinOut {
    /// Bound to this location.
    Loc(Location),
    /// Not supplied.
    NotSupplied,
}

/// Call target.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Callee {
    /// A unit, by SIK.
    Unit(Sik),
    /// A callee name that could not be resolved (kept as written).
    Unresolved(String),
}

/// The kind-specific fields of an op (`IR_SPEC.md` §6.2).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OpKind {
    /// `target := value` when the guard holds.
    Assign {
        /// Target.
        target: Location,
        /// Value.
        value: ExprId,
    },
    /// Flip-flop.
    SetReset {
        /// Target.
        target: Location,
        /// Set input.
        set: ExprId,
        /// Reset input.
        reset: ExprId,
        /// Dominance.
        dominance: Dominance,
    },
    /// Edge detection with explicit memory.
    Edge {
        /// Rising or falling.
        edge: EdgeKind,
        /// Input.
        input: ExprId,
        /// Memory location (read and written; persistent).
        mem: Location,
        /// Output location, if the result is stored; otherwise consumers use
        /// [`Expr::OpResult`](crate::Expr::OpResult).
        out: Option<Location>,
    },
    /// Stateful instruction (timer, counter, safety instruction) on an instance.
    Stateful {
        /// Catalogue id.
        catalogue_id: String,
        /// Version.
        version: Fact<String>,
        /// Instance location.
        instance: Location,
        /// Input pins.
        in_bind: BTreeMap<String, PinIn>,
        /// Output pins.
        out_bind: BTreeMap<String, PinOut>,
    },
    /// Call of a user FB/FC/AOI.
    Call {
        /// Callee.
        callee: Callee,
        /// Instance (FB/AOI calls).
        instance: Option<Location>,
        /// Input parameters.
        in_bind: BTreeMap<String, PinIn>,
        /// In/out parameters.
        inout_bind: BTreeMap<String, PinOut>,
        /// Output parameters.
        out_bind: BTreeMap<String, PinOut>,
        /// EN.
        en: ExprId,
    },
    /// Conditional jump.
    Jump {
        /// Condition.
        cond: ExprId,
        /// Target label.
        target: String,
        /// Jump if the condition is false.
        negate: bool,
    },
    /// Jump list.
    JumpList {
        /// Index.
        index: ExprId,
        /// Targets in order.
        targets: Vec<String>,
    },
    /// Return.
    Return {
        /// Condition.
        cond: ExprId,
    },
    /// Start of a zone.
    ZoneBegin {
        /// Zone kind.
        zone: ZoneKind,
        /// Condition.
        cond: ExprId,
    },
    /// End of a zone.
    ZoneEnd {
        /// Zone kind.
        zone: ZoneKind,
        /// Condition.
        cond: ExprId,
    },
    /// Label (jump target).
    Label {
        /// Label name.
        name: String,
    },
    /// Anything not modelled (IR-21).
    Opaque {
        /// Reason.
        reason: OpaqueReason,
        /// Locations read (set).
        reads: BTreeSet<Location>,
        /// Locations written (set; may-define).
        writes: BTreeSet<Location>,
        /// Fresh persistent state location.
        state: Location,
        /// Whether a content change is detectable.
        content_status: ContentStatus,
    },
}

impl OpKind {
    /// The canonical spelling of the kind.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Assign { .. } => "assign",
            Self::SetReset { .. } => "set-reset",
            Self::Edge { .. } => "edge",
            Self::Stateful { .. } => "stateful",
            Self::Call { .. } => "call",
            Self::Jump { .. } => "jump",
            Self::JumpList { .. } => "jump-list",
            Self::Return { .. } => "return",
            Self::ZoneBegin { .. } => "zone-begin",
            Self::ZoneEnd { .. } => "zone-end",
            Self::Label { .. } => "label",
            Self::Opaque { .. } => "opaque",
        }
    }
}

/// One L3 op (`IR_SPEC.md` §6.2).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Op {
    /// Kind-specific fields.
    pub kind: OpKind,
    /// Guard (`Const(TRUE)` when unconditional).
    pub guard: ExprId,
    /// Widening reasons; empty when precise.
    pub widening: BTreeSet<Widening>,
    /// Contributing sources (presentation; sorted canonically when serialised, IR-24).
    pub provenance: Vec<SourceRef>,
    /// `Parts` document order hint (presentation, IR-23).
    pub doc_order: Option<u32>,
}

impl Op {
    /// An op with no widening, provenance or order hint.
    pub fn new(kind: OpKind, guard: ExprId) -> Self {
        Self {
            kind,
            guard,
            widening: BTreeSet::new(),
            provenance: Vec::new(),
            doc_order: None,
        }
    }
}

/// A basic block of a statement-level CFG (text bodies, `IR_SPEC.md` §6.12).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CfgBlock {
    /// Op indices in execution order.
    pub ops: Vec<u32>,
    /// Successor block indices (a set).
    pub succs: Vec<u32>,
}

/// The order of ops inside one network.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OpOrder {
    /// Graph network (IR-23): only wire-induced pairs are ordered. `(a, b)` means op `a`
    /// runs before op `b`. The relation is closed transitively before hashing; the op list
    /// order itself is not semantic.
    Partial {
        /// Ordered pairs of op indices.
        before: BTreeSet<(u32, u32)>,
    },
    /// Ops run in list order (statement order, IR-22).
    Sequential,
    /// A statement-level CFG over the op list (text bodies). The op list order is semantic.
    Cfg {
        /// Entry block.
        entry: u32,
        /// Blocks.
        blocks: Vec<CfgBlock>,
    },
}

/// The L3 content of one network: expression pool, ops and their order.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NetworkOps {
    /// Expressions referenced by the ops.
    pub exprs: ExprPool,
    /// The ops.
    pub ops: Vec<Op>,
    /// Their order.
    pub order: OpOrder,
}

impl NetworkOps {
    /// No ops, in a partial order (an empty graph network).
    pub fn empty_graph() -> Self {
        Self {
            exprs: ExprPool::new(),
            ops: Vec::new(),
            order: OpOrder::Partial {
                before: BTreeSet::new(),
            },
        }
    }
}
