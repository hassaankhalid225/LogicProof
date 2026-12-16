//! Opening and walking input folders without following symbolic links, race-free (M8 security
//! review F-06; ADR-0031).
//!
//! The earlier walk checked each entry with `lstat` and then opened it **by path**, which
//! follows a link that someone with write access to the input share swaps in between the two
//! calls (time of check to time of use). Here, on Unix, every step is relative to a directory
//! file descriptor that was itself opened without following links:
//!
//! - folders: `openat(dirfd, name, O_DIRECTORY | O_NOFOLLOW)`; a link swapped in makes the open
//!   fail (`ELOOP` / `ENOTDIR`), it is never followed;
//! - files: `openat(dirfd, name, O_NOFOLLOW | O_NONBLOCK)`, then `fstat` on the opened file must
//!   show a regular file with the device and inode that `fstatat(AT_SYMLINK_NOFOLLOW)` listed;
//! - listings: `getdents` on the descriptor of the folder itself.
//!
//! A path below the [`InputRoot`] is resolved one segment at a time the same way, so a request
//! can never leave the root through a link, wherever on the path it is swapped in. The root
//! itself is opened once (by the server at start-up) and named by the administrator.
//!
//! On other systems (Windows) the walk stays path-based, as before; the server's input root
//! confinement there stays path-based (`services/api/DESIGN_NOTES.md` API-06).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Why a path below the root cannot be opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BeneathError {
    /// A segment is not a plain name (empty, `.`, `..`, or contains `/` or NUL).
    Invalid,
    /// A symbolic link on the way (never followed).
    Symlink,
    /// Nothing at that path (or a file where a folder is needed on the way).
    NotFound,
    /// The final entry is a file where a folder is expected, or the reverse.
    Kind,
    /// The file is larger than the cap.
    TooLarge,
    /// Another I/O error (its kind only, never a path).
    Io(String),
}

impl std::fmt::Display for BeneathError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid => f.write_str("not a plain name"),
            Self::Symlink => f.write_str("symbolic link"),
            Self::NotFound => f.write_str("not found"),
            Self::Kind => f.write_str("wrong kind of entry"),
            Self::TooLarge => f.write_str("too large"),
            Self::Io(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for BeneathError {}

/// Kind of a listed entry (from `lstat`, which never follows a link).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EntryKind {
    File,
    Dir,
    Symlink,
    Other,
}

/// What a listing says about one entry.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Meta {
    pub(crate) kind: EntryKind,
    pub(crate) len: u64,
    /// Device and inode (Unix); a file opened later must be the same file.
    #[cfg(unix)]
    id: (u64, u64),
}

/// One listed entry: its raw name and, if `lstat` worked, its metadata.
pub(crate) struct Listed {
    pub(crate) raw: OsString,
    pub(crate) meta: Option<Meta>,
}

/// An open input folder. On Unix a directory file descriptor (no link was followed to reach
/// it); elsewhere a path.
#[derive(Debug, Clone)]
pub struct InputDir {
    #[cfg(unix)]
    fd: std::sync::Arc<std::os::fd::OwnedFd>,
    #[cfg(not(unix))]
    path: PathBuf,
}

/// The input root: opened once; every path of a request is resolved below it.
#[derive(Debug, Clone)]
pub struct InputRoot {
    path: PathBuf,
    dir: InputDir,
}

fn kind_message(e: &std::io::Error) -> String {
    // As lp_intake::FsSource: the error kind only, never a path.
    e.kind().to_string()
}

fn plain(seg: &str) -> bool {
    !seg.is_empty() && seg != "." && seg != ".." && !seg.contains(['/', '\\', '\0'])
}

impl InputRoot {
    /// Opens the root folder (canonicalised; links in the configured path itself are the
    /// administrator's choice and resolved once, here).
    ///
    /// # Errors
    /// The folder cannot be opened or is not a folder.
    pub fn open(path: &Path) -> std::io::Result<Self> {
        let canon = path.canonicalize()?;
        let dir = InputDir::open_path(&canon)?;
        Ok(Self { path: canon, dir })
    }

