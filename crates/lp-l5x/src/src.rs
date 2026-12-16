//! Provenance of L5X elements (`IR_SPEC.md` §8, IR-24).

use lp_canon::Sha256Digest;
use lp_ir::{ArtefactFormat, Sik, SourceRef, Span, VendorKey};
use lp_xml::LineIndex;

/// The artefact being read.
pub(crate) struct Src<'a> {
    pub path: String,
    pub sha: Sha256Digest,
    pub lines: LineIndex<'a>,
}

pub(crate) fn u32_of(v: u64) -> u32 {
    u32::try_from(v).unwrap_or(u32::MAX)
}

impl Src<'_> {
    /// A reference to the element spanning `start..end` (byte offsets of its start and end
    /// tags): file line:col, start-tag line, rung number if any.
    pub fn sref(
        &self,
        start: u64,
        end: u64,
        unit: Option<&Sik>,
        ordinal: Option<u32>,
        key: VendorKey,
    ) -> SourceRef {
        let a = self.lines.line_col(start);
        let b = self.lines.line_col(end);
        let mut r = SourceRef::artefact(self.sha, self.path.clone(), ArtefactFormat::L5x);
        r.unit = unit.cloned();
        r.network_ordinal = ordinal;
        r.vendor_key = key;
        r.span = Some(Span {
            line: u32_of(a.line),
            col: u32_of(a.column),
            end_line: u32_of(b.line),
            end_col: u32_of(b.column),
        });
        r.xml_line = Some(u32_of(a.line));
        r
    }

    /// A reference to the whole artefact at `offset`.
    pub fn at(&self, offset: u64) -> SourceRef {
        self.sref(offset, offset, None, None, VendorKey::None)
    }

    /// The 1-based line of a byte offset.
    pub fn line(&self, offset: u64) -> u32 {
        u32_of(self.lines.line_col(offset).line)
    }
}
