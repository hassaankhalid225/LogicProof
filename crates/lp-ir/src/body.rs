//! Bodies and networks: L2 (graph and text, `IR_SPEC.md` §4.10–§4.12) together with L3 ops
//! (IR-01: both are kept in one snapshot; L2 is the source of truth for presentation, L3 for
//! analysis).

use std::collections::{BTreeMap, BTreeSet};

use lp_canon::Sha256Digest;

use crate::attr::MultilingualText;
use crate::fact::Fact;
use crate::literal::Literal;
use crate::location::Location;
use crate::op::{ContentStatus, NetworkOps, OpaqueReason};
use crate::provenance::SourceRef;

/// Programming language (`IR_SPEC.md` §4.6). `F_LAD`/`F_FBD` map to `Lad`/`Fbd` plus a
/// safety class (§13.1); the raw value stays in the attributes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Language {
    /// `LAD`.
    Lad,
    /// `FBD`.
    Fbd,
    /// `SCL`.
    Scl,
    /// `STL`.
    Stl,
    /// `GRAPH`.
    Graph,
    /// L5X `RLL`.
    Rll,
    /// L5X `ST`.
    St,
    /// L5X `FBD`.
    L5xFbd,
    /// `SFC`.
    Sfc,
    /// Several languages in one body.
    Mixed,
    /// Data unit (DB, UDT, tag table).
    Data,
    /// Any other value, kept verbatim.
    Other(String),
}

impl Language {
    /// The canonical spelling.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Lad => "LAD",
            Self::Fbd => "FBD",
            Self::Scl => "SCL",
            Self::Stl => "STL",
            Self::Graph => "GRAPH",
            Self::Rll => "RLL",
            Self::St => "ST",
            Self::L5xFbd => "L5X_FBD",
            Self::Sfc => "SFC",
            Self::Mixed => "MIXED",
            Self::Data => "DATA",
            Self::Other(s) => s,
        }
    }
}

/// `Access Scope` values (`IR_SPEC.md` §4.11).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AccessScope {
    /// `LocalVariable`.
    LocalVariable,
    /// `GlobalVariable`.
    GlobalVariable,
    /// `LiteralConstant`.
    LiteralConstant,
    /// `TypedConstant`.
    TypedConstant,
    /// `LocalConstant`.
    LocalConstant,
    /// `GlobalConstant`.
    GlobalConstant,
    /// `Label`.
    Label,
    /// `Call`.
    Call,
    /// Any other value, kept verbatim.
    Other(String),
}

impl AccessScope {
    /// The vendor spelling.
    pub fn as_str(&self) -> &str {
        match self {
            Self::LocalVariable => "LocalVariable",
            Self::GlobalVariable => "GlobalVariable",
            Self::LiteralConstant => "LiteralConstant",
            Self::TypedConstant => "TypedConstant",
            Self::LocalConstant => "LocalConstant",
            Self::GlobalConstant => "GlobalConstant",
            Self::Label => "Label",
            Self::Call => "Call",
            Self::Other(s) => s,
        }
    }
}

/// A segment of an access path.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AccessSeg {
    /// A component name (one segment, IR-03).
    Field(String),
    /// Array index expressions (nested accesses).
    Index(Vec<Access>),
}

/// A vendor operand access (`Access` element).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Access {
    /// Scope.
    pub scope: AccessScope,
    /// Path.
    pub path: Vec<AccessSeg>,
    /// Constant value for constant scopes.
    pub constant: Option<Literal>,
}

/// Key of an L2 node inside its network.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NodeKey {
    /// SimaticML `UId` (or L5X FBD `ID`).
    Uid(u64),
    /// Rung element (L5X neutral text, SD rungs).
    Element {
        /// Rung index.
        rung: u32,
        /// Element index.
        index: u32,
    },
}

/// A formal parameter as listed on a call (`Parameter Name Section Type`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CallParam {
    /// Name.
    pub name: String,
    /// Section.
    pub section: String,
    /// Type as written.
    pub ty: String,
}

/// An L2 graph node (`IR_SPEC.md` §4.11).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Node {
    /// Operand access.
    Operand {
        /// Key.
        key: NodeKey,
        /// The access.
        access: Access,
    },
    /// Instruction (`Part`, L5X mnemonic/block/function).
    Instr {
        /// Key.
        key: NodeKey,
        /// Vendor name (`Contact`, `TON`, `OTE` ...).
        vendor_name: String,
        /// `Version` attribute, if present.
        version: Option<String>,
        /// `TemplateValue`s by name.
        template_values: BTreeMap<String, String>,
        /// Negated pins.
        negated_pins: BTreeSet<String>,
        /// Instance access.
        instance: Option<Access>,
        /// `DisabledENO`.
        disabled_eno: bool,
        /// `AutomaticTyped` pins.
        automatic_typed: BTreeSet<String>,
    },
    /// Call of a user block.
    Call {
        /// Key.
        key: NodeKey,
        /// Callee name as written.
        callee_name: String,
        /// Block type as written.
        block_type: String,
        /// Instance access.
        instance: Option<Access>,
        /// Formal parameters.
        params: Vec<CallParam>,
    },
    /// Power rail.
    Rail {
        /// Key.
        key: NodeKey,
    },
    /// Label declaration.
    Label {
        /// Key.
        key: NodeKey,
        /// Label name.
        name: String,
    },
}

