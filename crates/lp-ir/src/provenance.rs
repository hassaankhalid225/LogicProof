//! Source provenance (`IR_SPEC.md` §8) and diagnostics (§3.3).
//!
//! Provenance is presentation: it is kept on every element (IR-24) but never enters a
//! semantic hash.

use lp_canon::Sha256Digest;

use crate::ident::Sik;

/// Input file format (`IR_SPEC.md` §4.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ArtefactFormat {
    /// `simaticml`: TIA Portal Openness XML export.
    SimaticMl,
    /// `simatic-sd-dcl`: SIMATIC SD `.s7dcl`.
    SimaticSdDcl,
    /// `simatic-sd-res`: SIMATIC SD `.s7res`.
    SimaticSdRes,
    /// `l5x`: Studio 5000 L5X export.
    L5x,
    /// `l5x-exploded`: L5X split into one file per element.
    L5xExploded,
    /// `scl-source`: a plain Siemens SCL source file (TIA Portal "external source"), parsed as
    /// text. Not listed in `IR_SPEC.md` §4.1 (spec gap recorded in
    /// `crates/lp-lower/DESIGN_NOTES.md` L-01).
    SclSource,
    /// `st-source`: a plain IEC 61131-3 Structured Text file, parsed as text (spec gap as for
    /// [`ArtefactFormat::SclSource`]).
    StSource,
}

impl ArtefactFormat {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SimaticMl => "simaticml",
            Self::SimaticSdDcl => "simatic-sd-dcl",
            Self::SimaticSdRes => "simatic-sd-res",
            Self::L5x => "l5x",
            Self::L5xExploded => "l5x-exploded",
            Self::SclSource => "scl-source",
            Self::StSource => "st-source",
        }
    }
}

/// The vendor's own key for an element (`IR_SPEC.md` §8).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VendorKey {
    /// SimaticML `UId`.
    Uid(u64),
    /// L5X rung `Number` (absent in the exploded layout).
    Rung(Option<u32>),
    /// L5X FBD element `ID`.
    FbdId(String),
    /// A line in a text source.
    Line(u32),
    /// No vendor key.
    None,
}

/// A 1-based text span. Columns count Unicode scalar values after BOM removal (§8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Span {
    /// Start line.
    pub line: u32,
    /// Start column.
    pub col: u32,
    /// End line.
    pub end_line: u32,
    /// End column.
    pub end_col: u32,
}

/// Where an IR element came from (`IR_SPEC.md` §8).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceRef {
    /// Plain SHA-256 of the artefact's raw bytes (L0).
    pub artefact_sha256: Sha256Digest,
    /// Normalised relative path, for display.
    pub path: String,
    /// Format of the artefact.
    pub format: ArtefactFormat,
    /// The unit, when the element belongs to one.
    pub unit: Option<Sik>,
    /// 1-based network ordinal.
    pub network_ordinal: Option<u32>,
    /// Vendor key.
    pub vendor_key: VendorKey,
    /// Canonical element path, e.g. `/Document/SW.Blocks.FB/...`.
    pub xpath: Option<String>,
    /// Text span (in the rebuilt text for SimaticML SCL, in the file otherwise).
    pub span: Option<Span>,
    /// Line of the element start tag in the original file.
    pub xml_line: Option<u32>,
}

impl SourceRef {
    /// A reference to a whole artefact; refine the optional fields as needed.
    pub fn artefact(
        artefact_sha256: Sha256Digest,
        path: impl Into<String>,
        format: ArtefactFormat,
    ) -> Self {
        Self {
            artefact_sha256,
            path: path.into(),
            format,
            unit: None,
            network_ordinal: None,
            vendor_key: VendorKey::None,
            xpath: None,
            span: None,
            xml_line: None,
        }
    }
}

/// Diagnostic severity (`IR_SPEC.md` §3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// Informational.
    Info,
    /// Warning.
    Warning,
    /// Blocking: the smallest enclosing element becomes opaque (IR-40).
    Blocking,
}

impl Severity {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Blocking => "blocking",
        }
    }
}

/// A parser or folding problem (`IR_SPEC.md` §3.3). Diagnostics are reported, never hashed.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Diagnostic {
    /// Stable code, e.g. `multi-driver-pin`.
    pub code: String,
    /// Severity.
    pub severity: Severity,
    /// Message parameters or text (results hold codes and parameters; rendering is later).
    pub message: String,
    /// Where it happened.
    pub source: Option<SourceRef>,
}
