//! Multi-file linking: lower every artefact with the global symbols of all the others, merge
//! the units and tags into one device, and detect duplicate and conflicting definitions
//! (`DESIGN_NOTES.md` LM-01..LM-04).
//!
//! The lowering itself is supplied by the caller (`lp-intake` dispatches to `lp-simaticml`,
//! `lp-sd` and `lp-lower`): this crate sits below the frontends, which use [`GlobalScope`].
//!
//! # Passes
//! Pass 1 lowers every file with an empty scope. Pass *k* + 1 lowers every file with the scope
//! collected from pass *k*. The build stops when the collected scope no longer changes (a
//! fixpoint: a DB member typed with a UDT from a third file needs pass 3), or after
//! [`LinkOptions::max_passes`] passes, with a warning. Files are always processed in the order
//! given, which the caller sorts by normalised path (`ANALYSIS_SPEC.md` D-06).

use std::collections::{BTreeMap, BTreeSet};

use lp_canon::{HashKind, Object, Sha256Digest, Value, hash_value};
use lp_ir::{
    ArtefactFormat, AttrClass, Body, ContentStatus, Declaration, Diagnostic, Fact, OpaqueBody,
    OpaqueReason, Safety, SafetyClass, Scope, Severity, Sik, SourceRef, Task, ToCanonical, Type,
    Unit, UnitKind,
};

use crate::scope::{GlobalScope, fold_key};

/// Default and ceiling of [`LinkOptions::max_passes`].
pub const MAX_PASSES: usize = 8;

/// Link options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkOptions {
    /// Maximum number of lowering passes (at least 2, at most [`MAX_PASSES`]).
    pub max_passes: usize,
}

impl Default for LinkOptions {
    fn default() -> Self {
        Self { max_passes: 4 }
    }
}

impl LinkOptions {
    /// The pass limit, clamped to `2..=MAX_PASSES`.
    pub fn passes(&self) -> usize {
        self.max_passes.clamp(2, MAX_PASSES)
    }
}

/// One input artefact, as the caller identifies it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    /// Normalised relative path (IR-07a).
    pub path: String,
    /// Plain SHA-256 of the raw bytes.
    pub sha256: Sha256Digest,
    /// Format.
    pub format: ArtefactFormat,
}

/// What a frontend produced for one artefact in one pass.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoweredArtefact {
    /// Units in source order.
    pub units: Vec<Unit>,
    /// Global tags by SIK.
    pub tags: BTreeMap<Sik, Declaration>,
    /// File-level diagnostics (unit diagnostics stay on the units).
    pub diagnostics: Vec<Diagnostic>,
    /// Format keys (namespace URIs ...) by key name.
    pub format_keys: BTreeMap<String, BTreeSet<String>>,
    /// `Engineering version`, when the format has one (presentation).
    pub engineering_version: Option<String>,
    /// Tasks declared by the artefact (L5X `Tasks`), by SIK. Formats without declared tasks
    /// (SimaticML: OBs are the tasks) leave it empty.
    pub tasks: BTreeMap<Sik, Task>,
}

impl LoweredArtefact {
    /// Adds this artefact's global symbols to `scope` (first definition wins for lookup). A
    /// unit in a namespace is registered under its qualified name `N.X` (the rule of
    /// `lp_lower::namespace::register_unit`, `lp-lower` L-17, which this crate cannot call:
    /// `lp-lower` depends on it), so equal names in different namespaces never merge.
    pub fn register(&self, scope: &mut GlobalScope) {
        for u in &self.units {
            let _ = register_unit(scope, u);
        }
        for (sik, d) in &self.tags {
            let _ = scope.add_tag(sik.clone(), d);
        }
    }
}

/// The final lowering of one artefact after linking, without the units themselves: they are
/// moved into [`Linked::units`] (one copy per unit, `DESIGN_NOTES.md` LM-21, ADR-0050).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkedArtefact {
    /// The SIKs of the units the artefact defines, in source order (duplicates kept).
    pub units: Vec<Sik>,
    /// Global tags by SIK.
    pub tags: BTreeMap<Sik, Declaration>,
    /// File-level diagnostics (unit diagnostics stay on the units).
    pub diagnostics: Vec<Diagnostic>,
    /// Format keys (namespace URIs ...) by key name.
    pub format_keys: BTreeMap<String, BTreeSet<String>>,
    /// `Engineering version`, when the format has one (presentation).
    pub engineering_version: Option<String>,
    /// Tasks declared by the artefact, by SIK.
    pub tasks: BTreeMap<Sik, Task>,
}

