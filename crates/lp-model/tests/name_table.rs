//! The two-layer `NameTable` (LM-24) against two oracles: the single-layer table as it was
//! before LM-24 (copied verbatim below, `old::NameTable`) and a brute-force reading of the
//! matching rule in `scope.rs` (`spec_*`). Random sequences of inserts, clones and drops are
//! applied to both tables in lock step; after every step every observable answer must agree:
//! `insert` outcome, `lookup` (exact, folded, ambiguous, missing), `by_sik`, `iter`, `len`,
//! `is_empty`, equality between any two live tables, and the `Debug` text. The shadowing front
//! layer (LM-25, `NameTable::layered`) is checked the same way: `layered(front, back)` must
//! answer like the old table filled with `front`'s entries and then `back`'s, before and after
//! further inserts and clones, also when `back` is itself layered.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests"
)]

use lp_ir::{Sik, Type};
use lp_model::scope::{
    GlobalKind, GlobalScope, GlobalSymbol, InsertOutcome, Lookup, NameTable, Named, fold_key,
};
use proptest::prelude::*;

/// An entry with a serial number, so two entries of the same name and SIK stay distinguishable.
#[derive(Debug, Clone, PartialEq, Eq)]
struct E {
    name: String,
    sik: Option<Sik>,
    serial: u32,
}

impl Named for E {
    fn name(&self) -> &str {
        &self.name
    }
    fn sik(&self) -> Option<&Sik> {
        self.sik.as_ref()
    }
}

/// The table before LM-24, verbatim apart from the module path (the oracle).
mod old {
    use std::collections::BTreeMap;

    use lp_ir::Sik;
    use lp_model::scope::{InsertOutcome, Lookup, Named, fold_key};

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct NameTable<T> {
        entries: Vec<T>,
        exact: BTreeMap<String, usize>,
        folded: BTreeMap<String, Vec<usize>>,
        siks: BTreeMap<Sik, usize>,
    }

    impl<T> Default for NameTable<T> {
        fn default() -> Self {
            Self {
                entries: Vec::new(),
                exact: BTreeMap::new(),
                folded: BTreeMap::new(),
                siks: BTreeMap::new(),
            }
        }
    }

    impl<T: Named> NameTable<T> {
        pub fn insert(&mut self, entry: T) -> InsertOutcome {
            let name = entry.name().to_owned();
            let index = self.entries.len();
            if let Some(sik) = entry.sik() {
                self.siks.entry(sik.clone()).or_insert(index);
            }
            if self.exact.contains_key(&name) {
                self.entries.push(entry);
                return InsertOutcome::Duplicate;
            }
            self.entries.push(entry);
            self.exact.insert(name.clone(), index);
            let slot = self.folded.entry(fold_key(&name)).or_default();
            slot.push(index);
            if slot.len() > 1 {
                InsertOutcome::FoldedClash
            } else {
                InsertOutcome::New
            }
        }

        pub fn lookup(&self, name: &str) -> Lookup<'_, T> {
            if let Some(&i) = self.exact.get(name) {
                return self.entries.get(i).map_or(Lookup::Missing, Lookup::Exact);
            }
            match self.folded.get(&fold_key(name)).map(Vec::as_slice) {
                Some([i]) => self.entries.get(*i).map_or(Lookup::Missing, Lookup::Folded),
                Some([_, _, ..]) => Lookup::Ambiguous,
                _ => Lookup::Missing,
            }
        }

        pub fn by_sik(&self, sik: &Sik) -> Option<&T> {
            self.siks.get(sik).and_then(|&i| self.entries.get(i))
        }

        pub fn iter(&self) -> impl Iterator<Item = &T> {
            self.entries.iter()
        }

        pub fn len(&self) -> usize {
            self.entries.len()
        }

        pub fn is_empty(&self) -> bool {
            self.entries.is_empty()
        }
    }
}

/// Brute-force reading of the rule: exact first; else the distinct spellings equal after
/// folding (each represented by its first entry); one is `Folded`, several are `Ambiguous`.
fn spec_lookup<'a>(entries: &[&'a E], name: &str) -> Lookup<'a, E> {
    if let Some(e) = entries.iter().find(|e| e.name == name) {
        return Lookup::Exact(e);
    }
    let mut firsts: Vec<&E> = Vec::new();
    for e in entries {
        if fold_key(&e.name) == fold_key(name) && !firsts.iter().any(|f| f.name == e.name) {
            firsts.push(e);
        }
    }
    match firsts.as_slice() {
        [one] => Lookup::Folded(one),
        [] => Lookup::Missing,
        _ => Lookup::Ambiguous,
    }
}

