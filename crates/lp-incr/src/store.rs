//! The persistent, content-addressed store (`DESIGN_NOTES.md` IN-04..IN-08).
//!
//! Layout below the cache root:
//!
//! ```text
//! <root>/CACHEDIR.TAG                  marks the folder as a cache (backup tools skip it)
//! <root>/lp-incr-1/objects/<64 hex>    one entry per key id (entry.rs format)
//! <root>/lp-incr-1/objects/.tmp-...    an entry being written (same folder: rename only)
//! ```
//!
//! - **Atomic writes:** an entry is written to a unique temporary file in the objects folder,
//!   flushed, then renamed onto its final name. Readers see the old entry, the new entry or
//!   none, never a partial one.
//! - **Concurrency without locks:** the name is the key id and the content is a pure function
//!   of the key, so two processes writing the same entry write the same bytes and either
//!   rename wins. A reader that loses a race with eviction or `clear` sees a miss.
//! - **Never trusted blindly:** every read runs the full integrity check of
//!   [`crate::entry::decode`]; a refused entry is a miss (and removed when possible).
//! - **Only our files:** `clear`, `evict` and `verify` touch only names of the two patterns
//!   above inside `lp-incr-1/objects`, so a cache root pointed at the wrong folder cannot
//!   lose anything else.
//! - **No folder creation after open:** [`Store::open`] creates nothing, so a sandboxed
//!   process (no `mkdir`) can use a store prepared by [`Store::create`].

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use crate::entry::{self, Corrupt, Record};
use crate::key::Key;

/// Folder below the cache root that holds this store version.
pub const LAYOUT_DIR: &str = "lp-incr-1";
/// Folder of the entries.
pub const OBJECTS_DIR: &str = "objects";
/// Prefix of temporary files.
const TMP_PREFIX: &str = ".tmp-";
/// Temporary files older than this are left over from a crashed writer.
const STALE_TMP_SECS: u64 = 3600;
/// Default largest entry read or written (bytes).
pub const DEFAULT_MAX_ENTRY: u64 = 1 << 30;

/// The cache-directory tag (<https://bford.info/cachedir/>, accessed 2026-12-16).
pub const CACHEDIR_TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n\
# This file is a cache directory tag created by LogicProof (lp-incr).\n\
# For information about cache directory tags, see: https://bford.info/cachedir/\n";

/// The result of a lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lookup {
    /// A stored record that passed the integrity check.
    Hit(Record),
    /// No entry.
    Miss,
    /// An entry was there but refused (and removed if possible); treat as a miss.
    Corrupt(String),
}

/// Counters of one store handle (this process).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counters {
    /// Lookups answered from the store.
    pub hits: u64,
    /// Lookups without an entry.
    pub misses: u64,
    /// Entries refused by the integrity check.
    pub corrupt: u64,
    /// Entries written.
    pub writes: u64,
    /// Writes that failed or were skipped (too large).
    pub write_errors: u64,
}

#[derive(Debug, Default)]
struct Atomics {
    hits: AtomicU64,
    misses: AtomicU64,
    corrupt: AtomicU64,
    writes: AtomicU64,
    write_errors: AtomicU64,
    seq: AtomicU64,
}

/// Options of a store handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// Set the entry's modification time on a hit, so that eviction is least-recently-used.
    /// Off where the process may not change file times (the analyzer sandbox): eviction is
    /// then by age of the write.
    pub touch_on_hit: bool,
    /// Largest entry read or written, in bytes.
    pub max_entry: u64,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            touch_on_hit: true,
            max_entry: DEFAULT_MAX_ENTRY,
        }
    }
}

/// A cache store.
#[derive(Debug)]
pub struct Store {
    root: PathBuf,
    objects: PathBuf,
    options: Options,
    n: Atomics,
}

/// One file of the objects folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileInfo {
    /// File name.
    pub name: String,
    /// Size in bytes.
    pub size: u64,
    /// Modification time.
    pub modified: SystemTime,
    /// A temporary file (not an entry).
    pub tmp: bool,
}

/// What `stats` reports.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stats {
    /// Entries.
    pub entries: u64,
    /// Bytes in entries.
    pub bytes: u64,
    /// Temporary files (writes in progress or left over).
    pub tmp_files: u64,
    /// Bytes in temporary files.
    pub tmp_bytes: u64,
}