    /// The canonical path (for the server log only; never sent to clients).
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Opens the folder `segs` below the root without following any link.
    ///
    /// # Errors
    /// See [`BeneathError`].
    pub fn open_dir(&self, segs: &[&str]) -> Result<InputDir, BeneathError> {
        self.walk(segs, true)
    }

    /// `last_is_target`: the last segment is the folder asked for (a file there is
    /// [`BeneathError::Kind`]), not a folder on the way to a file (then `NotFound`).
    fn walk(&self, segs: &[&str], last_is_target: bool) -> Result<InputDir, BeneathError> {
        let mut cur = self.dir.clone();
        for (i, s) in segs.iter().enumerate() {
            cur = cur.child_dir_checked(s, last_is_target && i + 1 == segs.len())?;
        }
        Ok(cur)
    }

    /// Reads the regular file `segs` below the root (at most `max` bytes) without following
    /// any link; a file swapped between the check and the open is refused.
    ///
    /// # Errors
    /// See [`BeneathError`].
    pub fn read_file(&self, segs: &[&str], max: u64) -> Result<Vec<u8>, BeneathError> {
        let Some((last, dirs)) = segs.split_last() else {
            return Err(BeneathError::Invalid);
        };
        if !plain(last) {
            return Err(BeneathError::Invalid);
        }
        let parent = self.walk(dirs, false)?;
        let meta = parent
            .lstat(OsString::from(*last).as_os_str())
            .map_err(|_| BeneathError::NotFound)?;
        match meta.kind {
            EntryKind::Symlink => return Err(BeneathError::Symlink),
            EntryKind::File => {}
            EntryKind::Dir | EntryKind::Other => return Err(BeneathError::Kind),
        }
        if meta.len > max {
            return Err(BeneathError::TooLarge);
        }
        parent
            .read_child(OsString::from(*last).as_os_str(), &meta, max)
            .map_err(|e| match e {
                ReadError::Changed => BeneathError::Symlink,
                ReadError::TooLarge => BeneathError::TooLarge,
                ReadError::Io(m) => BeneathError::Io(m),
            })
    }
}

/// Why reading a listed file failed.
pub(crate) enum ReadError {
    /// Not the regular file that was listed (swapped, or a link now).
    Changed,
    /// Larger than the cap.
    TooLarge,
    /// I/O error kind.
    Io(String),
}

#[cfg(unix)]
mod imp {
    use std::ffi::OsStr;
    use std::io::Read as _;
    use std::os::unix::ffi::OsStrExt as _;
    use std::path::Path;
    use std::sync::Arc;

    use rustix::fs::{AtFlags, FileType, Mode, OFlags, Stat};
    use rustix::io::Errno;

    use super::{BeneathError, EntryKind, InputDir, Listed, Meta, ReadError, kind_message, plain};

    const DIR_FLAGS: OFlags = OFlags::RDONLY
        .union(OFlags::DIRECTORY)
        .union(OFlags::NOFOLLOW)
        .union(OFlags::CLOEXEC);
    const FILE_FLAGS: OFlags = OFlags::RDONLY
        .union(OFlags::NOFOLLOW)
        .union(OFlags::CLOEXEC)
        .union(OFlags::NONBLOCK)
        .union(OFlags::NOCTTY);