/// One artefact after linking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedFile {
    /// Identity.
    pub source: SourceFile,
    /// The final lowering (last pass); its units are in [`Linked::units`].
    pub lowered: LinkedArtefact,
}

/// How many artefacts define a symbol, and whether the definitions agree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Definition {
    /// Exactly one definition.
    Single {
        /// The defining artefact.
        path: String,
    },
    /// Several definitions with the same semantic form: kept, blocking diagnostic.
    Identical {
        /// Defining artefacts in path order.
        paths: Vec<String>,
    },
    /// Several definitions that differ: replaced by an opaque stand-in, blocking diagnostic.
    Conflicting {
        /// Defining artefacts in path order.
        paths: Vec<String>,
        /// Digest over the sorted semantic hashes of the definitions.
        digest: Sha256Digest,
    },
}

impl Definition {
    /// The defining artefacts.
    pub fn paths(&self) -> Vec<&str> {
        match self {
            Self::Single { path } => vec![path.as_str()],
            Self::Identical { paths } | Self::Conflicting { paths, .. } => {
                paths.iter().map(String::as_str).collect()
            }
        }
    }

    /// The canonical status word.
    pub const fn status(&self) -> &'static str {
        match self {
            Self::Single { .. } => "single",
            Self::Identical { .. } => "duplicate-identical",
            Self::Conflicting { .. } => "conflicting",
        }
    }
}

/// The result of linking: merged units and tags of one device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Linked {
    /// Artefacts in input order with their final lowering.
    pub files: Vec<LinkedFile>,
    /// The global scope of the final pass (merged over all artefacts).
    pub scope: GlobalScope,
    /// Number of lowering passes run.
    pub passes: usize,
    /// `true` if the scope reached a fixpoint within the pass limit.
    pub converged: bool,
    /// Merged units by SIK (conflicts replaced, see [`Definition`]).
    pub units: BTreeMap<Sik, Unit>,
    /// Merged tags by SIK.
    pub tags: BTreeMap<Sik, Declaration>,
    /// Declared tasks by SIK (first declaration in input order wins, LM-19).
    pub tasks: BTreeMap<Sik, Task>,
    /// Where each unit and tag SIK is defined.
    pub definitions: BTreeMap<Sik, Definition>,
    /// Link diagnostics (duplicates, conflicts, case clashes, convergence).
    pub diagnostics: Vec<Diagnostic>,
}

impl Linked {
    /// `true` if any link, file or unit diagnostic is blocking.
    pub fn has_blocking(&self) -> bool {
        self.diagnostics
            .iter()
            .chain(self.files.iter().flat_map(|f| f.lowered.diagnostics.iter()))
            .chain(self.units.values().flat_map(|u| u.diagnostics.iter()))
            .any(|d| d.severity == Severity::Blocking)
    }

    /// Splits off the merged units and tags (moved, not copied) from the rest of the link
    /// result (LM-21): [`crate::ProjectModel::build_owned`] moves them into the model's device.
    pub fn split(self) -> (BTreeMap<Sik, Unit>, BTreeMap<Sik, Declaration>, LinkInfo) {
        let Self {
            files,
            scope,
            passes,
            converged,
            units,
            tags,
            tasks,
            definitions,
            diagnostics,
        } = self;
        (
            units,
            tags,
            LinkInfo {
                files,
                scope,
                passes,
                converged,
                tasks,
                definitions,
                diagnostics,
            },
        )
    }
}

/// The link result without the merged units and tags, which live in the model's device
/// after [`crate::ProjectModel::build_owned`] (LM-21): one copy of every unit per version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkInfo {
    /// Artefacts in input order with their final lowering (units by SIK only).
    pub files: Vec<LinkedFile>,
    /// The global scope of the final pass (merged over all artefacts).
    pub scope: GlobalScope,
    /// Number of lowering passes run.
    pub passes: usize,
    /// `true` if the scope reached a fixpoint within the pass limit.
    pub converged: bool,
    /// Declared tasks by SIK (first declaration in input order wins, LM-19).
    pub tasks: BTreeMap<Sik, Task>,
    /// Where each unit and tag SIK is defined.
    pub definitions: BTreeMap<Sik, Definition>,
    /// Link diagnostics (duplicates, conflicts, case clashes, convergence).
    pub diagnostics: Vec<Diagnostic>,
}

