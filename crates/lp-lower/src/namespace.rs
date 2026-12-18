//! SIMATIC SD / SCL namespaces: how a namespaced unit is named in a [`GlobalScope`] and how a
//! name written inside a namespace is resolved (`DESIGN_NOTES.md` L-17).
//!
//! The vendor rules are UNVERIFIED (no SD or SCL specification was read). What is observed in
//! public sources (`sparkz/TIA_MCP`, 2026-12-15): declarations are wrapped in
//! `NAMESPACE Unit.Part … END_NAMESPACE`; references to another block of the same namespace are
//! written either plainly (`"Fb"`) or fully qualified (`"Unit.Part.Fb"`); SimaticML exports of
//! such blocks carry `<Namespace>Unit.Part</Namespace>` next to the plain `<Name>` and write
//! global instances as one component `Unit.Part.Instance`.
//!
//! The rules are chosen so that a namespace mismatch can never merge two different symbols:
//! - a unit `X` in namespace `N` is registered under its qualified name `N.X` (root units under
//!   `X`), so two units `X` in different namespaces stay apart;
//! - inside namespace `N`, a name `R` without a `.` may mean `N.R` or the root `R`. If only one
//!   of the two exists it is used; if both exist the lookup is [`Lookup::Ambiguous`]
//!   (unresolved and widened by the caller). Parent namespaces are not searched, and a partly
//!   qualified name (`Part.R` written inside `Unit`) is not completed;
//! - a name with a `.` is looked up as written (fully qualified or a root name that contains a
//!   dot). If two different symbols are registered under that name (a root `"A.B"` and `B` in
//!   namespace `A`), the lookup is ambiguous;
//! - global variables (tags) have no namespace: a tag is found only from the root side.

use lp_ir::Unit;
use lp_model::scope::{GlobalScope, GlobalSymbol, InsertOutcome, Lookup, NameTable, fold_key};

/// Separator between namespace segments and between a namespace and a name.
pub const SEPARATOR: char = '.';

/// `name` qualified by `namespace` (`Unit.Part.name`); `name` itself for the root namespace.
pub fn qualified(namespace: &str, name: &str) -> String {
    if namespace.is_empty() {
        name.to_owned()
    } else {
        format!("{namespace}{SEPARATOR}{name}")
    }
}

/// The name under which `unit` is registered in a [`GlobalScope`].
pub fn registered_name(unit: &Unit) -> String {
    qualified(unit.namespace.as_deref().unwrap_or(""), &unit.name)
}

/// Adds the global symbol of a lowered unit under [`registered_name`]. Use this instead of
/// [`GlobalScope::add_unit`], which registers the plain name and would merge two units of the
/// same name in different namespaces.
pub fn register_unit(scope: &mut GlobalScope, unit: &Unit) -> InsertOutcome {
    let name = registered_name(unit);
    if name == unit.name {
        return scope.add_unit(unit);
    }
    // `add_unit` reads only the key, kind, name, interface and attributes.
    let mut renamed = Unit::new(unit.sik.clone(), unit.kind, name);
    renamed.interface.clone_from(&unit.interface);
    renamed.attributes.clone_from(&unit.attributes);
    scope.add_unit(&renamed)
}

#[derive(Debug, Clone, Copy)]
enum Table {
    Blocks,
    Types,
    Tags,
}

fn table(scope: &GlobalScope, t: Table) -> &NameTable<GlobalSymbol> {
    match t {
        Table::Blocks => &scope.blocks,
        Table::Types => &scope.types,
        Table::Tags => &scope.tags,
    }
}

/// Which side a plain name inside a namespace denotes.
enum Side {
    Root,
    Inner(String),
    Ambiguous,
}

/// Global names as seen from one namespace (see the module documentation). Scopes are searched
/// in order; the first that knows a name answers (a file's own symbols before other files').
#[derive(Debug)]
pub struct NamespacedScope<'s> {
    scopes: Vec<&'s GlobalScope>,
    namespace: String,
}

impl<'s> NamespacedScope<'s> {
    /// A view of `scopes` from `namespace` (`""` for the root namespace).
    pub fn new(scopes: Vec<&'s GlobalScope>, namespace: &str) -> Self {
        Self {
            scopes,
            namespace: namespace.to_owned(),
        }
    }

    /// The namespace names are resolved from.
    pub fn namespace(&self) -> &str {
        &self.namespace
    }

