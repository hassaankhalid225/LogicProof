//! Symbol scopes used while lowering one source file (`IR_SPEC.md` §5 resolution step).
//!
//! Only what lowering needs today: name tables with the ST/SCL matching rule, the global
//! symbols of one file (blocks, data blocks, types, global variables) plus symbols supplied by
//! the caller from other files, and the local symbols of one unit. The project-wide symbol
//! table, instance tree and call graph are later work.
//!
//! # Matching rule
//!
//! A name is looked up **exactly** first; if there is no exact match, it is looked up with
//! ASCII case folding ([`fold_key`]). IEC 61131-3 treats identifiers as case-insensitive (from
//! general knowledge of the standard; the standard text was not read: UNVERIFIED), while
//! `IR_SPEC.md` IR-05 calls Siemens matching case-sensitive. Exact-then-folded is correct under
//! both readings for code that compiles: a vendor that is case-sensitive would reject a use
//! whose only match differs in case, and a case-insensitive vendor would reject two
//! declarations that differ only in case. Two folded candidates and no exact match is
//! [`Lookup::Ambiguous`]. Folding is ASCII-only, so it does not depend on a Unicode version
//! (`ANALYSIS_SPEC.md` D-07); non-ASCII letters must match exactly.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::{Arc, OnceLock};

use lp_ir::{Attributes, Declaration, Scope, Sik, Type, Unit, UnitKind};

/// The case-folded lookup key of a name: ASCII letters lowercased, everything else unchanged.
pub fn fold_key(name: &str) -> String {
    name.to_ascii_lowercase()
}

/// Result of a name lookup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lookup<'a, T> {
    /// Exactly one entry with exactly this spelling.
    Exact(&'a T),
    /// No exact match, exactly one entry equal after ASCII case folding.
    Folded(&'a T),
    /// No exact match and several case-folded matches.
    Ambiguous,
    /// No match.
    Missing,
}

impl<'a, T> Lookup<'a, T> {
    /// The entry for an exact or folded match.
    pub fn found(self) -> Option<&'a T> {
        match self {
            Self::Exact(t) | Self::Folded(t) => Some(t),
            Self::Ambiguous | Self::Missing => None,
        }
    }
}

/// Something with a name.
pub trait Named {
    /// The name as declared.
    fn name(&self) -> &str;

    /// The stable identity key, for entries that have one (indexed by [`NameTable::by_sik`]).
    fn sik(&self) -> Option<&Sik> {
        None
    }
}

/// A name table with the exact-then-folded rule. Insertion order is kept; the first of two
/// entries with the same exact spelling wins (the second is reported by [`NameTable::insert`]).
///
/// # Shared base layer (`DESIGN_NOTES.md` LM-24)
///
/// The table is one logical sequence of entries, stored in two layers: a shared, read-only
/// `base` (behind an [`Arc`]) followed by a private `top`. Cloning a table shares the base and
/// copies only the top, so a per-file copy of a project-wide scope costs the size of its top
/// layer, not of the whole scope (`lp-simaticml` SM-17). Every observable answer (`insert`'s
/// outcome, [`NameTable::lookup`], [`NameTable::by_sik`], [`NameTable::iter`],
/// [`NameTable::len`], equality and `Debug`) is that of the flat sequence `base ++ top`; the
/// split itself is never observable. Invariants:
///
/// - indices in both layers are positions in the whole sequence (the top's first entry has
///   index `base.entries.len()`);
/// - an exact spelling is a key of at most one layer's `exact` map, and a SIK of at most one
///   layer's `siks` map (the top records only what the base does not have);
/// - the folded candidates of a key are `base.folded[key] ++ top.folded[key]`;
/// - a new entry goes into the base whenever this table owns the base alone (the top is moved
///   into it first, keeping the order); otherwise it goes into the top.
///
/// # Shadowing front layer (`DESIGN_NOTES.md` LM-25)
///
/// [`NameTable::layered`] puts a private `front` layer *before* a shared table: the sequence is
/// `front ++ base ++ top`, as if the front's entries had been inserted first and the shared
/// table's entries after them (`lp-sd` SD-20: a file's own symbols ahead of the project's).
/// The front is a complete single layer of its own (indices from 0); the base and top keep
/// their indices, which are shifted by the front's length when read. An exact spelling or SIK
/// in the front hides the same spelling or SIK in the base and top (those entries are the
/// flat table's duplicates), and a base or top spelling the front has is left out of the
/// folded candidates. `insert` into a table with a front first rebuilds it as one flat layer
/// (copy on write; no caller inserts into such a table today).
pub struct NameTable<T> {
    front: Layer<T>,
    base: Arc<Layer<T>>,
    top: Layer<T>,
}

