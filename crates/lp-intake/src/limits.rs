//! Intake limits (ARCHITECTURE §9.3, NFR-020). As in `lp-xml`, `lp-st` and `lp-sd`, the defaults
//! are also hard ceilings: the `with_*` methods can only tighten a limit (`SECURE_DEVELOPMENT.md`
//! CR-2). All limits are counts or sizes, never times (`ANALYSIS_SPEC.md` D-03).

/// Limits for one folder walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntakeLimits {
    max_files: usize,
    max_file_bytes: u64,
    max_total_bytes: u64,
    max_depth: usize,
    max_path_bytes: usize,
    max_dir_entries: usize,
}

const MIB: u64 = 1024 * 1024;

impl IntakeLimits {
    /// Defaults, which are also the ceilings. The file count, total size and per-file size
    /// follow the ZIP limits of ARCHITECTURE §9.3 and the XML file limit of §9.2 (ASSUMPTIONS,
    /// to be tuned after spike S-09).
    pub const DEFAULT: Self = Self {
        max_files: 100_000,
        max_file_bytes: 256 * MIB,
        max_total_bytes: 4 * 1024 * MIB,
        max_depth: 64,
        max_path_bytes: 4096,
        max_dir_entries: 100_000,
    };

    /// Maximum number of directory entries listed in total (files, directories, links;
    /// default and ceiling 100,000). Entries past it are not listed; a blocking diagnostic
    /// says so.
    pub const fn max_files(&self) -> usize {
        self.max_files
    }
    /// Maximum size of one file in bytes (default and ceiling 256 MiB). Larger files are not
    /// read (blocking).
    pub const fn max_file_bytes(&self) -> u64 {
        self.max_file_bytes
    }
    /// Maximum total bytes read (default and ceiling 4 GiB). Files past it are not read
    /// (blocking).
    pub const fn max_total_bytes(&self) -> u64 {
        self.max_total_bytes
    }
    /// Maximum directory depth below the root (default and ceiling 64).
    pub const fn max_depth(&self) -> usize {
        self.max_depth
    }
    /// Maximum length of a relative path in bytes (default and ceiling 4,096).
    pub const fn max_path_bytes(&self) -> usize {
        self.max_path_bytes
    }
    /// Maximum entries in one directory (default and ceiling 100,000).
    pub const fn max_dir_entries(&self) -> usize {
        self.max_dir_entries
    }

    /// Tightens the entry-count limit.
    #[must_use]
    pub fn with_max_files(mut self, v: usize) -> Self {
        self.max_files = v.min(Self::DEFAULT.max_files);
        self
    }
    /// Tightens the per-file size limit.
    #[must_use]
    pub fn with_max_file_bytes(mut self, v: u64) -> Self {
        self.max_file_bytes = v.min(Self::DEFAULT.max_file_bytes);
        self
    }
    /// Tightens the total size limit.
    #[must_use]
    pub fn with_max_total_bytes(mut self, v: u64) -> Self {
        self.max_total_bytes = v.min(Self::DEFAULT.max_total_bytes);
        self
    }
    /// Tightens the depth limit.
    #[must_use]
    pub fn with_max_depth(mut self, v: usize) -> Self {
        self.max_depth = v.min(Self::DEFAULT.max_depth);
        self
    }
    /// Tightens the path-length limit.
    #[must_use]
    pub fn with_max_path_bytes(mut self, v: usize) -> Self {
        self.max_path_bytes = v.min(Self::DEFAULT.max_path_bytes);
        self
    }
    /// Tightens the per-directory entry limit.
    #[must_use]
    pub fn with_max_dir_entries(mut self, v: usize) -> Self {
        self.max_dir_entries = v.min(Self::DEFAULT.max_dir_entries);
        self
    }
}

impl Default for IntakeLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_only_tighten() {
        let l = IntakeLimits::DEFAULT
            .with_max_files(usize::MAX)
            .with_max_file_bytes(u64::MAX)
            .with_max_total_bytes(u64::MAX)
            .with_max_depth(usize::MAX)
            .with_max_path_bytes(usize::MAX)
            .with_max_dir_entries(usize::MAX);
        assert_eq!(l, IntakeLimits::DEFAULT);
        let t = IntakeLimits::DEFAULT.with_max_files(3).with_max_depth(1);
        assert_eq!(t.max_files(), 3);
        assert_eq!(t.max_depth(), 1);
    }
}
