//! Where intake reads from: a real folder ([`FsSource`]) or an in-memory tree ([`MemSource`],
//! for tests and fuzzing). Paths are lists of segments below the root; a source never resolves
//! `..` or follows a symbolic link. On Unix [`FsSource`] walks by file descriptor, so a link
//! swapped in while the walk runs is not followed either.

use std::collections::BTreeMap;
#[cfg(not(unix))]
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
///
/// **Unix (M8 security review F-06, §9 residual):** the walk is descriptor-based, like the
/// server's capture (`lp-spool`). The root is opened once, with `O_NOFOLLOW`, when the source
/// is made; every folder below it is reached with `openat(parent, name, O_DIRECTORY |
/// O_NOFOLLOW)` one segment at a time, listed with `getdents` on that descriptor, its entries
/// classified with `fstatat(AT_SYMLINK_NOFOLLOW)`; a file is opened with `openat(parent, name,
/// O_NOFOLLOW | O_NONBLOCK)` and must then be (by `fstat`) the regular file with the device
/// and inode that was checked. A folder or file swapped for a symbolic link (or a FIFO) while
/// the walk runs is never followed: a listing fails with the error of that `openat`, a read
/// with [`ReadError::Changed`]. Nothing outside the root is read, whatever is renamed while the
/// walk runs.
///
/// **Other systems (Windows):** the documented fallback is the path-based walk: each entry is
/// checked with `symlink_metadata` and opened by path, and an opened file must still be a
/// regular file of the listed length. A link swapped in between the check and the open can be
/// followed there (time of check to time of use); the server does not run this code (it walks
/// with `lp-spool`), only the CLI does.
#[derive(Debug, Clone)]
pub struct FsSource {
    #[cfg_attr(unix, allow(dead_code, reason = "kept for Debug output"))]
    root: PathBuf,
    /// The root folder, opened without following a link; or why it could not be opened
    /// (reported by the first listing, as a failed listing of the root was before).
    #[cfg(unix)]
    dir: Result<std::sync::Arc<std::os::fd::OwnedFd>, String>,
}

const LINK_ROOT: &str = "the folder is a symbolic link (links are not followed)";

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
            return Err(LINK_ROOT.to_owned());
        }
        if !meta.is_dir() {
            return Err("not a folder".to_owned());
        }
        #[cfg(unix)]
        {
            let dir = match unix::open_root(&root) {
                Ok(fd) => Ok(std::sync::Arc::new(fd)),
                // Swapped for a link or a file since the check above.
                Err(rustix::io::Errno::LOOP) => return Err(LINK_ROOT.to_owned()),
                Err(rustix::io::Errno::NOTDIR) => return Err("not a folder".to_owned()),
                Err(e) => Err(unix::message(e)),
            };
            Ok(Self { root, dir })
        }
        #[cfg(not(unix))]
        Ok(Self { root })
    }

    #[cfg(not(unix))]
    fn path(&self, segs: &[String]) -> PathBuf {
        let mut p = self.root.clone();
        for s in segs {
            p.push(s);
        }
        p
    }
}

#[cfg(not(unix))]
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

/// A segment the walk can open: a plain name (never `..`, `.`, empty, or with a separator).
#[cfg(unix)]
fn plain(seg: &str) -> bool {
    !seg.is_empty() && seg != "." && seg != ".." && !seg.contains(['/', '\0'])
}

/// The descriptor-based walk (Unix). The `unsafe` system calls stay inside `rustix`.
#[cfg(unix)]
mod unix {
    use std::ffi::OsStr;
    use std::io::Read as _;
    use std::os::fd::{AsFd, OwnedFd};
    use std::os::unix::ffi::OsStrExt as _;
    use std::path::Path;

    use rustix::fs::{AtFlags, FileType, Mode, OFlags, Stat};
    use rustix::io::Errno;

    use super::{DirEntry, EntryKind, FsSource, ReadError, plain};

    const DIR_FLAGS: OFlags = OFlags::RDONLY
        .union(OFlags::DIRECTORY)
        .union(OFlags::NOFOLLOW)
        .union(OFlags::CLOEXEC);
    /// `O_NONBLOCK`: a FIFO swapped in for a file must not block the open (it is then refused
    /// by the `fstat` check).
    const FILE_FLAGS: OFlags = OFlags::RDONLY
        .union(OFlags::NOFOLLOW)
        .union(OFlags::CLOEXEC)
        .union(OFlags::NONBLOCK)
        .union(OFlags::NOCTTY);

    /// The error kind only, never a path (as the path-based walk and `lp-spool` report).
    pub(super) fn message(e: Errno) -> String {
        std::io::Error::from(e).kind().to_string()
    }

    pub(super) fn open_root(root: &Path) -> Result<OwnedFd, Errno> {
        rustix::fs::open(root, DIR_FLAGS, Mode::empty())
    }

