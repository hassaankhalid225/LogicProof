//! Server side: list an input folder and copy its files into the job's blob folder, without
//! parsing them.
//!
//! The capture records what `lp_intake::FsSource` reports for the same folder (the entry kinds
//! from `lstat`, names that are not UTF-8, the messages of listing and read errors), for every
//! entry intake may look at. It lists and reads a superset of what intake's walk uses, with
//! two exceptions where intake never descends: directories whose names start with `.` and
//! directories deeper than the depth ceiling (recorded as [`Listing::NotListed`]). Names that
//! are not UTF-8 are neither listed nor read, as in intake. `crates/lp-analyzer` tests that a
//! walk over the capture gives the same inventory as a walk over the folder.
//!
//! The capture refuses a folder over the intake ceilings (entries, total bytes) instead of
//! copying it: the server answers `input.too-large` where the CLI would report a blocking
//! diagnostic (`crates/lp-analyzer/DESIGN_NOTES.md` AZ-04).

use std::ffi::OsStr;
use std::io::Write as _;
use std::path::Path;

use crate::beneath::{EntryKind, InputDir, Meta, ReadError};
use crate::job::{FileContent, Listing, Node, NodeKind, ReadFailure, Tree};

/// Ceilings of a capture. The defaults equal `lp_intake::IntakeLimits::DEFAULT` (checked by a
/// test in `lp-analyzer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Maximum entries listed in one folder (all directories together).
    pub max_entries: usize,
    /// Files larger than this are listed but not read (intake skips them by their size).
    pub max_file_bytes: u64,
    /// Maximum bytes read from one folder.
    pub max_total_bytes: u64,
    /// Directories deeper than this are not listed.
    pub max_depth: usize,
}

const MIB: u64 = 1024 * 1024;

impl Limits {
    /// The intake ceilings.
    pub const DEFAULT: Self = Self {
        max_entries: 100_000,
        max_file_bytes: 256 * MIB,
        max_total_bytes: 4 * 1024 * MIB,
        max_depth: 64,
    };
}

