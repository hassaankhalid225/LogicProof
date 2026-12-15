//! Dialect profiles.
//!
//! Dialect differences are flags read by the lexer and parser, not separate grammars
//! (ADR-0003). Facts that were not checked against a vendor manual or the IEC standard text are
//! marked UNVERIFIED; see `SPIKE_S02.md` in this crate.

/// Source dialect of a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Dialect {
    /// Siemens SCL (TIA Portal sources, SIMATIC SD SCL bodies, text rebuilt from SimaticML
    /// `StructuredText`): `#local` names, `"quoted"` global names, `REGION`, `BEGIN`,
    /// `ORGANIZATION_BLOCK`, `DATA_BLOCK`, block header attributes.
    SiemensScl,
    /// Plain IEC 61131-3 Structured Text: `"..."` is a double-byte string literal, `#` only
    /// appears in typed literals and enumeration values.
    Iec61131,
}

impl Dialect {
    /// `"..."` lexes as a quoted name (Siemens) instead of a `WSTRING` literal (IEC).
    pub const fn quoted_names(self) -> bool {
        matches!(self, Self::SiemensScl)
    }

    /// `#name` is a local-variable reference (Siemens SCL).
    pub const fn local_prefix(self) -> bool {
        matches!(self, Self::SiemensScl)
    }

    /// Siemens-only keywords (`BEGIN`, `REGION`, `END_REGION`, `ORGANIZATION_BLOCK`,
    /// `DATA_BLOCK` and their `END_` forms) are reserved.
    pub const fn siemens_keywords(self) -> bool {
        matches!(self, Self::SiemensScl)
    }

    /// Block header attributes (`TITLE = ...`, `VERSION : 0.1`, `AUTHOR : ...`) are accepted
    /// between the block name and the declarations.
    pub const fn header_attributes(self) -> bool {
        matches!(self, Self::SiemensScl)
    }

    /// Combined assignments `+=`, `-=`, `*=`, `/=` (`#x += 1;`) are accepted. TIA Portal SCL
    /// has them (UNVERIFIED against the SCL reference: seen in public SCL sources, see
    /// `COVERAGE.md`); in IEC ST they are reported as a dialect mismatch.
    pub const fn compound_assignment(self) -> bool {
        matches!(self, Self::SiemensScl)
    }

    /// `NAMESPACE A.B … END_NAMESPACE` around top-level declarations is accepted (SIMATIC SD
    /// sources for TIA Portal software units; UNVERIFIED against a vendor specification, seen in
    /// public `.s7dcl`/`.scl` sources, see `SPIKE_S02.md`). In IEC ST, `NAMESPACE` (edition 3,
    /// with `USING` and nesting) stays an unsupported construct (`ST0202`).
    pub const fn namespaces(self) -> bool {
        matches!(self, Self::SiemensScl)
    }

    /// `/* ... */` is a comment. IEC 61131-3 edition 3 lists it (from memory of the standard,
    /// UNVERIFIED: the standard text was not read in research); for Siemens SCL it is UNVERIFIED
    /// and accepted for tolerance.
    pub const fn slash_star_comments(self) -> bool {
        true
    }

    /// `(* (* *) *)` nests. Off for both dialects: nesting is implementation-defined (UNVERIFIED
    /// for TIA Portal); an unbalanced inner opener then only shortens the comment.
    pub const fn nested_comments(self) -> bool {
        false
    }
}
