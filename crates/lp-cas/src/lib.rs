//! Content-addressed store keyed by plain SHA-256 of the stored bytes.
//!
//! Compression at rest never changes the key, so anyone can recompute it with `sha256sum`
//! (ADR-0005, ARCHITECTURE §12.1, ADR-0040). Design notes: `DESIGN_NOTES.md` (CAS-xx).
//!
//! Layout under the store root:
//!
//! ```text
//! objects/ab/cdef…        the object, stored as is (62 hex digits after the two of the folder)
//! objects/ab/cdef….zst    the object, Zstandard-compressed (one frame, nothing after it)
//! tmp/                    writes in flight (a crash leaves at most a file here, never a
//!                         partial object)
//! ```
//!
//! The uncompressed form is the one `lp-server` wrote before this crate existed, so existing
//! data folders are read unchanged.
//!
//! Rules:
//! - **Key = SHA-256 of the uncompressed bytes.** [`Store::get`] recomputes it on every read and
//!   returns an integrity error instead of bytes that do not match.
//! - **Atomic, crash-safe writes (NFR-041):** temporary file in `tmp/` (created exclusively),
//!   `fsync`, rename into place, `fsync` of the folder. An object is visible only when it is
//!   complete and durable.
//! - **Immutable:** there is no delete. Objects leave the store only through the documented
//!   retention procedure (ARCHITECTURE §12.4, FR-066), never through this API.
//! - **No symlinks, nothing outside the store:** keys are parsed as 64 lowercase hex digits, so
//!   no key names a path outside `objects/`; the root, its folders and every object must be
//!   real folders and regular files, and an object whose file was swapped for a link between
//!   check and open is refused (device and inode compared on Unix). [`Store::put_file`]
//!   refuses links and anything that is not a regular file.
//! - [`Store::fsck`] reads every object and reports corrupt, unreadable, linked, stray and
//!   leftover temporary files.
//!
//! The crate reads no clock and no environment.
#![forbid(unsafe_code)]

use std::fs::{self, File};
use std::io::{self, Read, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub use lp_canon::Sha256Digest;

/// Default largest object [`Store::get`] returns (uncompressed): 1 GiB.
pub const DEFAULT_MAX_OBJECT_BYTES: u64 = 1024 * 1024 * 1024;

/// Objects below this size are never compressed by [`Compression::Auto`].
pub const AUTO_MIN_BYTES: usize = 512;

/// Extension of a compressed object file.
pub const ZSTD_EXT: &str = "zst";

/// Largest Zstandard window the decoder accepts (bounds decoder memory on hostile frames).
const MAX_WINDOW_BYTES: u64 = 64 * 1024 * 1024;

/// How [`Store::put`] stores new bytes. The key is the same in every case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Compression {
    /// Store the bytes as they are.
    None,
    /// Store one Zstandard frame.
    Zstd,
    /// Zstandard if the object is at least [`AUTO_MIN_BYTES`] long and the frame saves at
    /// least 10 %; otherwise as they are.
    #[default]
    Auto,
}

/// How an object is stored on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// The file holds the bytes.
    Raw,
    /// The file holds one Zstandard frame of the bytes.
    Zstd,
}

