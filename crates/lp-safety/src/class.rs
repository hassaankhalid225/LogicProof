//! Class isolation: standard and safety code against safety- and standard-class tags
//! (Rockwell GuardLogix-style `Class="Safety"`/`"Standard"`; ADR-0028 condition 2, ADR-0030;
//! `DESIGN_NOTES.md` SB-13..SB-15; `ANALYSIS_SPEC.md` §e.3 RC-03 and §l.2 AL-11).
//!
//! The rules `CL-01`..`CL-09` ([`ClassRule`]) **flag** accesses across the class boundary for a
//! person to review. They are the Rockwell counterpart of RC-03 (standard writes to F-DBs).
//! GuardLogix is expected to reject or not permit some of these accesses, but that vendor
//! behaviour is `UNVERIFIED` for LogicProof (Rockwell manuals returned HTTP 403, L-45). The
//! findings are **never** an input to slicing or impact verdicts (AL-11: no class barrier).
//!
//! Alias tags are classified by their ultimate base ([`AliasTable`]): chains are followed for
//! at most [`MAX_ALIAS_DEPTH`] steps (as the L5X reader does), member aliases keep their member
//! path, and module connection tags (`Mod:SI`, `Local:1:I`) are ordinary bases. A cycle, a
//! longer chain or a base that is not declared gives `CL-09` and the alias is treated as
//! possibly safety. Which aliases a routine names comes from the L5X reader's presentation
//! attribute `l5x.alias-uses` (`lp-l5x` L5-21), because the logic itself is read with aliases
//! already replaced by their base.

use std::collections::{BTreeMap, BTreeSet};

use lp_ir::{Body, Declaration, Device, Location, Root, SafetyClass, Sel, Severity, Sik, Unit};
use lp_model::scope::fold_key;

/// Maximum alias chain length followed (the L5X reader's limit, `lp-l5x` L5-13).
pub const MAX_ALIAS_DEPTH: usize = 8;
/// Declaration attribute with the alias target text (`AliasFor`, written by `lp-l5x`).
pub const ATTR_ALIAS_FOR: &str = "l5x.AliasFor";
/// Unit attribute listing the alias tags a routine names (`lp-l5x` L5-21).
pub const ATTR_ALIAS_USES: &str = "l5x.alias-uses";
/// Declaration and unit attribute naming the L5X program (program scope).
const ATTR_PROGRAM: &str = "l5x.program";
/// Declaration attribute of module connection tags (`lp-l5x` L5-12).
const ATTR_MODULE: &str = "l5x.module";

/// The suffix every vendor-behaviour statement carries.
const UNVERIFIED: &str = "GuardLogix is expected to reject or not permit this (UNVERIFIED: \
                          check in Studio 5000)";

/// A class-isolation rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ClassRule {
    /// `CL-01`: standard code writes a safety-class tag (RC-03 counterpart).
    StandardWritesSafetyTag,
    /// `CL-02`: standard code writes a connection tag of a safety I/O module (`:SI`, `:SO`).
    StandardWritesSafetyIo,
    /// `CL-03`: code not flagged as safety code may write any location while safety-class tags
    /// exist (one summary finding per project listing the units).
    StandardMayWriteSafetyTag,
    /// `CL-04`: safety code writes a standard-class tag.
    SafetyWritesStandardTag,
    /// `CL-05`: safety code reads a standard-class tag directly.
    SafetyReadsStandardTag,
    /// `CL-06`: standard code calls a safety Add-On Instruction.
    SafetyAoiInStandardCode,
    /// `CL-07`: standard code names an alias whose base is a safety-class tag.
    StandardUsesSafetyAlias,
    /// `CL-08`: an alias's declared class differs from its base's class.
    AliasClassMismatch,
    /// `CL-09`: an alias's base cannot be resolved.
    AliasUnresolved,
    /// `CL-10` (`check` only): a register reference names an alias tag; it is rewritten to
    /// the alias's base (blocking when the base cannot be resolved).
    RegisterRefIsAlias,
}

