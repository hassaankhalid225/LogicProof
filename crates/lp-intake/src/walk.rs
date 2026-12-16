//! The folder walk: list every entry without following links, check names and limits, read
//! regular files in sorted path order, hash them and detect their format.
//!
//! Order (`ANALYSIS_SPEC.md` D-06): directories are listed depth-first with their entries
//! sorted by name bytes, so the listing (and where the entry-count limit cuts it) does not
//! depend on the order the file system returns. Files are then read in the order of their
//! normalised paths (UTF-8 bytes), so the total-size limit also cuts deterministically.

use std::collections::BTreeMap;

use lp_canon::{Int, Object, Sha256Digest, Value};
use lp_ir::{ArtefactFormat, ArtefactPath, Diagnostic, Form, Severity, ToCanonical as _};

use crate::detect::{Status, detect};
use crate::limits::IntakeLimits;
use crate::source::{DirEntry, EntryKind, ReadError, Source};

/// Version-control directories skipped silently (info); other hidden directories are skipped
/// with a warning.
const VCS_DIRS: [&str; 4] = [".git", ".svn", ".hg", ".bzr"];

/// One listed entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Normalised relative path (IR-07a), or a display form (`escape_debug`) for names that
    /// cannot be one.
    pub path: String,
    /// `true` for a directory entry (skipped directories only).
    pub dir: bool,
    /// Size in bytes as listed (files only).
    pub size: Option<u64>,
    /// Plain SHA-256 of the bytes read (files that were read only).
    pub sha256: Option<Sha256Digest>,
    /// Recognised format.
    pub format: Option<ArtefactFormat>,
    /// Treatment.
    pub status: Status,
    /// Why it is not read (empty when read).
    pub reason: String,
    /// Severity of not reading it (`Info` when read).
    pub severity: Severity,
    bytes: Option<Vec<u8>>,
}

impl Entry {
    /// The bytes of a file with [`Status::Read`].
    pub fn bytes(&self) -> Option<&[u8]> {
        self.bytes.as_deref()
    }

    fn skipped(path: String, dir: bool, reason: impl Into<String>, severity: Severity) -> Self {
        Self {
            path,
            dir,
            size: None,
            sha256: None,
            format: None,
            status: Status::Skipped,
            reason: reason.into(),
            severity,
            bytes: None,
        }
    }

    fn value(&self) -> Value {
        let mut o = Object::new();
        o.insert("path", self.path.as_str());
        if self.dir {
            o.insert("dir", true);
        }
        o.insert("status", self.status.as_str());
        if let Some(f) = self.format {
            o.insert("format", f.as_str());
        }
        if let Some(s) = self.size {
            o.insert("size", num(s));
        }
        if let Some(h) = &self.sha256 {
            o.insert("sha256", h.to_hex());
        }
        if !self.reason.is_empty() {
            o.insert("reason", self.reason.as_str());
            o.insert("severity", self.severity.as_str());
        }
        Value::Object(o)
    }
}

/// The result of a walk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inventory {
    /// Every listed file and every skipped entry, sorted by path bytes.
    pub entries: Vec<Entry>,
    /// Walk diagnostics (limits, unreadable root).
    pub diagnostics: Vec<Diagnostic>,
    /// `snapshot` hash over (path, SHA-256) of every file read, whatever its format (FR-008);
    /// `None` if it could not be computed.
    pub snapshot_id: Option<Sha256Digest>,
    /// The limits applied.
    pub limits: IntakeLimits,
}

/// A count as a canonical number (or a string when out of the canonical integer range).
fn num<T: Copy + ToString>(n: T) -> Value
where
    Int: TryFrom<T>,
{
    Int::try_from(n).map_or_else(|_| Value::from(n.to_string()), Value::Int)
}

fn diag(code: &str, severity: Severity, message: String) -> Diagnostic {
    Diagnostic {
        code: code.to_owned(),
        severity,
        message,
        source: None,
    }
}

impl Inventory {
    /// `true` if any entry or walk diagnostic is blocking.
    pub fn has_blocking(&self) -> bool {
        self.entries
            .iter()
            .any(|e| e.severity == Severity::Blocking)
            || self
                .diagnostics
                .iter()
                .any(|d| d.severity == Severity::Blocking)
    }

