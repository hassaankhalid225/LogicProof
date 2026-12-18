//! Storage locations of the analysis and their overlap relation (`IR_SPEC.md` §5, IR-16,
//! IR-17; `ANALYSIS_SPEC.md` §b.1 "leaf locations", §d.4, §d.5; `DESIGN_NOTES.md` G-03, G-04).
//!
//! A *storage location* is a frame-independent [`Location`] (globals, DB members, FB instance
//! storage `InstT(F)` or a concrete instance path) or a location in one frame (temps, FC formal
//! copies). Instead of expanding every declaration to its scalar leaves, the graph keeps the
//! access paths the program uses and connects two of them whenever they **overlap** (IR-16):
//! a write of `x` reaches a read of `x.a`, `arr[*]` overlaps `arr[3]` (flag
//! `W(variable-index)`), `InstT(F).p` overlaps the same member of every instance of `F`
//! (flag `M(merged-instances)` when `F` has two or more instances), and absolute addresses
//! overlap tags by bit range. This is the leaf semantics restricted to the paths that occur.

use std::collections::{BTreeMap, BTreeSet};

use lp_ir::{Location, Root, SafetyClass, Sel, Sik};

use crate::graph::{FlagTable, Flags, MReason, WReason};

/// A storage location: a location plus the frame it lives in (`None` = global storage).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StoreKey {
    /// Frame index for frame-local storage (`Root::Local`); `None` otherwise.
    pub frame: Option<u32>,
    /// The location.
    pub loc: Location,
}

/// Process-image class of a location (A-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IoClass {
    /// Not process image.
    None,
    /// Process-image input (`%I`).
    Input,
    /// Process-image output (`%Q`).
    Output,
}

/// External writability (A-07, IR §4.7 `hmi_exposure`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ExtClass {
    /// Not externally writable (or not a declared location).
    No,
    /// Declared writable.
    Writable,
    /// Writability unknown (treated as writable, labelled "writability unknown").
    Unknown,
}

impl ExtClass {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::No => "no",
            Self::Writable => "writable",
            Self::Unknown => "unknown",
        }
    }
}

/// Address of a tag-table tag, for overlap with absolute accesses (IR-17).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TagAddr {
    /// Symbolic only.
    None,
    /// Known area and bit range.
    Known {
        /// Area (`I`, `Q`, `M` ...).
        area: String,
        /// Bit offset.
        off: u64,
        /// Bit width.
        width: u32,
    },
    /// Address present but not decodable: overlaps every absolute access (widened).
    Unknown,
}

/// Facts about one storage location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocInfo {
    /// Keeps its value across scans (IR §5 "persistent vs transient").
    pub persistent: bool,
    /// Process image class.
    pub io: IoClass,
    /// External writability.
    pub ext: ExtClass,
    /// Safety class of the declaration (for the boundary set, §c.3).
    pub safety: SafetyClass,
    /// The declaration is a tag-table tag (`B_tags`, §c.3).
    pub is_tag: bool,
    /// Tag address (tags only).
    pub tag_addr: TagAddr,
    /// FC formal copy, by formal name (frame-local).
    pub formal: Option<String>,
    /// Display form.
    pub display: String,
}

/// Interned storage locations.
#[derive(Debug, Clone, Default)]
pub struct LocTable {
    pub(crate) keys: Vec<StoreKey>,
    pub(crate) info: Vec<LocInfo>,
    index: BTreeMap<StoreKey, u32>,
}

impl LocTable {
    /// The id of `key`, if interned.
    pub fn get(&self, key: &StoreKey) -> Option<u32> {
        self.index.get(key).copied()
    }

    /// Interns `key`, computing its facts with `info` when it is new.
    pub(crate) fn intern(&mut self, key: StoreKey, info: impl FnOnce(&StoreKey) -> LocInfo) -> u32 {
        if let Some(i) = self.index.get(&key) {
            return *i;
        }
        let i = u32::try_from(self.keys.len()).unwrap_or(u32::MAX);
        self.info.push(info(&key));
        self.index.insert(key.clone(), i);
        self.keys.push(key);
        i
    }

    /// Number of locations.
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// `true` if empty.
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// The key of location `i`.
    pub fn key(&self, i: u32) -> Option<&StoreKey> {
        self.keys.get(i as usize)
    }

    /// The facts of location `i`.
    pub fn info(&self, i: u32) -> Option<&LocInfo> {
        self.info.get(i as usize)
    }