impl ClassRule {
    /// Every rule, in id order.
    pub const ALL: [Self; 10] = [
        Self::StandardWritesSafetyTag,
        Self::StandardWritesSafetyIo,
        Self::StandardMayWriteSafetyTag,
        Self::SafetyWritesStandardTag,
        Self::SafetyReadsStandardTag,
        Self::SafetyAoiInStandardCode,
        Self::StandardUsesSafetyAlias,
        Self::AliasClassMismatch,
        Self::AliasUnresolved,
        Self::RegisterRefIsAlias,
    ];

    /// The rule id (`CL-nn`).
    pub const fn id(self) -> &'static str {
        match self {
            Self::StandardWritesSafetyTag => "CL-01",
            Self::StandardWritesSafetyIo => "CL-02",
            Self::StandardMayWriteSafetyTag => "CL-03",
            Self::SafetyWritesStandardTag => "CL-04",
            Self::SafetyReadsStandardTag => "CL-05",
            Self::SafetyAoiInStandardCode => "CL-06",
            Self::StandardUsesSafetyAlias => "CL-07",
            Self::AliasClassMismatch => "CL-08",
            Self::AliasUnresolved => "CL-09",
            Self::RegisterRefIsAlias => "CL-10",
        }
    }

    /// The diagnostic and finding code.
    pub const fn code(self) -> &'static str {
        match self {
            Self::StandardWritesSafetyTag => "boundary.standard-writes-safety-tag",
            Self::StandardWritesSafetyIo => "boundary.standard-writes-safety-io",
            Self::StandardMayWriteSafetyTag => "boundary.standard-may-write-safety-tag",
            Self::SafetyWritesStandardTag => "boundary.safety-writes-standard-tag",
            Self::SafetyReadsStandardTag => "boundary.safety-reads-standard-tag",
            Self::SafetyAoiInStandardCode => "boundary.safety-aoi-in-standard-code",
            Self::StandardUsesSafetyAlias => "boundary.standard-uses-safety-alias",
            Self::AliasClassMismatch => "boundary.alias-class-mismatch",
            Self::AliasUnresolved => "boundary.alias-unresolved",
            Self::RegisterRefIsAlias => "register.ref-is-alias",
        }
    }

    /// Severity: `info` for listings, `warning` for everything a person must look at
    /// (`check` raises `CL-10` to `blocking` for a confirmed function whose alias reference
    /// cannot be rewritten to a base).
    pub const fn severity(self) -> Severity {
        match self {
            Self::SafetyReadsStandardTag | Self::StandardUsesSafetyAlias => Severity::Info,
            _ => Severity::Warning,
        }
    }

    /// The message (English; `lp-safety` messages are not localised).
    pub fn message(self) -> String {
        match self {
            Self::StandardWritesSafetyTag => {
                format!("standard code writes a safety-class tag (RC-03); {UNVERIFIED}")
            }
            Self::StandardWritesSafetyIo => format!(
                "standard code writes a connection tag of a safety I/O module (RC-03); \
                 {UNVERIFIED}"
            ),
            Self::StandardMayWriteSafetyTag => format!(
                "code not flagged as safety code may write any location (unresolved, opaque or \
                 source-protected accesses), so possibly a safety-class tag; {UNVERIFIED}; the \
                 analysis keeps treating it as a possible writer (AL-11)"
            ),
            Self::SafetyWritesStandardTag => {
                format!("safety code writes a standard-class tag; {UNVERIFIED}")
            }
            Self::SafetyReadsStandardTag => "safety code reads a standard-class tag directly; \
                safety tag mapping is not modelled, so every such read is listed (whether \
                GuardLogix permits it is UNVERIFIED: check in Studio 5000)"
                .to_owned(),
            Self::SafetyAoiInStandardCode => {
                format!("standard code calls an Add-On Instruction of class safety; {UNVERIFIED}")
            }
            Self::StandardUsesSafetyAlias => "standard code names an alias whose base is a \
                safety-class tag (listed for review; writes are flagged as CL-01/CL-02)"
                .to_owned(),
            Self::AliasClassMismatch => "the alias's declared class differs from the class of \
                its base; LogicProof classifies by the base"
                .to_owned(),
            Self::AliasUnresolved => format!(
                "the alias's base cannot be resolved (cycle, chain longer than \
                 {MAX_ALIAS_DEPTH} steps, or base not declared); its class is unknown, so it is \
                 flagged as possibly a safety-class tag, and accesses through it are flagged \
                 where standard code names it"
            ),
            Self::RegisterRefIsAlias => "the reference names an alias tag; logic is read with \
                aliases replaced by their base (lp-l5x L5-13), so the reference was rewritten to \
                the alias's base and the function is analysed on the base; check that this is \
                the intended signal, or write the base reference instead"
                .to_owned(),
        }
    }
}