/// Errors. Messages name the path or key and what is wrong.
#[derive(Debug, thiserror::Error)]
pub enum CasError {
    /// An I/O error on a path.
    #[error("{path}: {source}")]
    Io {
        /// The path.
        path: PathBuf,
        /// The error.
        source: io::Error,
    },
    /// The text is not a key (64 lowercase hex digits).
    #[error("{0:?} is not an object key (64 lowercase hex digits)")]
    InvalidKey(String),
    /// No object with this key.
    #[error("object {0} is not in the store")]
    NotFound(Sha256Digest),
    /// A stored object does not match its key or cannot be decoded.
    #[error("object {key}: integrity error: {detail}")]
    Integrity {
        /// The key.
        key: Sha256Digest,
        /// What is wrong.
        detail: String,
    },
    /// A path that must be a real file or folder is a symbolic link (or was swapped for one).
    #[error("{0}: is a symbolic link or was replaced while being opened; refused")]
    Link(PathBuf),
    /// A path is not a regular file or folder as required.
    #[error("{0}: {1}")]
    NotRegular(PathBuf, &'static str),
    /// An object is larger than the configured limit.
    #[error("object {key}: larger than {limit} bytes")]
    TooLarge {
        /// The key (or the key the bytes would have).
        key: Sha256Digest,
        /// The limit.
        limit: u64,
    },
}

fn io_err(path: &Path) -> impl FnOnce(io::Error) -> CasError + '_ {
    move |source| CasError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Parses a key: exactly 64 lowercase hexadecimal digits.
///
/// # Errors
/// [`CasError::InvalidKey`].
pub fn parse_key(text: &str) -> Result<Sha256Digest, CasError> {
    text.parse()
        .map_err(|_| CasError::InvalidKey(text.chars().take(80).collect()))
}

/// The key of `bytes`: their plain SHA-256 (what `sha256sum` prints).
pub fn key_of(bytes: &[u8]) -> Sha256Digest {
    lp_canon::sha256(bytes)
}

/// Writes in flight per process, to name temporary files uniquely.
static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// A random number per process, in every temporary file name (CAS-11): processes on several
/// hosts sharing one store folder (a network share) can have the same process id.
fn process_nonce() -> u64 {
    use std::hash::{BuildHasher as _, Hasher as _};
    static NONCE: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    // `RandomState` is seeded from the operating system's random source once per process
    // (standard library; no clock, no new dependency).
    *NONCE.get_or_init(|| {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u32(std::process::id());
        h.finish()
    })
}

/// A content-addressed store rooted at one folder.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
    objects: PathBuf,
    tmp: PathBuf,
    max_object_bytes: u64,
}

/// Creates a folder only the owner can open (`0700` on Unix), or checks an existing one is a
/// real folder (not a link).
fn ensure_dir(path: &Path) -> Result<(), CasError> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => Err(CasError::Link(path.to_path_buf())),
        Ok(m) if m.is_dir() => Ok(()),
        Ok(_) => Err(CasError::NotRegular(path.to_path_buf(), "not a folder")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            #[cfg_attr(
                not(unix),
                allow(unused_mut, reason = "only Unix sets a mode on the builder")
            )]
            let mut b = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt as _;
                b.mode(0o700);
            }
            match b.create(path) {
                Ok(()) => Ok(()),
                // Created concurrently by another writer: check what is there now.
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    match fs::symlink_metadata(path) {
                        Ok(m) if m.is_dir() && !m.file_type().is_symlink() => Ok(()),
                        _ => Err(CasError::Link(path.to_path_buf())),
                    }
                }
                Err(e) => Err(io_err(path)(e)),
            }
        }
        Err(e) => Err(io_err(path)(e)),
    }
}

/// Opens a regular file without following a link: `lstat`, open, then (on Unix) the device and
/// inode of the open file must equal those of the `lstat`. `None` when the path does not exist.
///
/// Another process may atomically replace an object with an identical copy between the
/// `lstat` and the open (two writers of the same new object, ADR-0051); the inodes then
/// differ although no link is involved. The check is therefore repeated a few times; only a
/// path whose opened file never matches its `lstat` is reported as a link.
fn open_regular(path: &Path) -> Result<Option<(File, u64)>, CasError> {
    const ATTEMPTS: usize = 4;
    for _ in 1..ATTEMPTS {
        match open_regular_once(path) {
            Err(CasError::Link(_)) => {}
            other => return other,
        }
    }
    open_regular_once(path)
}