/// One layer of a [`NameTable`] (see its invariants).
#[derive(Clone)]
struct Layer<T> {
    entries: Vec<T>,
    /// Index of the first entry with each exact spelling.
    exact: BTreeMap<String, usize>,
    /// Indices of the entries in `exact`, by folded key, in insertion order.
    folded: BTreeMap<String, Vec<usize>>,
    /// First entry with each SIK (a function of the entries, so equality is unaffected).
    siks: BTreeMap<Sik, usize>,
    /// Every entry (duplicates included) by folded name, as positions in `entries`; built on
    /// first use, cleared by every change (LM-26).
    all_folded: OnceLock<BTreeMap<String, Vec<usize>>>,
}

impl<T> Default for Layer<T> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            exact: BTreeMap::new(),
            folded: BTreeMap::new(),
            siks: BTreeMap::new(),
            all_folded: OnceLock::new(),
        }
    }
}

impl<T: Named> Layer<T> {
    /// Adds an entry on top of `below` (`None` for a base layer): the flat rule of the whole
    /// sequence `below ++ self`.
    fn insert(&mut self, entry: T, below: Option<&Self>) -> InsertOutcome {
        self.all_folded = OnceLock::new();
        let index = below.map_or(0, |b| b.entries.len()) + self.entries.len();
        let name = entry.name().to_owned();
        if let Some(sik) = entry.sik()
            && !below.is_some_and(|b| b.siks.contains_key(sik))
        {
            self.siks.entry(sik.clone()).or_insert(index);
        }
        if self.exact.contains_key(&name) || below.is_some_and(|b| b.exact.contains_key(&name)) {
            self.entries.push(entry);
            return InsertOutcome::Duplicate;
        }
        self.entries.push(entry);
        let key = fold_key(&name);
        self.exact.insert(name, index);
        let below_folded = below.and_then(|b| b.folded.get(&key)).map_or(0, Vec::len);
        let slot = self.folded.entry(key).or_default();
        slot.push(index);
        if below_folded + slot.len() > 1 {
            InsertOutcome::FoldedClash
        } else {
            InsertOutcome::New
        }
    }
}

impl<T: Named> Layer<T> {
    /// Positions of every entry whose folded name is `key` (LM-26).
    fn all_folded(&self, key: &str) -> &[usize] {
        self.all_folded
            .get_or_init(|| {
                let mut m: BTreeMap<String, Vec<usize>> = BTreeMap::new();
                for (i, e) in self.entries.iter().enumerate() {
                    m.entry(fold_key(e.name())).or_default().push(i);
                }
                m
            })
            .get(key)
            .map_or(&[], Vec::as_slice)
    }
}

impl<T> Layer<T> {
    /// Appends `top`, a layer that was built on top of this one: afterwards this layer alone
    /// is the sequence `self ++ top` with the same indices.
    fn absorb(&mut self, top: Self) {
        self.all_folded = OnceLock::new();
        self.entries.extend(top.entries);
        for (name, i) in top.exact {
            self.exact.entry(name).or_insert(i);
        }
        for (key, indices) in top.folded {
            self.folded.entry(key).or_default().extend(indices);
        }
        for (sik, i) in top.siks {
            self.siks.entry(sik).or_insert(i);
        }
    }

    fn folded(&self, key: &str) -> &[usize] {
        self.folded.get(key).map_or(&[], Vec::as_slice)
    }
}

impl<T> Default for NameTable<T> {
    fn default() -> Self {
        Self {
            front: Layer::default(),
            base: Arc::new(Layer::default()),
            top: Layer::default(),
        }
    }
}

impl<T: Clone> Clone for NameTable<T> {
    /// Shares the base layer and copies the front and top layers.
    fn clone(&self) -> Self {
        Self {
            front: self.front.clone(),
            base: Arc::clone(&self.base),
            top: self.top.clone(),
        }
    }
}

impl<T: PartialEq> PartialEq for NameTable<T> {
    /// Equal entry sequences (the index maps are functions of the entries).
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.iter().eq(other.iter())
    }
}

impl<T: Eq> Eq for NameTable<T> {}

