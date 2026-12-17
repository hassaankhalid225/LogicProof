//! Loading, validation, hashing and lookup.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::OnceLock;

use lp_canon::{HashKind, Object, Sha256Digest, Value, hash_value, to_value};
use serde::Deserialize;

use crate::error::CatalogueError;
use crate::model::{
    CLOCK, Dependence, Dialect, EncodingStatus, Entry, EntryClass, Expr, Formula, LowersTo,
    NamePattern, NameStatus, Pin, PinStatus, RefKind, Semantics, SemanticsStatus, StateKind,
    Treatment, Vendor,
};

/// Value of the manifest `schema` field.
pub const MANIFEST_SCHEMA: &str = "lp-catalogue/1";
/// Value of the `schema` field of each entry file.
pub const FILE_SCHEMA: &str = "lp-catalogue-file/1";
/// Largest accepted data file.
pub const MAX_FILE_BYTES: usize = 1024 * 1024;
/// Most data files a manifest may list.
pub const MAX_FILES: usize = 64;
/// Id of the `unknown` entry (§3.12, CR-3, IR-36).
pub const UNKNOWN_ID: &str = "unknown";
/// Id of the generic `known-name-unverified` entry (§3.12).
pub const KNOWN_NAME_UNVERIFIED_ID: &str = "known-name-unverified";

/// The built-in catalogue data, embedded at compile time from `crates/lp-catalog/data/`.
const BUILTIN_MANIFEST: &str = include_str!("../data/catalogue.json");
const BUILTIN_FILES: [(&str, &str); 5] = [
    ("fallback.json", include_str!("../data/fallback.json")),
    ("siemens.json", include_str!("../data/siemens.json")),
    (
        "siemens-fsystem.json",
        include_str!("../data/siemens-fsystem.json"),
    ),
    (
        "st-operators.json",
        include_str!("../data/st-operators.json"),
    ),
    ("rockwell.json", include_str!("../data/rockwell.json")),
];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: String,
    version: String,
    spec: String,
    temps_initialized: bool,
    files: Vec<String>,
    #[serde(default)]
    notes: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EntryFile {
    schema: String,
    vendor: Vendor,
    entries: Vec<Entry>,
}

/// Name and content hash of a catalogue: what every output names (FR-015, IR-35).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CatalogueStamp {
    /// Version, e.g. `2026.12.0`.
    pub version: String,
    /// Content hash ([`HashKind::Catalogue`]).
    pub hash: Sha256Digest,
}

impl CatalogueStamp {
    /// Canonical value `{"hash": "<hex>", "version": "<version>"}` for output documents.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("version", self.version.as_str());
        o.insert("hash", self.hash.to_hex());
        Value::Object(o)
    }
}

impl fmt::Display for CatalogueStamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} sha256:{}", self.version, self.hash)
    }
}

/// How a lookup was resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    /// The name matched an entry and its version applies.
    Matched,
    /// No entry has this name: the `unknown` entry (CR-3, IR-36, FR-014).
    Unknown,
    /// The name matched an entry whose `versions.applies` does not cover the queried version
    /// (or no version was given): the `known-name-unverified` entry, conservative.
    VersionNotCovered,
}

/// A lookup query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Query<'q> {
    /// Dialect of the name.
    pub dialect: Dialect,
    /// Name as written.
    pub name: &'q str,
    /// Pins that carry `Negated` on this element (SimaticML).
    pub negated: &'q [&'q str],
    /// Vendor `Version` attribute, if the element has one.
    pub version: Option<&'q str>,
}

impl<'q> Query<'q> {
    /// A query without negations or version.
    pub const fn new(dialect: Dialect, name: &'q str) -> Self {
        Self {
            dialect,
            name,
            negated: &[],
            version: None,
        }
    }

    /// With negated pins.
    #[must_use]
    pub const fn negated(mut self, pins: &'q [&'q str]) -> Self {
        self.negated = pins;
        self
    }

    /// With a vendor version.
    #[must_use]
    pub const fn version(mut self, version: Option<&'q str>) -> Self {
        self.version = version;
        self
    }
}

