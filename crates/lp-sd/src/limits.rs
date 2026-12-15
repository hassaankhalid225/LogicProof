//! Resource limits for SIMATIC SD inputs (ADR-0003 "hard limits in the parser", NFR-020).

/// Resource limits for one `.s7dcl` or `.s7res` input.
///
/// As in `lp-xml` and `lp-st`, the defaults are also **hard ceilings**: the `with_*` methods can
/// only tighten a limit. Raising a ceiling needs a reviewed code change
/// (`SECURE_DEVELOPMENT.md` CR-2). The values are ASSUMPTIONS sized well above the public SD
/// samples measured for `DESIGN_NOTES.md` (largest file under 100 KiB, under 100 networks).
/// The SCL parts of a file are additionally bounded by the `lp-st` limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SdLimits {
    max_input_bytes: usize,
    max_networks: usize,
    max_network_elements: usize,
    max_args: usize,
    max_depth: usize,
    max_pragma_entries: usize,
    max_res_entries: usize,
    max_res_line_bytes: usize,
}

const MIB: usize = 1024 * 1024;

impl SdLimits {
    /// Defaults, which are also the ceilings.
    pub const DEFAULT: Self = Self {
        max_input_bytes: 16 * MIB,
        max_networks: 10_000,
        max_network_elements: 100_000,
        max_args: 1_000,
        max_depth: 32,
        max_pragma_entries: 1_000,
        max_res_entries: 200_000,
        max_res_line_bytes: MIB,
    };

    /// Maximum input size in bytes (default and ceiling: 16 MiB). Larger inputs are rejected
    /// before they are read.
    pub const fn max_input_bytes(&self) -> usize {
        self.max_input_bytes
    }
    /// Maximum number of networks in one block (default and ceiling: 10,000).
    pub const fn max_networks(&self) -> usize {
        self.max_networks
    }
    /// Maximum number of rungs, elements, operands and wires in one graphical network, counted
    /// together (default and ceiling: 100,000). A larger network is kept opaque.
    pub const fn max_network_elements(&self) -> usize {
        self.max_network_elements
    }
    /// Maximum number of arguments of one instruction (default and ceiling: 1,000).
    pub const fn max_args(&self) -> usize {
        self.max_args
    }
    /// Maximum nesting of operand values (`NOT`, array indices; default and ceiling: 32). Bounds
    /// recursion.
    pub const fn max_depth(&self) -> usize {
        self.max_depth
    }
    /// Maximum number of entries in one pragma block (default and ceiling: 1,000).
    pub const fn max_pragma_entries(&self) -> usize {
        self.max_pragma_entries
    }
    /// Maximum number of text entries in one `.s7res` file (default and ceiling: 200,000).
    pub const fn max_res_entries(&self) -> usize {
        self.max_res_entries
    }
    /// Maximum length of one `.s7res` line in bytes (default and ceiling: 1 MiB).
    pub const fn max_res_line_bytes(&self) -> usize {
        self.max_res_line_bytes
    }

    /// Tightens the input-size limit; values above the ceiling are clamped to it.
    #[must_use]
    pub fn with_max_input_bytes(mut self, value: usize) -> Self {
        self.max_input_bytes = value.min(Self::DEFAULT.max_input_bytes);
        self
    }
    /// Tightens the network limit; values above the ceiling are clamped to it.
    #[must_use]
    pub fn with_max_networks(mut self, value: usize) -> Self {
        self.max_networks = value.min(Self::DEFAULT.max_networks);
        self
    }
    /// Tightens the per-network element limit; values above the ceiling are clamped to it.
    #[must_use]
    pub fn with_max_network_elements(mut self, value: usize) -> Self {
        self.max_network_elements = value.min(Self::DEFAULT.max_network_elements);
        self
    }
    /// Tightens the argument limit; values above the ceiling are clamped to it.
    #[must_use]
    pub fn with_max_args(mut self, value: usize) -> Self {
        self.max_args = value.min(Self::DEFAULT.max_args);
        self
    }
    /// Tightens the nesting limit; values above the ceiling are clamped to it.
    #[must_use]
    pub fn with_max_depth(mut self, value: usize) -> Self {
        self.max_depth = value.min(Self::DEFAULT.max_depth);
        self
    }
    /// Tightens the pragma-entry limit; values above the ceiling are clamped to it.
    #[must_use]
    pub fn with_max_pragma_entries(mut self, value: usize) -> Self {
        self.max_pragma_entries = value.min(Self::DEFAULT.max_pragma_entries);
        self
    }
    /// Tightens the `.s7res` entry limit; values above the ceiling are clamped to it.
    #[must_use]
    pub fn with_max_res_entries(mut self, value: usize) -> Self {
        self.max_res_entries = value.min(Self::DEFAULT.max_res_entries);
        self
    }
    /// Tightens the `.s7res` line-length limit; values above the ceiling are clamped to it.
    #[must_use]
    pub fn with_max_res_line_bytes(mut self, value: usize) -> Self {
        self.max_res_line_bytes = value.min(Self::DEFAULT.max_res_line_bytes);
        self
    }
}

impl Default for SdLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_can_be_tightened_but_not_raised() {
        let l = SdLimits::default()
            .with_max_depth(4)
            .with_max_args(usize::MAX);
        assert_eq!(l.max_depth(), 4);
        assert_eq!(l.max_args(), SdLimits::DEFAULT.max_args());
        let raised = SdLimits::default()
            .with_max_input_bytes(usize::MAX)
            .with_max_networks(usize::MAX)
            .with_max_network_elements(usize::MAX)
            .with_max_args(usize::MAX)
            .with_max_depth(usize::MAX)
            .with_max_pragma_entries(usize::MAX)
            .with_max_res_entries(usize::MAX)
            .with_max_res_line_bytes(usize::MAX);
        assert_eq!(raised, SdLimits::DEFAULT);
    }
}