/// Adds `unit` under its namespace-qualified name (`N.X`; the plain name in the root
/// namespace). Must stay equal to `lp_lower::namespace::register_unit` (checked by a test in
/// `lp-intake`).
pub fn register_unit(scope: &mut GlobalScope, unit: &Unit) -> crate::scope::InsertOutcome {
    let ns = unit.namespace.as_deref().unwrap_or("");
    if ns.is_empty() {
        return scope.add_unit(unit);
    }
    let mut renamed = Unit::new(unit.sik.clone(), unit.kind, format!("{ns}.{}", unit.name));
    renamed.interface.clone_from(&unit.interface);
    renamed.attributes.clone_from(&unit.attributes);
    scope.add_unit(&renamed)
}

fn scope_of(lowered: &[LoweredArtefact]) -> GlobalScope {
    let mut scope = GlobalScope::new();
    for l in lowered {
        l.register(&mut scope);
    }
    scope
}

/// Links `files`: lowers each with `lower(index, externals)` until the global scope is stable,
/// then merges units and tags. `lower` must be deterministic.
pub fn link<F>(files: &[SourceFile], options: &LinkOptions, mut lower: F) -> Linked
where
    F: FnMut(usize, &GlobalScope) -> LoweredArtefact,
{
    let empty = GlobalScope::new();
    let mut lowered: Vec<LoweredArtefact> = (0..files.len()).map(|i| lower(i, &empty)).collect();
    let mut scope = scope_of(&lowered);
    let mut passes = 1;
    let mut converged = false;
    while passes < options.passes() {
        lowered = (0..files.len()).map(|i| lower(i, &scope)).collect();
        passes += 1;
        let next = scope_of(&lowered);
        let stable = next == scope;
        scope = next;
        if stable {
            converged = true;
            break;
        }
    }
    let mut diagnostics = Vec::new();
    if !converged {
        diagnostics.push(Diagnostic {
            code: "link.scope-not-converged".to_owned(),
            severity: Severity::Warning,
            message: format!(
                "the global symbol scope still changed after {passes} lowering passes; \
                 names that need more passes stay unresolved (widened)"
            ),
            source: None,
        });
    }
    // The units move out of the per-file lowerings into the merge: one copy per unit (LM-21).
    let mut unit_defs: BTreeMap<Sik, Vec<(usize, Unit)>> = BTreeMap::new();
    let mut linked_files: Vec<LinkedFile> = Vec::with_capacity(files.len());
    for (i, (source, l)) in files.iter().cloned().zip(lowered).enumerate() {
        let LoweredArtefact {
            units,
            tags,
            diagnostics: file_diagnostics,
            format_keys,
            engineering_version,
            tasks,
        } = l;
        let siks = units.iter().map(|u| u.sik.clone()).collect();
        for u in units {
            unit_defs.entry(u.sik.clone()).or_default().push((i, u));
        }
        linked_files.push(LinkedFile {
            source,
            lowered: LinkedArtefact {
                units: siks,
                tags,
                diagnostics: file_diagnostics,
                format_keys,
                engineering_version,
                tasks,
            },
        });
    }
    let (units, tags, definitions) = merge(&linked_files, unit_defs, &mut diagnostics);
    let tasks = merge_tasks(&linked_files, &mut diagnostics);
    case_clashes(&units, &tags, &mut diagnostics);
    Linked {
        files: linked_files,
        scope,
        passes,
        converged,
        units,
        tags,
        tasks,
        definitions,
        diagnostics,
    }
}