    #[allow(
        clippy::useless_conversion,
        reason = "the field types differ between targets"
    )]
    fn id(st: &Stat) -> (u64, u64) {
        (u64::from(st.st_dev), u64::from(st.st_ino))
    }

    fn meta(st: &Stat) -> Meta {
        let kind = match FileType::from_raw_mode(st.st_mode) {
            FileType::RegularFile => EntryKind::File,
            FileType::Directory => EntryKind::Dir,
            FileType::Symlink => EntryKind::Symlink,
            _ => EntryKind::Other,
        };
        Meta {
            kind,
            len: u64::try_from(st.st_size).unwrap_or(0),
            id: id(st),
        }
    }

    fn io(e: Errno) -> std::io::Error {
        std::io::Error::from(e)
    }

    impl InputDir {
        pub(super) fn open_path(path: &Path) -> std::io::Result<Self> {
            let fd = rustix::fs::open(path, DIR_FLAGS, Mode::empty()).map_err(io)?;
            Ok(Self { fd: Arc::new(fd) })
        }

        /// Opens a folder for a capture by its path (the caller vouches for the path).
        pub(crate) fn open_root(path: &Path) -> std::io::Result<Self> {
            // The root of a capture may be named through a link by the caller (CLI tests,
            // the server passes an already opened InputDir instead).
            let fd = rustix::fs::open(
                path,
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .map_err(io)?;
            Ok(Self { fd: Arc::new(fd) })
        }

        pub(super) fn child_dir_checked(
            &self,
            seg: &str,
            last: bool,
        ) -> Result<Self, BeneathError> {
            if !plain(seg) {
                return Err(BeneathError::Invalid);
            }
            let m = self
                .lstat(OsStr::new(seg))
                .map_err(|_| BeneathError::NotFound)?;
            match m.kind {
                EntryKind::Symlink => return Err(BeneathError::Symlink),
                EntryKind::Dir => {}
                _ if last => return Err(BeneathError::Kind),
                _ => return Err(BeneathError::NotFound),
            }
            match rustix::fs::openat(&*self.fd, seg, DIR_FLAGS, Mode::empty()) {
                Ok(fd) => Ok(Self { fd: Arc::new(fd) }),
                // It was a folder a moment ago: swapped (for a link) in between.
                Err(Errno::LOOP | Errno::NOTDIR) => Err(BeneathError::Symlink),
                Err(_) => Err(BeneathError::NotFound),
            }
        }

        /// `lstat` of an entry of this folder.
        pub(crate) fn lstat(&self, name: &OsStr) -> std::io::Result<Meta> {
            rustix::fs::statat(&*self.fd, name, AtFlags::SYMLINK_NOFOLLOW)
                .map(|st| meta(&st))
                .map_err(io)
        }

        /// The entries of this folder (without `.` and `..`), unsorted.
        pub(crate) fn list(&self) -> Result<Vec<Listed>, String> {
            let msg = |e: Errno| kind_message(&io(e));
            let mut d = rustix::fs::Dir::read_from(&*self.fd).map_err(msg)?;
            let mut out = Vec::new();
            while let Some(e) = d.read() {
                let e = e.map_err(msg)?;
                let raw = e.file_name().to_bytes();
                if raw == b"." || raw == b".." {
                    continue;
                }
                let raw = OsStr::from_bytes(raw).to_owned();
                let meta = self.lstat(&raw).ok();
                out.push(Listed { raw, meta });
            }
            Ok(out)
        }

        /// Opens a listed sub-folder without following a link.
        pub(crate) fn child_dir(&self, name: &OsStr) -> std::io::Result<Self> {
            let fd = rustix::fs::openat(&*self.fd, name, DIR_FLAGS, Mode::empty()).map_err(io)?;
            Ok(Self { fd: Arc::new(fd) })
        }

        /// Reads a listed regular file: no link followed, the same file as listed, at most
        /// `max` bytes.
        pub(crate) fn read_child(
            &self,
            name: &OsStr,
            listed: &Meta,
            max: u64,
        ) -> Result<Vec<u8>, ReadError> {
            let fd = match rustix::fs::openat(&*self.fd, name, FILE_FLAGS, Mode::empty()) {
                Ok(fd) => fd,
                // A link swapped in (O_NOFOLLOW): not the listed file.
                Err(Errno::LOOP) => return Err(ReadError::Changed),
                Err(e) => return Err(ReadError::Io(kind_message(&io(e)))),
            };
            let st = rustix::fs::fstat(&fd).map_err(|e| ReadError::Io(kind_message(&io(e))))?;
            let now = meta(&st);
            if now.kind != EntryKind::File || now.id != listed.id {
                return Err(ReadError::Changed);
            }
            let f = std::fs::File::from(fd);
            let mut bytes = Vec::new();
            f.take(max.saturating_add(1))
                .read_to_end(&mut bytes)
                .map_err(|e| ReadError::Io(kind_message(&e)))?;
            if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > max {
                return Err(ReadError::TooLarge);
            }
            Ok(bytes)
        }
    }
}

