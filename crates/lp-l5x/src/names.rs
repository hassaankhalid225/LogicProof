//! Name resolution of L5X operands (`DESIGN_NOTES.md` L5-11..L5-14).
//!
//! - Inside an AOI, parameters and local tags are the unit's locals (`LocalVariable`).
//! - Elsewhere a name is a program tag or a controller tag; program tags shadow controller
//!   tags of the same name (the per-program scope leaves shadowed controller tags out).
//! - Alias tags are rewritten to their `AliasFor` target before resolution (chains followed,
//!   at most [`MAX_ALIAS_DEPTH`] steps; a cycle leaves the name as written, unresolved).
//! - In a complete controller export a bare name that is no tag, parameter or module tag is
//!   an enumeration value (`MANUAL`, `HIGH` in safety instructions, research/08 §3) and
//!   becomes a constant **only** where the caller allows it ([`Use::Enum`]: a read or
//!   direction-unknown operand of an instruction whose catalogue entry declares enumerated
//!   arguments). Everywhere else (a write, another instruction, an index, a call operand, a
//!   partial export) it stays unresolved, so the access is widened (`DESIGN_NOTES.md` L5-14).
//!   A name reached through an alias is never an enumeration value: an alias names a tag.
//! - L5X names are case-insensitive (IR-05): lookups are exact first, then ASCII-folded
//!   (`lp_model::scope::NameTable`).

use std::collections::{BTreeMap, BTreeSet};

use lp_ir::{Access, AccessScope, AccessSeg, Literal};
use lp_model::scope::{GlobalScope, fold_key};

use crate::operand::{Index, Operand, Seg, TagPath};

/// Maximum alias chain length.
pub(crate) const MAX_ALIAS_DEPTH: u32 = 8;

/// An AOI's call signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AoiSig {
    /// Name as declared.
    pub name: String,
    /// Required parameters other than `EnableIn`/`EnableOut`, in definition order:
    /// (name, section `Input`/`Output`/`InOut`). The rung operands after the instance bind
    /// to them in this order (UNVERIFIED, `DESIGN_NOTES.md` L5-14).
    pub required: Vec<(String, &'static str)>,
}

/// The names visible to one routine.
pub(crate) struct Names<'a> {
    /// Global names (tags, routines and AOIs, types).
    pub globals: &'a GlobalScope,
    /// Folded names of the unit's interface (AOI parameters and local tags).
    pub locals: BTreeSet<String>,
    /// Alias tags: folded name → `AliasFor` text.
    pub aliases: &'a BTreeMap<String, String>,
    /// Bare unresolved names are enumeration constants.
    pub enums: bool,
    /// AOI signatures by folded name.
    pub aois: &'a BTreeMap<String, AoiSig>,
}

/// Whether an unresolved bare name may be read as an enumeration value (L5-14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Use {
    /// No: the name stays unresolved (widened) when it is not declared.
    Access,
    /// Yes, in a complete controller export: an operand of an instruction whose catalogue
    /// entry declares enumerated arguments, in a position that is not a definite write.
    Enum,
}

/// The result of resolving an operand path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Resolved {
    /// A variable access.
    Access(Access),
    /// An enumeration value (a constant).
    Enum(String),
}

