//! Units: POUs and data units (`IR_SPEC.md` §4.6).

use crate::attr::{Attributes, MultilingualText};
use crate::body::{Body, Language};
use crate::decl::{Declaration, Safety};
use crate::fact::Fact;
use crate::ident::Sik;
use crate::op::OpaqueReason;
use crate::provenance::{Diagnostic, SourceRef};

/// Unit kind (`IR_SPEC.md` §4.6). Not part of the SIK.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnitKind {
    /// Organisation block.
    Ob,
    /// Function block.
    Fb,
    /// Function.
    Fc,
    /// SD/ST `FUNCTION`.
    Function,
    /// L5X program.
    Program,
    /// L5X routine.
    Routine,
    /// L5X Add-On Instruction.
    Aoi,
    /// Global DB.
    GlobalDb,
    /// Instance DB.
    InstanceDb,
    /// User data type.
    Udt,
    /// Tag table.
    TagTable,
}

impl UnitKind {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ob => "OB",
            Self::Fb => "FB",
            Self::Fc => "FC",
            Self::Function => "FUNCTION",
            Self::Program => "PROGRAM",
            Self::Routine => "ROUTINE",
            Self::Aoi => "AOI",
            Self::GlobalDb => "GLOBAL_DB",
            Self::InstanceDb => "INSTANCE_DB",
            Self::Udt => "UDT",
            Self::TagTable => "TAG_TABLE",
        }
    }
}

/// Protection (`IR_SPEC.md` §4.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Protection {
    /// Not protected.
    None,
    /// Siemens know-how protection.
    KnowHowProtected,
    /// L5X source protection (`EncodedData`).
    SourceProtected,
    /// Write protection.
    WriteProtected,
}

impl Protection {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::KnowHowProtected => "know-how-protected",
            Self::SourceProtected => "source-protected",
            Self::WriteProtected => "write-protected",
        }
    }
}

/// A unit (`IR_SPEC.md` §4.6).
///
/// Every unit is either modelled or opaque with a reason; no unit is ever dropped (§14
/// invariant 6). A protected unit has an [`Body::Opaque`] body with invisible content, not an
/// absent body (`DESIGN_NOTES.md` D-12). Only data units have no body.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Unit {
    /// Stable identity key.
    pub sik: Sik,
    /// Kind.
    pub kind: UnitKind,
    /// Name as written (identity; not in `unit.sem`).
    pub name: String,
    /// Namespace, if any (identity; not in `unit.sem`).
    pub namespace: Option<String>,
    /// Block number; `None` = no number in this format.
    pub number: Option<Fact<i64>>,
    /// Language.
    pub language: Fact<Language>,
    /// Safety class.
    pub safety: Safety,
    /// Protection.
    pub protection: Fact<Protection>,
    /// Interface: declarations in source order; sections are contiguous runs of one scope
    /// (`DESIGN_NOTES.md` D-14).
    pub interface: Vec<Declaration>,
    /// Body; `None` for data units.
    pub body: Option<Body>,
    /// Vendor attributes (IR-08).
    pub attributes: Attributes,
    /// Title (presentation).
    pub title: MultilingualText,
    /// Comment (presentation).
    pub comment: MultilingualText,
    /// Provenance (presentation, IR-24).
    pub provenance: Vec<SourceRef>,
    /// Diagnostics for this unit (reported, never hashed).
    pub diagnostics: Vec<Diagnostic>,
}

impl Unit {
    /// A unit with an empty interface and no body; unknown facts are `not-recorded`.
    pub fn new(sik: Sik, kind: UnitKind, name: impl Into<String>) -> Self {
        Self {
            sik,
            kind,
            name: name.into(),
            namespace: None,
            number: None,
            language: Fact::not_recorded(),
            safety: Safety::not_recorded(),
            protection: Fact::not_recorded(),
            interface: Vec::new(),
            body: None,
            attributes: Attributes::new(),
            title: MultilingualText::new(),
            comment: MultilingualText::new(),
            provenance: Vec::new(),
            diagnostics: Vec::new(),
        }
    }

    /// SIK of one of this unit's declarations (with member path).
    pub fn declaration_sik(&self, path: &[&str]) -> Sik {
        Sik::declaration(&self.sik, path)
    }

    /// The opacity reason, if the body is opaque.
    pub fn opacity(&self) -> Option<&OpaqueReason> {
        match &self.body {
            Some(Body::Opaque(b)) => Some(&b.reason),
            _ => None,
        }
    }
}