fn open_regular_once(path: &Path) -> Result<Option<(File, u64)>, CasError> {
    let before = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io_err(path)(e)),
    };
    if before.file_type().is_symlink() {
        return Err(CasError::Link(path.to_path_buf()));
    }
    if !before.is_file() {
        return Err(CasError::NotRegular(
            path.to_path_buf(),
            "not a regular file",
        ));
    }
    let f = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io_err(path)(e)),
    };
    let after = f.metadata().map_err(io_err(path))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        if after.dev() != before.dev() || after.ino() != before.ino() {
            return Err(CasError::Link(path.to_path_buf()));
        }
    }
    if !after.is_file() {
        return Err(CasError::NotRegular(
            path.to_path_buf(),
            "not a regular file",
        ));
    }
    Ok(Some((f, after.len())))
}

/// Reads at most `limit` bytes; `Err(TooLarge)`-style `None` when the file is longer.
fn read_bounded(f: &mut File, path: &Path, limit: u64) -> Result<Option<Vec<u8>>, CasError> {
    let mut buf = Vec::new();
    f.take(limit.saturating_add(1))
        .read_to_end(&mut buf)
        .map_err(io_err(path))?;
    Ok((buf.len() as u64 <= limit).then_some(buf))
}

/// Syncs a folder so that a rename inside it is durable (no-op where folders cannot be opened).
fn sync_dir(path: &Path) {
    if let Ok(d) = File::open(path) {
        let _ = d.sync_all();
    }
}

/// Compresses `bytes` into one Zstandard frame. `None` if the encoder fails (it is never
/// trusted to be panic-free on every input; the object is then stored as it is).
fn zstd_compress(bytes: &[u8]) -> Option<Vec<u8>> {
    std::panic::catch_unwind(|| {
        ruzstd::encoding::compress_to_vec(bytes, ruzstd::encoding::CompressionLevel::Fastest)
    })
    .ok()
}

/// Decodes exactly one Zstandard frame with nothing after it, up to `limit` bytes.
fn zstd_decompress(frame: &[u8], limit: u64) -> Result<Vec<u8>, String> {
    let mut src: &[u8] = frame;
    let mut out = Vec::new();
    {
        let dec = ruzstd::decoding::StreamingDecoder::new_with_max_window_size(
            &mut src,
            MAX_WINDOW_BYTES,
        )
        .map_err(|e| format!("not a Zstandard frame: {e}"))?;
        dec.take(limit.saturating_add(1))
            .read_to_end(&mut out)
            .map_err(|e| format!("Zstandard frame cannot be decoded: {e}"))?;
    }
    if out.len() as u64 > limit {
        return Err(format!("decodes to more than {limit} bytes"));
    }
    if !src.is_empty() {
        return Err(format!("{} bytes after the Zstandard frame", src.len()));
    }
    Ok(out)
}

impl Store {
    /// Opens (and creates if missing) a store at `root`. The root, `objects/` and `tmp/` must be
    /// real folders, not links.
    ///
    /// # Errors
    /// A folder cannot be created, or is a link or not a folder.
    pub fn open(root: &Path) -> Result<Self, CasError> {
        ensure_dir(root)?;
        let objects = root.join("objects");
        let tmp = root.join("tmp");
        ensure_dir(&objects)?;
        ensure_dir(&tmp)?;
        Ok(Self {
            root: root.to_path_buf(),
            objects,
            tmp,
            max_object_bytes: DEFAULT_MAX_OBJECT_BYTES,
        })
    }

    /// Sets the largest object [`Store::get`] and [`Store::put`] accept.
    #[must_use]
    pub const fn with_max_object_bytes(mut self, limit: u64) -> Self {
        self.max_object_bytes = limit;
        self
    }

    /// The store root.
    pub fn root(&self) -> &Path {
        &self.root
    }

    fn fanout(&self, key: &Sha256Digest) -> (PathBuf, String) {
        let hex = key.to_hex();
        let (head, tail) = hex.split_at(2);
        (self.objects.join(head), tail.to_owned())
    }

