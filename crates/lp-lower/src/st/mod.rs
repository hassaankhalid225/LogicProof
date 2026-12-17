//! ST/SCL source → LPIR units (`IR_SPEC.md` §4, §6, §7 text bodies, §8 provenance).
//!
//! Three passes over one parsed file:
//! 1. **names**: every unit, type and global variable gets its SIK (`IR_SPEC.md` §9);
//! 2. **interfaces**: types, global variables and unit interfaces are lowered with every name
//!    of pass 1 (and the caller's external symbols) visible;
//! 3. **bodies**: statement lists become one text network per unit with a CFG of ops.
//!
//! Nothing is dropped silently (IR-40): a broken statement becomes an opaque op, a broken
//! declaration an opaque type, a broken unit an opaque body, and text outside any unit an
//! [`UnparsedRegion`]; each comes with a diagnostic.

mod body;
mod ctx;
mod decls;
mod expr;
mod opaque;
mod range;
mod units;

use std::collections::BTreeMap;

use lp_canon::{Sha256Digest, sha256};
use lp_ir::{ArtefactFormat, Declaration, Diagnostic, Sik, SourceRef};
use lp_model::scope::GlobalScope;
use lp_st::{Dialect, Limits};

pub use body::lower_st_body;

/// Where a text comes from (provenance of every node, `IR_SPEC.md` §8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextOrigin {
    /// Normalised artefact path (IR-07a).
    pub path: String,
    /// SHA-256 of the artefact bytes.
    pub artefact_sha256: Sha256Digest,
    /// Artefact format.
    pub format: ArtefactFormat,
    /// 1-based line of the first character of the text inside the artefact.
    pub line: u32,
    /// 1-based column of the first character of the text inside the artefact.
    pub col: u32,
}

impl TextOrigin {
    /// A whole source file: hash of `bytes`, text starting at 1:1.
    pub fn file(path: impl Into<String>, bytes: &[u8], format: ArtefactFormat) -> Self {
        Self {
            path: path.into(),
            artefact_sha256: sha256(bytes),
            format,
            line: 1,
            col: 1,
        }
    }
}

/// Lowering options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StOptions {
    /// Source dialect.
    pub dialect: Dialect,
    /// Device name used in SIKs (`dev:<device>`); a plain source file names none.
    pub device: String,
    /// Unit namespace used in SIKs (empty for none).
    pub namespace: String,
    /// Parser resource limits.
    pub limits: Limits,
}

impl StOptions {
    /// Options for a dialect with device `cpu0`, no namespace and default limits.
    pub fn new(dialect: Dialect) -> Self {
        Self {
            dialect,
            device: "cpu0".to_owned(),
            namespace: String::new(),
            limits: Limits::default(),
        }
    }
}

/// Text of a file that belongs to no unit and could not be lowered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnparsedRegion {
    /// Why (e.g. `parse-failure`, `missing-unit-name`, `duplicate-unit`).
    pub reason: String,
    /// Where.
    pub source: SourceRef,
    /// Digest of the region's normalised text (16 hex digits), so a change inside it is
    /// visible.
    pub digest: String,
}

/// Result of lowering one source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoweredFile {
    /// Units in source order.
    pub units: Vec<lp_ir::Unit>,
    /// Global variables (`VAR_GLOBAL`) keyed by SIK.
    pub tags: BTreeMap<Sik, Declaration>,
    /// File-level diagnostics (parser diagnostics and problems outside units). Unit-level
    /// diagnostics are in [`lp_ir::Unit::diagnostics`].
    pub diagnostics: Vec<Diagnostic>,
    /// Text outside any unit that could not be lowered.
    pub unparsed: Vec<UnparsedRegion>,
    /// `true` if the parse tree reproduces the input text exactly.
    pub lossless: bool,
}

impl LoweredFile {
    /// Every diagnostic: file-level first, then per unit in unit order.
    pub fn all_diagnostics(&self) -> impl Iterator<Item = &Diagnostic> {
        self.diagnostics
            .iter()
            .chain(self.units.iter().flat_map(|u| u.diagnostics.iter()))
    }

    /// `true` if any diagnostic is blocking (something was made opaque or left unparsed).
    pub fn has_blocking(&self) -> bool {
        self.all_diagnostics()
            .any(|d| d.severity == lp_ir::Severity::Blocking)
    }

    /// The global symbols this file defines, for a second lowering pass of other files.
    pub fn global_scope(&self) -> GlobalScope {
        let mut scope = GlobalScope::new();
        for u in &self.units {
            units::register_unit(&mut scope, u);
        }
        for (sik, d) in &self.tags {
            scope.add_tag(sik.clone(), d);
        }
        scope
    }
}

/// Lowers an ST/SCL source file. Names defined in other files are unresolved
/// (`Pseudo(Unresolved)`, D-05); use [`lower_st_source_with`] to supply them.
pub fn lower_st_source(bytes: &[u8], origin: &TextOrigin, options: &StOptions) -> LoweredFile {
    lower_st_source_with(bytes, origin, options, &GlobalScope::new())
}

/// Lowers an ST/SCL source file with the global symbols of other files visible. The file's
/// own symbols take precedence over `externals`.
pub fn lower_st_source_with(
    bytes: &[u8],
    origin: &TextOrigin,
    options: &StOptions,
    externals: &GlobalScope,
) -> LoweredFile {
    units::lower_file(bytes, origin, options, externals)
}