impl<T: fmt::Debug> fmt::Debug for NameTable<T> {
    /// The flat table, as the derived `Debug` of the single-layer table printed it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let shift = self.front.entries.len();
        let entries: Vec<&T> = self.iter().collect();
        // Base and top indices whose spelling or SIK the front already has (flat duplicates).
        let mut exact: BTreeMap<&str, usize> = self
            .front
            .exact
            .iter()
            .map(|(k, &i)| (k.as_str(), i))
            .collect();
        let mut hidden: BTreeSet<usize> = BTreeSet::new();
        for l in [&*self.base, &self.top] {
            for (k, &i) in &l.exact {
                if self.front.exact.contains_key(k) {
                    hidden.insert(i);
                } else {
                    exact.insert(k.as_str(), shift + i);
                }
            }
        }
        let mut folded: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (k, v) in &self.front.folded {
            folded.entry(k.as_str()).or_default().extend(v);
        }
        for l in [&*self.base, &self.top] {
            for (k, v) in &l.folded {
                folded
                    .entry(k.as_str())
                    .or_default()
                    .extend(v.iter().filter(|i| !hidden.contains(i)).map(|i| shift + i));
            }
        }
        let mut siks: BTreeMap<&Sik, usize> = BTreeMap::new();
        for (k, &i) in &self.front.siks {
            siks.insert(k, i);
        }
        for l in [&*self.base, &self.top] {
            for (k, &i) in &l.siks {
                siks.entry(k).or_insert(shift + i);
            }
        }
        f.debug_struct("NameTable")
            .field("entries", &entries)
            .field("exact", &exact)
            .field("folded", &folded)
            .field("siks", &siks)
            .finish()
    }
}

/// Why an insertion was not plain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertOutcome {
    /// New name.
    New,
    /// A different entry already has a name equal after case folding (both are kept).
    FoldedClash,
    /// An entry with exactly this name exists; the new one is ignored for lookup.
    Duplicate,
}

impl<T> NameTable<T> {
    /// The entry at `index` of the whole sequence.
    fn get(&self, index: usize) -> Option<&T> {
        let f = self.front.entries.len();
        if index < f {
            return self.front.entries.get(index);
        }
        let index = index - f;
        let n = self.base.entries.len();
        if index < n {
            self.base.entries.get(index)
        } else {
            self.top.entries.get(index - n)
        }
    }

    /// Entries in insertion order (duplicates included).
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.front
            .entries
            .iter()
            .chain(self.base.entries.iter())
            .chain(self.top.entries.iter())
    }

    /// Number of entries (duplicates included).
    pub fn len(&self) -> usize {
        self.front.entries.len() + self.base.entries.len() + self.top.entries.len()
    }

    /// `true` if empty.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The first entry (in insertion order, duplicates included) with this SIK: the same
    /// entry as `iter().find(|e| e.sik() == Some(sik))`, without the linear scan.
    pub fn by_sik(&self, sik: &Sik) -> Option<&T> {
        if let Some(&i) = self.front.siks.get(sik) {
            return self.front.entries.get(i);
        }
        self.base
            .siks
            .get(sik)
            .or_else(|| self.top.siks.get(sik))
            .and_then(|&i| self.get(self.front.entries.len() + i))
    }
}

impl<T: Named> NameTable<T> {
    /// An empty table.
    pub fn new() -> Self {
        Self::default()
    }

    /// Looks up a name (exact, then ASCII case-folded).
    pub fn lookup(&self, name: &str) -> Lookup<'_, T> {
        if let Some(&i) = self.front.exact.get(name) {
            return self
                .front
                .entries
                .get(i)
                .map_or(Lookup::Missing, Lookup::Exact);
        }
        let shift = self.front.entries.len();
        if let Some(&i) = self
            .base
            .exact
            .get(name)
            .or_else(|| self.top.exact.get(name))
        {
            return self.get(shift + i).map_or(Lookup::Missing, Lookup::Exact);
        }
        let key = fold_key(name);
        if shift == 0 {
            return match (self.base.folded(&key), self.top.folded(&key)) {
                ([i], []) | ([], [i]) => self.get(*i).map_or(Lookup::Missing, Lookup::Folded),
                (b, t) if b.len() + t.len() > 1 => Lookup::Ambiguous,
                _ => Lookup::Missing,
            };
        }
        // With a front: its candidates, then those of the base and top whose spelling the
        // front does not have (a spelling the front has is a flat duplicate there).
        let in_front = self.front.folded(&key);
        let mut first = in_front.first().copied();
        let mut count = in_front.len();
        for &i in self.base.folded(&key).iter().chain(self.top.folded(&key)) {
            let i = shift + i;
            if self
                .get(i)
                .is_some_and(|e| !self.front.exact.contains_key(e.name()))
            {
                count += 1;
                first = first.or(Some(i));
            }
        }
        match (count, first) {
            (1, Some(i)) => self.get(i).map_or(Lookup::Missing, Lookup::Folded),
            (0, _) => Lookup::Missing,
            _ => Lookup::Ambiguous,
        }
    }
}