    /// Display form of location `i`.
    pub fn display(&self, i: u32) -> &str {
        self.info
            .get(i as usize)
            .map_or("?", |x| x.display.as_str())
    }

    /// Every location id with its key.
    pub fn iter(&self) -> impl Iterator<Item = (u32, &StoreKey)> {
        (0_u32..).zip(self.keys.iter())
    }
}

/// The overlap relation and the kill (cover) relation over the interned locations.
#[derive(Debug, Clone, Default)]
pub struct Overlaps {
    /// For each location: overlapping locations (itself included) with the flag id the
    /// overlap adds to an edge (`W(variable-index)`, `W(unknown-address)`,
    /// `M(merged-instances)`), sorted by location id.
    pub(crate) lists: Vec<Vec<(u32, u32)>>,
    /// For each location `l` that a must-definition can name: the locations it covers (`l` and
    /// its structural extensions in the same root). Only these definitions are killed.
    pub(crate) covers: Vec<Vec<u32>>,
}

impl Overlaps {
    /// Locations overlapping `l` (with flag ids).
    pub fn of(&self, l: u32) -> &[(u32, u32)] {
        self.lists.get(l as usize).map_or(&[], Vec::as_slice)
    }

    /// Locations a must-definition of `l` kills.
    pub fn covers(&self, l: u32) -> &[u32] {
        self.covers.get(l as usize).map_or(&[], Vec::as_slice)
    }
}

impl Overlaps {
    /// The relation without the pairs `(W, C)`, `C` a piece of `W` (G-23, ADR-0058). The
    /// cover relation is unchanged.
    pub(crate) fn without_pieces(&self, pieces: &BTreeMap<u32, Vec<u32>>) -> Self {
        let mut drop: BTreeSet<(u32, u32)> = BTreeSet::new();
        for (&w, cs) in pieces {
            for &c in cs {
                drop.insert((w, c));
                drop.insert((c, w));
            }
        }
        let lists = self
            .lists
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let i = u32::try_from(i).unwrap_or(u32::MAX);
                l.iter()
                    .copied()
                    .filter(|(x, _)| !drop.contains(&(i, *x)))
                    .collect()
            })
            .collect();
        Self {
            lists,
            covers: self.covers.clone(),
        }
    }
}

/// Most pieces a variable-index location is expanded to (G-23); above it, the location is
/// left as it is (one location joining every element, the construction before ADR-0058).
pub(crate) const MAX_PIECES: usize = 64;

/// Pieces of every expandable location in `candidates` (G-23, ADR-0058): for `W = P[*]S`
/// (exactly one `AnyElem`, no `Whole`, not absolute or `Top`), the plain locations of the same
/// frame and root whose path starts with `P`, has an `Elem` at position `|P|` and overlaps
/// `W`. Locations with no piece or more than [`MAX_PIECES`] are left out.
pub(crate) fn pieces(table: &LocTable, candidates: &BTreeSet<u32>) -> BTreeMap<u32, Vec<u32>> {
    let mut plain: BTreeMap<GroupKey, Vec<(&[Sel], u32)>> = BTreeMap::new();
    for (i, k) in table.iter() {
        let gk = group_key(k);
        if matches!(gk, GroupKey::Root(..)) && !k.loc.path.iter().any(is_wild) {
            plain
                .entry(gk)
                .or_default()
                .push((k.loc.path.as_slice(), i));
        }
    }
    let mut out = BTreeMap::new();
    for &w in candidates {
        let Some(k) = table.key(w) else { continue };
        let gk = group_key(k);
        if !matches!(gk, GroupKey::Root(..)) {
            continue;
        }
        let path = &k.loc.path;
        if path.iter().any(|s| matches!(s, Sel::Whole))
            || path.iter().filter(|s| matches!(s, Sel::AnyElem)).count() != 1
        {
            continue;
        }
        let Some(at) = path.iter().position(|s| matches!(s, Sel::AnyElem)) else {
            continue;
        };
        let prefix = &path[..at];
        let mut cs: Vec<u32> = plain
            .get(&gk)
            .into_iter()
            .flatten()
            .filter(|(p, _)| {
                p.len() > at
                    && p.starts_with(prefix)
                    && matches!(p[at], Sel::Elem(_))
                    && paths_overlap(path, 0, p).is_some()
            })
            .map(|(_, c)| *c)
            .collect();
        if cs.is_empty() || cs.len() > MAX_PIECES {
            continue;
        }
        cs.sort_unstable();
        out.insert(w, cs);
    }
    out
}