/// Declared tasks of all artefacts: the first declaration of a SIK in input order is kept; a
/// different later declaration is reported (LM-19).
fn merge_tasks(files: &[LinkedFile], diagnostics: &mut Vec<Diagnostic>) -> BTreeMap<Sik, Task> {
    let mut tasks: BTreeMap<Sik, Task> = BTreeMap::new();
    for f in files {
        for (sik, t) in &f.lowered.tasks {
            match tasks.get(sik) {
                None => {
                    tasks.insert(sik.clone(), t.clone());
                }
                Some(prev) => {
                    let same = prev.kind == t.kind
                        && prev.priority == t.priority
                        && prev.period_ns == t.period_ns
                        && prev.roots == t.roots
                        && prev.class == t.class;
                    if !same {
                        diagnostics.push(Diagnostic {
                            code: "link.task-conflict".to_owned(),
                            severity: Severity::Warning,
                            message: format!(
                                "task {} is declared differently in {}; the first declaration \
                                 is kept",
                                sik.as_str(),
                                f.source.path
                            ),
                            source: Some(src_ref(&f.source)),
                        });
                    }
                }
            }
        }
    }
    tasks
}

/// The name space of a scoped name: L5X routines and program tags are only visible inside
/// their program, so their names are compared within the program (the SIK's parent).
fn name_space(sik: &Sik, scoped: bool) -> String {
    if scoped {
        sik.as_str()
            .rsplit_once('/')
            .map_or_else(String::new, |(parent, _)| format!("{parent}/"))
    } else {
        String::new()
    }
}

type Merged = (
    BTreeMap<Sik, Unit>,
    BTreeMap<Sik, Declaration>,
    BTreeMap<Sik, Definition>,
);

fn src_ref(f: &SourceFile) -> SourceRef {
    SourceRef::artefact(f.sha256, f.path.clone(), f.format)
}