impl<T: Named> NameTable<T> {
    /// Every entry (duplicates included) whose name equals `key` after ASCII folding
    /// ([`fold_key`]), in insertion order: the same entries as
    /// `iter().filter(|e| fold_key(e.name()) == key)`, from an index each layer builds on first
    /// use, so a shared base is indexed once for all its copies (`DESIGN_NOTES.md` LM-26).
    pub fn with_folded_key<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a T> + 'a {
        [&self.front, &*self.base, &self.top]
            .into_iter()
            .flat_map(move |l| l.all_folded(key).iter().filter_map(|&i| l.entries.get(i)))
    }
}

impl<T: Named + Clone> NameTable<T> {
    /// The table `front ++ back`: every entry of `front` and then every entry of `back`, in
    /// order, answering exactly as a flat table built by inserting them in that order (so
    /// `front`'s entries shadow `back`'s; `DESIGN_NOTES.md` LM-25). `back`'s shared base is
    /// shared, not copied: the cost is the size of `front` plus `back`'s private layers.
    pub fn layered(front: Self, back: &Self) -> Self {
        let mut layer = Layer::default();
        let flat = front.front.entries.is_empty() && front.top.entries.is_empty();
        match Arc::try_unwrap(front.base) {
            Ok(base) if flat => layer = base,
            Ok(base) => {
                for e in front.front.entries.into_iter().chain(base.entries) {
                    layer.insert(e, None);
                }
                for e in front.top.entries {
                    layer.insert(e, None);
                }
            }
            Err(base) => {
                for e in front
                    .front
                    .entries
                    .into_iter()
                    .chain(base.entries.iter().cloned())
                {
                    layer.insert(e, None);
                }
                for e in front.top.entries {
                    layer.insert(e, None);
                }
            }
        }
        for e in back.front.entries.iter().cloned() {
            layer.insert(e, None);
        }
        if layer.entries.is_empty() {
            return back.clone();
        }
        Self {
            front: layer,
            base: Arc::clone(&back.base),
            top: back.top.clone(),
        }
    }

    /// Adds an entry.
    pub fn insert(&mut self, entry: T) -> InsertOutcome {
        if !self.front.entries.is_empty() {
            // Copy on write: one flat layer with the same sequence.
            let mut flat = Layer::default();
            for e in self.iter().cloned() {
                flat.insert(e, None);
            }
            *self = Self {
                front: Layer::default(),
                base: Arc::new(flat),
                top: Layer::default(),
            };
        }
        if let Some(base) = Arc::get_mut(&mut self.base) {
            // Sole owner of the base: keep everything in one layer.
            if !self.top.entries.is_empty() {
                base.absorb(std::mem::take(&mut self.top));
            }
            return base.insert(entry, None);
        }
        self.top.insert(entry, Some(&self.base))
    }
}

/// A formal parameter of a block, in interface order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Param {
    /// Name as declared.
    pub name: String,
    /// Section.
    pub scope: Scope,
    /// Type.
    pub ty: Type,
}

impl Named for Param {
    fn name(&self) -> &str {
        &self.name
    }
}

/// What a global name denotes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GlobalKind {
    /// A code unit (FB, FC, FUNCTION, PROGRAM, OB).
    Block {
        /// Unit kind.
        kind: UnitKind,
        /// Every interface member in order (parameters, statics ...), for formal lookup and
        /// member access through instances.
        members: Vec<Param>,
    },
    /// A data block.
    DataBlock {
        /// Global or instance DB.
        kind: UnitKind,
        /// The FB or type it is based on, as written, if any.
        based_on: Option<String>,
        /// Members declared in the DB itself.
        members: Vec<Param>,
    },
    /// A user data type.
    Type {
        /// The type definition.
        ty: Type,
    },
    /// A global variable / tag.
    Tag {
        /// Its type.
        ty: Type,
        /// `CONSTANT` section.
        constant: bool,
        /// Start value as a literal, when it is one (constant folding of array bounds).
        int_value: Option<i128>,
    },
}