    /// The path of an object in one encoding (whether or not it exists).
    pub fn object_path(&self, key: &Sha256Digest, encoding: Encoding) -> PathBuf {
        let (dir, tail) = self.fanout(key);
        match encoding {
            Encoding::Raw => dir.join(tail),
            Encoding::Zstd => dir.join(format!("{tail}.{ZSTD_EXT}")),
        }
    }

    /// Reads and checks one stored form. `Ok(None)`: that form does not exist.
    fn read_form(
        &self,
        key: &Sha256Digest,
        encoding: Encoding,
    ) -> Result<Option<Vec<u8>>, CasError> {
        let path = self.object_path(key, encoding);
        let Some((mut f, _len)) = open_regular(&path)? else {
            return Ok(None);
        };
        let limit = self.max_object_bytes;
        let bytes = match encoding {
            Encoding::Raw => read_bounded(&mut f, &path, limit)?
                .ok_or(CasError::TooLarge { key: *key, limit })?,
            Encoding::Zstd => {
                // A frame is never larger than its content by more than a small header; a
                // stored frame above the limit plus slack is refused unread.
                let frame = read_bounded(&mut f, &path, limit.saturating_add(64 * 1024))?
                    .ok_or(CasError::TooLarge { key: *key, limit })?;
                zstd_decompress(&frame, limit).map_err(|detail| CasError::Integrity {
                    key: *key,
                    detail: format!("{}: {detail}", path.display()),
                })?
            }
        };
        let actual = key_of(&bytes);
        if actual != *key {
            return Err(CasError::Integrity {
                key: *key,
                detail: format!(
                    "{}: content hashes to {actual}, not to its key",
                    path.display()
                ),
            });
        }
        Ok(Some(bytes))
    }

    /// Reads an object and checks that its content hashes to `key`.
    ///
    /// # Errors
    /// [`CasError::NotFound`], [`CasError::Integrity`] (never bytes that do not match the key),
    /// [`CasError::Link`], [`CasError::TooLarge`], I/O errors.
    pub fn get(&self, key: &Sha256Digest) -> Result<Vec<u8>, CasError> {
        if let Some(b) = self.read_form(key, Encoding::Raw)? {
            return Ok(b);
        }
        self.read_form(key, Encoding::Zstd)?
            .ok_or(CasError::NotFound(*key))
    }

    /// [`Store::get`] with the key as text.
    ///
    /// # Errors
    /// [`CasError::InvalidKey`] and the errors of [`Store::get`].
    pub fn get_hex(&self, key: &str) -> Result<Vec<u8>, CasError> {
        self.get(&parse_key(key)?)
    }

    /// How an object is stored, without reading it (`None`: not in the store). A raw form is
    /// reported first when both exist.
    ///
    /// # Errors
    /// A stored form is a link or not a regular file; I/O errors.
    pub fn encoding(&self, key: &Sha256Digest) -> Result<Option<Encoding>, CasError> {
        for e in [Encoding::Raw, Encoding::Zstd] {
            let p = self.object_path(key, e);
            match fs::symlink_metadata(&p) {
                Ok(m) if m.file_type().is_symlink() => return Err(CasError::Link(p)),
                Ok(m) if m.is_file() => return Ok(Some(e)),
                Ok(_) => return Err(CasError::NotRegular(p, "not a regular file")),
                Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                Err(err) => return Err(io_err(&p)(err)),
            }
        }
        Ok(None)
    }

    /// `true` if an object with this key is stored and reads back intact.
    pub fn contains(&self, key: &Sha256Digest) -> bool {
        self.get(key).is_ok()
    }