impl Default for Limits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Why a capture stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureError {
    /// The folder is over a ceiling.
    TooLarge(String),
    /// Writing the job folder failed.
    Io(String),
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge(m) | Self::Io(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for CaptureError {}

/// Writes `bytes` as a blob (named by its SHA-256) unless it exists; returns the blob id.
///
/// # Errors
/// [`CaptureError::Io`].
pub fn write_blob(blobs: &Path, bytes: &[u8]) -> Result<String, CaptureError> {
    let id = lp_canon::sha256(bytes).to_hex();
    let path = blobs.join(&id);
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(mut f) => f
            .write_all(bytes)
            .and_then(|()| f.sync_all())
            .map_err(|e| CaptureError::Io(format!("blob {id}: {e}")))?,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(CaptureError::Io(format!("blob {id}: {e}"))),
    }
    Ok(id)
}

fn kind_message(e: &std::io::Error) -> String {
    // As lp_intake::FsSource: the error kind only, never a path.
    e.kind().to_string()
}

/// Reads a listed regular file as `FsSource::read` does (no link followed, swapped entry
/// detected, at most `max` bytes), relative to its folder's descriptor.
fn read_file(
    dir: &InputDir,
    name: &OsStr,
    listed: &Meta,
    max: u64,
) -> Result<Vec<u8>, ReadFailure> {
    dir.read_child(name, listed, max).map_err(|e| match e {
        ReadError::Changed => ReadFailure::Changed,
        ReadError::TooLarge => ReadFailure::TooLarge,
        ReadError::Io(message) => ReadFailure::Io { message },
    })
}

/// A folder still to be listed.
enum Pending {
    Root(InputDir),
    Child(InputDir, std::ffi::OsString),
}

struct Entry {
    name: Result<String, String>,
    raw: std::ffi::OsString,
    meta: Option<Meta>,
}

fn list(dir: &InputDir) -> Result<Vec<Entry>, String> {
    let mut out: Vec<Entry> = dir
        .list()?
        .into_iter()
        .map(|l| Entry {
            name: l
                .raw
                .clone()
                .into_string()
                .map_err(|os| os.to_string_lossy().into_owned()),
            raw: l.raw,
            meta: l.meta,
        })
        .collect();
    // Sorted as intake sorts (valid names first, by bytes), so the job bytes do not depend on
    // the order the file system returns.
    out.sort_by(|a, b| match (&a.name, &b.name) {
        (Ok(x), Ok(y)) | (Err(x), Err(y)) => x.as_bytes().cmp(y.as_bytes()),
        (Ok(_), Err(_)) => std::cmp::Ordering::Less,
        (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
    });
    Ok(out)
}

/// Lists the folder at `root` (opened by path: the caller vouches for it) and copies every
/// file intake may read into `blobs`. The walk below `root` follows no link (see
/// [`capture_dir`]).
///
/// # Errors
/// [`CaptureError::TooLarge`] over a ceiling, [`CaptureError::Io`] when the folder cannot be
/// opened or a blob cannot be written.
pub fn capture(root: &Path, blobs: &Path, limits: &Limits) -> Result<Tree, CaptureError> {
    match InputDir::open_root(root) {
        Ok(dir) => capture_dir(&dir, blobs, limits),
        // As a failed listing of the root before (FsSource reports the same).
        Err(e) => Ok(Tree {
            root: Listing::Error {
                message: kind_message(&e),
            },
            nodes: Vec::new(),
        }),
    }
}

/// Lists an opened input folder (from [`crate::InputRoot::open_dir`]) and copies every file
/// intake may read into `blobs`. Every sub-folder and file is opened relative to its parent's
/// descriptor without following links, and a file must be the one that was listed (M8 review
/// F-06): a folder swapped for a link while the walk runs is recorded as a listing error, a
/// file swapped for a link as changed; nothing outside the folder is read.
///
/// # Errors
/// [`CaptureError::TooLarge`] over a ceiling, [`CaptureError::Io`] when a blob cannot be
/// written.
pub fn capture_dir(root: &InputDir, blobs: &Path, limits: &Limits) -> Result<Tree, CaptureError> {
    let mut tree = Tree {
        root: Listing::Listed,
        nodes: Vec::new(),
    };
    let mut total: u64 = 0;
    // (parent folder and the name of the folder in it, or the root; node index or None for
    // the root; depth of that folder). Sub-folders are opened when they are listed, so at most
    // one descriptor per level is open.
    let mut stack: Vec<(Pending, Option<u32>, usize)> =
        vec![(Pending::Root(root.clone()), None, 0)];
    while let Some((pending, parent, depth)) = stack.pop() {
        let opened = match pending {
            Pending::Root(d) => Ok(d),
            Pending::Child(p, name) => p.child_dir(&name).map_err(|e| kind_message(&e)),
        };
        let entries = match opened.and_then(|dir| list(&dir).map(|l| (dir, l))) {
            Ok(x) => x,
            Err(message) => {
                match parent.and_then(|p| tree.nodes.get_mut(usize::try_from(p).ok()?)) {
                    Some(n) => {
                        n.entry = NodeKind::Dir {
                            listing: Listing::Error { message },
                        };
                    }
                    None => tree.root = Listing::Error { message },
                }
                continue;
            }
        };
        let (dir, entries) = entries;
        let mut subdirs = Vec::new();
        for e in entries {
            if tree.nodes.len() >= limits.max_entries {
                return Err(CaptureError::TooLarge(format!(
                    "more than {} entries in one folder",
                    limits.max_entries
                )));
            }
            let index = u32::try_from(tree.nodes.len())
                .map_err(|_| CaptureError::TooLarge("too many entries".to_owned()))?;
            let (name, bad_name) = match &e.name {
                Ok(n) => (n.clone(), false),
                Err(lossy) => (lossy.clone(), true),
            };
            let entry = match e.meta {
                Some(m) if m.kind == EntryKind::Symlink => NodeKind::Symlink,
                Some(m) if m.kind == EntryKind::Dir => {
                    let descend = !bad_name && !name.starts_with('.') && depth < limits.max_depth;
                    if descend {
                        subdirs.push((
                            Pending::Child(dir.clone(), e.raw.clone()),
                            Some(index),
                            depth + 1,
                        ));
                        NodeKind::Dir {
                            listing: Listing::Listed,
                        }
                    } else {
                        NodeKind::Dir {
                            listing: Listing::NotListed,
                        }
                    }
                }
                Some(m) if m.kind == EntryKind::File => {
                    let size = m.len;
                    let content = if bad_name || size > limits.max_file_bytes {
                        FileContent::NotRead
                    } else {
                        match read_file(&dir, &e.raw, &m, limits.max_file_bytes) {
                            Ok(bytes) => {
                                let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
                                total = total.saturating_add(len);
                                if total > limits.max_total_bytes {
                                    return Err(CaptureError::TooLarge(format!(
                                        "more than {} bytes in one folder",
                                        limits.max_total_bytes
                                    )));
                                }
                                FileContent::Blob {
                                    sha256: write_blob(blobs, &bytes)?,
                                    len,
                                }
                            }
                            Err(failure) => FileContent::Error { failure },
                        }
                    };
                    NodeKind::File { size, content }
                }
                _ => NodeKind::Other,
            };
            tree.nodes.push(Node {
                parent,
                name,
                bad_name,
                entry,
            });
        }
        // Reverse so that the first directory in name order is listed first.
        for s in subdirs.into_iter().rev() {
            stack.push(s);
        }
    }
    // Parents must come before children; depth-first order with indexes assigned on push
    // guarantees it (a directory's node is pushed before it is listed).
    Ok(tree)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("lp-spool-capture-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn captures_files_dirs_and_dedupes_blobs() {
        let d = tmp("basic");
        let root = d.join("in");
        let blobs = d.join("blobs");
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        std::fs::create_dir_all(root.join(".git/objects")).unwrap();
        std::fs::create_dir_all(&blobs).unwrap();
        std::fs::write(root.join("a/x.scl"), b"same").unwrap();
        std::fs::write(root.join("a/b/y.scl"), b"same").unwrap();
        std::fs::write(root.join(".git/objects/o"), b"git").unwrap();
        std::fs::write(root.join("big.bin"), vec![0_u8; 10]).unwrap();
        let t = capture(
            &root,
            &blobs,
            &Limits {
                max_file_bytes: 5,
                ..Limits::DEFAULT
            },
        )
        .unwrap();
        let files = t.files();
        assert_eq!(
            files.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>(),
            ["a/x.scl", "a/b/y.scl"]
        );
        assert_eq!(files[0].1, files[1].1);
        assert_eq!(std::fs::read_dir(&blobs).unwrap().count(), 1);
        let git = t.nodes.iter().find(|n| n.name == ".git").unwrap();
        assert_eq!(
            git.entry,
            NodeKind::Dir {
                listing: Listing::NotListed
            }
        );
        let big = t.nodes.iter().find(|n| n.name == "big.bin").unwrap();
        assert!(matches!(
            big.entry,
            NodeKind::File {
                size: 10,
                content: FileContent::NotRead
            }
        ));
        // Deterministic: the same folder gives the same tree.
        assert_eq!(
            capture(
                &root,
                &blobs,
                &Limits {
                    max_file_bytes: 5,
                    ..Limits::DEFAULT
                }
            )
            .unwrap(),
            t
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn ceilings_refuse() {
        let d = tmp("ceil");
        let root = d.join("in");
        let blobs = d.join("blobs");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&blobs).unwrap();
        for i in 0..5 {
            std::fs::write(root.join(format!("f{i}")), [i]).unwrap();
        }
        let few = Limits {
            max_entries: 4,
            ..Limits::DEFAULT
        };
        assert!(matches!(
            capture(&root, &blobs, &few),
            Err(CaptureError::TooLarge(_))
        ));
        let small = Limits {
            max_total_bytes: 3,
            ..Limits::DEFAULT
        };
        assert!(matches!(
            capture(&root, &blobs, &small),
            Err(CaptureError::TooLarge(_))
        ));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn links_are_recorded_not_followed() {
        let d = tmp("links");
        let root = d.join("in");
        let blobs = d.join("blobs");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&blobs).unwrap();
        std::fs::write(d.join("secret"), b"outside").unwrap();
        std::os::unix::fs::symlink(d.join("secret"), root.join("link")).unwrap();
        std::os::unix::fs::symlink(&d, root.join("dirlink")).unwrap();
        let t = capture(&root, &blobs, &Limits::DEFAULT).unwrap();
        assert!(t.nodes.iter().all(|n| n.entry == NodeKind::Symlink));
        assert_eq!(std::fs::read_dir(&blobs).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&d);
    }
}