    /// Entries that were read and have a lowering format (or are `.s7res` texts).
    pub fn read(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| e.status == Status::Read)
    }

    /// Number of entries per status.
    pub fn counts(&self) -> BTreeMap<&'static str, usize> {
        let mut m = BTreeMap::new();
        for e in &self.entries {
            *m.entry(e.status.as_str()).or_insert(0) += 1;
        }
        m
    }

    /// The inventory as canonical JSON.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert(
            "snapshot_id",
            self.snapshot_id
                .map_or(Value::Null, |h| Value::from(h.to_hex())),
        );
        let mut counts = Object::new();
        for (k, v) in self.counts() {
            counts.insert(k, num(v));
        }
        o.insert("counts", Value::Object(counts));
        o.insert(
            "entries",
            Value::Array(self.entries.iter().map(Entry::value).collect()),
        );
        let l = &self.limits;
        let mut lim = Object::new();
        lim.insert("max_files", num(l.max_files()));
        lim.insert("max_file_bytes", num(l.max_file_bytes()));
        lim.insert("max_total_bytes", num(l.max_total_bytes()));
        lim.insert("max_depth", num(l.max_depth()));
        lim.insert("max_path_bytes", num(l.max_path_bytes()));
        lim.insert("max_dir_entries", num(l.max_dir_entries()));
        o.insert("limits", Value::Object(lim));
        o.insert(
            "diagnostics",
            Value::Array(
                self.diagnostics
                    .iter()
                    .map(|d| d.to_canonical(Form::Presentation))
                    .collect(),
            ),
        );
        o.insert("blocking", self.has_blocking());
        Value::Object(o)
    }

    /// A human-readable listing: one line per entry, then the counts.
    pub fn text(&self) -> String {
        use std::fmt::Write as _;
        let mut s = String::new();
        for e in &self.entries {
            let fmt = e.format.map_or("-", ArtefactFormat::as_str);
            let _ = write!(s, "{:<13} {:<17} {}", e.status.as_str(), fmt, e.path);
            if e.dir {
                s.push('/');
            }
            if !e.reason.is_empty() {
                let _ = write!(s, "  [{}] {}", e.severity.as_str(), e.reason);
            }
            s.push('\n');
        }
        for d in &self.diagnostics {
            let _ = writeln!(s, "{} {}: {}", d.severity.as_str(), d.code, d.message);
        }
        let counts: Vec<String> = self
            .counts()
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        let _ = writeln!(s, "counts {}", counts.join(" "));
        let _ = write!(
            s,
            "snapshot {}",
            self.snapshot_id
                .map_or_else(|| "-".to_owned(), |h| h.to_hex())
        );
        s
    }
}

/// Why a name cannot be a path segment, if it cannot.
fn bad_segment(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        Some("empty name")
    } else if name == "." || name == ".." {
        Some("'.' or '..' name")
    } else if name.contains('/') || name.contains('\\') {
        Some("name contains a path separator")
    } else if name.contains('\0') {
        Some("name contains NUL")
    } else {
        None
    }
}

fn display(dir: &[String], name: &str) -> String {
    let mut parts: Vec<String> = dir.iter().map(|s| s.escape_debug().to_string()).collect();
    parts.push(name.escape_debug().to_string());
    parts.join("/")
}

struct Candidate {
    segs: Vec<String>,
    path: String,
    size: u64,
}

struct Lister<'a> {
    source: &'a dyn Source,
    limits: IntakeLimits,
    entries: Vec<Entry>,
    candidates: Vec<Candidate>,
    diagnostics: Vec<Diagnostic>,
    listed: usize,
}