/// Where an alias chain ends.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AliasBase {
    /// A declared tag that is not an alias, with the member path of the whole chain
    /// (ASCII-folded fields, `[..]` indices, bit numbers).
    Resolved {
        /// The base tag.
        sik: Sik,
        /// Member path below the base.
        path: Vec<String>,
    },
    /// The chain returns to an alias already visited.
    Cycle,
    /// The chain is longer than [`MAX_ALIAS_DEPTH`] steps.
    TooLong,
    /// A name in the chain is not declared in scope.
    NotFound(String),
}

impl AliasBase {
    /// The canonical status spelling.
    pub const fn status(&self) -> &'static str {
        match self {
            Self::Resolved { .. } => "resolved",
            Self::Cycle => "cycle",
            Self::TooLong => "too-long",
            Self::NotFound(_) => "base-not-found",
        }
    }

    /// Why the chain does not resolve (`resolved` when it does).
    pub fn detail(&self) -> String {
        match self {
            Self::Cycle => "the chain returns to an alias already visited".to_owned(),
            Self::TooLong => format!("the chain is longer than {MAX_ALIAS_DEPTH} steps"),
            Self::NotFound(n) => format!("\"{n}\" is not declared in scope"),
            Self::Resolved { .. } => "resolved".to_owned(),
        }
    }
}

/// One alias tag, resolved to its ultimate base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AliasInfo {
    /// Name as declared.
    pub name: String,
    /// The chain as written: the alias name, then each `AliasFor` text.
    pub chain: Vec<String>,
    /// Where the chain ends.
    pub base: AliasBase,
    /// The alias's own class (explicit `Class`, or inherited from its program).
    pub declared_class: SafetyClass,
    /// The base's class (`unknown` when unresolved).
    pub base_class: SafetyClass,
    /// The member path of the whole chain below the base as the logic spells it (fields as
    /// written, constant indices as elements, a variable index as any element, a bit number
    /// as [`Sel::Bit`]); empty when unresolved. Used to rewrite register references (SB-15).
    pub base_sels: Vec<Sel>,
}

impl AliasInfo {
    /// The class used for classification: the base's class (unknown when unresolved).
    pub const fn class(&self) -> SafetyClass {
        self.base_class
    }

    /// The chain as display text (`A -> B -> Mod:SI.Pt00Data`).
    pub fn chain_text(&self) -> String {
        self.chain.join(" -> ")
    }

    /// The location an access through this alias reaches, with `suffix` (the selectors
    /// written after the alias name) appended; `None` when the chain does not resolve.
    ///
    /// The path stops before the first bit number: the RLL reader spells a bit `Data.0` as a
    /// member named `0`, ST and register references as a bit selector, so the location is the
    /// whole word, which overlaps both (a larger location only widens a slice, SB-15).
    pub fn base_location(&self, suffix: &[Sel]) -> Option<Location> {
        let AliasBase::Resolved { sik, .. } = &self.base else {
            return None;
        };
        let path = self
            .base_sels
            .iter()
            .chain(suffix)
            .take_while(|s| !matches!(s, Sel::Bit(_)))
            .cloned()
            .collect();
        Some(Location {
            root: Root::Decl { sik: sik.clone() },
            path,
        })
    }
}

/// The alias tags of a device with their bases, and the name tables to resolve alias names
/// in a program's scope (program tags shadow controller tags, `lp-l5x` L5-11; names fold
/// ASCII case, L5-03).
#[derive(Debug, Clone, Default)]
pub struct AliasTable {
    /// Alias tags by SIK.
    pub aliases: BTreeMap<Sik, AliasInfo>,
    ctrl: BTreeMap<String, Sik>,
    prog: BTreeMap<(String, String), Sik>,
}