/// A global symbol: name, SIK and kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalSymbol {
    /// Name as declared.
    pub name: String,
    /// Stable identity key.
    pub sik: Sik,
    /// Kind.
    pub kind: GlobalKind,
}

impl Named for GlobalSymbol {
    fn name(&self) -> &str {
        &self.name
    }

    fn sik(&self) -> Option<&Sik> {
        Some(&self.sik)
    }
}

/// Global names visible to a file: blocks and data blocks, types, and global variables, each
/// in its own table (whether Siemens shares one namespace for them is UNVERIFIED; separate
/// tables never merge two symbols).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GlobalScope {
    /// FBs, FCs, functions, programs, OBs and DBs.
    pub blocks: NameTable<GlobalSymbol>,
    /// User data types.
    pub types: NameTable<GlobalSymbol>,
    /// Global variables and tags.
    pub tags: NameTable<GlobalSymbol>,
}

/// Members of a unit interface as [`Param`]s.
pub fn params_of(interface: &[Declaration]) -> Vec<Param> {
    interface
        .iter()
        .map(|d| Param {
            name: d.name.clone(),
            scope: d.scope,
            ty: d.ty.clone(),
        })
        .collect()
}

/// The `based_on` attribute name `lp-lower` writes on data blocks.
pub const ATTR_DB_BASED_ON: &str = "lp.db.based_on";
/// The `type` attribute name `lp-lower` writes on UDT units whose definition is not a struct.
pub const ATTR_TYPE_DEF: &str = "lp.type.def";

fn attr(attrs: &Attributes, name: &str) -> Option<String> {
    attrs.get(name).map(|a| a.value.clone())
}

impl GlobalScope {
    /// A block (code or data) named `name` as written inside `namespace` (`None` or `""` for the
    /// root), following `lp-lower` L-17: a plain name may mean `namespace.name` or the root
    /// `name`; if both exist the lookup is ambiguous (`None`), never merged. A name with a `.`
    /// is looked up as written. Units must have been added under their qualified names
    /// (`crate::link::register_unit`).
    pub fn block_in(&self, namespace: Option<&str>, name: &str) -> Option<&GlobalSymbol> {
        let ns = namespace.unwrap_or("");
        if ns.is_empty() || name.contains('.') {
            return self.blocks.lookup(name).found();
        }
        let q = format!("{ns}.{name}");
        let exists = |n: &str| {
            !matches!(self.blocks.lookup(n), Lookup::Missing)
                || !matches!(self.types.lookup(n), Lookup::Missing)
        };
        let inner = exists(&q);
        let root = exists(name) || !matches!(self.tags.lookup(name), Lookup::Missing);
        match (inner, root) {
            (true, true) => None,
            (true, false) => self.blocks.lookup(&q).found(),
            _ => self.blocks.lookup(name).found(),
        }
    }

    /// An empty scope.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the global symbol a lowered unit defines (pass 1 of a two-pass build: lower every
    /// file, collect its units here, lower again with this scope).
    pub fn add_unit(&mut self, unit: &Unit) -> InsertOutcome {
        let members = params_of(&unit.interface);
        let kind = match unit.kind {
            UnitKind::GlobalDb | UnitKind::InstanceDb => GlobalKind::DataBlock {
                kind: unit.kind,
                based_on: attr(&unit.attributes, ATTR_DB_BASED_ON),
                members,
            },
            UnitKind::Udt => GlobalKind::Type {
                ty: Type::Struct {
                    fields: unit
                        .interface
                        .iter()
                        .map(|d| lp_ir::StructField {
                            name: d.name.clone(),
                            ty: d.ty.clone(),
                            start_value: d.start_value.clone(),
                            attributes: Attributes::new(),
                            comment: lp_ir::MultilingualText::new(),
                        })
                        .collect(),
                },
            },
            kind => GlobalKind::Block { kind, members },
        };
        let symbol = GlobalSymbol {
            name: unit.name.clone(),
            sik: unit.sik.clone(),
            kind,
        };
        match symbol.kind {
            GlobalKind::Type { .. } => self.types.insert(symbol),
            _ => self.blocks.insert(symbol),
        }
    }