impl Lister<'_> {
    /// Lists everything below the root. Returns early when the entry-count limit is hit.
    fn run(&mut self) {
        let mut stack: Vec<(Vec<String>, usize)> = vec![(Vec::new(), 0)];
        while let Some((dir, depth)) = stack.pop() {
            let list = match self.source.list(&dir) {
                Ok(l) => l,
                Err(e) => {
                    if dir.is_empty() {
                        self.diagnostics.push(diag(
                            "intake.unreadable-folder",
                            Severity::Blocking,
                            format!("the folder cannot be listed: {e}"),
                        ));
                    } else {
                        self.entries.push(Entry::skipped(
                            dir.join("/"),
                            true,
                            format!("unreadable-directory: {e}"),
                            Severity::Blocking,
                        ));
                    }
                    continue;
                }
            };
            if list.len() > self.limits.max_dir_entries() {
                let path = if dir.is_empty() {
                    ".".to_owned()
                } else {
                    dir.join("/")
                };
                self.entries.push(Entry::skipped(
                    path,
                    true,
                    format!(
                        "too-many-entries: {} entries, limit {}",
                        list.len(),
                        self.limits.max_dir_entries()
                    ),
                    Severity::Blocking,
                ));
                continue;
            }
            let mut list = list;
            list.sort_by(|a, b| sort_key(a).cmp(&sort_key(b)));
            let mut subdirs = Vec::new();
            for e in list {
                self.listed += 1;
                if self.listed > self.limits.max_files() {
                    self.diagnostics.push(diag(
                        "intake.too-many-files",
                        Severity::Blocking,
                        format!(
                            "more than {} entries; the rest of the folder is not listed",
                            self.limits.max_files()
                        ),
                    ));
                    return;
                }
                if let Some(sub) = self.entry(&dir, depth, e) {
                    subdirs.push(sub);
                }
            }
            // Reverse so that the first directory in name order is listed first.
            for sub in subdirs.into_iter().rev() {
                stack.push((sub, depth + 1));
            }
        }
    }

    /// Classifies one entry; returns a sub-directory to descend into.
    fn entry(&mut self, dir: &[String], depth: usize, e: DirEntry) -> Option<Vec<String>> {
        let name = match e.name {
            Ok(n) => n,
            Err(lossy) => {
                self.entries.push(Entry::skipped(
                    display(dir, &lossy),
                    e.kind == EntryKind::Dir,
                    "non-utf8-name: the name is not valid UTF-8",
                    Severity::Blocking,
                ));
                return None;
            }
        };
        let is_dir = e.kind == EntryKind::Dir;
        if let Some(why) = bad_segment(&name) {
            self.entries.push(Entry::skipped(
                display(dir, &name),
                is_dir,
                format!("unsafe-name: {why}"),
                Severity::Blocking,
            ));
            return None;
        }
        let mut segs = dir.to_vec();
        segs.push(name.clone());
        let path = segs.join("/");
        if path.len() > self.limits.max_path_bytes() {
            self.entries.push(Entry::skipped(
                display(dir, &name),
                is_dir,
                format!(
                    "path-too-long: {} bytes, limit {}",
                    path.len(),
                    self.limits.max_path_bytes()
                ),
                Severity::Blocking,
            ));
            return None;
        }
        match e.kind {
            EntryKind::Dir if name.starts_with('.') => {
                let sev = if VCS_DIRS.contains(&name.as_str()) {
                    Severity::Info
                } else {
                    Severity::Warning
                };
                self.entries
                    .push(Entry::skipped(path, true, "hidden-directory", sev));
                None
            }
            EntryKind::Dir if depth + 1 > self.limits.max_depth() => {
                self.entries.push(Entry::skipped(
                    path,
                    true,
                    format!("too-deep: limit {}", self.limits.max_depth()),
                    Severity::Blocking,
                ));
                None
            }
            EntryKind::Dir => Some(segs),
            EntryKind::File { size } => {
                self.candidates.push(Candidate { segs, path, size });
                None
            }
            EntryKind::Symlink => {
                self.entries.push(Entry::skipped(
                    path,
                    false,
                    "symlink-not-followed: symbolic links are never followed",
                    Severity::Blocking,
                ));
                None
            }
            EntryKind::Other => {
                self.entries.push(Entry::skipped(
                    path,
                    false,
                    "special-file: not a regular file",
                    Severity::Blocking,
                ));
                None
            }
        }
    }
}

fn sort_key(e: &DirEntry) -> (bool, &[u8]) {
    match &e.name {
        Ok(n) => (false, n.as_bytes()),
        Err(n) => (true, n.as_bytes()),
    }
}