/// `true` for selectors that match more than one concrete path.
fn is_wild(s: &Sel) -> bool {
    matches!(s, Sel::AnyElem | Sel::Whole)
}

/// Structural overlap of query path `q` (its first `root_len` selectors come from an
/// instance root) with location path `p` (IR-16). `Some(true)` if the overlap goes through a
/// variable index of the program.
fn paths_overlap(q: &[Sel], root_len: usize, p: &[Sel]) -> Option<bool> {
    let mut var = false;
    for (i, (a, b)) in q.iter().zip(p).enumerate() {
        match (a, b) {
            (Sel::Field(x), Sel::Field(y)) if x == y => {}
            (Sel::Elem(x), Sel::Elem(y)) if x == y => {}
            (Sel::Bit(x), Sel::Bit(y)) if x == y => {}
            (Sel::Whole, _) | (_, Sel::Whole) => {}
            (Sel::AnyElem, Sel::Elem(_) | Sel::AnyElem) => {
                var |= i >= root_len || matches!(b, Sel::AnyElem);
            }
            (Sel::Elem(_), Sel::AnyElem) => var = true,
            _ => return None,
        }
    }
    Some(var)
}

/// A group of locations sharing one root.
#[derive(Debug, Default)]
struct Group {
    /// Paths without wildcards, sorted.
    plain: Vec<(Vec<Sel>, u32)>,
    /// Paths with a wildcard.
    wild: Vec<(Vec<Sel>, u32)>,
}

impl Group {
    /// Locations whose path overlaps `q`; `(loc, variable-index)`.
    fn matches(&self, q: &[Sel], root_len: usize, out: &mut Vec<(u32, bool)>) {
        if q.iter().any(is_wild) {
            for (p, l) in self.plain.iter().chain(&self.wild) {
                if let Some(v) = paths_overlap(q, root_len, p) {
                    out.push((*l, v));
                }
            }
            return;
        }
        // Prefixes of q (including q itself).
        for k in 0..=q.len() {
            let pre = &q[..k];
            if let Ok(i) = self.plain.binary_search_by(|(p, _)| p.as_slice().cmp(pre)) {
                out.push((self.plain[i].1, false));
            }
        }
        // Strict extensions of q are contiguous right after q in the sorted order.
        let start = self.plain.partition_point(|(p, _)| p.as_slice() <= q);
        for (p, l) in &self.plain[start..] {
            if !p.starts_with(q) {
                break;
            }
            out.push((*l, false));
        }
        for (p, l) in &self.wild {
            if let Some(v) = paths_overlap(q, root_len, p) {
                out.push((*l, v));
            }
        }
    }
}

/// Group key: frame and root (absolute roots group by area).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum GroupKey {
    Root(Option<u32>, Root),
    Abs(String),
    Top,
}

fn group_key(k: &StoreKey) -> GroupKey {
    match &k.loc.root {
        Root::Abs { area, .. } => GroupKey::Abs(area.clone()),
        Root::Pseudo {
            kind: lp_ir::PseudoKind::Top | lp_ir::PseudoKind::Unresolved,
            ..
        } => GroupKey::Top,
        r => GroupKey::Root(k.frame, r.clone()),
    }
}

/// An instance root: storage that holds one instance of an FB type.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct InstRoot {
    /// Root.
    pub root: Root,
    /// Path to the instance (an array of instances ends with `AnyElem`).
    pub path: Vec<Sel>,
}

/// Maximum nesting followed when expanding `InstT(F)` to instance paths.
const MAX_EXPAND_DEPTH: usize = 32;

struct Expander<'a> {
    groups: &'a BTreeMap<GroupKey, Group>,
    roots: &'a BTreeMap<Sik, Vec<InstRoot>>,
}

impl Expander<'_> {
    /// Locations overlapping `InstT(fb).p` through instance roots of `fb`:
    /// `(loc, variable-index, merged)`.
    fn expand(
        &self,
        fb: &Sik,
        p: &[Sel],
        root_len: usize,
        depth: usize,
        merged: bool,
        out: &mut Vec<(u32, bool, bool)>,
    ) {
        if depth > MAX_EXPAND_DEPTH {
            return;
        }
        let Some(roots) = self.roots.get(fb) else {
            return;
        };
        let merged = merged || roots.len() >= 2;
        for r in roots {
            let mut q = r.path.clone();
            q.extend(p.iter().cloned());
            let rl = r.path.len() + root_len;
            let mut hits = Vec::new();
            if let Some(g) = self.groups.get(&GroupKey::Root(None, r.root.clone())) {
                g.matches(&q, rl, &mut hits);
            }
            out.extend(hits.into_iter().map(|(l, v)| (l, v, merged)));
            if let Root::InstT { fb: inner } = &r.root {
                self.expand(inner, &q, rl, depth + 1, merged, out);
            }
        }
    }
}