    fn kind(st: &Stat) -> EntryKind {
        match FileType::from_raw_mode(st.st_mode) {
            FileType::RegularFile => EntryKind::File {
                size: u64::try_from(st.st_size).unwrap_or(0),
            },
            FileType::Directory => EntryKind::Dir,
            FileType::Symlink => EntryKind::Symlink,
            _ => EntryKind::Other,
        }
    }

    #[allow(
        clippy::useless_conversion,
        reason = "the field types differ between targets"
    )]
    fn id(st: &Stat) -> (u64, u64) {
        (u64::from(st.st_dev), u64::from(st.st_ino))
    }

    impl FsSource {
        /// Opens the folder `segs` below the root, one segment at a time, relative to the
        /// previous descriptor and without following a link.
        fn open_dir(&self, segs: &[String]) -> Result<OwnedFd, Errno> {
            let root = self.dir.as_ref().map_err(|_| Errno::ACCESS)?;
            let mut cur: Option<OwnedFd> = None;
            for s in segs {
                if !plain(s) {
                    return Err(Errno::INVAL);
                }
                let parent = cur.as_ref().map_or_else(|| root.as_fd(), AsFd::as_fd);
                cur = Some(rustix::fs::openat(
                    parent,
                    s.as_str(),
                    DIR_FLAGS,
                    Mode::empty(),
                )?);
            }
            match cur {
                Some(fd) => Ok(fd),
                None => rustix::fs::openat(root.as_fd(), ".", DIR_FLAGS, Mode::empty()),
            }
        }

        pub(super) fn list_fd(&self, dir: &[String]) -> Result<Vec<DirEntry>, String> {
            if dir.is_empty()
                && let Err(m) = &self.dir
            {
                return Err(m.clone());
            }
            let fd = self.open_dir(dir).map_err(message)?;
            let mut d = rustix::fs::Dir::read_from(&fd).map_err(message)?;
            let mut out = Vec::new();
            while let Some(e) = d.read() {
                let e = e.map_err(message)?;
                let raw = e.file_name().to_bytes();
                if raw == b"." || raw == b".." {
                    continue;
                }
                let raw = OsStr::from_bytes(raw);
                let name = raw
                    .to_owned()
                    .into_string()
                    .map_err(|os| os.to_string_lossy().into_owned());
                // `fstatat(AT_SYMLINK_NOFOLLOW)` never follows a link.
                let kind = rustix::fs::statat(&fd, raw, AtFlags::SYMLINK_NOFOLLOW)
                    .map_or(EntryKind::Other, |st| kind(&st));
                out.push(DirEntry { name, kind });
            }
            Ok(out)
        }

        pub(super) fn read_fd(&self, file: &[String], max: u64) -> Result<Vec<u8>, ReadError> {
            let io = |e: Errno| ReadError::Io(message(e));
            let Some((name, dirs)) = file.split_last() else {
                return Err(ReadError::Io(message(Errno::INVAL)));
            };
            if !plain(name) {
                return Err(ReadError::Io(message(Errno::INVAL)));
            }
            let parent = match self.open_dir(dirs) {
                Ok(fd) => fd,
                // A folder on the way was swapped for a link or a file after the listing.
                Err(Errno::LOOP | Errno::NOTDIR) => return Err(ReadError::Changed),
                Err(e) => return Err(io(e)),
            };
            let before = rustix::fs::statat(&parent, name.as_str(), AtFlags::SYMLINK_NOFOLLOW)
                .map_err(io)?;
            match kind(&before) {
                EntryKind::File { size } if size > max => return Err(ReadError::TooLarge),
                EntryKind::File { .. } => {}
                _ => return Err(ReadError::Changed),
            }
            let fd = match rustix::fs::openat(&parent, name.as_str(), FILE_FLAGS, Mode::empty()) {
                Ok(fd) => fd,
                // A link swapped in (`O_NOFOLLOW`): not the checked file.
                Err(Errno::LOOP) => return Err(ReadError::Changed),
                Err(e) => return Err(io(e)),
            };
            let after = rustix::fs::fstat(&fd).map_err(io)?;
            if !matches!(kind(&after), EntryKind::File { .. }) || id(&after) != id(&before) {
                return Err(ReadError::Changed);
            }
            let mut bytes = Vec::new();
            std::fs::File::from(fd)
                .take(max.saturating_add(1))
                .read_to_end(&mut bytes)
                .map_err(|e| ReadError::Io(e.kind().to_string()))?;
            if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > max {
                return Err(ReadError::TooLarge);
            }
            Ok(bytes)
        }
    }
}

#[cfg(unix)]
impl Source for FsSource {
    fn list(&self, dir: &[String]) -> Result<Vec<DirEntry>, String> {
        self.list_fd(dir)
    }

    fn read(&self, file: &[String], max: u64) -> Result<Vec<u8>, ReadError> {
        self.read_fd(file, max)
    }
}

/// The path-based fallback (not Unix; see [`FsSource`]).
#[cfg(not(unix))]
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
        // opened file is a different one. No stable file identity here: type and length.
        if !after.is_file() || after.len() != before.len() {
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
