//! Resource limits (ADR-0004, ARCHITECTURE §9.2).

/// Resource limits for one XML input.
///
/// The defaults are the ADR-0004 values and are also **hard ceilings**: the `with_*` methods
/// can only tighten a limit. Raising a ceiling needs a code change reviewed under
/// `SECURE_DEVELOPMENT.md` CR-2 and an ADR update.
///
/// The 256 MiB input ceiling is an ASSUMPTION driven by large L5X full-project files; it is to
/// be tuned after spike S-09 (ARCHITECTURE §9.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    max_input_bytes: usize,
    max_depth: usize,
    max_attributes: usize,
    max_attr_value_bytes: usize,
    max_text_bytes: usize,
    max_elements: u64,
}

const MIB: usize = 1024 * 1024;

impl Limits {
    /// ADR-0004 defaults, which are also the ceilings.
    pub const DEFAULT: Self = Self {
        max_input_bytes: 256 * MIB,
        max_depth: 256,
        max_attributes: 256,
        max_attr_value_bytes: 16 * MIB,
        max_text_bytes: 16 * MIB,
        max_elements: 50_000_000,
    };

    /// Maximum input size in bytes (default and ceiling: 256 MiB).
    pub const fn max_input_bytes(&self) -> usize {
        self.max_input_bytes
    }
    /// Maximum element nesting depth (default and ceiling: 256).
    pub const fn max_depth(&self) -> usize {
        self.max_depth
    }
    /// Maximum attributes on one element (default and ceiling: 256).
    pub const fn max_attributes(&self) -> usize {
        self.max_attributes
    }
    /// Maximum length of one attribute value in bytes, before unescaping (default and ceiling:
    /// 16 MiB).
    pub const fn max_attr_value_bytes(&self) -> usize {
        self.max_attr_value_bytes
    }
    /// Maximum length of one text node in bytes, after merging and unescaping (default and
    /// ceiling: 16 MiB).
    pub const fn max_text_bytes(&self) -> usize {
        self.max_text_bytes
    }
    /// Maximum number of elements in one input (default and ceiling: 50 million).
    pub const fn max_elements(&self) -> u64 {
        self.max_elements
    }

    /// Tightens the input-size limit; values above the ceiling are clamped to it.
    #[must_use]
    pub fn with_max_input_bytes(mut self, value: usize) -> Self {
        self.max_input_bytes = value.min(Self::DEFAULT.max_input_bytes);
        self
    }
    /// Tightens the depth limit; values above the ceiling are clamped to it.
    #[must_use]
    pub fn with_max_depth(mut self, value: usize) -> Self {
        self.max_depth = value.min(Self::DEFAULT.max_depth);
        self
    }
    /// Tightens the attribute-count limit; values above the ceiling are clamped to it.
    #[must_use]
    pub fn with_max_attributes(mut self, value: usize) -> Self {
        self.max_attributes = value.min(Self::DEFAULT.max_attributes);
        self
    }
    /// Tightens the attribute-value limit; values above the ceiling are clamped to it.
    #[must_use]
    pub fn with_max_attr_value_bytes(mut self, value: usize) -> Self {
        self.max_attr_value_bytes = value.min(Self::DEFAULT.max_attr_value_bytes);
        self
    }
    /// Tightens the text-node limit; values above the ceiling are clamped to it.
    #[must_use]
    pub fn with_max_text_bytes(mut self, value: usize) -> Self {
        self.max_text_bytes = value.min(Self::DEFAULT.max_text_bytes);
        self
    }
    /// Tightens the element-count limit; values above the ceiling are clamped to it.
    #[must_use]
    pub fn with_max_elements(mut self, value: u64) -> Self {
        self.max_elements = value.min(Self::DEFAULT.max_elements);
        self
    }
}

impl Default for Limits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_adr_0004() {
        let l = Limits::default();
        assert_eq!(l.max_input_bytes(), 256 * 1024 * 1024);
        assert_eq!(l.max_depth(), 256);
        assert_eq!(l.max_attributes(), 256);
        assert_eq!(l.max_attr_value_bytes(), 16 * 1024 * 1024);
        assert_eq!(l.max_text_bytes(), 16 * 1024 * 1024);
        assert_eq!(l.max_elements(), 50_000_000);
    }

    #[test]
    fn limits_can_be_tightened_but_not_raised() {
        let l = Limits::default()
            .with_max_depth(8)
            .with_max_elements(u64::MAX);
        assert_eq!(l.max_depth(), 8);
        assert_eq!(l.max_elements(), Limits::DEFAULT.max_elements());
        let raised = Limits::default()
            .with_max_input_bytes(usize::MAX)
            .with_max_attributes(10_000)
            .with_max_attr_value_bytes(usize::MAX)
            .with_max_text_bytes(usize::MAX)
            .with_max_depth(100_000);
        assert_eq!(raised, Limits::DEFAULT);
    }
}