    /// A code block or data block.
    pub fn block(&self, name: &str) -> Lookup<'s, GlobalSymbol> {
        self.lookup(Table::Blocks, name)
    }

    /// A user data type.
    pub fn ty(&self, name: &str) -> Lookup<'s, GlobalSymbol> {
        self.lookup(Table::Types, name)
    }

    /// A global variable (tags have no namespace).
    pub fn tag(&self, name: &str) -> Lookup<'s, GlobalSymbol> {
        self.lookup(Table::Tags, name)
    }

    fn lookup(&self, t: Table, name: &str) -> Lookup<'s, GlobalSymbol> {
        match self.side(name) {
            Side::Root => self.raw(t, name),
            Side::Inner(q) => match t {
                Table::Tags => Lookup::Missing,
                _ => self.raw(t, &q),
            },
            Side::Ambiguous => Lookup::Ambiguous,
        }
    }

    fn side(&self, name: &str) -> Side {
        if self.namespace.is_empty() || name.contains(SEPARATOR) {
            return Side::Root;
        }
        let q = qualified(&self.namespace, name);
        let inner = [Table::Blocks, Table::Types]
            .into_iter()
            .any(|t| !matches!(self.raw(t, &q), Lookup::Missing));
        if !inner {
            return Side::Root;
        }
        let root = [Table::Blocks, Table::Types, Table::Tags]
            .into_iter()
            .any(|t| !matches!(self.raw(t, name), Lookup::Missing));
        if root {
            Side::Ambiguous
        } else {
            Side::Inner(q)
        }
    }

    /// Plain lookup in one table: first scope that knows the name; a clashing dotted name is
    /// ambiguous.
    fn raw(&self, t: Table, name: &str) -> Lookup<'s, GlobalSymbol> {
        if name.contains(SEPARATOR) && self.clashes(name) {
            return Lookup::Ambiguous;
        }
        for scope in &self.scopes {
            match table(scope, t).lookup(name) {
                Lookup::Missing => {}
                other => return other,
            }
        }
        Lookup::Missing
    }

    /// `true` if `name` (a dotted name), case-folded, is registered for two or more different
    /// SIKs in any table of any scope (only dotted names can clash through namespaces). Reads
    /// only the entries of that folded name (LM-26 index), not every entry (L-20).
    fn clashes(&self, name: &str) -> bool {
        let key = fold_key(name);
        let mut first = None;
        for scope in &self.scopes {
            for t in [Table::Blocks, Table::Types, Table::Tags] {
                for s in table(scope, t).with_folded_key(&key) {
                    match first {
                        None => first = Some(&s.sik),
                        Some(f) if f != &s.sik => return true,
                        Some(_) => {}
                    }
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use lp_ir::{Sik, UnitKind};
    use lp_model::scope::GlobalKind;
    use proptest::prelude::*;

    use super::*;

    fn unit(ns: &str, name: &str, kind: UnitKind) -> Unit {
        let mut u = Unit::new(Sik::siemens_unit(&Sik::device("d"), ns, name), kind, name);
        if !ns.is_empty() {
            u.namespace = Some(ns.to_owned());
        }
        u
    }

    fn scope(units: &[Unit]) -> GlobalScope {
        let mut g = GlobalScope::new();
        for u in units {
            register_unit(&mut g, u);
        }
        g
    }

    fn sik(l: Lookup<'_, GlobalSymbol>) -> Option<String> {
        l.found().map(|s| s.sik.as_str().to_owned())
    }

    #[test]
    fn same_name_in_two_namespaces_stays_apart() {
        let g = scope(&[
            unit("U", "F", UnitKind::Fb),
            unit("U.Alt", "F", UnitKind::Fb),
        ]);
        assert_eq!(g.blocks.len(), 2);
        let root = NamespacedScope::new(vec![&g], "");
        assert_eq!(sik(root.block("U.F")).as_deref(), Some("dev:d/unit:U::F"));
        assert_eq!(
            sik(root.block("U.Alt.F")).as_deref(),
            Some("dev:d/unit:U%2EAlt::F")
        );
        assert_eq!(root.block("F"), Lookup::Missing);
        let alt = NamespacedScope::new(vec![&g], "U.Alt");
        assert_eq!(
            sik(alt.block("F")).as_deref(),
            Some("dev:d/unit:U%2EAlt::F")
        );
        // Parent namespaces are not searched; partial paths are not completed.
        let other = NamespacedScope::new(vec![&g], "U.Other");
        assert_eq!(other.block("F"), Lookup::Missing);
        let u = NamespacedScope::new(vec![&g], "U");
        assert_eq!(u.block("Alt.F"), Lookup::Missing);
    }

    #[test]
    fn inner_and_root_candidates_are_ambiguous() {
        let g = scope(&[unit("N", "F", UnitKind::Fb), unit("", "F", UnitKind::Fc)]);
        let n = NamespacedScope::new(vec![&g], "N");
        assert_eq!(n.block("F"), Lookup::Ambiguous);
        assert_eq!(n.ty("F"), Lookup::Ambiguous);
        assert_eq!(
            sik(n.block("N.F")).as_deref(),
            Some("dev:d/unit:N::F"),
            "a qualified name is not ambiguous"
        );
        let root = NamespacedScope::new(vec![&g], "");
        assert_eq!(sik(root.block("F")).as_deref(), Some("dev:d/unit:::F"));
    }

    #[test]
    fn a_root_tag_and_a_namespaced_block_are_ambiguous() {
        let mut g = scope(&[unit("N", "X", UnitKind::GlobalDb)]);
        let d = lp_ir::Declaration::new(
            "X",
            lp_ir::Scope::GlobalTag,
            lp_ir::Type::elementary("Bool"),
        );
        g.add_tag(Sik::tag(&Sik::device("d"), "X"), &d);
        let n = NamespacedScope::new(vec![&g], "N");
        assert_eq!(n.tag("X"), Lookup::Ambiguous);
        assert_eq!(n.block("X"), Lookup::Ambiguous);
        let only_db = scope(&[unit("N", "X", UnitKind::GlobalDb)]);
        let n = NamespacedScope::new(vec![&only_db], "N");
        assert_eq!(n.tag("X"), Lookup::Missing);
        assert!(n.block("X").found().is_some());
    }

    #[test]
    fn a_dotted_root_name_clashing_with_a_qualified_name_is_ambiguous() {
        let file = scope(&[unit("A", "B", UnitKind::Fb)]);
        let ext = scope(&[unit("", "A.B", UnitKind::Fb)]);
        for ns in ["", "A", "C"] {
            let v = NamespacedScope::new(vec![&file, &ext], ns);
            assert_eq!(v.block("A.B"), Lookup::Ambiguous, "from {ns:?}");
            assert_eq!(v.block("a.b"), Lookup::Ambiguous, "folded, from {ns:?}");
        }
        // The same unit seen twice (file and externals) is not a clash.
        let v = NamespacedScope::new(vec![&file, &file], "");
        assert!(v.block("A.B").found().is_some());
    }

    #[test]
    fn root_names_are_unchanged() {
        let g = scope(&[unit("", "Fb", UnitKind::Fb)]);
        let root = NamespacedScope::new(vec![&g], "");
        assert_eq!(sik(root.block("fb")).as_deref(), Some("dev:d/unit:::Fb"));
        let n = NamespacedScope::new(vec![&g], "N");
        assert_eq!(sik(n.block("Fb")).as_deref(), Some("dev:d/unit:::Fb"));
    }

    /// The clash set before L-20 (computed from every entry of every table), the oracle.
    fn old_clashes(scopes: &[&GlobalScope]) -> BTreeSet<String> {
        let mut siks: BTreeMap<String, BTreeSet<&Sik>> = BTreeMap::new();
        for scope in scopes {
            for t in [Table::Blocks, Table::Types, Table::Tags] {
                for s in table(scope, t).iter() {
                    if s.name.contains(SEPARATOR) {
                        siks.entry(fold_key(&s.name)).or_default().insert(&s.sik);
                    }
                }
            }
        }
        siks.into_iter()
            .filter(|(_, s)| s.len() > 1)
            .map(|(n, _)| n)
            .collect()
    }

    const NAMES: [&str; 8] = ["A.B", "a.b", "A.b", "C.D", "B", "A.B.C", "c.d", "X"];

    fn sym(n: usize, s: u8) -> GlobalSymbol {
        GlobalSymbol {
            name: NAMES[n].to_owned(),
            sik: Sik::siemens_unit(&Sik::device("d"), "", &format!("s{s}")),
            kind: GlobalKind::Block {
                kind: UnitKind::Fb,
                members: Vec::new(),
            },
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 512, ..ProptestConfig::default() })]

        /// L-20: the per-name clash test answers like the old clash set, for every dotted
        /// name, with scopes that share a base (a project scope and its per-file copies).
        #[test]
        fn clash_test_equals_the_old_clash_set(
            base in proptest::collection::vec((0..3_usize, 0..NAMES.len(), 0u8..3), 0..10),
            file in proptest::collection::vec((0..3_usize, 0..NAMES.len(), 0u8..3), 0..6),
            front in any::<bool>(),
        ) {
            let fill = |g: &mut GlobalScope, items: &[(usize, usize, u8)]| {
                for &(t, n, s) in items {
                    let table = match t {
                        0 => &mut g.blocks,
                        1 => &mut g.types,
                        _ => &mut g.tags,
                    };
                    table.insert(sym(n, s));
                }
            };
            let mut ext = GlobalScope::new();
            fill(&mut ext, &base);
            let mut own = GlobalScope::new();
            fill(&mut own, &file);
            // The file's view: its own symbols on top of a shared copy, or as a front layer.
            let per_file = if front {
                GlobalScope {
                    blocks: NameTable::layered(own.blocks.clone(), &ext.blocks),
                    types: NameTable::layered(own.types.clone(), &ext.types),
                    tags: NameTable::layered(own.tags.clone(), &ext.tags),
                }
            } else {
                let mut c = ext.clone();
                fill(&mut c, &file);
                c
            };
            for scopes in [vec![&per_file], vec![&own, &ext], vec![&per_file, &ext, &own]] {
                let old = old_clashes(&scopes);
                let v = NamespacedScope::new(scopes.clone(), "");
                for n in NAMES.iter().filter(|n| n.contains(SEPARATOR)) {
                    for name in [n.to_string(), n.to_ascii_uppercase()] {
                        prop_assert_eq!(v.clashes(&name), old.contains(&fold_key(&name)), "{}", name);
                    }
                }
            }
        }
    }
}