fn spec_outcome(before: &[&E], name: &str) -> InsertOutcome {
    if before.iter().any(|e| e.name == name) {
        return InsertOutcome::Duplicate;
    }
    let clash = before.iter().any(|e| fold_key(&e.name) == fold_key(name));
    if clash {
        InsertOutcome::FoldedClash
    } else {
        InsertOutcome::New
    }
}

/// Spellings: case variants, a dotted name, non-ASCII letters (folding is ASCII-only).
const NAMES: [&str; 11] = [
    "a", "A", "b", "B", "ab", "Ab", "AB", "\u{c4}x", "\u{e4}x", "\u{c4}X", "Ns.a",
];

fn sik(i: u8) -> Sik {
    Sik::siemens_unit(&Sik::device("d"), "", &format!("s{i}"))
}

#[derive(Debug, Clone)]
enum Op {
    /// Insert into table `h`: name index, SIK index (4 = none).
    Insert(usize, usize, u8),
    /// Clone table `h` (the per-file copy of a scope).
    Clone(usize),
    /// Drop table `h` (makes a shared base unique again).
    Drop(usize),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        6 => (any::<usize>(), 0..NAMES.len(), 0u8..5).prop_map(|(h, n, s)| Op::Insert(h, n, s)),
        1 => any::<usize>().prop_map(Op::Clone),
        1 => any::<usize>().prop_map(Op::Drop),
    ]
}

fn check(new: &NameTable<E>, old: &old::NameTable<E>) {
    let entries: Vec<&E> = old.iter().collect();
    assert_eq!(new.iter().collect::<Vec<_>>(), entries);
    assert_eq!(new.len(), old.len());
    assert_eq!(new.is_empty(), old.is_empty());
    for name in NAMES.iter().copied().chain(["ns.A", "\u{e4}X", "zz", ""]) {
        assert_eq!(new.lookup(name), old.lookup(name), "lookup {name:?}");
        assert_eq!(
            new.lookup(name),
            spec_lookup(&entries, name),
            "spec {name:?}"
        );
    }
    for i in 0..5 {
        let k = sik(i);
        assert_eq!(new.by_sik(&k), old.by_sik(&k));
        assert_eq!(
            new.by_sik(&k),
            entries.iter().copied().find(|e| e.sik.as_ref() == Some(&k))
        );
    }
    assert_eq!(format!("{new:?}"), format!("{old:?}"));
    assert_eq!(format!("{new:#?}"), format!("{old:#?}"));
    // LM-26: every entry of one folded name, duplicates included, in order.
    for name in NAMES.iter().copied().chain(["zz"]) {
        let key = fold_key(name);
        let want: Vec<&E> = entries
            .iter()
            .copied()
            .filter(|e| fold_key(&e.name) == key)
            .collect();
        assert_eq!(
            new.with_folded_key(&key).collect::<Vec<_>>(),
            want,
            "{key:?}"
        );
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, ..ProptestConfig::default() })]

    #[test]
    fn two_layers_answer_like_one(ops in proptest::collection::vec(op(), 0..60)) {
        let mut tables: Vec<(NameTable<E>, old::NameTable<E>)> =
            vec![(NameTable::new(), old::NameTable::default())];
        for (serial, op) in (0u32..).zip(ops) {
            match op {
                Op::Insert(h, n, s) => {
                    let i = h % tables.len();
                    let (new, old) = &mut tables[i];
                    let e = E {
                        name: NAMES[n].to_owned(),
                        sik: (s < 4).then(|| sik(s)),
                        serial,
                    };
                    let before: Vec<E> = old.iter().cloned().collect();
                    let refs: Vec<&E> = before.iter().collect();
                    let expected = spec_outcome(&refs, &e.name);
                    let o = old.insert(e.clone());
                    prop_assert_eq!(new.insert(e), o);
                    prop_assert_eq!(o, expected);
                }
                Op::Clone(h) => {
                    let (new, old) = &tables[h % tables.len()];
                    let pair = (new.clone(), old.clone());
                    tables.push(pair);
                }
                Op::Drop(h) => {
                    if tables.len() > 1 {
                        let i = h % tables.len();
                        tables.remove(i);
                    }
                }
            }
            for (new, old) in &tables {
                check(new, old);
            }
            for (a, oa) in &tables {
                for (b, ob) in &tables {
                    prop_assert_eq!(a == b, oa == ob);
                }
            }
        }
    }
}