/// A wire endpoint.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Endpoint {
    /// The power rail.
    Powerrail,
    /// An operand node (`IdentCon`).
    IdentCon(NodeKey),
    /// A pin of a node (`NameCon`).
    NameCon {
        /// Node.
        node: NodeKey,
        /// Pin name.
        pin: String,
    },
    /// Unconnected (`OpenCon`).
    OpenCon(NodeKey),
}

/// A wire: one driver, ordered sinks (IR-12). Wire keys and wire order are not semantic.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Wire {
    /// Vendor key of the wire, if any (presentation).
    pub key: Option<NodeKey>,
    /// Driver.
    pub driver: Endpoint,
    /// Sinks.
    pub sinks: Vec<Endpoint>,
}

/// L2 content of a graph network.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GraphL2 {
    /// Nodes in `Parts` document order (the order is the *`doc_order`* hint).
    pub nodes: Vec<Node>,
    /// Wires.
    pub wires: Vec<Wire>,
}

/// A character range of rebuilt text and the vendor element it came from (IR-15).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TokenSpan {
    /// Start offset in Unicode scalar values.
    pub start: u32,
    /// End offset (exclusive).
    pub end: u32,
    /// Originating element key.
    pub key: NodeKey,
}

/// L2 content of a text network (SCL/ST). The AST is owned by `lp-st` and re-derived from the
/// text when needed (`DESIGN_NOTES.md` D-13); L3 holds the analysis view.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextL2 {
    /// The (rebuilt) source text.
    pub text: String,
    /// Token map.
    pub tokens: Vec<TokenSpan>,
}

/// L2 content of a network.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NetworkContent {
    /// `<NetworkSource />`: an empty network.
    Empty,
    /// Graph content.
    Graph(GraphL2),
    /// Text content.
    Text(TextL2),
    /// The network could not be modelled (blocking diagnostic, unsupported language ...). Its
    /// L3 holds an opaque op (IR-40).
    Opaque {
        /// Why.
        reason: OpaqueReason,
    },
}

/// A network, rung, sheet or text block (`IR_SPEC.md` §4.10). Networks have no SIK (IR-26).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Network {
    /// 1-based ordinal in document order (presentation; position in the body is semantic).
    pub ordinal: u32,
    /// Network language.
    pub language: Fact<Language>,
    /// Declared labels (a set).
    pub labels: BTreeSet<String>,
    /// L2 content.
    pub content: NetworkContent,
    /// L3 ops.
    pub ops: NetworkOps,
    /// Title (presentation).
    pub title: MultilingualText,
    /// Comment (presentation).
    pub comment: MultilingualText,
    /// Provenance (presentation).
    pub provenance: Vec<SourceRef>,
}

impl Network {
    /// A network with the given content and ops, no labels and no texts.
    pub fn new(
        ordinal: u32,
        language: Fact<Language>,
        content: NetworkContent,
        ops: NetworkOps,
    ) -> Self {
        Self {
            ordinal,
            language,
            labels: BTreeSet::new(),
            content,
            ops,
            title: MultilingualText::new(),
            comment: MultilingualText::new(),
            provenance: Vec::new(),
        }
    }
}

/// A body that is not modelled (STL, GRAPH, SFC, protected, parse failure; §4.10).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OpaqueBody {
    /// Why.
    pub reason: OpaqueReason,
    /// Operands the body visibly accesses; unknown when the body is invisible (IR-21).
    pub operand_set: Fact<BTreeSet<Location>>,
    /// Whether a content change is detectable.
    pub content_status: ContentStatus,
    /// Digest of the visible content, computed by the producer over its noise-free form, so
    /// that a change inside a visible opaque body changes `unit.sem`
    /// (`ANALYSIS_SPEC.md` §d; `DESIGN_NOTES.md` D-12). `None` for invisible content.
    pub content_digest: Option<Sha256Digest>,
}

/// A unit body (`IR_SPEC.md` §4.10). Graph, text and mixed bodies are all a list of networks;
/// the content of each network says which.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Body {
    /// Networks in order.
    Networks(Vec<Network>),
    /// Not modelled.
    Opaque(OpaqueBody),
}
