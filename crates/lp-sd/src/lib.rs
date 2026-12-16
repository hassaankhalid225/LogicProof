//! SIMATIC SD (`.s7dcl`, `.s7res`) frontend (`IR_SPEC.md` §13, research/08 §2).
//!
//! - **Declarations and SCL** are read by `lp-lower` (`lp-st` grammar): this crate hands it a
//!   *skeleton* of the file in which header pragmas and network regions are blanked, so the
//!   interface, member pragmas, data blocks and types are lowered exactly as SCL sources are.
//! - **Header pragmas** (`{ S7_Optimized := "TRUE"; … }`) become unit attributes, the unit
//!   number, the language and the safety class (`DESIGN_NOTES.md` SD-08, SD-09).
//! - **SCL networks** are lowered by `lp_lower::lower_st_body` in the context of their unit.
//! - **LAD/FBD networks** (`NETWORK … RUNG … END_RUNG … END_NETWORK`) are parsed into an LPIR
//!   L2 [`lp_ir::GraphL2`] with `wire#` junctions resolved independently of their textual order.
//!   Per IR-39 their L3 is one provisional opaque op (`sd-graphical-provisional`) whose operand
//!   set is the variables the network names and whose state carries a content digest — no
//!   precision is claimed until differential tests against TIA exports exist.
//! - **`.s7res`** texts are read by a small, hardened reader of the observed YAML subset (no
//!   YAML library; SD-10) or by `lp-xml` for the XML variant; see [`read_s7res`].
//!
//! Everything about the SD format here is taken from public samples and secondary sources; the
//! format has no public specification we could verify (UNVERIFIED; see `DESIGN_NOTES.md`).
#![forbid(unsafe_code)]

mod assemble;
pub mod dump;
mod error;
mod graph;
mod limits;
mod pragma;
mod precise;
mod res;
mod resolve;
mod rung;
mod structure;
mod tokens;

use std::collections::BTreeMap;

use lp_ir::{Body, Severity, Sik};
use lp_lower::LoweredFile;
use lp_model::scope::GlobalScope;

pub use limits::SdLimits;
pub use res::{ResFile, ResVariant, read_s7res};

/// Options for reading `.s7dcl` files.
#[derive(Debug, Clone)]
pub struct SdOptions {
    /// Device name used in SIKs (`dev:<device>`).
    pub device: String,
    /// Unit namespace used in SIKs (empty for none).
    pub namespace: String,
    /// SD resource limits.
    pub limits: SdLimits,
    /// Limits for the SCL parts (`lp-st`).
    pub st_limits: lp_st::Limits,
}

impl Default for SdOptions {
    fn default() -> Self {
        Self {
            device: "cpu0".to_owned(),
            namespace: String::new(),
            limits: SdLimits::default(),
            st_limits: lp_st::Limits::default(),
        }
    }
}

/// How one SD network was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NetworkKind {
    /// LAD/FBD parsed into a graph; L3 is one provisional opaque op (IR-39).
    Graphical,
    /// LAD/FBD inside the documented SD subset, folded into precise ops (SD-19).
    Folded,
    /// An empty graphical network.
    Empty,
    /// SCL lowered to ops.
    Scl,
    /// Not modelled (unsupported language, parse failure, stray content).
    Opaque,
    /// Text before the first network, lowered by `lp-lower`.
    Text,
}

impl NetworkKind {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Graphical => "graphical",
            Self::Folded => "folded",
            Self::Empty => "empty",
            Self::Scl => "scl",
            Self::Opaque => "opaque",
            Self::Text => "text",
        }
    }
}

/// What lp-sd knows about one network beyond the LPIR (for dumps and tests).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdNetwork {
    /// The unit.
    pub unit: Sik,
    /// Network ordinal in the unit body.
    pub ordinal: u32,
    /// How it was read.
    pub kind: NetworkKind,
    /// The `S7_Language` value as written (empty when absent).
    pub language: String,
    /// Content digest (hex) of a graphical, stray or opaque network.
    pub digest: Option<String>,
    /// Why a [`NetworkKind::Graphical`] network is not read precisely: the first construct
    /// outside the documented SD subset (`DESIGN_NOTES.md` SD-19).
    pub provisional: Option<String>,
}

/// A read `.s7dcl` file.
#[derive(Debug, Clone)]
pub struct SdFile {
    /// Units, tags, diagnostics and unparsed regions, as for SCL sources.
    pub lowered: LoweredFile,
    /// One entry per network of every code unit, in order.
    pub networks: Vec<SdNetwork>,
}

impl SdFile {
    /// `true` if any diagnostic is blocking.
    pub fn has_blocking(&self) -> bool {
        self.lowered
            .all_diagnostics()
            .any(|d| d.severity == Severity::Blocking)
    }
}

/// Reads an `.s7dcl` file. Never panics; problems are diagnostics with stable `sd.*` codes
/// (plus the `lower.*` and `lp-st` codes of the SCL parts).
pub fn read_s7dcl(bytes: &[u8], path: &str, options: &SdOptions) -> SdFile {
    read_s7dcl_with(bytes, path, options, &GlobalScope::new())
}

/// Reads an `.s7dcl` file with the global symbols of other files visible (the file's own
/// symbols take precedence).
pub fn read_s7dcl_with(
    bytes: &[u8],
    path: &str,
    options: &SdOptions,
    externals: &GlobalScope,
) -> SdFile {
    assemble::read(bytes, path, options, externals)
}

/// Fills network titles/comments and unit titles/comments from resource texts. Texts are
/// presentation (`IR_SPEC.md` §13); an id that is not in `res` stays as its `x-mlc` marker and
/// is reported as an info diagnostic. Returns the number of texts applied.
pub fn apply_texts(file: &mut SdFile, res: &ResFile) -> usize {
    let mut applied = 0;
    let mut missing: BTreeMap<Sik, Vec<String>> = BTreeMap::new();
    let mut resolve_text = |sik: &Sik, t: &mut lp_ir::MultilingualText| {
        let Some(id) = t.0.get(assemble::MLC_KEY).cloned() else {
            return;
        };
        match res.texts.get(&id) {
            Some(found) if !found.is_empty() => {
                t.0.remove(assemble::MLC_KEY);
                t.0.extend(found.0.clone());
                applied += 1;
            }
            _ => missing.entry(sik.clone()).or_default().push(id),
        }
    };
    for u in &mut file.lowered.units {
        let sik = u.sik.clone();
        resolve_text(&sik, &mut u.title);
        resolve_text(&sik, &mut u.comment);
        if let Some(Body::Networks(nets)) = &mut u.body {
            for n in nets {
                resolve_text(&sik, &mut n.title);
                resolve_text(&sik, &mut n.comment);
            }
        }
    }
    for u in &mut file.lowered.units {
        if let Some(ids) = missing.remove(&u.sik) {
            u.diagnostics.push(lp_ir::Diagnostic {
                code: "sd.text-missing".to_owned(),
                severity: Severity::Info,
                message: format!("text ids not found in {}: {}", res.path, ids.join(", ")),
                source: None,
            });
        }
    }
    applied
}

/// Counts of networks by kind (for reports).
pub fn network_counts(file: &SdFile) -> BTreeMap<&'static str, usize> {
    let mut m = BTreeMap::new();
    for n in &file.networks {
        *m.entry(n.kind.as_str()).or_insert(0) += 1;
    }
    m
}