/// Walks `source` under `limits`.
pub fn walk(source: &dyn Source, limits: IntakeLimits) -> Inventory {
    let mut lister = Lister {
        source,
        limits,
        entries: Vec::new(),
        candidates: Vec::new(),
        diagnostics: Vec::new(),
        listed: 0,
    };
    lister.run();
    let Lister {
        mut entries,
        mut candidates,
        mut diagnostics,
        ..
    } = lister;
    candidates.sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));

    // Path collisions (IR-07a, D-06): every member of a colliding group is rejected.
    let mut keyed: Vec<(Candidate, Option<ArtefactPath>)> = Vec::new();
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for c in candidates {
        match ArtefactPath::new(&c.path) {
            Ok(p) => {
                groups
                    .entry(p.collision_key())
                    .or_default()
                    .push(c.path.clone());
                keyed.push((c, Some(p)));
            }
            Err(e) => {
                entries.push(Entry::skipped(
                    c.path.escape_debug().to_string(),
                    false,
                    format!("invalid-path: {e}"),
                    Severity::Blocking,
                ));
            }
        }
    }

    let mut total: u64 = 0;
    let mut hashed: Vec<(ArtefactPath, Sha256Digest)> = Vec::new();
    for (c, p) in keyed {
        let Some(p) = p else { continue };
        let group = groups
            .get(&p.collision_key())
            .map_or(&[][..], Vec::as_slice);
        if group.len() > 1 {
            let others: Vec<&str> = group
                .iter()
                .filter(|o| **o != c.path)
                .map(String::as_str)
                .collect();
            entries.push(Entry::skipped(
                c.path,
                false,
                format!(
                    "path-collision: equal after Unicode NFC and case folding to {}",
                    others.join(", ")
                ),
                Severity::Blocking,
            ));
            continue;
        }
        let (entry, hash) = read_one(source, &limits, c, &mut total);
        if let Some(h) = hash {
            hashed.push((p, h));
        }
        entries.push(entry);
    }
    entries.sort_by(|a, b| {
        a.path
            .as_bytes()
            .cmp(b.path.as_bytes())
            .then(a.dir.cmp(&b.dir))
    });
    let snapshot_id = match lp_ir::snapshot_id(hashed.iter().map(|(p, h)| (p, h))) {
        Ok(h) => Some(h),
        Err(e) => {
            diagnostics.push(diag(
                "intake.snapshot",
                Severity::Blocking,
                format!("no snapshot id: {e}"),
            ));
            None
        }
    };
    Inventory {
        entries,
        diagnostics,
        snapshot_id,
        limits,
    }
}