/// Result of a lookup. Never "not found": unknown names give the `unknown` entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lookup<'a> {
    /// The entry whose model applies.
    pub entry: &'a Entry,
    /// How it was resolved.
    pub resolution: Resolution,
    /// The entry the name matched, also when its version was not covered.
    pub matched: Option<&'a Entry>,
    /// Negated pins absorbed by the matched name (e.g. `operand` for the NC contact). The
    /// caller applies the remaining negations as pin negations.
    pub absorbed_negations: &'a [String],
}

/// A loaded, validated instruction catalogue.
#[derive(Debug, Clone)]
pub struct Catalogue {
    version: String,
    spec: String,
    temps_initialized: bool,
    notes: Vec<String>,
    /// Sorted by id.
    entries: Vec<Entry>,
    by_id: BTreeMap<String, usize>,
    /// (dialect, matched name, negated pins) → (entry index, name index).
    by_name: BTreeMap<(Dialect, String, Vec<String>), (usize, usize)>,
    /// (dialect, pattern) → entry index, in key order.
    patterns: BTreeMap<(Dialect, NamePattern), usize>,
    unknown: usize,
    known_name_unverified: usize,
    hash: Sha256Digest,
}

impl Catalogue {
    /// The catalogue shipped with this build (parsed once; the same instance afterwards).
    ///
    /// # Errors
    /// Any [`CatalogueError`] if the embedded data does not validate (a build defect; the
    /// crate's tests load it).
    pub fn builtin() -> Result<&'static Self, CatalogueError> {
        static BUILTIN: OnceLock<Result<Catalogue, CatalogueError>> = OnceLock::new();
        BUILTIN
            .get_or_init(|| Self::from_json(BUILTIN_MANIFEST, &BUILTIN_FILES))
            .as_ref()
            .map_err(Clone::clone)
    }

    /// Loads a catalogue from a manifest and the files it lists, given as `(file name,
    /// content)`. The set of files must equal the manifest's list.
    ///
    /// # Errors
    /// [`CatalogueError`] for any syntax, schema or rule violation.
    pub fn from_json(manifest: &str, files: &[(&str, &str)]) -> Result<Self, CatalogueError> {
        check_size("catalogue.json", manifest)?;
        let manifest: Manifest = parse("catalogue.json", manifest)?;
        if manifest.schema != MANIFEST_SCHEMA {
            return Err(CatalogueError::Manifest(format!(
                "schema {:?}, expected {MANIFEST_SCHEMA:?}",
                manifest.schema
            )));
        }
        check_version(&manifest.version)?;
        if manifest.spec.trim().is_empty() {
            return Err(CatalogueError::Manifest("empty spec reference".into()));
        }
        if manifest.files.is_empty() || manifest.files.len() > MAX_FILES {
            return Err(CatalogueError::Manifest(format!(
                "between 1 and {MAX_FILES} files required"
            )));
        }
        if manifest.notes.iter().any(|n| n.trim().is_empty()) {
            return Err(CatalogueError::Manifest("empty note".into()));
        }
        let listed: BTreeSet<&str> = manifest.files.iter().map(String::as_str).collect();
        if listed.len() != manifest.files.len() {
            return Err(CatalogueError::Manifest("duplicate file name".into()));
        }
        let mut supplied = BTreeMap::new();
        for (name, content) in files {
            if supplied.insert(*name, *content).is_some() {
                return Err(CatalogueError::Files(format!("file {name} supplied twice")));
            }
        }
        let supplied_names: BTreeSet<&str> = supplied.keys().copied().collect();
        if supplied_names != listed {
            return Err(CatalogueError::Files(format!(
                "manifest lists {listed:?} but files {supplied_names:?} were supplied"
            )));
        }

        let mut entries = Vec::new();
        for name in &manifest.files {
            let content = supplied.get(name.as_str()).copied().unwrap_or_default();
            check_size(name, content)?;
            let file: EntryFile = parse(name, content)?;
            if file.schema != FILE_SCHEMA {
                return Err(CatalogueError::Files(format!(
                    "{name}: schema {:?}, expected {FILE_SCHEMA:?}",
                    file.schema
                )));
            }
            for (i, entry) in file.entries.into_iter().enumerate() {
                if entry.vendor != file.vendor {
                    return Err(CatalogueError::Entry {
                        id: format!("{name}#{i}"),
                        message: format!(
                            "vendor {} in a {} file",
                            entry.vendor.as_str(),
                            file.vendor.as_str()
                        ),
                    });
                }
                entries.push(entry);
            }
        }
        Self::build(manifest, entries)
    }

    fn build(manifest: Manifest, mut entries: Vec<Entry>) -> Result<Self, CatalogueError> {
        for entry in &entries {
            validate_entry(entry)?;
        }
        entries.sort_by(|a, b| a.id.cmp(&b.id));
        let mut by_id = BTreeMap::new();
        let mut by_name = BTreeMap::new();
        let mut patterns = BTreeMap::new();
        for (i, entry) in entries.iter().enumerate() {
            if by_id.insert(entry.id.clone(), i).is_some() {
                return Err(entry_err(entry, "duplicate id"));
            }
            for (j, name) in entry.names.iter().enumerate() {
                if let Some(n) = &name.name {
                    let key = (
                        name.dialect,
                        match_key(name.dialect, n),
                        name.negated.clone(),
                    );
                    if let Some((other, _)) = by_name.insert(key, (i, j)) {
                        return Err(entry_err(
                            entry,
                            &format!(
                                "name {n:?} ({}) also used by {}",
                                name.dialect.as_str(),
                                entries[other].id
                            ),
                        ));
                    }
                }
                if let Some(p) = name.pattern
                    && patterns.insert((name.dialect, p), i).is_some()
                {
                    return Err(entry_err(entry, "duplicate name pattern"));
                }
            }
        }
        let unknown = required(&entries, &by_id, UNKNOWN_ID, EntryClass::Fallback)?;
        let known_name_unverified = required(
            &entries,
            &by_id,
            KNOWN_NAME_UNVERIFIED_ID,
            EntryClass::KnownNameUnverified,
        )?;
        if let Some(e) = entries
            .iter()
            .find(|e| e.class == EntryClass::Fallback && e.id != UNKNOWN_ID)
        {
            return Err(entry_err(e, "only `unknown` may have class fallback"));
        }

        let hash = content_hash(&manifest, &entries)?;
        Ok(Self {
            version: manifest.version,
            spec: manifest.spec,
            temps_initialized: manifest.temps_initialized,
            notes: manifest.notes,
            entries,
            by_id,
            by_name,
            patterns,
            unknown,
            known_name_unverified,
            hash,
        })
    }

    /// Catalogue version, e.g. `2026.12.0` (IR-35 `catalogue`).
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Content hash over the version, the flags and every entry (sorted by id), domain
    /// [`HashKind::Catalogue`]. Independent of file layout, entry order and formatting.
    pub fn content_hash(&self) -> Sha256Digest {
        self.hash
    }

    /// Version and hash, for output documents (FR-015).
    pub fn stamp(&self) -> CatalogueStamp {
        CatalogueStamp {
            version: self.version.clone(),
            hash: self.hash,
        }
    }

    /// The specification document (and its version) the data transcribes.
    pub fn spec(&self) -> &str {
        &self.spec
    }

    /// Catalogue flag `temps_initialized` (`ANALYSIS_SPEC.md` §b.9): whether Siemens initialises
    /// temps. `false` until verified (VB-8).
    pub fn temps_initialized(&self) -> bool {
        self.temps_initialized
    }

    /// Manifest notes.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// All entries, sorted by id.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Entries of one vendor family, sorted by id.
    pub fn entries_by_vendor(&self, vendor: Vendor) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(move |e| e.vendor == vendor)
    }

    /// The entry with this id.
    pub fn entry(&self, id: &str) -> Option<&Entry> {
        self.by_id.get(id).map(|&i| &self.entries[i])
    }

    /// The `unknown` entry (CR-3).
    pub fn unknown(&self) -> &Entry {
        &self.entries[self.unknown]
    }

    /// The generic `known-name-unverified` entry.
    pub fn known_name_unverified(&self) -> &Entry {
        &self.entries[self.known_name_unverified]
    }

    /// Resolves a name. Exact names (with the query's negated pins, then without negation)
    /// win over patterns. Never fails: an unmatched name gives [`Catalogue::unknown`].
    pub fn lookup(&self, query: &Query<'_>) -> Lookup<'_> {
        let key = match_key(query.dialect, query.name);
        let mut negated: Vec<String> = query.negated.iter().map(|s| (*s).to_owned()).collect();
        negated.sort();
        negated.dedup();
        let hit = self
            .by_name
            .get(&(query.dialect, key.clone(), negated))
            .or_else(|| self.by_name.get(&(query.dialect, key.clone(), Vec::new())))
            .map(|&(i, j)| (i, Some(j)))
            .or_else(|| {
                self.patterns
                    .iter()
                    .find(|((d, p), _)| *d == query.dialect && p.matches(&key))
                    .map(|(_, &i)| (i, None))
            });
        let Some((i, name_index)) = hit else {
            return Lookup {
                entry: self.unknown(),
                resolution: Resolution::Unknown,
                matched: None,
                absorbed_negations: &[],
            };
        };
        let entry = &self.entries[i];
        let absorbed: &[String] = name_index.map_or(&[], |j| &entry.names[j].negated);
        let covered = match &entry.versions.applies {
            None => true,
            Some(list) => query.version.is_some_and(|v| list.iter().any(|x| x == v)),
        };
        if covered {
            Lookup {
                entry,
                resolution: Resolution::Matched,
                matched: Some(entry),
                absorbed_negations: absorbed,
            }
        } else {
            Lookup {
                entry: self.known_name_unverified(),
                resolution: Resolution::VersionNotCovered,
                matched: Some(entry),
                absorbed_negations: absorbed,
            }
        }
    }
}