#[cfg(not(unix))]
mod imp {
    use std::ffi::OsStr;
    use std::io::Read as _;
    use std::path::Path;

    use super::{BeneathError, EntryKind, InputDir, Listed, Meta, ReadError, kind_message, plain};

    fn meta(m: &std::fs::Metadata) -> Meta {
        let t = m.file_type();
        let kind = if t.is_symlink() {
            EntryKind::Symlink
        } else if t.is_dir() {
            EntryKind::Dir
        } else if t.is_file() {
            EntryKind::File
        } else {
            EntryKind::Other
        };
        Meta { kind, len: m.len() }
    }

    impl InputDir {
        pub(super) fn open_path(path: &Path) -> std::io::Result<Self> {
            if !std::fs::metadata(path)?.is_dir() {
                return Err(std::io::Error::other("not a folder"));
            }
            Ok(Self {
                path: path.to_owned(),
            })
        }

        pub(crate) fn open_root(path: &Path) -> std::io::Result<Self> {
            Self::open_path(path)
        }

        pub(super) fn child_dir_checked(
            &self,
            seg: &str,
            last: bool,
        ) -> Result<Self, BeneathError> {
            if !plain(seg) {
                return Err(BeneathError::Invalid);
            }
            let m = self
                .lstat(OsStr::new(seg))
                .map_err(|_| BeneathError::NotFound)?;
            match m.kind {
                EntryKind::Symlink => Err(BeneathError::Symlink),
                EntryKind::Dir => Ok(Self {
                    path: self.path.join(seg),
                }),
                _ if last => Err(BeneathError::Kind),
                _ => Err(BeneathError::NotFound),
            }
        }

        pub(crate) fn lstat(&self, name: &OsStr) -> std::io::Result<Meta> {
            std::fs::symlink_metadata(self.path.join(name)).map(|m| meta(&m))
        }

        pub(crate) fn list(&self) -> Result<Vec<Listed>, String> {
            let rd = std::fs::read_dir(&self.path).map_err(|e| kind_message(&e))?;
            let mut out = Vec::new();
            for e in rd {
                let e = e.map_err(|e| kind_message(&e))?;
                let raw = e.file_name();
                let meta = self.lstat(&raw).ok();
                out.push(Listed { raw, meta });
            }
            Ok(out)
        }

        #[allow(
            clippy::unnecessary_wraps,
            reason = "the same signature as the Unix implementation, whose open can fail"
        )]
        pub(crate) fn child_dir(&self, name: &OsStr) -> std::io::Result<Self> {
            Ok(Self {
                path: self.path.join(name),
            })
        }

        pub(crate) fn read_child(
            &self,
            name: &OsStr,
            listed: &Meta,
            max: u64,
        ) -> Result<Vec<u8>, ReadError> {
            let p = self.path.join(name);
            let before =
                std::fs::symlink_metadata(&p).map_err(|e| ReadError::Io(kind_message(&e)))?;
            if !before.file_type().is_file() || listed.kind != EntryKind::File {
                return Err(ReadError::Changed);
            }
            let f = std::fs::File::open(&p).map_err(|e| ReadError::Io(kind_message(&e)))?;
            let after = f.metadata().map_err(|e| ReadError::Io(kind_message(&e)))?;
            if !after.is_file() || after.len() != before.len() {
                return Err(ReadError::Changed);
            }
            let mut bytes = Vec::new();
            f.take(max.saturating_add(1))
                .read_to_end(&mut bytes)
                .map_err(|e| ReadError::Io(kind_message(&e)))?;
            if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > max {
                return Err(ReadError::TooLarge);
            }
            Ok(bytes)
        }
    }
}