    /// Stores `bytes` and returns their key. Storing bytes that are already stored intact is a
    /// no-op (the first encoding is kept); a stored copy that fails its check is replaced by a
    /// good one.
    ///
    /// # Errors
    /// The object is larger than the limit, a folder is a link, I/O errors.
    pub fn put(&self, bytes: &[u8], compression: Compression) -> Result<Sha256Digest, CasError> {
        let key = key_of(bytes);
        if bytes.len() as u64 > self.max_object_bytes {
            return Err(CasError::TooLarge {
                key,
                limit: self.max_object_bytes,
            });
        }
        match self.get(&key) {
            Ok(_) => return Ok(key),
            Err(CasError::NotFound(_) | CasError::Integrity { .. }) => {}
            Err(e) => return Err(e),
        }
        let frame = match compression {
            Compression::Zstd => zstd_compress(bytes),
            Compression::Auto if bytes.len() >= AUTO_MIN_BYTES => {
                zstd_compress(bytes).filter(|f| f.len() * 10 <= bytes.len() * 9)
            }
            Compression::None | Compression::Auto => None,
        };
        // A frame is only stored if it decodes back to exactly these bytes.
        let frame = frame
            .filter(|f| zstd_decompress(f, self.max_object_bytes).is_ok_and(|back| back == bytes));
        let (dir, _) = self.fanout(&key);
        ensure_dir(&dir)?;
        let (encoding, data) = match &frame {
            Some(f) => (Encoding::Zstd, f.as_slice()),
            None => (Encoding::Raw, bytes),
        };
        self.write_durable(&self.object_path(&key, encoding), &key, data)?;
        // A damaged copy in the other encoding would shadow or duplicate the good one. It is
        // removed only if it is proven damaged now (its content does not match the key):
        // another process writing the same object in the other encoding at the same time
        // leaves an intact copy, and removing it could remove the last copy (CAS-11; both
        // intact is a harmless `duplicate`). Any other read failure (a transient race, an I/O
        // error, a link) removes nothing: two writers that each removed the other's copy on
        // such an error could leave no copy at all.
        let other = match encoding {
            Encoding::Raw => Encoding::Zstd,
            Encoding::Zstd => Encoding::Raw,
        };
        let other_path = self.object_path(&key, other);
        if fs::symlink_metadata(&other_path).is_ok()
            && matches!(self.read_form(&key, other), Err(CasError::Integrity { .. }))
        {
            match fs::remove_file(&other_path) {
                Ok(()) => sync_dir(&dir),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(io_err(&other_path)(e)),
            }
        }
        Ok(key)
    }

    /// Stores the content of a regular file (read whole, then [`Store::put`]).
    ///
    /// # Errors
    /// The path is a link or not a regular file, the file is larger than the limit, I/O
    /// errors.
    pub fn put_file(
        &self,
        path: &Path,
        compression: Compression,
    ) -> Result<Sha256Digest, CasError> {
        let Some((mut f, _)) = open_regular(path)? else {
            return Err(io_err(path)(io::Error::from(io::ErrorKind::NotFound)));
        };
        let bytes = read_bounded(&mut f, path, self.max_object_bytes)?.ok_or_else(|| {
            CasError::NotRegular(path.to_path_buf(), "larger than the store's object limit")
        })?;
        self.put(&bytes, compression)
    }