impl Names<'_> {
    /// `true` if `root` names an alias tag in this scope (not shadowed by a local).
    pub fn is_alias(&self, root: &str) -> bool {
        self.aliases.contains_key(&fold_key(root))
    }

    /// Rewrites alias roots to their targets.
    pub fn dealias(&self, p: &TagPath) -> TagPath {
        let mut cur = p.clone();
        for _ in 0..MAX_ALIAS_DEPTH {
            let key = fold_key(&cur.root);
            if self.locals.contains(&key) && !self.aliases.contains_key(&key) {
                return cur;
            }
            let Some(target) = self.aliases.get(&key) else {
                return cur;
            };
            let Operand::Path(t) = crate::operand::parse(target) else {
                return cur;
            };
            let mut segs = t.segs;
            segs.extend(cur.segs);
            cur = TagPath { root: t.root, segs };
        }
        // Too long or a cycle: as written (unresolved unless it is a base tag).
        p.clone()
    }

    /// The access of a tag path (aliases rewritten). `whole_root` drops every segment
    /// (range instructions with an indexed operand). An undeclared bare name is an
    /// enumeration value only for [`Use::Enum`] in a controller export, and never when it is
    /// the base of an alias (L5-14, L5-21).
    pub fn resolve(&self, p: &TagPath, whole_root: bool, usage: Use) -> Resolved {
        let written = p;
        let p = self.dealias(p);
        let aliased = fold_key(&p.root) != fold_key(&written.root);
        let key = fold_key(&p.root);
        let local = self.locals.contains(&key);
        if !local
            && usage == Use::Enum
            && !aliased
            && self.enums
            && p.segs.is_empty()
            && !p.root.contains(':')
            && self.globals.tags.lookup(&p.root).found().is_none()
        {
            return Resolved::Enum(p.root.clone());
        }
        let scope = if local {
            AccessScope::LocalVariable
        } else {
            AccessScope::GlobalVariable
        };
        let mut path = vec![AccessSeg::Field(p.root.clone())];
        if !whole_root {
            for s in &p.segs {
                path.push(match s {
                    Seg::Field(f) => AccessSeg::Field(f.clone()),
                    Seg::Index(ix) => AccessSeg::Index(ix.iter().map(|i| self.index(i)).collect()),
                });
            }
        }
        Resolved::Access(Access {
            scope,
            path,
            constant: None,
        })
    }

    fn index(&self, i: &Index) -> Access {
        match i {
            Index::Const(c) => constant(Literal::int(i128::from(*c), None)),
            Index::Path(p) => match self.resolve(p, false, Use::Access) {
                Resolved::Access(a) => a,
                Resolved::Enum(e) => constant(Literal::raw(e, None)),
            },
            Index::Expr(ps) => match ps.first() {
                // Several tags in one index expression: the first is the index read; the
                // others are read through `Index::Expr` reads below (dimension count is not
                // semantic for `AnyElem`).
                Some(p) => match self.resolve(p, false, Use::Access) {
                    Resolved::Access(a) => a,
                    Resolved::Enum(e) => constant(Literal::raw(e, None)),
                },
                None => constant(Literal::raw("expression", None)),
            },
        }
    }
}

/// Every tag read inside the indices of `p` beyond the first of each index expression
/// (so that `A[i+j]` reads both `i` and `j`).
pub(crate) fn extra_index_reads(p: &TagPath) -> Vec<TagPath> {
    let mut out = Vec::new();
    for s in &p.segs {
        if let Seg::Index(ix) = s {
            for i in ix {
                match i {
                    Index::Expr(ps) => {
                        out.extend(ps.iter().skip(1).cloned());
                        for q in ps {
                            out.extend(extra_index_reads(q));
                        }
                    }
                    Index::Path(q) => out.extend(extra_index_reads(q)),
                    Index::Const(_) => {}
                }
            }
        }
    }
    out
}

/// A constant access.
pub(crate) fn constant(lit: Literal) -> Access {
    Access {
        scope: AccessScope::LiteralConstant,
        path: Vec::new(),
        constant: Some(lit),
    }
}

/// Module-tag roots (`Local:1:I`) referenced by an operand text.
pub(crate) fn module_roots(text: &str, out: &mut BTreeSet<String>) {
    fn walk(p: &TagPath, out: &mut BTreeSet<String>) {
        if p.root.contains(':') {
            out.insert(p.root.clone());
        }
        for s in &p.segs {
            if let Seg::Index(ix) = s {
                for i in ix {
                    match i {
                        Index::Path(q) => walk(q, out),
                        Index::Expr(qs) => qs.iter().for_each(|q| walk(q, out)),
                        Index::Const(_) => {}
                    }
                }
            }
        }
    }
    match crate::operand::parse(text) {
        Operand::Path(p) => walk(&p, out),
        Operand::Expr(ps) => ps.iter().for_each(|p| walk(p, out)),
        Operand::Literal(_) | Operand::Unspecified => {}
    }
}