fn required(
    entries: &[Entry],
    by_id: &BTreeMap<String, usize>,
    id: &str,
    class: EntryClass,
) -> Result<usize, CatalogueError> {
    let i = *by_id
        .get(id)
        .ok_or_else(|| CatalogueError::Manifest(format!("required entry `{id}` is missing")))?;
    let e = &entries[i];
    if e.class != class
        || e.dependence != Dependence::AllToAll
        || e.treatment != Treatment::Widened
        || e.lowers_to != LowersTo::Opaque
        || !e.names.is_empty()
        || e.state.iter().all(|s| s.kind != StateKind::Internal)
    {
        return Err(entry_err(
            e,
            "must be an opaque, widened, all-to-all entry without names and with fresh internal state (CR-3)",
        ));
    }
    Ok(i)
}

/// The key a name is matched by.
fn match_key(dialect: Dialect, name: &str) -> String {
    if dialect.case_folded() {
        name.to_ascii_uppercase()
    } else {
        name.to_owned()
    }
}

fn check_size(file: &str, content: &str) -> Result<(), CatalogueError> {
    if content.len() > MAX_FILE_BYTES {
        return Err(CatalogueError::TooLarge {
            file: file.to_owned(),
            size: content.len(),
            limit: MAX_FILE_BYTES,
        });
    }
    Ok(())
}