fn attr<'a>(d: &'a lp_ir::Attributes, name: &str) -> Option<&'a str> {
    d.get(name).map(|a| a.value.as_str())
}

/// The program a declaration or unit belongs to (folded), if any.
fn program_of(attrs: &lp_ir::Attributes) -> Option<String> {
    attr(attrs, ATTR_PROGRAM).map(fold_key)
}

/// Splits an alias target into its root name and member path (`Mod:SI.Pt00Data` →
/// (`Mod:SI`, [`pt00data`]); `Arr[3].x` → (`Arr`, [`[3]`, `x`])).
fn split_target(text: &str) -> (String, Vec<String>) {
    let text = text.trim();
    let end = text.find(['.', '[']).unwrap_or(text.len());
    let (root, mut rest) = text.split_at(end);
    let mut path = Vec::new();
    while let Some(c) = rest.chars().next() {
        if c == '[' {
            let close = rest.find(']').map_or(rest.len(), |i| i + 1);
            let seg: String = rest
                .get(..close)
                .unwrap_or_default()
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect();
            path.push(fold_key(&seg));
            rest = rest.get(close..).unwrap_or_default();
        } else {
            let body = rest.get(1..).unwrap_or_default();
            let end = body.find(['.', '[']).unwrap_or(body.len());
            path.push(fold_key(body.get(..end).unwrap_or_default().trim()));
            rest = body.get(end..).unwrap_or_default();
        }
    }
    (root.trim().to_owned(), path)
}

/// The selectors of an alias target as the logic spells them: fields as written, all-constant
/// indices as [`Sel::Elem`], any other index as [`Sel::AnyElem`], a numeric member as
/// [`Sel::Bit`] (`Arr[3].x.0` → `[3]`, `x`, bit 0).
fn target_sels(text: &str) -> Vec<Sel> {
    let text = text.trim();
    let end = text.find(['.', '[']).unwrap_or(text.len());
    let mut rest = text.get(end..).unwrap_or_default();
    let mut out = Vec::new();
    while let Some(c) = rest.chars().next() {
        if c == '[' {
            let close = rest.find(']').unwrap_or(rest.len());
            let inner = rest.get(1..close).unwrap_or_default();
            let ix: Option<Vec<i64>> = inner.split(',').map(|x| x.trim().parse().ok()).collect();
            out.push(ix.map_or(Sel::AnyElem, Sel::Elem));
            rest = rest.get(close + 1..).unwrap_or_default();
        } else {
            let body = rest.get(1..).unwrap_or_default();
            let end = body.find(['.', '[']).unwrap_or(body.len());
            let name = body.get(..end).unwrap_or_default().trim();
            out.push(match name.parse::<u32>() {
                Ok(b) if name.bytes().all(|x| x.is_ascii_digit()) => Sel::Bit(b),
                _ => Sel::Field(name.to_owned()),
            });
            rest = body.get(end..).unwrap_or_default();
        }
    }
    out
}

/// One selector as alias-path text; `None` is a wildcard (any element, whole value).
fn sel_text(s: &Sel) -> Option<String> {
    match s {
        Sel::Field(f) => Some(fold_key(f)),
        Sel::Bit(b) => Some(b.to_string()),
        Sel::Elem(ix) => Some(format!(
            "[{}]",
            ix.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
        )),
        Sel::AnyElem | Sel::Whole => None,
    }
}

/// `true` if an alias member path and a location path may name the same data (one is a
/// prefix of the other; variable indices and `[*]` match any element).
fn path_matches(alias: &[String], loc: &[Sel]) -> bool {
    alias.iter().zip(loc).all(|(a, l)| {
        let variable = a.starts_with('[') && a.chars().any(|c| c.is_ascii_alphabetic());
        variable || sel_text(l).is_none_or(|t| &t == a)
    })
}

/// `true` if a declaration is a module connection tag (`lp-l5x` L5-12).
pub fn is_module_tag(d: &Declaration) -> bool {
    attr(&d.attributes, ATTR_MODULE).is_some()
        || d.io_binding
            .as_ref()
            .and_then(lp_ir::Fact::value)
            .is_some_and(|b| b.area == "module")
}