    /// Writes `data` to `target` atomically: exclusive temporary file in `tmp/`, `fsync`,
    /// rename, `fsync` of the target folder.
    fn write_durable(
        &self,
        target: &Path,
        key: &Sha256Digest,
        data: &[u8],
    ) -> Result<(), CasError> {
        let n = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp = self.tmp.join(format!(
            "{}.{}-{:016x}-{n}.tmp",
            key.to_hex(),
            std::process::id(),
            process_nonce()
        ));
        let result = (|| {
            let mut o = fs::OpenOptions::new();
            o.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt as _;
                o.mode(0o600);
            }
            let mut f = o.open(&tmp).map_err(io_err(&tmp))?;
            f.write_all(data).map_err(io_err(&tmp))?;
            f.sync_all().map_err(io_err(&tmp))?;
            drop(f);
            fs::rename(&tmp, target).map_err(io_err(target))?;
            if let Some(d) = target.parent() {
                sync_dir(d);
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result
    }

    /// Every key in the store, sorted (from the file names; not read or checked).
    ///
    /// # Errors
    /// A folder cannot be read.
    pub fn list(&self) -> Result<Vec<Sha256Digest>, CasError> {
        let mut keys = std::collections::BTreeSet::new();
        for (_, entry) in self.walk()? {
            if let Entry::Object { key, .. } = entry {
                keys.insert(key);
            }
        }
        Ok(keys.into_iter().collect())
    }

    /// Classifies every entry below `objects/` and `tmp/`, sorted by path.
    fn walk(&self) -> Result<Vec<(PathBuf, Entry)>, CasError> {
        let mut out = Vec::new();
        for (path, name, kind) in read_dir_sorted(&self.objects)? {
            match kind {
                Kind::Dir if is_fanout(&name) => {
                    for (p, n, k) in read_dir_sorted(&path)? {
                        let entry = match k {
                            Kind::Link => Entry::Problem(ProblemKind::Link),
                            Kind::File => object_name(&name, &n)
                                .map_or(Entry::Problem(ProblemKind::Stray), |(key, encoding)| {
                                    Entry::Object { key, encoding }
                                }),
                            Kind::Dir | Kind::Other => Entry::Problem(ProblemKind::Stray),
                        };
                        out.push((p, entry));
                    }
                }
                Kind::Link => out.push((path, Entry::Problem(ProblemKind::Link))),
                _ => out.push((path, Entry::Problem(ProblemKind::Stray))),
            }
        }
        for (path, _, kind) in read_dir_sorted(&self.tmp)? {
            let k = if kind == Kind::Link {
                ProblemKind::Link
            } else {
                ProblemKind::Leftover
            };
            out.push((path, Entry::Problem(k)));
        }
        Ok(out)
    }

    /// Integrity check: reads every object and checks it against its key; reports every
    /// entry that is not a well-formed object (links, stray files, leftover temporary files of
    /// an interrupted write, an object stored in both encodings).
    ///
    /// # Errors
    /// A folder of the store cannot be read.
    pub fn fsck(&self) -> Result<FsckReport, CasError> {
        let mut report = FsckReport::default();
        let mut seen = std::collections::BTreeMap::new();
        for (path, entry) in self.walk()? {
            match entry {
                Entry::Problem(kind) => report.problems.push(FsckProblem {
                    path,
                    kind,
                    detail: kind.describe().to_owned(),
                }),
                Entry::Object { key, encoding } => {
                    if let Some(first) = seen.insert(key, encoding) {
                        report.problems.push(FsckProblem {
                            path: path.clone(),
                            kind: ProblemKind::Duplicate,
                            detail: format!(
                                "object {key} is stored both as {first:?} and as {encoding:?}"
                            ),
                        });
                    }
                    match self.read_form(&key, encoding) {
                        Ok(Some(b)) => {
                            report.objects += 1;
                            report.bytes += b.len() as u64;
                        }
                        Ok(None) => {}
                        Err(e) => report.problems.push(FsckProblem {
                            path,
                            kind: match e {
                                CasError::Integrity { .. } => ProblemKind::Corrupt,
                                CasError::Link(_) => ProblemKind::Link,
                                CasError::TooLarge { .. } => ProblemKind::TooLarge,
                                _ => ProblemKind::Unreadable,
                            },
                            detail: e.to_string(),
                        }),
                    }
                }
            }
        }
        Ok(report)
    }

    /// Removes leftover temporary files of interrupted writes (call only while no other
    /// process writes to the store, e.g. at start-up). Returns how many were removed. Links in
    /// `tmp/` are removed without following them.
    ///
    /// # Errors
    /// A file cannot be removed.
    pub fn remove_leftovers(&self) -> Result<usize, CasError> {
        let mut n = 0;
        for (path, _, kind) in read_dir_sorted(&self.tmp)? {
            if kind != Kind::Dir {
                fs::remove_file(&path).map_err(io_err(&path))?;
                n += 1;
            }
        }
        Ok(n)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    File,
    Dir,
    Link,
    Other,
}

enum Entry {
    Object {
        key: Sha256Digest,
        encoding: Encoding,
    },
    Problem(ProblemKind),
}

fn read_dir_sorted(dir: &Path) -> Result<Vec<(PathBuf, String, Kind)>, CasError> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).map_err(io_err(dir))? {
        let e = e.map_err(io_err(dir))?;
        let path = e.path();
        let t = e.file_type().map_err(io_err(&path))?;
        let kind = if t.is_symlink() {
            Kind::Link
        } else if t.is_dir() {
            Kind::Dir
        } else if t.is_file() {
            Kind::File
        } else {
            Kind::Other
        };
        out.push((path, e.file_name().to_string_lossy().into_owned(), kind));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

fn is_lower_hex(s: &str) -> bool {
    s.bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn is_fanout(name: &str) -> bool {
    name.len() == 2 && is_lower_hex(name)
}

/// Key and encoding of a well-formed object file name in fan-out folder `head`.
fn object_name(head: &str, name: &str) -> Option<(Sha256Digest, Encoding)> {
    let (tail, encoding) = match name.strip_suffix(&format!(".{ZSTD_EXT}")) {
        Some(t) => (t, Encoding::Zstd),
        None => (name, Encoding::Raw),
    };
    if tail.len() != 62 || !is_lower_hex(tail) {
        return None;
    }
    format!("{head}{tail}").parse().ok().map(|k| (k, encoding))
}

/// What [`Store::fsck`] found wrong with one entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProblemKind {
    /// The content does not hash to the key, or a compressed form cannot be decoded.
    Corrupt,
    /// The file cannot be read.
    Unreadable,
    /// A symbolic link (never followed).
    Link,
    /// A file or folder that is not part of the layout.
    Stray,
    /// A temporary file left by an interrupted write (harmless: never visible as an object).
    Leftover,
    /// The same object stored in both encodings.
    Duplicate,
    /// The object is larger than the configured limit.
    TooLarge,
}

impl ProblemKind {
    /// Stable spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Corrupt => "corrupt",
            Self::Unreadable => "unreadable",
            Self::Link => "link",
            Self::Stray => "stray",
            Self::Leftover => "leftover",
            Self::Duplicate => "duplicate",
            Self::TooLarge => "too-large",
        }
    }

    const fn describe(self) -> &'static str {
        match self {
            Self::Corrupt => "content does not match its key",
            Self::Unreadable => "cannot be read",
            Self::Link => "symbolic link inside the store (never followed)",
            Self::Stray => "not part of the store layout",
            Self::Leftover => "temporary file of an interrupted write (never visible as an object)",
            Self::Duplicate => "object stored in both encodings",
            Self::TooLarge => "larger than the configured object limit",
        }
    }

    /// `true` for problems that mean lost or untrustworthy data, or a layout someone tampered
    /// with (everything except leftovers and duplicates).
    pub const fn is_serious(self) -> bool {
        !matches!(self, Self::Leftover | Self::Duplicate)
    }
}

/// One problem found by [`Store::fsck`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FsckProblem {
    /// The path.
    pub path: PathBuf,
    /// What is wrong.
    pub kind: ProblemKind,
    /// Details.
    pub detail: String,
}

/// Result of [`Store::fsck`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FsckReport {
    /// Objects read and found intact.
    pub objects: u64,
    /// Their uncompressed size in total.
    pub bytes: u64,
    /// Problems, in path order.
    pub problems: Vec<FsckProblem>,
}

impl FsckReport {
    /// `true` if no serious problem was found ([`ProblemKind::is_serious`]).
    pub fn is_clean(&self) -> bool {
        self.problems.iter().all(|p| !p.kind.is_serious())
    }
}

#[cfg(test)]
mod tests;