fn parse<T: for<'de> Deserialize<'de>>(file: &str, content: &str) -> Result<T, CatalogueError> {
    serde_json::from_str(content).map_err(|e| CatalogueError::Parse {
        file: file.to_owned(),
        message: e.to_string(),
    })
}

/// `YYYY.M.P`: four-digit year, month 1–12, patch; decimal without leading zeros (except a
/// single `0` patch).
fn check_version(v: &str) -> Result<(), CatalogueError> {
    let bad = || CatalogueError::Manifest(format!("version {v:?} is not YYYY.M.PATCH"));
    let parts: Vec<&str> = v.split('.').collect();
    let [year, month, patch] = parts.as_slice() else {
        return Err(bad());
    };
    let num = |s: &str| -> Option<u32> {
        if s.is_empty()
            || !s.bytes().all(|b| b.is_ascii_digit())
            || (s.len() > 1 && s.starts_with('0'))
        {
            None
        } else {
            s.parse().ok()
        }
    };
    let (Some(y), Some(m), Some(_)) = (num(year), num(month), num(patch)) else {
        return Err(bad());
    };
    if year.len() != 4 || !(2000..=9999).contains(&y) || !(1..=12).contains(&m) {
        return Err(bad());
    }
    Ok(())
}

fn content_hash(manifest: &Manifest, entries: &[Entry]) -> Result<Sha256Digest, CatalogueError> {
    let mut doc = Object::new();
    doc.insert("schema", MANIFEST_SCHEMA);
    doc.insert("version", manifest.version.as_str());
    doc.insert("spec", manifest.spec.as_str());
    doc.insert("temps_initialized", manifest.temps_initialized);
    doc.insert(
        "entries",
        to_value(entries).map_err(|e| CatalogueError::Canon(e.to_string()))?,
    );
    Ok(hash_value(HashKind::Catalogue, &Value::Object(doc)))
}

