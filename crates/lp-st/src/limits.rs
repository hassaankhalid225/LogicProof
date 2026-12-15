//! Resource limits (ADR-0003 "hard limits in the parser"; NFR-020).

/// Resource limits for one ST/SCL input.
///
/// The defaults are also **hard ceilings**: the `with_*` methods can only tighten a limit, as in
/// `lp-xml`. Raising a ceiling needs a reviewed code change (`SECURE_DEVELOPMENT.md` CR-2).
///
/// The ceilings are ASSUMPTIONS sized well above the largest SCL sources we expect (generated
/// data blocks of a few MiB); to be tuned against the corpus in spike S-02.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    max_input_bytes: usize,
    max_tokens: usize,
    max_depth: usize,
    max_errors: usize,
}

const MIB: usize = 1024 * 1024;

impl Limits {
    /// Defaults, which are also the ceilings.
    pub const DEFAULT: Self = Self {
        max_input_bytes: 32 * MIB,
        max_tokens: 8_000_000,
        max_depth: 128,
        max_errors: 1_000,
    };

    /// Maximum input size in bytes (default and ceiling: 32 MiB). Larger inputs are not lexed.
    pub const fn max_input_bytes(&self) -> usize {
        self.max_input_bytes
    }
    /// Maximum number of tokens, trivia included (default and ceiling: 8 million). The rest of
    /// the input is kept as one error token.
    pub const fn max_tokens(&self) -> usize {
        self.max_tokens
    }
    /// Maximum syntactic nesting depth: blocks, statements, types, expressions, operator chains
    /// and member/index chains all count (default and ceiling: 128). This bounds parser
    /// recursion and the depth of the tree.
    pub const fn max_depth(&self) -> usize {
        self.max_depth
    }
    /// Maximum number of error diagnostics before parsing stops; the rest of the input is kept as
    /// one error node (default and ceiling: 1,000). This bounds recovery attempts.
    pub const fn max_errors(&self) -> usize {
        self.max_errors
    }

    /// Tightens the input-size limit; values above the ceiling are clamped to it.
    #[must_use]
    pub fn with_max_input_bytes(mut self, value: usize) -> Self {
        self.max_input_bytes = value.min(Self::DEFAULT.max_input_bytes);
        self
    }
    /// Tightens the token limit; values above the ceiling are clamped to it.
    #[must_use]
    pub fn with_max_tokens(mut self, value: usize) -> Self {
        self.max_tokens = value.min(Self::DEFAULT.max_tokens);
        self
    }
    /// Tightens the nesting limit; values above the ceiling are clamped to it.
    #[must_use]
    pub fn with_max_depth(mut self, value: usize) -> Self {
        self.max_depth = value.min(Self::DEFAULT.max_depth);
        self
    }
    /// Tightens the error limit; values above the ceiling are clamped to it.
    #[must_use]
    pub fn with_max_errors(mut self, value: usize) -> Self {
        self.max_errors = value.min(Self::DEFAULT.max_errors);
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
    fn limits_can_be_tightened_but_not_raised() {
        let l = Limits::default()
            .with_max_depth(8)
            .with_max_tokens(usize::MAX);
        assert_eq!(l.max_depth(), 8);
        assert_eq!(l.max_tokens(), Limits::DEFAULT.max_tokens());
        let raised = Limits::default()
            .with_max_input_bytes(usize::MAX)
            .with_max_tokens(usize::MAX)
            .with_max_depth(usize::MAX)
            .with_max_errors(usize::MAX);
        assert_eq!(raised, Limits::DEFAULT);
    }
}
