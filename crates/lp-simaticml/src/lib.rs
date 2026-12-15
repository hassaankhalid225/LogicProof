//! Siemens SimaticML (TIA Portal Openness XML export) frontend (M2 part A).
//!
//! [`read`] turns one SimaticML file into LPIR units (`IR_SPEC.md` §13):
//! - block exports (`SW.Blocks.FB/FC/OB/GlobalDB/InstanceDB`), PLC data types
//!   (`SW.Types.PlcStruct`) and tag tables (`SW.Tags.PlcTagTable`, tags into
//!   [`LoweredFile::tags`](lp_lower::st::LoweredFile));
//! - interfaces (`Interface/Sections/Section/Member`: types, start values, attributes);
//! - block attributes with their class (semantic / presentation / unknown, IR-08, IR-32),
//!   language, safety class (from `F_` languages) and know-how protection (protected blocks
//!   become opaque units; protection is never broken);
//! - networks: `FlgNet` → `GraphL2` → guarded equations (`lp_lower::graph`, spike S-01);
//!   `StructuredText` → rebuilt SCL text → `lp-st` → `lp-lower`; STL and GRAPH → opaque with a
//!   content digest.
//!
//! Namespaces are keyed per URI and version ([`ns::HANDLERS`]); an unknown version of a known
//! family is "unsupported version" for the file (FR-002, IR-07) unless
//! [`ReadOptions::try_nearest_version`] is set. Every node carries provenance: artefact hash,
//! XML line:col and `UId` (IR-24). `DocumentInfo`, `ID`s, titles, comments, namespace URIs and
//! the engineering version are presentation only (IR-32).
//!
//! The reader pulls `lp-xml` events. Only one attribute, one interface, one compile unit or one
//! tag at a time is held as a node-limited subtree; the document is never held as a DOM.
//! Decisions: `crates/lp-simaticml/DESIGN_NOTES.md`; spike result: `SPIKE_S01.md`.
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use lp_lower::graph::{FoldLimits, InstructionCatalog, LpCatalog};
use lp_lower::st::LoweredFile;
use lp_model::scope::GlobalScope;

mod access;
mod flgnet;
mod iface;
mod net;
pub mod ns;
mod read;
mod scl;
mod src;
mod xml;

/// Reader options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadOptions {
    /// Device name used in SIKs (`dev:<device>`).
    pub device: String,
    /// Read an unsupported namespace version with the nearest supported handler, with
    /// `ProvisionalVersion` widening on every op (IR-07 option), instead of making the units
    /// opaque.
    pub try_nearest_version: bool,
    /// XML limits (ADR-0004 defaults).
    pub xml_limits: lp_xml::Limits,
    /// SCL parser limits.
    pub st_limits: lp_st::Limits,
    /// Graph folding limits.
    pub fold_limits: FoldLimits,
    /// Maximum elements of one subtree held in memory (one compile unit, the interface).
    pub max_subtree_nodes: usize,
}

impl Default for ReadOptions {
    fn default() -> Self {
        Self {
            device: "cpu0".to_owned(),
            try_nearest_version: false,
            xml_limits: lp_xml::Limits::DEFAULT,
            st_limits: lp_st::Limits::default(),
            fold_limits: FoldLimits::default(),
            max_subtree_nodes: 1_000_000,
        }
    }
}

/// A read SimaticML file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimaticFile {
    /// Units, tags, diagnostics. `lossless` is `true` when the XML was read completely.
    pub lowered: LoweredFile,
    /// `Engineering version` (presentation).
    pub engineering_version: Option<String>,
    /// Instruction catalogue used (version + content hash, FR-015).
    pub catalog_version: String,
    /// Namespace URIs used by interfaces and networks.
    pub namespaces: BTreeSet<String>,
}

/// Reads one SimaticML file. `externals` are global names from other files (tag tables, other
/// blocks); the file's own units and tags are added to them as they are read.
pub fn read(
    bytes: &[u8],
    path: &str,
    options: &ReadOptions,
    externals: &GlobalScope,
    catalog: &dyn InstructionCatalog,
) -> SimaticFile {
    read::read(bytes, path, options, externals, catalog)
}

/// [`read`] with default options, no external names and the built-in `lp-catalog`.
pub fn read_default(bytes: &[u8], path: &str) -> SimaticFile {
    let catalog = LpCatalog::builtin();
    read(
        bytes,
        path,
        &ReadOptions::default(),
        &GlobalScope::new(),
        &catalog,
    )
}

/// `true` if the bytes look like SimaticML: the first element is `Document` or a `SW.*`
/// element. Used for format detection; the reader itself validates the document.
pub fn looks_like_simaticml(bytes: &[u8]) -> bool {
    let text = bytes.get(..bytes.len().min(64 * 1024)).unwrap_or_default();
    let text = String::from_utf8_lossy(text);
    let mut rest: &str = text.trim_start_matches('\u{feff}');
    loop {
        rest = rest.trim_start();
        if let Some(r) = rest.strip_prefix("<?") {
            let Some(i) = r.find("?>") else { return false };
            rest = &r[i + 2..];
        } else if let Some(r) = rest.strip_prefix("<!--") {
            let Some(i) = r.find("-->") else { return false };
            rest = &r[i + 3..];
        } else if let Some(r) = rest.strip_prefix('<') {
            let name: String = r
                .chars()
                .take_while(|c| !c.is_whitespace() && *c != '>' && *c != '/')
                .collect();
            return name == "Document" || name.starts_with("SW.");
        } else {
            return false;
        }
    }
}