/// What `verify` found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Verified {
    /// Entries that passed, per query name: (count, bytes).
    pub ok: std::collections::BTreeMap<String, (u64, u64)>,
    /// Refused entries: (file name, reason).
    pub corrupt: Vec<(String, String)>,
    /// Refused entries removed (with `fix`).
    pub removed: u64,
}

/// What `evict` removed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Evicted {
    /// Entries removed.
    pub entries: u64,
    /// Stale temporary files removed.
    pub tmp_files: u64,
    /// Bytes freed.
    pub bytes: u64,
    /// Bytes left in entries.
    pub remaining: u64,
}

fn is_entry_name(n: &str) -> bool {
    n.len() == 64
        && n.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[cfg(unix)]
fn private_dir(p: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt as _;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(p)
}

#[cfg(not(unix))]
fn private_dir(p: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(p)
}

fn new_private_file(p: &Path) -> std::io::Result<std::fs::File> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        o.mode(0o600);
    }
    o.open(p)
}

impl Store {
    /// Creates the store's folders below `root` if needed (and `CACHEDIR.TAG`), then opens it.
    ///
    /// # Errors
    /// A folder cannot be created.
    pub fn create(root: &Path, options: Options) -> std::io::Result<Self> {
        let objects = root.join(LAYOUT_DIR).join(OBJECTS_DIR);
        private_dir(&objects)?;
        match new_private_file(&root.join("CACHEDIR.TAG")) {
            Ok(mut f) => {
                let _ = f.write_all(CACHEDIR_TAG.as_bytes());
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => {} // The tag is a courtesy to backup tools; the store works without it.
        }
        Self::open(root, options)
    }

    /// Opens an existing store; creates nothing.
    ///
    /// # Errors
    /// `lp-incr-1/objects` is not a folder below `root`.
    pub fn open(root: &Path, options: Options) -> std::io::Result<Self> {
        let objects = root.join(LAYOUT_DIR).join(OBJECTS_DIR);
        if !std::fs::symlink_metadata(&objects)?.is_dir() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "not a cache folder",
            ));
        }
        Ok(Self {
            root: root.to_path_buf(),
            objects,
            options,
            n: Atomics::default(),
        })
    }

    /// The cache root.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The folder that holds the entries (what a sandbox must allow).
    pub fn objects_dir(&self) -> &Path {
        &self.objects
    }

    /// The handle's options.
    pub const fn options(&self) -> Options {
        self.options
    }

    /// This handle's counters.
    pub fn counters(&self) -> Counters {
        let g = |a: &AtomicU64| a.load(Ordering::Relaxed);
        Counters {
            hits: g(&self.n.hits),
            misses: g(&self.n.misses),
            corrupt: g(&self.n.corrupt),
            writes: g(&self.n.writes),
            write_errors: g(&self.n.write_errors),
        }
    }

    fn path(&self, key: &Key) -> PathBuf {
        self.objects.join(key.id().to_hex())
    }

    fn read_capped(&self, p: &Path) -> std::io::Result<Vec<u8>> {
        let f = std::fs::File::open(p)?;
        let mut b = Vec::new();
        f.take(self.options.max_entry.saturating_add(1))
            .read_to_end(&mut b)?;
        if u64::try_from(b.len()).unwrap_or(u64::MAX) > self.options.max_entry {
            return Err(std::io::Error::other("entry over the size limit"));
        }
        Ok(b)
    }

    /// Looks `key` up. Never fails: an unreadable or refused entry is a miss.
    pub fn get(&self, key: &Key) -> Lookup {
        let p = self.path(key);
        let bytes = match self.read_capped(&p) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.n.misses.fetch_add(1, Ordering::Relaxed);
                return Lookup::Miss;
            }
            Err(e) => {
                self.n.corrupt.fetch_add(1, Ordering::Relaxed);
                return Lookup::Corrupt(format!("unreadable: {e}"));
            }
        };
        match entry::decode(&bytes, key) {
            Ok(r) => {
                self.n.hits.fetch_add(1, Ordering::Relaxed);
                if self.options.touch_on_hit {
                    touch(&p);
                }
                Lookup::Hit(r)
            }
            Err(Corrupt(why)) => {
                self.n.corrupt.fetch_add(1, Ordering::Relaxed);
                // Best effort: a sandboxed process may not remove files; the next write of
                // this key replaces the entry anyway.
                let _ = std::fs::remove_file(&p);
                Lookup::Corrupt(why)
            }
        }
    }

    /// Stores `record` under `key` (atomic replace). Returns the entry size.
    ///
    /// # Errors
    /// The entry is larger than `max_entry`, or it cannot be written.
    pub fn put(&self, key: &Key, record: &Record) -> std::io::Result<u64> {
        let r = self.put_inner(key, record);
        match &r {
            Ok(_) => self.n.writes.fetch_add(1, Ordering::Relaxed),
            Err(_) => self.n.write_errors.fetch_add(1, Ordering::Relaxed),
        };
        r
    }

    fn put_inner(&self, key: &Key, record: &Record) -> std::io::Result<u64> {
        let bytes = entry::encode(key, record).map_err(|e| std::io::Error::other(e.0))?;
        let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        if size > self.options.max_entry {
            return Err(std::io::Error::other(format!(
                "entry of {size} bytes over the limit of {} bytes; not stored",
                self.options.max_entry
            )));
        }
        let tmp = self.objects.join(format!(
            "{TMP_PREFIX}{}-{}-{}",
            key.id().to_hex(),
            std::process::id(),
            self.n.seq.fetch_add(1, Ordering::Relaxed)
        ));
        let written = (|| {
            let mut f = new_private_file(&tmp)?;
            f.write_all(&bytes)?;
            f.sync_data()?;
            drop(f);
            std::fs::rename(&tmp, self.path(key))
        })();
        if written.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        written.map(|()| size)
    }

    /// Every entry and temporary file, sorted by name.
    ///
    /// # Errors
    /// The objects folder cannot be listed.
    pub fn files(&self) -> std::io::Result<Vec<FileInfo>> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(&self.objects)? {
            let e = e?;
            let Ok(name) = e.file_name().into_string() else {
                continue;
            };
            let tmp = name.starts_with(TMP_PREFIX);
            if !tmp && !is_entry_name(&name) {
                continue;
            }
            let Ok(meta) = e.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            out.push(FileInfo {
                name,
                size: meta.len(),
                modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                tmp,
            });
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    /// Entry and temporary-file counts and sizes (no content is read).
    ///
    /// # Errors
    /// The objects folder cannot be listed.
    pub fn stats(&self) -> std::io::Result<Stats> {
        let mut s = Stats::default();
        for f in self.files()? {
            if f.tmp {
                s.tmp_files += 1;
                s.tmp_bytes += f.size;
            } else {
                s.entries += 1;
                s.bytes += f.size;
            }
        }
        Ok(s)
    }

    /// Reads every entry and runs the integrity check (and checks that each entry is stored
    /// under its own key id). With `fix`, refused entries are removed.
    ///
    /// # Errors
    /// The objects folder cannot be listed.
    pub fn verify(&self, fix: bool) -> std::io::Result<Verified> {
        let mut v = Verified::default();
        for f in self.files()?.into_iter().filter(|f| !f.tmp) {
            let p = self.objects.join(&f.name);
            let checked = self
                .read_capped(&p)
                .map_err(|e| format!("unreadable: {e}"))
                .and_then(|b| entry::check(&b).map_err(|c| c.0))
                .and_then(|h| {
                    if h.id.to_hex() == f.name {
                        Ok(h)
                    } else {
                        Err("stored under another key id".to_owned())
                    }
                });
            match checked {
                Ok(h) => {
                    let e = v.ok.entry(h.query).or_insert((0, 0));
                    e.0 += 1;
                    e.1 += f.size;
                }
                Err(why) => {
                    if fix && std::fs::remove_file(&p).is_ok() {
                        v.removed += 1;
                    }
                    v.corrupt.push((f.name, why));
                }
            }
        }
        Ok(v)
    }

    /// Removes every entry and temporary file. Returns the number of files removed.
    ///
    /// # Errors
    /// The objects folder cannot be listed.
    pub fn clear(&self) -> std::io::Result<u64> {
        let mut n = 0;
        for f in self.files()? {
            if std::fs::remove_file(self.objects.join(&f.name)).is_ok() {
                n += 1;
            }
        }
        Ok(n)
    }

    /// Removes temporary files older than an hour, then the least recently used entries
    /// (oldest modification time first, ties by name) until the entries take at most
    /// `max_bytes`.
    ///
    /// # Errors
    /// The objects folder cannot be listed.
    pub fn evict(&self, max_bytes: u64) -> std::io::Result<Evicted> {
        self.evict_at(max_bytes, now())
    }

    fn evict_at(&self, max_bytes: u64, now: SystemTime) -> std::io::Result<Evicted> {
        let mut ev = Evicted::default();
        let (tmp, mut entries): (Vec<FileInfo>, Vec<FileInfo>) =
            self.files()?.into_iter().partition(|f| f.tmp);
        for f in tmp {
            let old = now
                .duration_since(f.modified)
                .is_ok_and(|d| d.as_secs() >= STALE_TMP_SECS);
            if old && std::fs::remove_file(self.objects.join(&f.name)).is_ok() {
                ev.tmp_files += 1;
                ev.bytes += f.size;
            }
        }
        entries.sort_by(|a, b| a.modified.cmp(&b.modified).then(a.name.cmp(&b.name)));
        let mut total: u64 = entries.iter().map(|f| f.size).sum();
        for f in entries {
            if total <= max_bytes {
                break;
            }
            if std::fs::remove_file(self.objects.join(&f.name)).is_ok() {
                ev.entries += 1;
                ev.bytes += f.size;
            }
            // Gone either way (removed here or by a concurrent process).
            total = total.saturating_sub(f.size);
        }
        ev.remaining = total;
        Ok(ev)
    }
}

