//! Byte offset → line/column conversion, built in one pass over the input.

const BOM: &[u8] = b"\xEF\xBB\xBF";

/// A 1-based line and column. Columns count Unicode scalar values, not bytes, so they match
/// what an engineer sees in a text editor (tabs count as one column).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LineCol {
    /// 1-based line number.
    pub line: u64,
    /// 1-based column, counted in Unicode scalar values.
    pub column: u64,
}

/// Line-start index for one input. Line breaks are LF, CRLF and a lone CR (the XML 1.0
/// end-of-line rules). A leading BOM is not counted as a column.
#[derive(Debug, Clone)]
pub struct LineIndex<'a> {
    input: &'a [u8],
    line_starts: Vec<usize>,
}

impl<'a> LineIndex<'a> {
    /// Builds the index for `input` (the same bytes that were given to the reader).
    pub fn new(input: &'a [u8]) -> Self {
        let first = if input.starts_with(BOM) { BOM.len() } else { 0 };
        let mut line_starts = vec![first];
        let mut i = first;
        while i < input.len() {
            match input[i] {
                b'\n' => line_starts.push(i + 1),
                b'\r' if input.get(i + 1) != Some(&b'\n') => line_starts.push(i + 1),
                _ => {}
            }
            i += 1;
        }
        Self { input, line_starts }
    }

    /// Converts a byte offset into a line and column. Offsets past the end are clamped to the
    /// end of the input; offsets inside a BOM map to line 1, column 1.
    pub fn line_col(&self, offset: u64) -> LineCol {
        let offset = usize::try_from(offset)
            .unwrap_or(usize::MAX)
            .min(self.input.len());
        // `line_starts` is sorted and non-empty, so the partition point is at least 1 unless
        // the offset lies inside a leading BOM.
        let idx = self.line_starts.partition_point(|&start| start <= offset);
        let line_idx = idx.saturating_sub(1);
        let start = self.line_starts[line_idx].min(offset);
        let column = self.input[start..offset]
            .iter()
            .filter(|&&b| (b & 0xC0) != 0x80)
            .count();
        LineCol {
            line: line_idx as u64 + 1,
            column: column as u64 + 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_and_columns_are_one_based() {
        let text = b"ab\ncd\r\nef\rgh";
        let idx = LineIndex::new(text);
        assert_eq!(idx.line_col(0), LineCol { line: 1, column: 1 });
        assert_eq!(idx.line_col(1), LineCol { line: 1, column: 2 });
        assert_eq!(idx.line_col(3), LineCol { line: 2, column: 1 });
        assert_eq!(idx.line_col(7), LineCol { line: 3, column: 1 });
        assert_eq!(idx.line_col(10), LineCol { line: 4, column: 1 });
        assert_eq!(idx.line_col(11), LineCol { line: 4, column: 2 });
        assert_eq!(idx.line_col(999), LineCol { line: 4, column: 3 });
    }

    #[test]
    fn columns_count_characters_not_bytes() {
        let text = "äöü<x/>".as_bytes();
        let idx = LineIndex::new(text);
        assert_eq!(idx.line_col(6), LineCol { line: 1, column: 4 });
    }

    #[test]
    fn bom_is_not_a_column() {
        let text = b"\xEF\xBB\xBF<a/>";
        let idx = LineIndex::new(text);
        assert_eq!(idx.line_col(0), LineCol { line: 1, column: 1 });
        assert_eq!(idx.line_col(3), LineCol { line: 1, column: 1 });
        assert_eq!(idx.line_col(4), LineCol { line: 1, column: 2 });
    }
}
