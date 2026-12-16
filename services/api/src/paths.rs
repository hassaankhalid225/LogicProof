//! Server-side input paths under the configured input root (`services/api/DESIGN_NOTES.md`
//! API-06). A request names a folder or file **relative to the root**; the server refuses
//! anything that could leave it: absolute paths, drive letters, backslashes, `.` and `..`
//! segments, empty segments, control characters, and symbolic links anywhere on the way. The
//! folder walk itself then uses `lp-intake`'s safe walk (no links, hostile names refused).

use std::path::{Component, Path, PathBuf};

/// Why a path is refused. [`PathError::code`] is stable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathError {
    /// Not a plain relative path (absolute, `..`, `.`, backslash, empty segment, …).
    Invalid(&'static str),
    /// A symbolic link on the way (links are never followed).
    Symlink,
    /// Nothing at that path.
    NotFound,
    /// A file where a folder was expected, or the other way round.
    Kind,
    /// The resolved path is outside the root (defence in depth).
    Outside,
}

impl PathError {
    /// Stable code.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Invalid(_) => "path.invalid",
            Self::Symlink => "path.symlink",
            Self::NotFound => "path.not-found",
            Self::Kind => "path.kind",
            Self::Outside => "path.outside-root",
        }
    }

    /// English detail (never includes the absolute root).
    pub fn detail(&self) -> String {
        match self {
            Self::Invalid(why) => format!("the path is not a plain relative path: {why}"),
            Self::Symlink => "the path contains a symbolic link; links are not followed".to_owned(),
            Self::NotFound => "nothing exists at this path under the input root".to_owned(),
            Self::Kind => {
                "the path is a file where a folder is expected, or the reverse".to_owned()
            }
            Self::Outside => "the path leads outside the input root".to_owned(),
        }
    }
}

/// What the path must name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A folder.
    Dir,
    /// A regular file.
    File,
}

/// Maximum length of a relative path in bytes.
pub const MAX_REL_BYTES: usize = 1024;

/// Checks the text of a relative path without touching the file system.
///
/// # Errors
/// [`PathError::Invalid`].
pub fn check_relative(rel: &str) -> Result<Vec<&str>, PathError> {
    if rel.is_empty() {
        return Err(PathError::Invalid("empty"));
    }
    if rel.len() > MAX_REL_BYTES {
        return Err(PathError::Invalid("too long"));
    }
    if rel.chars().any(char::is_control) {
        return Err(PathError::Invalid("control characters"));
    }
    if rel.contains('\\') {
        return Err(PathError::Invalid("backslash"));
    }
    if rel.starts_with('/') || Path::new(rel).is_absolute() || rel.contains(':') {
        return Err(PathError::Invalid("absolute path or drive"));
    }
    let segs: Vec<&str> = rel.split('/').collect();
    for s in &segs {
        match *s {
            "" => return Err(PathError::Invalid("empty segment")),
            "." | ".." => return Err(PathError::Invalid("`.` or `..` segment")),
            _ => {}
        }
    }
    // Belt and braces: the platform parser must agree that every component is normal.
    if !Path::new(rel)
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err(PathError::Invalid("not a normal path"));
    }
    Ok(segs)
}

/// Resolves `rel` under `root` (which must already be canonical), refusing links on every
/// segment, and checks the kind of the final entry. Path-based: used only for the web app's
/// static files, a folder that the installer owns; customer input goes through [`open_dir`]
/// and [`read_file`], which follow no link even when one is swapped in while they run.
///
/// # Errors
/// See [`PathError`].
pub fn resolve(root: &Path, rel: &str, kind: Kind) -> Result<PathBuf, PathError> {
    let segs = check_relative(rel)?;
    let mut p = root.to_path_buf();
    for s in segs {
        p.push(s);
        let meta = std::fs::symlink_metadata(&p).map_err(|_| PathError::NotFound)?;
        if meta.file_type().is_symlink() {
            return Err(PathError::Symlink);
        }
    }
    let meta = std::fs::symlink_metadata(&p).map_err(|_| PathError::NotFound)?;
    let ok = match kind {
        Kind::Dir => meta.is_dir(),
        Kind::File => meta.is_file(),
    };
    if !ok {
        return Err(PathError::Kind);
    }
    let canon = p.canonicalize().map_err(|_| PathError::NotFound)?;
    if !canon.starts_with(root) {
        return Err(PathError::Outside);
    }
    Ok(p)
}

fn beneath_error(e: &lp_spool::BeneathError) -> PathError {
    use lp_spool::BeneathError as B;
    match e {
        B::Invalid => PathError::Invalid("not a plain name"),
        B::Symlink => PathError::Symlink,
        B::NotFound | B::Io(_) => PathError::NotFound,
        B::Kind => PathError::Kind,
        B::TooLarge => PathError::Invalid("file too large"),
    }
}

/// Opens the folder `rel` below the input root without following any link (M8 review F-06):
/// each segment is opened relative to the descriptor of the one before, so a folder swapped
/// for a link at any time is refused, never followed. The analysis captures from the returned
/// descriptor, not from a path.
///
/// # Errors
/// See [`PathError`].
pub fn open_dir(root: &lp_spool::InputRoot, rel: &str) -> Result<lp_spool::InputDir, PathError> {
    let segs = check_relative(rel)?;
    root.open_dir(&segs).map_err(|e| beneath_error(&e))
}

/// Reads a regular file below the input root with a size cap, without following any link; a
/// file swapped between the check and the open is refused.
///
/// # Errors
/// [`PathError`] codes, or `path.too-large` as [`PathError::Invalid`].
pub fn read_file(root: &lp_spool::InputRoot, rel: &str, max: u64) -> Result<Vec<u8>, PathError> {
    let segs = check_relative(rel)?;
    root.read_file(&segs, max).map_err(|e| beneath_error(&e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_text_rules() {
        for bad in [
            "", "/etc", "../x", "a/../b", "a/./b", "./a", "a//b", "a/", "a\\b", "C:/x", "c:x",
            "a\u{0}b", "a\nb",
        ] {
            assert!(check_relative(bad).is_err(), "{bad:?}");
        }
        assert_eq!(check_relative("press/old").unwrap(), vec!["press", "old"]);
        assert!(check_relative("x.json").is_ok());
        assert!(check_relative("a..b/c").is_ok());
        assert!(check_relative(&"a".repeat(MAX_REL_BYTES + 1)).is_err());
    }
}
