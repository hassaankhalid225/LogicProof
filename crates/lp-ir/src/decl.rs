//! Declarations (variables, parameters, tags; `IR_SPEC.md` §4.7) and safety classification.

use crate::attr::{Attributes, MultilingualText};
use crate::fact::Fact;
use crate::literal::Literal;
use crate::location::Location;
use crate::provenance::SourceRef;
use crate::types::Type;

/// Safety class of a unit or declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SafetyClass {
    /// Part of the safety program (F-block, F-DB, `Class="Safety"` ...).
    Safety,
    /// Standard program.
    Standard,
    /// Not known. For declarations: treated as standard for boundary computation and flagged
    /// (`IR_SPEC.md` §4.7). Also allowed for units (`DESIGN_NOTES.md` D-11).
    Unknown,
}

impl SafetyClass {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Safety => "safety",
            Self::Standard => "standard",
            Self::Unknown => "unknown",
        }
    }
}

/// A safety class with the reason it was assigned (a short code, e.g. `language:F_LAD`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Safety {
    /// The class.
    pub class: SafetyClass,
    /// Why (semantic: a changed reason is reported).
    pub reason: String,
}

impl Safety {
    /// A classification with a reason.
    pub fn new(class: SafetyClass, reason: impl Into<String>) -> Self {
        Self {
            class,
            reason: reason.into(),
        }
    }

    /// Unknown, because the producer recorded nothing.
    pub fn not_recorded() -> Self {
        Self::new(SafetyClass::Unknown, crate::fact::NOT_RECORDED)
    }
}

/// Declaration scope (`IR_SPEC.md` §4.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Scope {
    /// `Input` / `VAR_INPUT`.
    Input,
    /// `Output` / `VAR_OUTPUT`.
    Output,
    /// `InOut` / `VAR_IN_OUT`.
    InOut,
    /// `Static` / `VAR`.
    Static,
    /// `Temp` / `VAR_TEMP`.
    Temp,
    /// `Constant` / `VAR CONSTANT`.
    Constant,
    /// `Return`.
    Return,
    /// Global PLC tag (tag table).
    GlobalTag,
    /// Member of a global DB.
    DbMember,
    /// L5X controller tag.
    ControllerTag,
    /// L5X program tag.
    ProgramTag,
    /// L5X AOI parameter.
    AoiParam,
    /// L5X AOI local tag.
    AoiLocal,
}

impl Scope {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Output => "output",
            Self::InOut => "inout",
            Self::Static => "static",
            Self::Temp => "temp",
            Self::Constant => "constant",
            Self::Return => "return",
            Self::GlobalTag => "global_tag",
            Self::DbMember => "db_member",
            Self::ControllerTag => "controller_tag",
            Self::ProgramTag => "program_tag",
            Self::AoiParam => "aoi_param",
            Self::AoiLocal => "aoi_local",
        }
    }
}

/// HMI exposure (`IR_SPEC.md` §4.7). Unknown is a tri-state unknown, never "not exposed".
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HmiExposure {
    /// Readable from outside.
    pub readable: Fact<bool>,
    /// Writable from outside.
    pub writable: Fact<bool>,
}

impl HmiExposure {
    /// Both unknown (not recorded).
    pub fn not_recorded() -> Self {
        Self {
            readable: Fact::not_recorded(),
            writable: Fact::not_recorded(),
        }
    }
}

/// I/O direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IoDirection {
    /// Input.
    In,
    /// Output.
    Out,
}

/// I/O binding of a declaration (`IR_SPEC.md` §4.7).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IoBinding {
    /// Direction.
    pub direction: IoDirection,
    /// Area (e.g. `I`, `Q`, module).
    pub area: String,
    /// Address or module path as written (e.g. `Local:1:I.Pt00Data`).
    pub address: String,
    /// Whether this is F-I/O.
    pub is_f_io: Fact<bool>,
    /// F-channel.
    pub f_channel: Fact<String>,
}

/// An absolute address (encoding `UNVERIFIED`, `IR_SPEC.md` IQ-2).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AbsAddress {
    /// Area.
    pub area: String,
    /// Bit offset in the area.
    pub bit_offset: u64,
    /// Bit width.
    pub bit_width: u32,
}

/// A declaration (`IR_SPEC.md` §4.7). Its SIK is derived from the owner's SIK and the name
/// ([`Sik::declaration`](crate::Sik::declaration)), or is the key of
/// [`Device::tags`](crate::Device::tags).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Declaration {
    /// Name (one segment, exact source string, IR-04).
    pub name: String,
    /// Scope.
    pub scope: Scope,
    /// Type.
    pub ty: Type,
    /// Absolute address; `None` = symbolic only.
    pub address: Option<Fact<AbsAddress>>,
    /// Retentive flag. Unknown → treated as retentive for state edges.
    pub retentive: Fact<bool>,
    /// Start value; `None` = absent in the source (IR-31; absent ≠ default).
    pub start_value: Option<Fact<Literal>>,
    /// Safety class.
    pub safety: Safety,
    /// HMI exposure.
    pub hmi: HmiExposure,
    /// I/O binding; `None` = not bound.
    pub io_binding: Option<Fact<IoBinding>>,
    /// Alias target; `None` = not an alias. Unknown alias → overlaps its whole container.
    pub alias_of: Option<Fact<Location>>,
    /// Declared constant.
    pub constant: bool,
    /// Vendor attributes (IR-08).
    pub attributes: Attributes,
    /// Comment (presentation).
    pub comment: MultilingualText,
    /// Provenance (presentation, IR-24).
    pub provenance: Vec<SourceRef>,
}

impl Declaration {
    /// A declaration whose optional facts are explicitly unknown (`not-recorded`): retentive
    /// flag, safety class and HMI exposure. Absent-able fields start absent.
    pub fn new(name: impl Into<String>, scope: Scope, ty: Type) -> Self {
        Self {
            name: name.into(),
            scope,
            ty,
            address: None,
            retentive: Fact::not_recorded(),
            start_value: None,
            safety: Safety::not_recorded(),
            hmi: HmiExposure::not_recorded(),
            io_binding: None,
            alias_of: None,
            constant: matches!(scope, Scope::Constant),
            attributes: Attributes::new(),
            comment: MultilingualText::new(),
            provenance: Vec::new(),
        }
    }
}