fn read_one(
    source: &dyn Source,
    limits: &IntakeLimits,
    c: Candidate,
    total: &mut u64,
) -> (Entry, Option<Sha256Digest>) {
    let size = Some(c.size);
    if c.size > limits.max_file_bytes() {
        let mut e = Entry::skipped(
            c.path,
            false,
            format!("file-too-large: limit {} bytes", limits.max_file_bytes()),
            Severity::Blocking,
        );
        e.size = size;
        return (e, None);
    }
    let remaining = limits.max_total_bytes().saturating_sub(*total);
    if c.size > remaining {
        let mut e = Entry::skipped(
            c.path,
            false,
            format!("total-size-limit: limit {} bytes", limits.max_total_bytes()),
            Severity::Blocking,
        );
        e.size = size;
        return (e, None);
    }
    let bytes = match source.read(&c.segs, limits.max_file_bytes().min(remaining)) {
        Ok(b) => b,
        Err(err) => {
            let reason = match err {
                ReadError::Io(m) => format!("unreadable: {m}"),
                ReadError::TooLarge => "file-too-large: grew while reading".to_owned(),
                ReadError::Changed => {
                    "changed-while-reading: the entry changed after it was listed".to_owned()
                }
            };
            let mut e = Entry::skipped(c.path, false, reason, Severity::Blocking);
            e.size = size;
            return (e, None);
        }
    };
    let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    *total = total.saturating_add(len);
    let sha = lp_canon::sha256(&bytes);
    let name = c.segs.last().map_or("", String::as_str);
    let d = detect(name, &bytes);
    let keep = d.status == Status::Read;
    (
        Entry {
            path: c.path,
            dir: false,
            size: Some(len),
            sha256: Some(sha),
            format: d.format,
            status: d.status,
            reason: d.reason,
            severity: d.severity,
            bytes: keep.then_some(bytes),
        },
        Some(sha),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::{MemNode, MemSource};

    fn tree() -> MemSource {
        let mut m = MemSource::new();
        m.file("b/fb.scl", "FUNCTION_BLOCK \"Fb\" BEGIN END_FUNCTION_BLOCK");
        m.file("a.xml", "<Document/>");
        m.file("README.md", "# x");
        m.file(".git/HEAD", "ref");
        m
    }

    #[test]
    fn sorted_hashed_and_detected() {
        let inv = walk(&tree(), IntakeLimits::DEFAULT);
        let paths: Vec<&str> = inv.entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, [".git", "README.md", "a.xml", "b/fb.scl"]);
        assert!(!inv.has_blocking());
        assert!(inv.snapshot_id.is_some());
        assert_eq!(inv.read().count(), 2);
        assert_eq!(
            inv.entries.first().map(|e| e.severity),
            Some(Severity::Info)
        );
    }

    #[test]
    fn hostile_names_symlinks_and_collisions_are_blocking() {
        for bad in ["..", ".", "", "a/b", "a\\b", "x\0y"] {
            let mut m = tree();
            m.insert(&[bad], MemNode::File(b"x".to_vec()));
            let inv = walk(&m, IntakeLimits::DEFAULT);
            assert!(inv.has_blocking(), "{bad:?}");
            assert!(
                inv.entries
                    .iter()
                    .all(|e| e.status != Status::Read || !e.path.contains(".."))
            );
        }
        let mut m = tree();
        m.insert(&["link"], MemNode::Symlink);
        m.insert(&["dev"], MemNode::Other);
        m.insert(&["bad"], MemNode::BadName(Box::new(MemNode::File(vec![]))));
        let inv = walk(&m, IntakeLimits::DEFAULT);
        let reasons: Vec<&str> = inv.entries.iter().map(|e| e.reason.as_str()).collect();
        assert!(
            reasons
                .iter()
                .any(|r| r.starts_with("symlink-not-followed"))
        );
        assert!(reasons.iter().any(|r| r.starts_with("special-file")));
        assert!(reasons.iter().any(|r| r.starts_with("non-utf8-name")));
        let mut m = tree();
        m.file("A.xml", "<Document/>");
        m.file("b/FB.scl", "x");
        let inv = walk(&m, IntakeLimits::DEFAULT);
        let collided: Vec<&str> = inv
            .entries
            .iter()
            .filter(|e| e.reason.starts_with("path-collision"))
            .map(|e| e.path.as_str())
            .collect();
        assert_eq!(collided, ["A.xml", "a.xml", "b/FB.scl", "b/fb.scl"]);
        assert_eq!(inv.read().count(), 0);
    }

    #[test]
    fn limits_cut_deterministically() {
        let mut m = MemSource::new();
        for i in 0..10 {
            m.file(&format!("f{i}.scl"), vec![b'x'; 10]);
        }
        let inv = walk(&m, IntakeLimits::DEFAULT.with_max_files(4));
        assert!(inv.has_blocking());
        assert_eq!(inv.entries.len(), 4);
        let inv = walk(&m, IntakeLimits::DEFAULT.with_max_total_bytes(35));
        assert_eq!(inv.entries.iter().filter(|e| e.sha256.is_some()).count(), 3);
        assert!(
            inv.entries
                .last()
                .is_some_and(|e| e.reason.starts_with("total-size"))
        );
        let inv = walk(&m, IntakeLimits::DEFAULT.with_max_file_bytes(9));
        assert!(
            inv.entries
                .iter()
                .all(|e| e.reason.starts_with("file-too-large"))
        );
        let mut deep = MemSource::new();
        deep.file("a/b/c/d.scl", "x");
        let inv = walk(&deep, IntakeLimits::DEFAULT.with_max_depth(2));
        assert!(inv.entries.iter().any(|e| e.path == "a/b/c" && e.dir));
        let inv = walk(&deep, IntakeLimits::DEFAULT.with_max_path_bytes(8));
        assert!(
            inv.entries
                .iter()
                .any(|e| e.reason.starts_with("path-too-long"))
        );
        let inv = walk(&m, IntakeLimits::DEFAULT.with_max_dir_entries(9));
        assert!(inv.has_blocking());
        assert_eq!(inv.read().count(), 0);
    }
}