/// Computes the overlap and cover relations (IR-16, IR-17).
#[allow(
    clippy::too_many_lines,
    reason = "structural, instance and absolute overlap in one pass"
)]
pub(crate) fn compute(
    table: &LocTable,
    inst_roots: &BTreeMap<Sik, Vec<InstRoot>>,
    flags: &mut FlagTable,
) -> Overlaps {
    let n = table.len();
    let mut groups: BTreeMap<GroupKey, Group> = BTreeMap::new();
    let mut abs: BTreeMap<String, Vec<(u64, u64, u32)>> = BTreeMap::new();
    let mut tags_by_area: BTreeMap<String, Vec<(u64, u64, u32)>> = BTreeMap::new();
    let mut tags_unknown: Vec<u32> = Vec::new();
    for (i, k) in table.iter() {
        let gk = group_key(k);
        if let GroupKey::Abs(area) = &gk {
            if let Root::Abs {
                bit_offset,
                bit_width,
                ..
            } = &k.loc.root
            {
                let end = bit_offset.saturating_add(u64::from((*bit_width).max(1)));
                abs.entry(area.clone())
                    .or_default()
                    .push((*bit_offset, end, i));
            }
            continue;
        }
        let g = groups.entry(gk).or_default();
        if k.loc.path.iter().any(is_wild) {
            g.wild.push((k.loc.path.clone(), i));
        } else {
            g.plain.push((k.loc.path.clone(), i));
        }
        if let Some(info) = table.info(i) {
            match &info.tag_addr {
                TagAddr::Known { area, off, width } => {
                    let end = off.saturating_add(u64::from((*width).max(1)));
                    tags_by_area
                        .entry(area.clone())
                        .or_default()
                        .push((*off, end, i));
                }
                TagAddr::Unknown => tags_unknown.push(i),
                TagAddr::None => {}
            }
        }
    }
    for g in groups.values_mut() {
        g.plain.sort();
    }

    let var_flag = flags.intern(&Flags::w(WReason::VariableIndex));
    let merged_flag = flags.intern(&Flags::m(MReason::MergedInstances));
    let both_flag =
        flags.intern(&Flags::w(WReason::VariableIndex).union(&Flags::m(MReason::MergedInstances)));
    let unknown_addr = flags.intern(&Flags::w(WReason::UnknownAddress));
    let flag_of = |var: bool, merged: bool| match (var, merged) {
        (false, false) => 0,
        (true, false) => var_flag,
        (false, true) => merged_flag,
        (true, true) => both_flag,
    };

    let mut lists: Vec<BTreeMap<u32, u32>> = vec![BTreeMap::new(); n];
    let add =
        |lists: &mut Vec<BTreeMap<u32, u32>>, flags: &mut FlagTable, a: u32, b: u32, f: u32| {
            for (x, y) in [(a, b), (b, a)] {
                if let Some(m) = lists.get_mut(x as usize) {
                    let e = m.entry(y).or_insert(f);
                    if *e != f {
                        // Keep the less flagged overlap: an unflagged structural overlap wins over
                        // a flagged one between the same pair (both exist; the precise one is
                        // the true relation).
                        if f == 0 || *e == 0 {
                            *e = 0;
                        } else {
                            *e = flags.union(*e, f);
                        }
                    }
                }
            }
        };

    // Structural overlap within each group, and InstT expansion.
    let ex = Expander {
        groups: &groups,
        roots: inst_roots,
    };
    for (gk, g) in &groups {
        if matches!(gk, GroupKey::Top) {
            continue;
        }
        for (p, l) in g.plain.iter().chain(&g.wild) {
            let mut hits = Vec::new();
            g.matches(p, 0, &mut hits);
            for (m, v) in hits {
                add(&mut lists, flags, *l, m, flag_of(v, false));
            }
            if let GroupKey::Root(None, Root::InstT { fb }) = gk {
                let mut ext = Vec::new();
                ex.expand(fb, p, 0, 0, false, &mut ext);
                for (m, v, merged) in ext {
                    add(&mut lists, flags, *l, m, flag_of(v, merged));
                }
            }
        }
    }
    // Absolute accesses: by bit range, with tags of known address, and with every tag of
    // unknown address (widened).
    for (area, accs) in &abs {
        for &(s, e, l) in accs {
            for &(s2, e2, m) in accs {
                if s < e2 && s2 < e {
                    add(&mut lists, flags, l, m, 0);
                }
            }
            for &(s2, e2, m) in tags_by_area.get(area).map_or(&[][..], Vec::as_slice) {
                if s < e2 && s2 < e {
                    add(&mut lists, flags, l, m, 0);
                }
            }
            for &m in &tags_unknown {
                add(&mut lists, flags, l, m, unknown_addr);
            }
        }
    }
    let mut out_lists: Vec<Vec<(u32, u32)>> =
        lists.into_iter().map(|m| m.into_iter().collect()).collect();
    for (i, l) in out_lists.iter_mut().enumerate() {
        let i = u32::try_from(i).unwrap_or(u32::MAX);
        if !l.iter().any(|(x, _)| *x == i) {
            l.push((i, 0));
            l.sort_unstable();
        }
    }

    // Covers: l and its extensions in the same group (only for paths without wildcards).
    let mut covers: Vec<Vec<u32>> = vec![Vec::new(); n];
    for (gk, g) in &groups {
        if matches!(gk, GroupKey::Top) {
            continue;
        }
        for (idx, (p, l)) in g.plain.iter().enumerate() {
            let mut c = vec![*l];
            for (p2, l2) in &g.plain[idx + 1..] {
                if !p2.starts_with(p) {
                    break;
                }
                c.push(*l2);
            }
            for (p2, l2) in &g.wild {
                if p2.starts_with(p) {
                    c.push(*l2);
                }
            }
            c.sort_unstable();
            if let Some(slot) = covers.get_mut(*l as usize) {
                *slot = c;
            }
        }
    }
    for accs in abs.values() {
        for &(_, _, l) in accs {
            if let Some(slot) = covers.get_mut(l as usize) {
                *slot = vec![l];
            }
        }
    }
    Overlaps {
        lists: out_lists,
        covers,
    }
}

