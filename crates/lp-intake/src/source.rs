//! Where intake reads from: a real folder ([`FsSource`]) or an in-memory tree ([`MemSource`],
//! for tests and fuzzing). Paths are lists of segments below the root; a source never resolves
//! `..` or follows a symbolic link.

use std::collections::BTreeMap;
use std::io::Read as _;
use std::path::PathBuf;

/// The kind of a directory entry, as `lstat` reports it (links are not followed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    /// A regular file with its size.
    File {
        /// Size in bytes.
        size: u64,
    },
    /// A directory.
    Dir,
    /// A symbolic link (or Windows reparse point reported as one).
    Symlink,
    /// Anything else (device, socket, FIFO ...).
    Other,
}

/// One directory entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntry {
    /// The name, or `Err(lossy name)` when it is not valid UTF-8.
    pub name: Result<String, String>,
    /// Kind.
    pub kind: EntryKind,
}

/// Why a file could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// An I/O error (message only; no absolute path).
    Io(String),
    /// Larger than the limit.
    TooLarge,
    /// The entry changed between listing and reading (e.g. replaced by a link).
    Changed,
}

/// A tree that intake can walk.
pub trait Source {
    /// Lists a directory (`dir` = segments below the root; empty = the root).
    ///
    /// # Errors
    /// An I/O error message.
    fn list(&self, dir: &[String]) -> Result<Vec<DirEntry>, String>;

    /// Reads a regular file, at most `max` bytes (more → [`ReadError::TooLarge`]). Must not
    /// follow a symbolic link.
    ///
    /// # Errors
    /// See [`ReadError`].
    fn read(&self, file: &[String], max: u64) -> Result<Vec<u8>, ReadError>;
}

/// A folder on disk.
#[derive(Debug, Clone)]
pub struct FsSource {
    root: PathBuf,
}

impl FsSource {
    /// A source rooted at `root`.
    ///
    /// # Errors
    /// The root is missing, not a directory, or a symbolic link (links are never followed,
    /// not even at the root).
    pub fn new(root: impl Into<PathBuf>) -> Result<Self, String> {
        let root = root.into();
        let meta = std::fs::symlink_metadata(&root).map_err(|e| e.kind().to_string())?;
        if meta.file_type().is_symlink() {
            return Err("the folder is a symbolic link (links are not followed)".to_owned());
        }
        if !meta.is_dir() {
            return Err("not a folder".to_owned());
        }
        Ok(Self { root })
    }

    fn path(&self, segs: &[String]) -> PathBuf {
        let mut p = self.root.clone();
        for s in segs {
            p.push(s);
        }
        p
    }
}

fn kind_of(meta: &std::fs::Metadata) -> EntryKind {
    let ft = meta.file_type();
    if ft.is_symlink() {
        EntryKind::Symlink
    } else if ft.is_dir() {
        EntryKind::Dir
    } else if ft.is_file() {
        EntryKind::File { size: meta.len() }
    } else {
        EntryKind::Other
    }
}

#[cfg(unix)]
fn same_file(a: &std::fs::Metadata, b: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    a.dev() == b.dev() && a.ino() == b.ino()
}

#[cfg(not(unix))]
fn same_file(a: &std::fs::Metadata, b: &std::fs::Metadata) -> bool {
    // No stable file identity on this platform: compare type and length only.
    a.is_file() && b.is_file() && a.len() == b.len()
}

impl Source for FsSource {
    fn list(&self, dir: &[String]) -> Result<Vec<DirEntry>, String> {
        let rd = std::fs::read_dir(self.path(dir)).map_err(|e| e.kind().to_string())?;
        let mut out = Vec::new();
        for e in rd {
            let e = e.map_err(|e| e.kind().to_string())?;
            let name = e
                .file_name()
                .into_string()
                .map_err(|os| os.to_string_lossy().into_owned());
            // `symlink_metadata` never follows a link.
            let kind =
                std::fs::symlink_metadata(e.path()).map_or(EntryKind::Other, |m| kind_of(&m));
            out.push(DirEntry { name, kind });
        }
        Ok(out)
    }