    /// Adds a global variable.
    pub fn add_tag(&mut self, sik: Sik, decl: &Declaration) -> InsertOutcome {
        let int_value = decl
            .start_value
            .as_ref()
            .and_then(|f| f.value())
            .and_then(|l| match l.value {
                lp_ir::LiteralValue::Int(i) => Some(i),
                _ => None,
            });
        self.tags.insert(GlobalSymbol {
            name: decl.name.clone(),
            sik,
            kind: GlobalKind::Tag {
                ty: decl.ty.clone(),
                constant: decl.constant,
                int_value,
            },
        })
    }
}

/// A local symbol of a unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalSymbol {
    /// Name as declared.
    pub name: String,
    /// Section.
    pub scope: Scope,
    /// Type.
    pub ty: Type,
    /// Constant integer value (constant section with an integer start value).
    pub int_value: Option<i128>,
}

impl Named for LocalSymbol {
    fn name(&self) -> &str {
        &self.name
    }
}

/// The local names of one unit (its interface).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnitScope {
    /// Interface members.
    pub locals: NameTable<LocalSymbol>,
}

impl UnitScope {
    /// The scope of an interface. Returns the scope and the names that clash (exact
    /// duplicates, or names equal after case folding), in declaration order.
    pub fn from_interface(interface: &[Declaration]) -> (Self, Vec<(String, InsertOutcome)>) {
        let mut scope = Self::default();
        let mut clashes = Vec::new();
        for d in interface {
            let int_value = if d.constant {
                d.start_value
                    .as_ref()
                    .and_then(|f| f.value())
                    .and_then(|l| match l.value {
                        lp_ir::LiteralValue::Int(i) => Some(i),
                        _ => None,
                    })
            } else {
                None
            };
            let outcome = scope.locals.insert(LocalSymbol {
                name: d.name.clone(),
                scope: d.scope,
                ty: d.ty.clone(),
                int_value,
            });
            if outcome != InsertOutcome::New {
                clashes.push((d.name.clone(), outcome));
            }
        }
        (scope, clashes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(name: &str) -> LocalSymbol {
        LocalSymbol {
            name: name.to_owned(),
            scope: Scope::Static,
            ty: Type::elementary("Int"),
            int_value: None,
        }
    }

    #[test]
    fn exact_then_folded_lookup() {
        let mut t = NameTable::new();
        assert_eq!(t.insert(local("Start")), InsertOutcome::New);
        assert!(matches!(t.lookup("Start"), Lookup::Exact(s) if s.name == "Start"));
        assert!(matches!(t.lookup("START"), Lookup::Folded(s) if s.name == "Start"));
        assert_eq!(t.lookup("Stop"), Lookup::Missing);
        assert_eq!(t.insert(local("start")), InsertOutcome::FoldedClash);
        // Exact spellings still resolve; a third spelling is ambiguous.
        assert!(matches!(t.lookup("start"), Lookup::Exact(s) if s.name == "start"));
        assert_eq!(t.lookup("START"), Lookup::Ambiguous);
        assert_eq!(t.insert(local("Start")), InsertOutcome::Duplicate);
        assert_eq!(t.len(), 3);
    }

    fn sik(n: &str) -> Sik {
        Sik::siemens_unit(&Sik::device("d"), "", n)
    }

    fn global(name: &str, s: &str) -> GlobalSymbol {
        GlobalSymbol {
            name: name.to_owned(),
            sik: sik(s),
            kind: GlobalKind::Tag {
                ty: Type::elementary("Bool"),
                constant: false,
                int_value: None,
            },
        }
    }

    #[test]
    fn by_sik_is_the_first_entry_with_that_sik() {
        let mut t = NameTable::new();
        t.insert(global("A", "a"));
        t.insert(global("A", "dup"));
        t.insert(global("B", "dup"));
        t.insert(global("C", "c"));
        for s in ["a", "dup", "c", "none"] {
            let k = sik(s);
            let scan = t.iter().find(|e| e.sik == k);
            assert_eq!(t.by_sik(&k), scan, "{s}");
        }
        assert_eq!(t.by_sik(&sik("dup")).map(|e| e.name.as_str()), Some("A"));
    }

    #[test]
    fn folding_is_ascii_only() {
        let mut t = NameTable::new();
        t.insert(local("Ärger"));
        assert_eq!(t.lookup("äRGER"), Lookup::Missing);
        assert!(matches!(t.lookup("ÄRGER"), Lookup::Folded(_)));
        assert_eq!(fold_key("ÄbC"), "Äbc");
    }
}
