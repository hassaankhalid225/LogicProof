//! Rockwell Studio 5000 L5X frontend (M3).
//!
//! [`read`] turns one L5X file (Logix Designer's documented XML import/export format) into
//! LPIR units (`IR_SPEC.md` §13):
//! - user-defined data types (`DataTypes/DataType`) → `Udt` units;
//! - Add-On Instructions (`AddOnInstructionDefinitions`) → `Aoi` units (parameters, local
//!   tags, `Logic` routine); source-protected AOIs (`EncodedData`) keep their clear-text
//!   parameters and an opaque body (protection is never broken, ground rule 6);
//! - controller tags and module connection tags → [`LoweredFile::tags`];
//! - programs → `Program` units (program tags, main/fault routine calls) and their routines →
//!   `Routine` units: RLL rungs are parsed (`rung`) and folded into the `GraphL2` /
//!   guarded-equation form shared with LAD (`lp_lower::graph`); ST routines go through a
//!   small adapter (`st`) to `lp-st`; FBD and SFC are opaque with a content digest;
//! - tasks → [`L5xFile::tasks`] (type, priority, rate, class, scheduled programs).
//!
//! The reader pulls `lp-xml` events (no DOCTYPE, no entities); only one component
//! (data type, module, AOI, tag, program, task) at a time is held as a node-limited subtree.
//! Decisions: `crates/lp-l5x/DESIGN_NOTES.md` (L5-xx); verification: `M3_VERIFICATION.md`.
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use lp_ir::{Sik, Task};
use lp_lower::graph::FoldLimits;
use lp_lower::st::LoweredFile;
use lp_model::scope::GlobalScope;

mod catalog;
mod names;
mod operand;
mod read;
mod rll;
mod rung;
mod src;
mod st;
mod xml;

pub use catalog::L5xCatalog;

/// Reader options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadOptions {
    /// Device name used in SIKs (`dev:<device>`).
    pub device: String,
    /// XML limits (ADR-0004 defaults).
    pub xml_limits: lp_xml::Limits,
    /// ST parser limits.
    pub st_limits: lp_st::Limits,
    /// Graph folding limits.
    pub fold_limits: FoldLimits,
    /// Maximum elements of one subtree held in memory (one program, AOI, tag ...).
    pub max_subtree_nodes: usize,
}

impl Default for ReadOptions {
    fn default() -> Self {
        Self {
            device: "cpu0".to_owned(),
            xml_limits: lp_xml::Limits::DEFAULT,
            st_limits: lp_st::Limits::default(),
            fold_limits: FoldLimits::default(),
            max_subtree_nodes: 2_000_000,
        }
    }
}

/// Reading statistics (coverage reporting).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stats {
    /// RLL routines read.
    pub rll_routines: u32,
    /// ST routines read.
    pub st_routines: u32,
    /// ST routines with a blocking diagnostic.
    pub st_blocking: u32,
    /// FBD routines (opaque).
    pub fbd_routines: u32,
    /// SFC routines (opaque).
    pub sfc_routines: u32,
    /// Rungs read.
    pub rungs: u32,
    /// Rungs that could not be parsed (opaque).
    pub rungs_opaque: u32,
    /// Bare words read as enumeration values (e.g. `MANUAL`) rather than tags.
    pub enums: BTreeSet<String>,
}

/// A read L5X file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct L5xFile {
    /// Units, tags, diagnostics. `lossless` is `true` when the XML was read completely.
    pub lowered: LoweredFile,
    /// Declared tasks keyed by SIK.
    pub tasks: BTreeMap<Sik, Task>,
    /// Instruction catalogue used (version + content hash, FR-015).
    pub catalog_version: String,
    /// `SoftwareRevision` of the export (presentation).
    pub software_revision: Option<String>,
    /// `TargetType` (`Controller`, `Program`, `Routine`, `AddOnInstructionDefinition` ...).
    pub target_type: Option<String>,
    /// `TargetName`.
    pub target_name: Option<String>,
    /// Name of the `Controller` element.
    pub controller: Option<String>,
    /// Reading statistics.
    pub stats: Stats,
}

/// Reads one L5X file. `externals` are global names from other files of the project; only
/// their controller-level names (AOIs, data types, controller tags) are visible here.
pub fn read(
    bytes: &[u8],
    path: &str,
    options: &ReadOptions,
    externals: &GlobalScope,
    catalog: &L5xCatalog,
) -> L5xFile {
    read::read(bytes, path, options, externals, *catalog)
}

/// [`read`] with default options, no external names and the built-in `lp-catalog`.
pub fn read_default(bytes: &[u8], path: &str) -> L5xFile {
    read(
        bytes,
        path,
        &ReadOptions::default(),
        &GlobalScope::new(),
        &L5xCatalog::builtin(),
    )
}

/// The name of the first element, after the XML declaration, comments and a BOM.
fn first_element(bytes: &[u8]) -> Option<String> {
    let text = bytes.get(..bytes.len().min(64 * 1024)).unwrap_or_default();
    let text = String::from_utf8_lossy(text);
    let mut rest: &str = text.trim_start_matches('\u{feff}');
    loop {
        rest = rest.trim_start();
        if let Some(r) = rest.strip_prefix("<?") {
            let i = r.find("?>")?;
            rest = r.get(i + 2..)?;
        } else if let Some(r) = rest.strip_prefix("<!--") {
            let i = r.find("-->")?;
            rest = r.get(i + 3..)?;
        } else {
            let r = rest.strip_prefix('<')?;
            return Some(
                r.chars()
                    .take_while(|c| !c.is_whitespace() && *c != '>' && *c != '/')
                    .collect(),
            );
        }
    }
}

/// `true` if the bytes look like L5X: the first element is `RSLogix5000Content`. Used for
/// format detection; the reader itself validates the document.
pub fn looks_like_l5x(bytes: &[u8]) -> bool {
    first_element(bytes).as_deref() == Some("RSLogix5000Content")
}

/// `true` if the bytes look like an L5K text export (`IE_VER` header line). L5K is not read
/// (`DESIGN_NOTES.md` L5-01).
pub fn looks_like_l5k(bytes: &[u8]) -> bool {
    let text = bytes.get(..bytes.len().min(4096)).unwrap_or_default();
    let text = String::from_utf8_lossy(text);
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("(*"))
        .is_some_and(|l| l.starts_with("IE_VER"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_l5x_and_l5k() {
        assert!(looks_like_l5x(
            b"<?xml version=\"1.0\"?>\n<RSLogix5000Content SchemaRevision=\"1.0\"/>"
        ));
        assert!(!looks_like_l5x(b"<Document/>"));
        assert!(looks_like_l5k(b"(* comment *)\nIE_VER := 2.25;\n"));
        assert!(!looks_like_l5k(b"<RSLogix5000Content/>"));
    }
}