/// Merges the definitions of every unit (`unit_defs`: by SIK, in input order, with the index of
/// the defining file) and every tag of `files`.
fn merge(
    files: &[LinkedFile],
    unit_defs: BTreeMap<Sik, Vec<(usize, Unit)>>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Merged {
    let mut tag_defs: BTreeMap<Sik, Vec<(&SourceFile, &Declaration)>> = BTreeMap::new();
    for f in files {
        for (sik, d) in &f.lowered.tags {
            tag_defs
                .entry(sik.clone())
                .or_default()
                .push((&f.source, d));
        }
    }
    let mut units = BTreeMap::new();
    let mut tags = BTreeMap::new();
    let mut definitions = BTreeMap::new();
    for (sik, defs) in unit_defs {
        let defs: Vec<(&SourceFile, Unit)> = defs
            .into_iter()
            .filter_map(|(i, u)| files.get(i).map(|f| (&f.source, u)))
            .collect();
        let (unit, def) = merge_unit(&sik, defs, diagnostics);
        units.insert(sik.clone(), unit);
        definitions.insert(sik, def);
    }
    for (sik, defs) in tag_defs {
        let (decl, def) = merge_tag(&sik, &defs, diagnostics);
        tags.insert(sik.clone(), decl);
        if let Some(prev) = definitions.insert(sik.clone(), def) {
            // A unit and a tag with one SIK cannot happen (different SIK prefixes); keep the
            // unit's entry and report it rather than lose it.
            diagnostics.push(blocking(
                "link.sik-collision",
                format!("{} is both a unit and a tag", sik.as_str()),
                None,
            ));
            definitions.insert(sik, prev);
        }
    }
    (units, tags, definitions)
}

fn blocking(code: &str, message: String, source: Option<SourceRef>) -> Diagnostic {
    Diagnostic {
        code: code.to_owned(),
        severity: Severity::Blocking,
        message,
        source,
    }
}

fn paths_of<T>(defs: &[(&SourceFile, T)]) -> Vec<String> {
    defs.iter().map(|(f, _)| f.path.clone()).collect()
}

fn digest_of(hashes: &BTreeSet<String>) -> Sha256Digest {
    let list = hashes.iter().map(|h| Value::from(h.as_str())).collect();
    hash_value(HashKind::UnitSem, &Value::Array(list))
}

fn unit_hash(u: &Unit) -> String {
    // A structurally broken unit has no hash; its debug form still separates it from others.
    u.sem_hash().map_or_else(
        |e| {
            format!(
                "error:{e}:{}",
                lp_canon::sha256(format!("{u:?}").as_bytes()).to_hex()
            )
        },
        |h| h.to_hex(),
    )
}

/// Merges the definitions of one unit; takes them by value, so a single definition is moved,
/// not copied (LM-21).
fn merge_unit(
    sik: &Sik,
    defs: Vec<(&SourceFile, Unit)>,
    diagnostics: &mut Vec<Diagnostic>,
) -> (Unit, Definition) {
    if defs.len() <= 1 {
        return defs.into_iter().next().map_or_else(
            || {
                (
                    Unit::new(sik.clone(), UnitKind::Fc, ""),
                    Definition::Single {
                        path: String::new(),
                    },
                )
            },
            |(f, u)| {
                (
                    u,
                    Definition::Single {
                        path: f.path.clone(),
                    },
                )
            },
        );
    }
    let paths = paths_of(&defs);
    let hashes: BTreeSet<String> = defs.iter().map(|(_, u)| unit_hash(u)).collect();
    let source = defs.first().map(|(f, _)| src_ref(f));
    if hashes.len() == 1 {
        let count = defs.len();
        let mut it = defs.into_iter();
        let Some((_, mut unit)) = it.next() else {
            return (
                Unit::new(sik.clone(), UnitKind::Fc, ""),
                Definition::Identical { paths },
            );
        };
        for (f, u) in it {
            unit.provenance.extend(u.provenance);
            unit.provenance.push(src_ref(f));
        }
        diagnostics.push(blocking(
            "link.duplicate-unit",
            format!(
                "{} is defined {} times with the same semantic form in: {}",
                sik.as_str(),
                count,
                paths.join(", ")
            ),
            source,
        ));
        return (unit, Definition::Identical { paths });
    }
    let digest = digest_of(&hashes);
    diagnostics.push(blocking(
        "link.conflicting-definitions",
        format!(
            "{} is defined differently in: {}; the unit is opaque (reads and writes Top)",
            sik.as_str(),
            paths.join(", ")
        ),
        source,
    ));
    let refs: Vec<(&SourceFile, &Unit)> = defs.iter().map(|(f, u)| (*f, u)).collect();
    (
        conflict_unit(sik, &refs, digest),
        Definition::Conflicting { paths, digest },
    )
}

/// The fail-closed stand-in for conflicting definitions: no definition is preferred.
fn conflict_unit(sik: &Sik, defs: &[(&SourceFile, &Unit)], digest: Sha256Digest) -> Unit {
    let first = defs.first().map(|(_, u)| *u);
    let kinds: BTreeSet<UnitKind> = defs.iter().map(|(_, u)| u.kind).collect();
    let kind = first.map_or(UnitKind::Fc, |u| u.kind);
    let name = first.map_or_else(String::new, |u| u.name.clone());
    let mut unit = Unit::new(sik.clone(), kind, name);
    unit.namespace = first.and_then(|u| u.namespace.clone());
    unit.language = Fact::unknown("conflicting-definitions");
    unit.protection = Fact::unknown("conflicting-definitions");
    let classes: BTreeSet<SafetyClass> = defs.iter().map(|(_, u)| u.safety.class).collect();
    unit.safety = match classes.iter().next() {
        Some(c) if classes.len() == 1 => Safety::new(*c, "conflicting-definitions:agree"),
        _ => Safety::new(SafetyClass::Unknown, "conflicting-definitions"),
    };
    let interfaces: BTreeSet<String> = defs
        .iter()
        .map(|(_, u)| {
            let v: Vec<Value> = u
                .interface
                .iter()
                .map(|d| d.to_canonical(lp_ir::Form::Semantic))
                .collect();
            lp_canon::to_canonical_string(&Value::Array(v))
        })
        .collect();
    if interfaces.len() == 1 {
        unit.interface = first.map(|u| u.interface.clone()).unwrap_or_default();
    }
    unit.attributes
        .insert("lp.link.conflict", digest.to_hex(), AttrClass::Semantic);
    let kinds: Vec<&str> = kinds.iter().map(|k| k.as_str()).collect();
    unit.attributes
        .insert("lp.link.kinds", kinds.join(","), AttrClass::Semantic);
    let code = matches!(
        kind,
        UnitKind::Ob
            | UnitKind::Fb
            | UnitKind::Fc
            | UnitKind::Function
            | UnitKind::Program
            | UnitKind::Routine
            | UnitKind::Aoi
    );
    if code || kinds.len() > 1 {
        unit.body = Some(Body::Opaque(OpaqueBody {
            reason: OpaqueReason::Other("conflicting-definitions".to_owned()),
            operand_set: Fact::unknown("conflicting-definitions"),
            content_status: ContentStatus::Invisible,
            content_digest: Some(digest),
        }));
    }
    for (f, u) in defs {
        unit.provenance.extend(u.provenance.iter().cloned());
        unit.provenance.push(src_ref(f));
    }
    unit
}

fn merge_tag(
    sik: &Sik,
    defs: &[(&SourceFile, &Declaration)],
    diagnostics: &mut Vec<Diagnostic>,
) -> (Declaration, Definition) {
    let Some((first_file, first)) = defs.first() else {
        return (
            Declaration::new(
                "",
                Scope::GlobalTag,
                Type::Opaque {
                    reason: "missing".to_owned(),
                },
            ),
            Definition::Single {
                path: String::new(),
            },
        );
    };
    if defs.len() == 1 {
        return (
            (*first).clone(),
            Definition::Single {
                path: first_file.path.clone(),
            },
        );
    }
    let paths = paths_of(defs);
    let forms: BTreeSet<String> = defs
        .iter()
        .map(|(_, d)| lp_canon::to_canonical_string(&d.to_canonical(lp_ir::Form::Semantic)))
        .collect();
    let source = Some(src_ref(first_file));
    if forms.len() == 1 {
        diagnostics.push(blocking(
            "link.duplicate-tag",
            format!(
                "tag {} is defined {} times with the same semantic form in: {}",
                sik.as_str(),
                defs.len(),
                paths.join(", ")
            ),
            source,
        ));
        return ((*first).clone(), Definition::Identical { paths });
    }
    let digest = digest_of(
        &forms
            .iter()
            .map(|f| lp_canon::sha256(f.as_bytes()).to_hex())
            .collect(),
    );
    diagnostics.push(blocking(
        "link.conflicting-definitions",
        format!(
            "tag {} is defined differently in: {}; its type is opaque and its address unknown",
            sik.as_str(),
            paths.join(", ")
        ),
        source,
    ));
    let mut decl = Declaration::new(
        first.name.clone(),
        first.scope,
        Type::Opaque {
            reason: format!("conflicting-definitions:{}", digest.to_hex()),
        },
    );
    decl.address = Some(Fact::unknown("conflicting-definitions"));
    decl.safety = Safety::new(SafetyClass::Unknown, "conflicting-definitions");
    (decl, Definition::Conflicting { paths, digest })
}

/// Different SIKs whose (namespace-qualified) names are equal after ASCII case folding: references with another
/// spelling are ambiguous (unresolved, widened), so this is a warning (IR-05, L-03).
fn case_clashes(
    units: &BTreeMap<Sik, Unit>,
    tags: &BTreeMap<Sik, Declaration>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut by_key: BTreeMap<(bool, String), BTreeSet<&str>> = BTreeMap::new();
    for (sik, u) in units {
        let is_type = u.kind == UnitKind::Udt;
        let name = match u.namespace.as_deref() {
            Some(ns) if !ns.is_empty() => format!("{ns}.{}", u.name),
            _ => u.name.clone(),
        };
        let space = name_space(sik, u.kind == UnitKind::Routine);
        by_key
            .entry((is_type, format!("{space}{}", fold_key(&name))))
            .or_default()
            .insert(sik.as_str());
    }
    for (sik, d) in tags {
        let space = name_space(sik, d.scope == Scope::ProgramTag);
        by_key
            .entry((false, format!("tag:{space}{}", fold_key(&d.name))))
            .or_default()
            .insert(sik.as_str());
    }
    for siks in by_key.values().filter(|s| s.len() > 1) {
        diagnostics.push(Diagnostic {
            code: "link.case-clash".to_owned(),
            severity: Severity::Warning,
            message: format!(
                "names differ only in letter case: {}; references in another spelling are \
                 ambiguous and stay unresolved",
                siks.iter().copied().collect::<Vec<_>>().join(", ")
            ),
            source: None,
        });
    }
}

/// Canonical summary of the definitions table (for outputs).
pub fn definitions_value(defs: &BTreeMap<Sik, Definition>) -> Value {
    let mut o = Object::new();
    for (sik, d) in defs {
        let mut e = Object::new();
        e.insert("status", d.status());
        e.insert(
            "paths",
            Value::Array(d.paths().into_iter().map(Value::from).collect()),
        );
        if let Definition::Conflicting { digest, .. } = d {
            e.insert("digest", digest.to_hex());
        }
        o.insert(sik.as_str(), Value::Object(e));
    }
    Value::Object(o)
}
