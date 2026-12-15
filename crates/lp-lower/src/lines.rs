//! Byte offsets → 1-based line and column (`IR_SPEC.md` §8).
//!
//! Columns count Unicode scalar values. A leading byte-order mark does not shift columns.
//! `\n`, `\r\n` and a lone `\r` each end a line. The text may start inside a larger artefact
//! (an SD SCL network, an L5X routine): [`LineIndex::with_origin`] shifts every position.

use lp_ir::Span;
use lp_st::TextRange;

/// Maps byte offsets of one text to line/column positions.
#[derive(Debug, Clone)]
pub struct LineIndex {
    /// Byte offset of the first character of each line.
    starts: Vec<usize>,
    text_len: usize,
    bom_len: usize,
    origin_line: u32,
    origin_col: u32,
}

impl LineIndex {
    /// Index for `text`, which starts at line 1, column 1 of its artefact.
    pub fn new(text: &str) -> Self {
        Self::with_origin(text, 1, 1)
    }

    /// Index for `text`, which starts at `line`:`col` (1-based) of its artefact.
    pub fn with_origin(text: &str, line: u32, col: u32) -> Self {
        let bytes = text.as_bytes();
        let mut starts = vec![0];
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                b'\n' => starts.push(i + 1),
                b'\r' if bytes.get(i + 1) != Some(&b'\n') => starts.push(i + 1),
                _ => {}
            }
            i += 1;
        }
        let bom_len = if text.starts_with('\u{FEFF}') { 3 } else { 0 };
        Self {
            starts,
            text_len: text.len(),
            bom_len,
            origin_line: line.max(1),
            origin_col: col.max(1),
        }
    }

    /// Line and column (both 1-based) of a byte offset. Offsets past the end are clamped.
    pub fn position(&self, text: &str, offset: usize) -> (u32, u32) {
        let offset = offset.min(self.text_len);
        let line_idx = match self.starts.binary_search(&offset) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        let line_start = self.starts.get(line_idx).copied().unwrap_or(0);
        let from = if line_idx == 0 {
            line_start.max(self.bom_len.min(offset))
        } else {
            line_start
        };
        let col0 = text.get(from..offset).map_or(0, |s| s.chars().count());
        let line = u32::try_from(line_idx).unwrap_or(u32::MAX);
        let col = u32::try_from(col0).unwrap_or(u32::MAX);
        if line == 0 {
            (self.origin_line, self.origin_col.saturating_add(col))
        } else {
            (self.origin_line.saturating_add(line), col.saturating_add(1))
        }
    }

    /// The span of a byte range.
    pub fn span(&self, text: &str, range: TextRange) -> Span {
        let (line, col) = self.position(text, usize::from(range.start()));
        let (end_line, end_col) = self.position(text, usize::from(range.end()));
        Span {
            line,
            col,
            end_line,
            end_col,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_count_scalar_values_and_line_breaks() {
        let text = "ab\r\nä c\rx\n";
        let ix = LineIndex::new(text);
        assert_eq!(ix.position(text, 0), (1, 1));
        assert_eq!(ix.position(text, 2), (1, 3));
        assert_eq!(ix.position(text, 4), (2, 1));
        // 'ä' is two bytes but one column.
        assert_eq!(ix.position(text, 6), (2, 2));
        assert_eq!(ix.position(text, 9), (3, 1));
        assert_eq!(ix.position(text, 99), (4, 1));
    }

    #[test]
    fn bom_does_not_shift_columns_and_origin_shifts() {
        let text = "\u{FEFF}x := 1;";
        let ix = LineIndex::new(text);
        assert_eq!(ix.position(text, 3), (1, 1));
        assert_eq!(ix.position(text, 4), (1, 2));
        let text = "a\nb";
        let ix = LineIndex::with_origin(text, 10, 5);
        assert_eq!(ix.position(text, 0), (10, 5));
        assert_eq!(ix.position(text, 2), (11, 1));
    }
}