fn entry_err(entry: &Entry, message: &str) -> CatalogueError {
    CatalogueError::Entry {
        id: entry.id.clone(),
        message: message.to_owned(),
    }
}

fn is_valid_id(id: &str) -> bool {
    id.len() <= 128
        && id.split('.').all(|seg| {
            let b = seg.as_bytes();
            !b.is_empty()
                && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
                && b.iter().all(|c| {
                    c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_' || *c == b'-'
                })
        })
}

fn is_clean_text(s: &str) -> bool {
    !s.is_empty() && s.trim() == s && !s.chars().any(char::is_control)
}

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
        && matches!(
            &s[5..7],
            "01" | "02" | "03" | "04" | "05" | "06" | "07" | "08" | "09" | "10" | "11" | "12"
        )
        && matches!(s[8..10].parse::<u8>(), Ok(1..=31))
}

fn find_pin<'a>(e: &'a Entry, name: &str) -> Option<&'a Pin> {
    e.pins.iter().find(|p| p.name == name)
}

fn is_sorted_unique(v: &[String]) -> bool {
    v.windows(2).all(|w| w[0] < w[1])
}

/// Every rule an entry must satisfy on its own. See `crates/lp-catalog/README.md` for the
/// list with the spec rule each one enforces.
#[allow(clippy::too_many_lines)]
fn validate_entry(e: &Entry) -> Result<(), CatalogueError> {
    let err = |m: &str| Err(entry_err(e, m));
    if !is_valid_id(&e.id) {
        return err("id must be dot-separated segments of [a-z0-9_-], starting with [a-z0-9]");
    }
    if !is_clean_text(&e.title) {
        return err("empty or untrimmed title");
    }
    if !e.spec_ref.starts_with("§3.") || !is_clean_text(&e.spec_ref) {
        return err("spec_ref must name a section of INSTRUCTION_SEMANTICS.md §3");
    }
    if e.notes.iter().any(|n| !is_clean_text(n)) {
        return err("empty or untrimmed note");
    }

    // Pins and state.
    let mut pin_names = BTreeSet::new();
    for p in &e.pins {
        if !is_clean_text(&p.name) || p.aliases.iter().any(|a| !is_clean_text(a)) {
            return err("empty pin name or alias");
        }
        if p.ty.as_deref().is_some_and(|t| !is_clean_text(t)) {
            return err("empty pin type");
        }
        if !pin_names.insert(p.name.to_ascii_uppercase()) {
            return err(&format!(
                "pin name {:?} used twice (case-insensitive)",
                p.name
            ));
        }
    }
    // An alias may differ from its own pin name only in case (e.g. `pt` for `PT`), but must
    // not name another pin or repeat.
    let mut spellings = BTreeSet::new();
    for p in &e.pins {
        for a in std::iter::once(&p.name).chain(&p.aliases) {
            let other_pin = e
                .pins
                .iter()
                .any(|q| q.name != p.name && q.name.eq_ignore_ascii_case(a));
            if other_pin || !spellings.insert(a.as_str()) {
                return err(&format!("pin alias {a:?} is ambiguous"));
            }
        }
    }
    let pin = |n: &str| find_pin(e, n);
    let mut state_names = BTreeSet::new();
    for s in &e.state {
        if !is_clean_text(&s.name) || !state_names.insert(s.name.as_str()) {
            return err("empty or duplicate state member");
        }
        match s.kind {
            StateKind::Operand => {
                if pin(&s.name).is_none_or(|p| !p.dir.is_output()) {
                    return err(&format!("operand state {:?} must be a written pin", s.name));
                }
            }
            StateKind::Internal => {
                if pin_names.contains(&s.name.to_ascii_uppercase()) {
                    return err(&format!("internal state {:?} collides with a pin", s.name));
                }
            }
        }
    }
    let has_internal = e.state.iter().any(|s| s.kind == StateKind::Internal);
    let is_state = |n: &str| e.state.iter().any(|s| s.name == n);
    let is_input = |n: &str| pin(n).is_some_and(|p| p.dir.is_input()) || is_state(n);
    let is_output = |n: &str| pin(n).is_some_and(|p| p.dir.is_output()) || is_state(n);

    // Names.
    let mut seen_names = BTreeSet::new();
    for n in &e.names {
        if !n.dialect.allows_vendor(e.vendor) {
            return err(&format!(
                "dialect {} not allowed for vendor {}",
                n.dialect.as_str(),
                e.vendor.as_str()
            ));
        }
        match (&n.name, n.pattern) {
            (Some(s), None) => {
                if !is_clean_text(s) {
                    return err("empty or untrimmed name");
                }
            }
            (None, Some(_)) => {}
            _ => return err("a name needs exactly one of `name` and `pattern`"),
        }
        if !is_sorted_unique(&n.negated) || n.negated.iter().any(|p| pin(p).is_none()) {
            return err("`negated` must be sorted, unique listed pins");
        }
        let key = (
            n.dialect,
            n.name.as_deref().map(|s| match_key(n.dialect, s)),
            n.pattern,
            n.negated.clone(),
        );
        if !seen_names.insert(key) {
            return err("duplicate name");
        }
    }
    if e.names.is_empty()
        && !matches!(
            e.class,
            EntryClass::Fallback | EntryClass::KnownNameUnverified | EntryClass::CallForm
        )
        && e.treatment != Treatment::Widened
    {
        return err("an entry without names must be widened (it is reachable only as `unknown`)");
    }

    // Versions.
    if let Some(list) = &e.versions.applies
        && (list.is_empty() || list.iter().any(|v| !is_clean_text(v)))
    {
        return err("`versions.applies` must be a non-empty list of versions");
    }
    if e.versions.observed.iter().any(|v| !is_clean_text(v)) {
        return err("empty observed version");
    }

    // Dependence.
    match &e.dependence {
        Dependence::AllToAll => {}
        Dependence::Exact(rows) => {
            if has_internal {
                return err("CR-1: an entry with internal state must be all-to-all");
            }
            let mut outs = BTreeSet::new();
            for r in rows {
                if !outs.insert(r.out.as_str()) {
                    return err(&format!("two dependence rows for {:?}", r.out));
                }
                if !is_output(&r.out) {
                    return err(&format!(
                        "dependence row for {:?}, not a written pin or state",
                        r.out
                    ));
                }
                if r.from.is_empty() || !is_sorted_unique(&r.from) {
                    return err("dependence `from` must be non-empty, sorted and unique");
                }
                for f in &r.from {
                    let ok = if f == CLOCK { e.timed } else { is_input(f) };
                    if !ok {
                        return err(&format!(
                            "dependence source {f:?} is not a read pin, state or the clock of a timed entry"
                        ));
                    }
                }
            }
        }
    }

    // Semantics.
    match &e.semantics {
        Semantics::Formulas(formulas) => {
            if !matches!(
                e.semantics_status,
                Some(SemanticsStatus::SRes | SemanticsStatus::SVen)
            ) {
                return err("formulas are allowed only for S-RES and S-VEN entries");
            }
            if formulas.is_empty() {
                return err("empty formula list");
            }
            for f in formulas {
                check_formula(e, f, &is_input, &is_output)?;
            }
        }
        Semantics::Named(n) => {
            if !is_clean_text(&n.description) {
                return err("empty semantics description");
            }
        }
    }

    // Op shape.
    if (e.lowers_to == LowersTo::Edge) != e.edge.is_some() {
        return err("`edge` is required exactly for lowers_to edge");
    }
    if (e.lowers_to == LowersTo::SetReset) != e.dominance.is_some() {
        return err("`dominance` is required exactly for lowers_to set-reset");
    }
    if e.lowers_to == LowersTo::Stateful && !has_internal {
        return err("a stateful entry needs internal (instance) state");
    }

    // Status rules.
    if e.equiv {
        let boolean = match &e.semantics {
            Semantics::Formulas(fs) => fs
                .iter()
                .all(|f| f.value.is_boolean() && f.guard.as_ref().is_none_or(Expr::is_boolean)),
            Semantics::Named(_) => matches!(e.class, EntryClass::Modifier | EntryClass::Operator),
        };
        let encoding_ok =
            e.encoding_status == Some(EncodingStatus::EObs) || e.class == EntryClass::Operator;
        let semantics_ok = matches!(
            e.semantics_status,
            Some(SemanticsStatus::SRes | SemanticsStatus::SVen)
        );
        if !semantics_ok || !boolean || !encoding_ok {
            return err("CR-4: equiv requires S-RES Boolean semantics and E-OBS encoding");
        }
    }
    if e.semantics_status == Some(SemanticsStatus::SUnv) && e.treatment == Treatment::Precise {
        return err("CR-6: an S-UNV entry cannot be precise");
    }
    if e.semantics_status == Some(SemanticsStatus::SUnv) && e.equiv {
        return err("CR-4: an S-UNV entry cannot be equiv");
    }
    if matches!(
        e.class,
        EntryClass::Fallback | EntryClass::KnownNameUnverified
    ) && (e.treatment != Treatment::Widened || e.dependence != Dependence::AllToAll)
    {
        return err("CR-6: unknown and known-name-unverified entries are widened and all-to-all");
    }
    if e.class == EntryClass::Instruction
        && matches!(
            e.encoding_status,
            Some(EncodingStatus::EUnv | EncodingStatus::E3p)
        )
        && e.treatment != Treatment::Widened
    {
        return err("CR-6: an instruction whose encoding is not observed must be widened");
    }
    if e.safety_op
        && (e.treatment == Treatment::Precise || !e.timed || e.dependence != Dependence::AllToAll)
    {
        return err("§3.9/§3.10: safety instructions are timed, all-to-all and not precise in v1");
    }

    // Sources.
    if e.sources.is_empty() {
        return err("at least one source is required");
    }
    for s in &e.sources {
        let doc_ok = match (&s.doc, &s.section) {
            (Some(d), Some(sec)) => is_clean_text(d) && is_clean_text(sec),
            (None, None) => true,
            _ => false,
        };
        let url_ok = match (&s.url, &s.accessed) {
            (Some(u), Some(a)) => u.starts_with("https://") && is_clean_text(u) && is_date(a),
            (None, None) => true,
            _ => false,
        };
        if !doc_ok || !url_ok || (s.doc.is_none() && s.url.is_none()) {
            return err("a source needs `doc` + `section`, or `url` + `accessed` (YYYY-MM-DD)");
        }
    }
    // ADR-0054: a vendor-documented level needs a vendor page that was read, cited by URL and
    // access date.
    let documented = e.encoding_status == Some(EncodingStatus::EVen)
        || e.semantics_status == Some(SemanticsStatus::SVen)
        || e.names.iter().any(|n| n.status == NameStatus::Documented)
        || e.pins.iter().any(|p| p.status == PinStatus::Documented);
    if documented && !e.sources.iter().any(|s| s.url.is_some()) {
        return err(
            "E-VEN, S-VEN and `documented` names or pins need a `url` + `accessed` source (ADR-0054)",
        );
    }
    Ok(())
}