    fn read(&self, file: &[String], max: u64) -> Result<Vec<u8>, ReadError> {
        let path = self.path(file);
        let before =
            std::fs::symlink_metadata(&path).map_err(|e| ReadError::Io(e.kind().to_string()))?;
        if !before.file_type().is_file() {
            return Err(ReadError::Changed);
        }
        if before.len() > max {
            return Err(ReadError::TooLarge);
        }
        let f = std::fs::File::open(&path).map_err(|e| ReadError::Io(e.kind().to_string()))?;
        let after = f
            .metadata()
            .map_err(|e| ReadError::Io(e.kind().to_string()))?;
        // `open` follows links: if the entry was swapped for a link after the listing, the
        // opened file is a different one.
        if !same_file(&before, &after) {
            return Err(ReadError::Changed);
        }
        let mut bytes = Vec::new();
        f.take(max.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|e| ReadError::Io(e.kind().to_string()))?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > max {
            return Err(ReadError::TooLarge);
        }
        Ok(bytes)
    }
}

/// One node of an in-memory tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemNode {
    /// A file with its bytes.
    File(Vec<u8>),
    /// A directory (its children are the nodes whose path extends it).
    Dir,
    /// A symbolic link (never followed; the target is not modelled).
    Symlink,
    /// Something else.
    Other,
    /// A name that is not valid UTF-8 (shown lossily), with the node it stands for.
    BadName(Box<MemNode>),
}

/// An in-memory tree. Directories are implied by the paths of their children. Names are taken
/// as given, so hostile names (`..`, `a/b`, empty, NUL) can be tested.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemSource {
    nodes: BTreeMap<Vec<String>, MemNode>,
}

impl MemSource {
    /// An empty tree.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a node at `path` (segments), creating parent directories.
    pub fn insert(&mut self, path: &[&str], node: MemNode) {
        let segs: Vec<String> = path.iter().map(|s| (*s).to_owned()).collect();
        for i in 1..segs.len() {
            self.nodes
                .entry(segs.get(..i).unwrap_or_default().to_vec())
                .or_insert(MemNode::Dir);
        }
        self.nodes.insert(segs, node);
    }

    /// Adds a file at a `/`-separated path.
    pub fn file(&mut self, path: &str, bytes: impl Into<Vec<u8>>) {
        let segs: Vec<&str> = path.split('/').collect();
        self.insert(&segs, MemNode::File(bytes.into()));
    }
}

fn mem_kind(n: &MemNode) -> EntryKind {
    match n {
        MemNode::File(b) => EntryKind::File {
            size: u64::try_from(b.len()).unwrap_or(u64::MAX),
        },
        MemNode::Dir => EntryKind::Dir,
        MemNode::Symlink => EntryKind::Symlink,
        MemNode::Other => EntryKind::Other,
        MemNode::BadName(inner) => mem_kind(inner),
    }
}

impl Source for MemSource {
    fn list(&self, dir: &[String]) -> Result<Vec<DirEntry>, String> {
        if !dir.is_empty() && !matches!(self.nodes.get(dir), Some(MemNode::Dir)) {
            return Err("not a directory".to_owned());
        }
        Ok(self
            .nodes
            .iter()
            .filter(|(p, _)| p.len() == dir.len() + 1 && p.starts_with(dir))
            .filter_map(|(p, n)| {
                let name = p.last()?.clone();
                Some(DirEntry {
                    name: if matches!(n, MemNode::BadName(_)) {
                        Err(name)
                    } else {
                        Ok(name)
                    },
                    kind: mem_kind(n),
                })
            })
            .collect())
    }

    fn read(&self, file: &[String], max: u64) -> Result<Vec<u8>, ReadError> {
        let node = match self.nodes.get(file) {
            Some(MemNode::BadName(inner)) => inner.as_ref(),
            Some(n) => n,
            None => return Err(ReadError::Io("not found".to_owned())),
        };
        match node {
            MemNode::File(b) if u64::try_from(b.len()).unwrap_or(u64::MAX) > max => {
                Err(ReadError::TooLarge)
            }
            MemNode::File(b) => Ok(b.clone()),
            _ => Err(ReadError::Changed),
        }
    }
}