/// The alias tags a unit names, by network ordinal (`lp-l5x` L5-21): `(ordinal, name)`.
pub fn alias_uses(u: &Unit) -> Vec<(u32, String)> {
    attr(&u.attributes, ATTR_ALIAS_USES)
        .unwrap_or_default()
        .split_ascii_whitespace()
        .filter_map(|t| {
            let (n, name) = t.split_once(':')?;
            Some((n.parse().ok()?, name.to_owned()))
        })
        .collect()
}

impl AliasTable {
    /// Builds the table from the device's tags.
    pub fn new(dev: &Device) -> Self {
        let mut t = Self::default();
        for (sik, d) in &dev.tags {
            let key = fold_key(&d.name);
            match program_of(&d.attributes) {
                Some(p) => {
                    t.prog.entry((p, key)).or_insert_with(|| sik.clone());
                }
                None => {
                    t.ctrl.entry(key).or_insert_with(|| sik.clone());
                }
            }
        }
        for (sik, d) in &dev.tags {
            let Some(target) = attr(&d.attributes, ATTR_ALIAS_FOR) else {
                continue;
            };
            let (base, chain, base_sels) = t.follow(dev, sik, d, target);
            let base_class = match &base {
                AliasBase::Resolved { sik, .. } => dev
                    .tags
                    .get(sik)
                    .map_or(SafetyClass::Unknown, |b| b.safety.class),
                _ => SafetyClass::Unknown,
            };
            t.aliases.insert(
                sik.clone(),
                AliasInfo {
                    name: d.name.clone(),
                    chain,
                    base,
                    declared_class: d.safety.class,
                    base_class,
                    base_sels,
                },
            );
        }
        t
    }

    /// The tag a name refers to in a program's scope (program tags first).
    pub fn lookup(&self, program: Option<&str>, name: &str) -> Option<&Sik> {
        let key = fold_key(name);
        program
            .and_then(|p| self.prog.get(&(fold_key(p), key.clone())))
            .or_else(|| self.ctrl.get(&key))
    }

    /// The alias a name refers to in a unit's scope, if it is one.
    pub fn alias_in(&self, unit: &Unit, name: &str) -> Option<(&Sik, &AliasInfo)> {
        let program = program_of(&unit.attributes);
        let sik = self.lookup(program.as_deref(), name)?;
        self.aliases.get_key_value(sik)
    }

    /// The class of a tag, classified by its ultimate base when it is an alias.
    pub fn class_of(&self, sik: &Sik, d: &Declaration) -> SafetyClass {
        self.aliases
            .get(sik)
            .map_or(d.safety.class, AliasInfo::class)
    }

    /// Follows an alias to its base; returns the base, the chain as written (the alias
    /// name, then each `AliasFor` text, ending at the step that resolves or fails) and the
    /// selectors below the base as the logic spells them (empty unless resolved).
    fn follow(
        &self,
        dev: &Device,
        start: &Sik,
        d: &Declaration,
        target: &str,
    ) -> (AliasBase, Vec<String>, Vec<Sel>) {
        let mut chain = vec![d.name.clone()];
        let mut visited: BTreeSet<Sik> = [start.clone()].into();
        let mut scope = program_of(&d.attributes);
        let mut text = target.to_owned();
        let mut path: Vec<String> = Vec::new();
        let mut base_sels: Vec<Sel> = Vec::new();
        for _ in 0..MAX_ALIAS_DEPTH {
            chain.push(text.clone());
            let (root, segs) = split_target(&text);
            path.splice(0..0, segs);
            base_sels.splice(0..0, target_sels(&text));
            let Some((sik, next)) = self
                .lookup(scope.as_deref(), &root)
                .and_then(|s| dev.tags.get_key_value(s))
            else {
                return (AliasBase::NotFound(root), chain, Vec::new());
            };
            if !visited.insert(sik.clone()) {
                return (AliasBase::Cycle, chain, Vec::new());
            }
            let Some(t) = attr(&next.attributes, ATTR_ALIAS_FOR) else {
                let base = AliasBase::Resolved {
                    sik: sik.clone(),
                    path,
                };
                return (base, chain, base_sels);
            };
            scope = program_of(&next.attributes);
            t.clone_into(&mut text);
        }
        (AliasBase::TooLong, chain, Vec::new())
    }