fn check_formula(
    e: &Entry,
    f: &Formula,
    is_input: &dyn Fn(&str) -> bool,
    is_output: &dyn Fn(&str) -> bool,
) -> Result<(), CatalogueError> {
    let pin = |n: &str| find_pin(e, n);
    let err = |m: String| Err(entry_err(e, &m));
    if !is_output(&f.target) {
        return err(format!(
            "formula target {:?} is not a written pin or state",
            f.target
        ));
    }
    let mut problem = None;
    let mut refs = BTreeSet::new();
    let mut visit = |name: &str, kind: RefKind| {
        let ok = match kind {
            RefKind::Pin => is_input(name),
            RefKind::Prev => is_output(name),
            RefKind::Group => pin(name).is_some_and(|p| p.variadic && p.dir.is_input()),
        };
        if !ok && problem.is_none() {
            problem = Some(format!(
                "formula reference {name:?} ({kind:?}) is not declared"
            ));
        }
        refs.insert(name.to_owned());
    };
    f.value.for_each_ref(&mut visit);
    if let Some(g) = &f.guard {
        g.for_each_ref(&mut visit);
    }
    if let Some(p) = problem {
        return err(p);
    }
    check_shape(&f.value, false).map_err(|m| entry_err(e, &m))?;
    if let Some(g) = &f.guard {
        check_shape(g, false).map_err(|m| entry_err(e, &m))?;
    }
    // A formula never reads more than its dependence row admits.
    if let crate::model::DepSet::Exact(from) = e.dependence_of(&f.target)
        && let Some(missing) = refs.iter().find(|r| !from.contains(r))
    {
        return err(format!(
            "formula for {:?} reads {missing:?}, which its dependence row omits",
            f.target
        ));
    }
    Ok(())
}