/// Builds a table pair from inserts and clones (the clones share a base, as a project scope
/// and its per-file copies do); returns the last table.
fn build(ops: &[(usize, usize, u8, bool)], serial: &mut u32) -> (NameTable<E>, old::NameTable<E>) {
    let mut tables: Vec<(NameTable<E>, old::NameTable<E>)> =
        vec![(NameTable::new(), old::NameTable::default())];
    for &(h, n, s, clone) in ops {
        let i = h % tables.len();
        if clone {
            let (new, old) = &tables[i];
            let pair = (new.clone(), old.clone());
            tables.push(pair);
            continue;
        }
        let (new, old) = &mut tables[i];
        let e = E {
            name: NAMES[n].to_owned(),
            sik: (s < 4).then(|| sik(s)),
            serial: *serial,
        };
        *serial += 1;
        let o = old.insert(e.clone());
        assert_eq!(new.insert(e), o);
    }
    tables.pop().unwrap()
}

fn build_ops() -> impl Strategy<Value = Vec<(usize, usize, u8, bool)>> {
    proptest::collection::vec(
        (
            any::<usize>(),
            0..NAMES.len(),
            0u8..5,
            prop::bool::weighted(0.15),
        ),
        0..14,
    )
}

/// The old table filled with `a`'s entries, then `b`'s.
fn flat_of(a: &old::NameTable<E>, b: &old::NameTable<E>) -> old::NameTable<E> {
    let mut t = old::NameTable::default();
    for e in a.iter().chain(b.iter()) {
        t.insert(e.clone());
    }
    t
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, ..ProptestConfig::default() })]

    #[test]
    fn a_front_layer_answers_like_one(
        back_ops in build_ops(),
        mid_ops in build_ops(),
        front_ops in build_ops(),
        nested in any::<bool>(),
        after in proptest::collection::vec((0..NAMES.len(), 0u8..5, prop::bool::weighted(0.2)), 0..8),
    ) {
        let mut serial = 0;
        let (back, back_old) = build(&back_ops, &mut serial);
        let back_before = format!("{back:?}");
        // `back` may itself be a layered table (a front over a shared base).
        let (back, back_old) = if nested {
            let (mid, mid_old) = build(&mid_ops, &mut serial);
            (NameTable::layered(mid, &back), flat_of(&mid_old, &back_old))
        } else {
            (back, back_old)
        };
        check(&back, &back_old);
        let (front, front_old) = build(&front_ops, &mut serial);
        let mut t = NameTable::layered(front, &back);
        let mut t_old = flat_of(&front_old, &back_old);
        check(&t, &t_old);
        prop_assert_eq!(t == back, t_old == back_old);
        // Later inserts and clones answer like the flat table too; `back` never changes.
        let mut copies = Vec::new();
        for (n, s, clone) in after {
            if clone {
                copies.push((t.clone(), t_old.clone()));
                continue;
            }
            let e = E { name: NAMES[n].to_owned(), sik: (s < 4).then(|| sik(s)), serial };
            serial += 1;
            let o = t_old.insert(e.clone());
            prop_assert_eq!(t.insert(e), o);
            check(&t, &t_old);
        }
        for (c, c_old) in &copies {
            check(c, c_old);
        }
        check(&back, &back_old);
        if !nested {
            prop_assert_eq!(format!("{back:?}"), back_before);
        }
    }
}