    /// The chain of an alias named in network `network` of `unit` that leads to `loc`, if any
    /// (evidence only; aliases are tried in name order).
    pub fn chain_for(&self, unit: &Unit, network: u32, loc: &Location) -> Option<&AliasInfo> {
        let Root::Decl { sik } = &loc.root else {
            return None;
        };
        alias_uses(unit)
            .into_iter()
            .filter(|(n, _)| *n == network)
            .filter_map(|(_, name)| self.alias_in(unit, &name).map(|(_, i)| i))
            .find(|i| {
                matches!(&i.base, AliasBase::Resolved { sik: b, path } if b == sik
                    && path_matches(path, &loc.path))
            })
    }
}

/// `true` for a body that is lowered into networks (used to find statements).
pub(crate) fn networks(u: &Unit) -> &[lp_ir::Network] {
    match &u.body {
        Some(Body::Networks(n)) => n,
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_split_into_root_and_members() {
        assert_eq!(
            split_target("SafeIO:SI.Pt00Data"),
            ("SafeIO:SI".to_owned(), vec!["pt00data".to_owned()])
        );
        assert_eq!(
            split_target("Local:1:I.Data.0"),
            (
                "Local:1:I".to_owned(),
                vec!["data".to_owned(), "0".to_owned()]
            )
        );
        assert_eq!(
            split_target("Arr[ 3 ].X"),
            ("Arr".to_owned(), vec!["[3]".to_owned(), "x".to_owned()])
        );
        assert_eq!(split_target("Tag"), ("Tag".to_owned(), vec![]));
        assert_eq!(
            target_sels("Mod:SI.Pt00Data"),
            vec![Sel::Field("Pt00Data".into())]
        );
        assert_eq!(
            target_sels("Arr[ 3 ,1].X.0"),
            vec![Sel::Elem(vec![3, 1]), Sel::Field("X".into()), Sel::Bit(0)]
        );
        assert_eq!(target_sels("Arr[idx]"), vec![Sel::AnyElem]);
        assert!(target_sels("Tag").is_empty());
    }

    #[test]
    fn alias_paths_match_by_prefix_and_wildcards() {
        let p = |s: &[&str]| s.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        assert!(path_matches(
            &p(&["pt00data"]),
            &[Sel::Field("Pt00Data".into())]
        ));
        assert!(!path_matches(
            &p(&["pt00data"]),
            &[Sel::Field("Pt01Data".into())]
        ));
        assert!(path_matches(
            &p(&["data", "0"]),
            &[Sel::Field("Data".into())]
        ));
        assert!(path_matches(&p(&["[3]"]), &[Sel::AnyElem]));
        assert!(path_matches(&p(&["[idx]"]), &[Sel::Elem(vec![2])]));
        assert!(!path_matches(&p(&["[3]"]), &[Sel::Elem(vec![2])]));
        assert!(path_matches(&[], &[Sel::Field("x".into())]));
    }

    #[test]
    fn alias_uses_parse_ignores_bad_tokens() {
        let mut u = Unit::new(Sik::device("d"), lp_ir::UnitKind::Routine, "R".to_owned());
        u.attributes.insert(
            ATTR_ALIAS_USES,
            "1:A 3:B x:C 4",
            lp_ir::AttrClass::Presentation,
        );
        assert_eq!(
            alias_uses(&u),
            vec![(1, "A".to_owned()), (3, "B".to_owned())]
        );
    }

    #[test]
    fn rule_ids_and_codes_are_unique() {
        let ids: BTreeSet<_> = ClassRule::ALL.iter().map(|r| r.id()).collect();
        let codes: BTreeSet<_> = ClassRule::ALL.iter().map(|r| r.code()).collect();
        assert_eq!(ids.len(), ClassRule::ALL.len());
        assert_eq!(codes.len(), ClassRule::ALL.len());
        for r in ClassRule::ALL {
            let m = r.message();
            for banned in ["certif", "guarantee", "ensures", "proves"] {
                assert!(!m.contains(banned), "{m}");
            }
        }
    }
}