/// Arity rules; `group` only directly under an n-ary operator.
fn check_shape(e: &Expr, in_nary: bool) -> Result<(), String> {
    match e {
        Expr::Group(g) if !in_nary => Err(format!("group {g:?} outside an n-ary operator")),
        Expr::Pin(_) | Expr::Prev(_) | Expr::Group(_) | Expr::Bool(_) => Ok(()),
        Expr::Not(x) => check_shape(x, false),
        Expr::And(v) | Expr::Or(v) | Expr::Xor(v) | Expr::Add(v) | Expr::Mul(v) => {
            if v.is_empty() {
                return Err("n-ary operator without operands".into());
            }
            v.iter().try_for_each(|x| check_shape(x, true))
        }
        Expr::Sub(v) | Expr::Div(v) => {
            if v.len() != 2 {
                return Err("sub/div need exactly two operands".into());
            }
            v.iter().try_for_each(|x| check_shape(x, false))
        }
        Expr::Cmp(c) => {
            check_shape(&c.lhs, false)?;
            check_shape(&c.rhs, false)
        }
        Expr::Apply(a) => {
            if a.args.is_empty() {
                return Err("function without arguments".into());
            }
            a.args.iter().try_for_each(|x| check_shape(x, false))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_format() {
        for ok in ["2026.12.0", "2027.1.13", "2026.12.10"] {
            assert!(check_version(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "2026.12",
            "2026.13.0",
            "2026.0.0",
            "26.12.0",
            "2026.12.0-draft",
            "2026.012.0",
            "2026.12.00",
            "v2026.12.0",
            "2026.12.0.1",
        ] {
            assert!(check_version(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn ids_and_dates() {
        assert!(is_valid_id("siemens.fsys.estop1"));
        assert!(is_valid_id("unknown"));
        assert!(!is_valid_id("Siemens.x"));
        assert!(!is_valid_id("a..b"));
        assert!(!is_valid_id(".a"));
        assert!(is_date("2026-12-15"));
        assert!(!is_date("2026-13-15"));
        assert!(!is_date("2026-12-32"));
        assert!(!is_date("2026/12/15"));
    }
}