fn tag(name: &str, s: u8) -> GlobalSymbol {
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

/// The per-file copy of a project scope (`lp-simaticml` SM-17): what the copy adds shadows,
/// clashes and duplicates exactly as in one flat table, and the original never changes.
#[test]
fn a_copy_adds_on_top_without_touching_the_original() {
    let mut ext = GlobalScope::new();
    ext.tags.insert(tag("Motor", 0));
    ext.tags.insert(tag("Pump", 1));
    let before = format!("{ext:?}");

    let mut file = ext.clone();
    // Same spelling, other SIK: a duplicate, the project's entry keeps answering.
    assert_eq!(file.tags.insert(tag("Motor", 2)), InsertOutcome::Duplicate);
    assert!(matches!(file.tags.lookup("Motor"), Lookup::Exact(s) if s.sik == sik(0)));
    // ... but its SIK is new, so by_sik finds the copy's entry.
    assert_eq!(
        file.tags.by_sik(&sik(2)).map(|s| s.sik.clone()),
        Some(sik(2))
    );
    // Another case of a project name: both exact spellings resolve, a third is ambiguous.
    assert_eq!(file.tags.insert(tag("PUMP", 3)), InsertOutcome::FoldedClash);
    assert!(matches!(file.tags.lookup("PUMP"), Lookup::Exact(s) if s.sik == sik(3)));
    assert!(matches!(file.tags.lookup("Pump"), Lookup::Exact(s) if s.sik == sik(1)));
    assert_eq!(file.tags.lookup("pump"), Lookup::Ambiguous);
    // A folded match only in the copy.
    assert_eq!(file.tags.insert(tag("Valve", 4)), InsertOutcome::New);
    assert!(matches!(file.tags.lookup("VALVE"), Lookup::Folded(s) if s.sik == sik(4)));
    assert_eq!(file.tags.len(), 5);
    let names: Vec<&str> = file.tags.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Motor", "Pump", "Motor", "PUMP", "Valve"]);

    // The original is unchanged and still answers as before.
    assert_eq!(format!("{ext:?}"), before);
    assert_eq!(ext.tags.len(), 2);
    assert!(matches!(ext.tags.lookup("pump"), Lookup::Folded(s) if s.sik == sik(1)));
    assert_eq!(ext.tags.lookup("Valve"), Lookup::Missing);

    // Equality is by content, whatever the layers: a flat table with the same entries is equal.
    let mut flat = GlobalScope::new();
    for t in ["Motor", "Pump"] {
        let s = file.tags.lookup(t).found().unwrap().clone();
        flat.tags.insert(s);
    }
    flat.tags.insert(tag("Motor", 2));
    flat.tags.insert(tag("PUMP", 3));
    flat.tags.insert(tag("Valve", 4));
    assert_eq!(flat, file);
    assert_eq!(format!("{flat:?}"), format!("{file:?}"));
    drop(ext);
    // Once the copy owns its base alone, new entries go into one layer; answers stay the same.
    file.tags.insert(tag("valve", 0));
    flat.tags.insert(tag("valve", 0));
    assert_eq!(flat, file);
    assert_eq!(format!("{flat:?}"), format!("{file:?}"));
    assert_eq!(file.tags.lookup("VALVE"), Lookup::Ambiguous);
}

/// `GlobalScope::block_in` (namespaces, L-17) over a copy with blocks in both layers.
#[test]
fn namespaced_lookup_sees_both_layers() {
    let block = |name: &str, s: u8| GlobalSymbol {
        name: name.to_owned(),
        sik: sik(s),
        kind: GlobalKind::Block {
            kind: lp_ir::UnitKind::Fb,
            members: Vec::new(),
        },
    };
    let mut ext = GlobalScope::new();
    ext.blocks.insert(block("Fb", 0));
    let mut file = ext.clone();
    // Only the root `Fb` exists: a plain name inside `Ns` resolves to it.
    assert_eq!(
        file.block_in(Some("Ns"), "Fb").map(|s| s.sik.clone()),
        Some(sik(0))
    );
    // The copy adds `Ns.Fb`: now both sides exist and the plain name is ambiguous.
    file.blocks.insert(block("Ns.Fb", 1));
    assert_eq!(file.block_in(Some("Ns"), "Fb"), None);
    assert_eq!(
        file.block_in(None, "Ns.Fb").map(|s| s.sik.clone()),
        Some(sik(1))
    );
    // The original still resolves the plain name to the root block.
    assert_eq!(
        ext.block_in(Some("Ns"), "Fb").map(|s| s.sik.clone()),
        Some(sik(0))
    );
}