/// The current time, for eviction bookkeeping only.
#[allow(
    clippy::disallowed_methods,
    reason = "cache bookkeeping only: the time is a file attribute for eviction and never \
              enters a result, a key or an entry"
)]
fn now() -> SystemTime {
    SystemTime::now()
}

/// Marks an entry as used (least-recently-used eviction). Best effort.
fn touch(p: &Path) {
    if let Ok(f) = std::fs::OpenOptions::new().write(true).open(p) {
        let _ = f.set_modified(now());
    }
}

#[cfg(test)]
#[allow(
    clippy::many_single_char_names,
    clippy::duration_suboptimal_units,
    reason = "short names for scratch folders, stores and keys in tests"
)]
mod tests {
    use super::*;
    use crate::key::KeyBuilder;
    use std::time::Duration;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lp-incr-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn key(x: &str) -> Key {
        KeyBuilder::new("test.q/1")
            .version("tool", "1")
            .input("x", x)
            .build()
            .unwrap()
    }

    fn rec(s: &str) -> Record {
        Record::new().with("out", s.as_bytes().to_vec())
    }

    #[test]
    fn put_get_and_counters() {
        let d = scratch("putget");
        let s = Store::create(&d, Options::default()).unwrap();
        assert!(d.join("CACHEDIR.TAG").is_file());
        assert_eq!(s.get(&key("a")), Lookup::Miss);
        s.put(&key("a"), &rec("A")).unwrap();
        assert_eq!(s.get(&key("a")), Lookup::Hit(rec("A")));
        assert_eq!(s.get(&key("b")), Lookup::Miss);
        // Replacing is atomic and idempotent.
        s.put(&key("a"), &rec("A")).unwrap();
        assert_eq!(s.get(&key("a")), Lookup::Hit(rec("A")));
        let c = s.counters();
        assert_eq!((c.hits, c.misses, c.writes, c.corrupt), (2, 2, 2, 0));
        let st = s.stats().unwrap();
        assert_eq!((st.entries, st.tmp_files), (1, 0));
        // `open` finds the same store and creates nothing.
        let again = Store::open(&d, Options::default()).unwrap();
        assert_eq!(again.get(&key("a")), Lookup::Hit(rec("A")));
        assert!(Store::open(&d.join("nowhere"), Options::default()).is_err());
        assert!(!d.join("nowhere").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn entries_and_folders_are_private() {
        use std::os::unix::fs::PermissionsExt as _;
        let d = scratch("private");
        let s = Store::create(&d, Options::default()).unwrap();
        s.put(&key("a"), &rec("A")).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(s.objects_dir()), 0o700);
        assert_eq!(mode(&s.objects_dir().join(key("a").id().to_hex())), 0o600);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn corrupt_truncated_and_misplaced_entries_are_misses_and_removed() {
        let d = scratch("corrupt");
        let s = Store::create(&d, Options::default()).unwrap();
        s.put(&key("a"), &rec("AAAA")).unwrap();
        let p = s.objects_dir().join(key("a").id().to_hex());
        // Truncated.
        let b = std::fs::read(&p).unwrap();
        std::fs::write(&p, &b[..b.len() - 5]).unwrap();
        assert!(matches!(s.get(&key("a")), Lookup::Corrupt(_)));
        assert!(!p.exists(), "a refused entry is removed");
        assert_eq!(s.get(&key("a")), Lookup::Miss);
        // Bit flip.
        let mut b2 = b.clone();
        let i = b2.len() / 2;
        b2[i] ^= 0x10;
        std::fs::write(&p, &b2).unwrap();
        assert!(matches!(s.get(&key("a")), Lookup::Corrupt(_)));
        // A valid entry of another key copied under this name.
        s.put(&key("b"), &rec("B")).unwrap();
        std::fs::copy(s.objects_dir().join(key("b").id().to_hex()), &p).unwrap();
        assert!(matches!(s.get(&key("a")), Lookup::Corrupt(_)));
        // Empty file.
        std::fs::write(&p, b"").unwrap();
        assert!(matches!(s.get(&key("a")), Lookup::Corrupt(_)));
        assert_eq!(s.counters().corrupt, 4);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn verify_reports_and_fixes() {
        let d = scratch("verify");
        let s = Store::create(&d, Options::default()).unwrap();
        s.put(&key("a"), &rec("A")).unwrap();
        s.put(&key("b"), &rec("B")).unwrap();
        // Entry b stored under a wrong (but valid-looking) name.
        let wrong = s.objects_dir().join("0".repeat(64));
        std::fs::copy(s.objects_dir().join(key("b").id().to_hex()), &wrong).unwrap();
        // A truncated entry.
        let pa = s.objects_dir().join(key("a").id().to_hex());
        let b = std::fs::read(&pa).unwrap();
        std::fs::write(&pa, &b[..10]).unwrap();
        // Foreign files are ignored.
        std::fs::write(s.objects_dir().join("README"), b"x").unwrap();
        let v = s.verify(false).unwrap();
        assert_eq!(
            v.ok.get("test.q/1"),
            Some(&(
                1,
                std::fs::metadata(s.objects_dir().join(key("b").id().to_hex()))
                    .unwrap()
                    .len()
            ))
        );
        assert_eq!(v.corrupt.len(), 2, "{v:?}");
        assert_eq!(v.removed, 0);
        assert!(pa.exists() && wrong.exists());
        let v = s.verify(true).unwrap();
        assert_eq!(v.removed, 2);
        assert!(!pa.exists() && !wrong.exists());
        assert!(s.verify(false).unwrap().corrupt.is_empty());
        assert!(s.objects_dir().join("README").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn clear_removes_only_cache_files() {
        let d = scratch("clear");
        let s = Store::create(&d, Options::default()).unwrap();
        s.put(&key("a"), &rec("A")).unwrap();
        std::fs::write(s.objects_dir().join(".tmp-x-1-0"), b"partial").unwrap();
        std::fs::write(s.objects_dir().join("keep.txt"), b"x").unwrap();
        std::fs::write(d.join("other"), b"x").unwrap();
        assert_eq!(s.clear().unwrap(), 2);
        assert_eq!(s.get(&key("a")), Lookup::Miss);
        assert!(s.objects_dir().join("keep.txt").exists() && d.join("other").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn eviction_removes_least_recently_used_first() {
        let d = scratch("evict");
        let s = Store::create(&d, Options::default()).unwrap();
        let base = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        for (i, x) in ["a", "b", "c"].iter().enumerate() {
            s.put(&key(x), &rec(&x.repeat(100))).unwrap();
            let f = std::fs::OpenOptions::new()
                .write(true)
                .open(s.objects_dir().join(key(x).id().to_hex()))
                .unwrap();
            f.set_modified(base + Duration::from_secs(u64::try_from(i).unwrap() * 10))
                .unwrap();
        }
        let size = s.stats().unwrap().bytes / 3;
        // A hit on "a" makes it the most recently used.
        let f = std::fs::OpenOptions::new()
            .write(true)
            .open(s.objects_dir().join(key("a").id().to_hex()))
            .unwrap();
        f.set_modified(base + Duration::from_secs(100)).unwrap();
        // A stale temporary file and a fresh one.
        let stale = s.objects_dir().join(".tmp-stale-1-0");
        std::fs::write(&stale, b"x").unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(&stale)
            .unwrap()
            .set_modified(base)
            .unwrap();
        let fresh = s.objects_dir().join(".tmp-fresh-1-0");
        std::fs::write(&fresh, b"x").unwrap();
        let now = base + Duration::from_secs(2 * STALE_TMP_SECS);
        std::fs::OpenOptions::new()
            .write(true)
            .open(&fresh)
            .unwrap()
            .set_modified(now)
            .unwrap();
        let ev = s.evict_at(2 * size, now).unwrap();
        assert_eq!((ev.entries, ev.tmp_files, ev.remaining), (1, 1, 2 * size));
        assert_eq!(
            s.get(&key("b")),
            Lookup::Miss,
            "b was the least recently used"
        );
        assert!(matches!(s.get(&key("a")), Lookup::Hit(_)));
        assert!(matches!(s.get(&key("c")), Lookup::Hit(_)));
        assert!(!stale.exists() && fresh.exists());
        let ev = s.evict_at(0, now).unwrap();
        assert_eq!((ev.entries, ev.remaining), (2, 0));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn touch_on_hit_updates_the_time() {
        let d = scratch("touch");
        let s = Store::create(&d, Options::default()).unwrap();
        s.put(&key("a"), &rec("A")).unwrap();
        let p = s.objects_dir().join(key("a").id().to_hex());
        let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        std::fs::OpenOptions::new()
            .write(true)
            .open(&p)
            .unwrap()
            .set_modified(old)
            .unwrap();
        let no_touch = Store::open(
            &d,
            Options {
                touch_on_hit: false,
                ..Options::default()
            },
        )
        .unwrap();
        assert!(matches!(no_touch.get(&key("a")), Lookup::Hit(_)));
        assert_eq!(std::fs::metadata(&p).unwrap().modified().unwrap(), old);
        assert!(matches!(s.get(&key("a")), Lookup::Hit(_)));
        assert!(std::fs::metadata(&p).unwrap().modified().unwrap() > old);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn oversized_entries_are_not_written_or_read() {
        let d = scratch("size");
        let small = Store::create(
            &d,
            Options {
                max_entry: 200,
                ..Options::default()
            },
        )
        .unwrap();
        assert!(small.put(&key("a"), &rec(&"x".repeat(500))).is_err());
        assert_eq!(small.counters().write_errors, 1);
        assert_eq!(small.stats().unwrap(), Stats::default());
        let big = Store::open(&d, Options::default()).unwrap();
        big.put(&key("a"), &rec(&"x".repeat(500))).unwrap();
        assert!(matches!(small.get(&key("a")), Lookup::Corrupt(_)));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn concurrent_writers_and_readers_never_see_a_partial_entry() {
        let d = scratch("concurrent");
        let s = Store::create(&d, Options::default()).unwrap();
        let big = rec(&"z".repeat(200_000));
        std::thread::scope(|sc| {
            for t in 0..4 {
                let (s, big) = (&s, &big);
                sc.spawn(move || {
                    for i in 0..30 {
                        if (i + t) % 2 == 0 {
                            s.put(&key("shared"), big).unwrap();
                        } else {
                            match s.get(&key("shared")) {
                                Lookup::Hit(r) => assert_eq!(&r, big),
                                Lookup::Miss => {}
                                Lookup::Corrupt(why) => panic!("partial entry seen: {why}"),
                            }
                        }
                        if i % 10 == 9 {
                            let _ = s.evict(0);
                        }
                    }
                });
            }
        });
        assert_eq!(s.counters().corrupt, 0);
        assert_eq!(s.stats().unwrap().tmp_files, 0);
        let _ = std::fs::remove_dir_all(&d);
    }
}