/// Instance roots of every user FB type, from the unit interfaces (IR §4.9, `lp-model` LM-07):
/// instance DBs, FB-typed members of global DBs and FB-typed members of FBs (`InstT`), and
/// AOI-typed tags (L5X).
pub(crate) fn instance_roots(
    units: &BTreeMap<Sik, lp_ir::Unit>,
    model: &lp_model::ProjectModel,
) -> BTreeMap<Sik, Vec<InstRoot>> {
    let mut out: BTreeMap<Sik, BTreeSet<InstRoot>> = BTreeMap::new();
    for (db, fb) in &model.aliases.instance_dbs {
        out.entry(fb.clone()).or_default().insert(InstRoot {
            root: Root::Db { sik: db.clone() },
            path: Vec::new(),
        });
    }
    for (sik, u) in units {
        let root = match u.kind {
            lp_ir::UnitKind::GlobalDb => Root::Db { sik: sik.clone() },
            lp_ir::UnitKind::Fb | lp_ir::UnitKind::Aoi => Root::InstT { fb: sik.clone() },
            _ => continue,
        };
        for d in &u.interface {
            let member = matches!(u.kind, lp_ir::UnitKind::GlobalDb)
                || lp_model::types::is_instance_member(d.scope);
            if !member {
                continue;
            }
            let Some(fb) = model.types.instance_fb(&d.ty) else {
                continue;
            };
            let mut path = vec![Sel::Field(d.name.clone())];
            if matches!(d.ty, lp_ir::Type::Array { .. }) {
                path.push(Sel::AnyElem);
            }
            out.entry(fb.clone()).or_default().insert(InstRoot {
                root: root.clone(),
                path,
            });
        }
    }
    // Tags typed with an AOI (L5X instance tags, `lp-l5x` L5-18): controller and program
    // tags are the instance storage of the AOI.
    if let Some(dev) = model.project.devices.get(&model.device) {
        for (sik, d) in &dev.tags {
            let Some(fb) = model.types.instance_fb(&d.ty) else {
                continue;
            };
            let path = if matches!(d.ty, lp_ir::Type::Array { .. }) {
                vec![Sel::AnyElem]
            } else {
                Vec::new()
            };
            out.entry(fb.clone()).or_default().insert(InstRoot {
                root: Root::Decl { sik: sik.clone() },
                path,
            });
        }
    }
    out.into_iter()
        .map(|(k, v)| (k, v.into_iter().collect()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(s: &str) -> Sel {
        Sel::Field(s.to_owned())
    }

    #[test]
    fn structural_overlap_rules() {
        assert_eq!(paths_overlap(&[f("a")], 0, &[f("a"), f("b")]), Some(false));
        assert_eq!(paths_overlap(&[f("a"), f("c")], 0, &[f("a"), f("b")]), None);
        assert_eq!(
            paths_overlap(&[Sel::AnyElem], 0, &[Sel::Elem(vec![3])]),
            Some(true)
        );
        assert_eq!(
            paths_overlap(&[Sel::AnyElem], 1, &[Sel::Elem(vec![3])]),
            Some(false)
        );
        assert_eq!(
            paths_overlap(&[Sel::Elem(vec![2])], 0, &[Sel::Elem(vec![3])]),
            None
        );
        assert_eq!(paths_overlap(&[Sel::Bit(1)], 0, &[Sel::Bit(2)]), None);
        assert_eq!(paths_overlap(&[Sel::Whole], 0, &[f("x")]), Some(false));
    }

    fn table(paths: &[Vec<Sel>]) -> LocTable {
        let mut t = LocTable::default();
        for p in paths {
            let key = StoreKey {
                frame: None,
                loc: Location {
                    root: Root::Local {
                        name: "g".to_owned(),
                    },
                    path: p.clone(),
                },
            };
            t.intern(key, |_| LocInfo {
                persistent: true,
                io: IoClass::None,
                ext: ExtClass::No,
                safety: SafetyClass::Standard,
                is_tag: false,
                tag_addr: TagAddr::None,
                formal: None,
                display: String::new(),
            });
        }
        t
    }

    /// G-23: pieces are the plain element locations under the wildcard; containers, other
    /// wildcards, two `AnyElem`, `Whole` and more than `MAX_PIECES` pieces are left out.
    #[test]
    fn pieces_of_a_variable_index_location() {
        let e = |i: i64| Sel::Elem(vec![i]);
        let t = table(&[
            vec![f("arr"), Sel::AnyElem],             // 0 W
            vec![f("arr"), e(1)],                     // 1 piece
            vec![f("arr"), e(4), f("x")],             // 2 piece (inside an element)
            vec![f("arr")],                           // 3 container
            vec![f("arr"), Sel::AnyElem, f("x")],     // 4 W' = arr[*].x
            vec![f("arr"), e(5), f("y")],             // 5 piece of 0, not of 4
            vec![f("m"), Sel::AnyElem, Sel::AnyElem], // 6 two wildcards
            vec![f("m"), e(1), e(2)],                 // 7
            vec![f("w"), Sel::Whole],                 // 8 Whole
            vec![f("w"), e(1)],                       // 9
        ]);
        let cand: BTreeSet<u32> = (0..10).collect();
        let p = pieces(&t, &cand);
        assert_eq!(p.get(&0), Some(&vec![1, 2, 5]));
        assert_eq!(
            p.get(&4),
            Some(&vec![1, 2]),
            "arr[1] overlaps arr[*].x; arr[5].y does not"
        );
        assert!(!p.contains_key(&6) && !p.contains_key(&8) && !p.contains_key(&3));
        // Not a candidate: not expanded.
        let only: BTreeSet<u32> = [4].into_iter().collect();
        assert!(!pieces(&t, &only).contains_key(&0));
        // Above the cap: not expanded.
        let mut many = vec![vec![f("a"), Sel::AnyElem]];
        for i in 0..=i64::try_from(MAX_PIECES).unwrap() {
            many.push(vec![f("a"), e(i)]);
        }
        let t = table(&many);
        assert!(pieces(&t, &[0].into_iter().collect()).is_empty());
    }

    /// G-23: only the (W, piece) pairs leave the relation used to build edges.
    #[test]
    fn without_pieces_drops_only_the_pairs() {
        let ov = Overlaps {
            lists: vec![
                vec![(0, 0), (1, 7), (2, 0)],
                vec![(0, 7), (1, 0)],
                vec![(0, 0), (2, 0)],
            ],
            covers: vec![vec![0], vec![1], vec![2]],
        };
        let p: BTreeMap<u32, Vec<u32>> = [(0, vec![1])].into_iter().collect();
        let r = ov.without_pieces(&p);
        assert_eq!(r.of(0), &[(0, 0), (2, 0)]);
        assert_eq!(r.of(1), &[(1, 0)]);
        assert_eq!(r.of(2), ov.of(2));
        assert_eq!(r.covers(1), ov.covers(1));
    }
}
