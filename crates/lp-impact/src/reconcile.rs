//! Reconciliation with the vendor compare (`ANALYSIS_SPEC.md` §i; F-038, FR-040, FR-010).
//!
//! **Input.** No documented, exported machine-readable format of the TIA Portal compare result
//! is cited in `docs/research` (the compare result is "printable or PDF", research/04 [S28]
//! §10.5). The input is therefore a small LogicProof-defined JSON file,
//! `logicproof.vendor-compare/1`, that a person types from the compare editor or its printout
//! (FR-010: "entered manually … or attached as PDF with a typed list"). **It is not a vendor
//! format.** See `DESIGN_NOTES.md` RC-01 and `VENDOR_COMPARE_FORMAT.md`.
//!
//! **Reconciliation.** The vendor set `V` (block names) is compared with LogicProof's set
//! `L = L_body ∪ L_dep ∪ L_invisible`, restricted to the scope of the compare filter.
//! Every difference is a **blocking** finding (R1..R4) with candidate explanations that are
//! offered, never applied (AN-10). Reconciliation does not change verdicts. Its one link to
//! the verdicts is the V4 source of §g.3: an invisible-content unit within the compare scope
//! that the vendor list does not name has an established unchanged status
//! ([`Reconciliation::established_unchanged`], RC-07); one the list names never has.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use lp_canon::{HashKind, Object, Value, hash_value, to_canonical_string};
use lp_diff::{ChangeSet, ElementRef, LocRef, SeedRef, UnitStatus};
use lp_ir::{Body, ContentStatus, Location, Root, Sel, Sik};
use lp_model::ProjectModel;
use lp_model::tasks::ContextKind;
use serde::Deserialize;

/// Schema identifier of the user-typed vendor-compare list.
pub const INPUT_SCHEMA: &str = "logicproof.vendor-compare/1";

/// Schema identifier of the reconciliation JSON.
pub const SCHEMA: &str = "logicproof.reconciliation/1";

/// Maximum size of a vendor-compare file.
pub const MAX_INPUT_BYTES: usize = 16 * 1024 * 1024;

/// Maximum number of listed blocks.
pub const MAX_ENTRIES: usize = 100_000;

const MAX_TEXT_BYTES: usize = 4096;

/// The compare filter the person used (research/04 [S28] §10.5), as stated in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Filter {
    /// "Compare only F-blocks".
    FBlocks,
    /// "Compare only F-blocks relevant for certification". Which blocks it includes is
    /// `UNVERIFIED` (RC-04).
    FBlocksCertification,
    /// "Compare only standard blocks".
    StandardBlocks,
    /// No filter: the person states that the compare covered every block.
    All,
}

impl Filter {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FBlocks => "f-blocks",
            Self::FBlocksCertification => "f-blocks-relevant-for-certification",
            Self::StandardBlocks => "standard-blocks",
            Self::All => "all",
        }
    }

    /// Parses the canonical spelling.
    pub fn parse(s: &str) -> Option<Self> {
        [
            Self::FBlocks,
            Self::FBlocksCertification,
            Self::StandardBlocks,
            Self::All,
        ]
        .into_iter()
        .find(|f| f.as_str() == s)
    }

    /// `true` if a unit with this F-classification is within the compare scope.
    const fn covers(self, f_unit: bool) -> bool {
        match self {
            Self::FBlocks | Self::FBlocksCertification => f_unit,
            Self::StandardBlocks => !f_unit,
            Self::All => true,
        }
    }
}

/// One block the vendor compare shows as changed.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct VendorEntry {
    /// Block name, as shown by the vendor tool.
    pub name: String,
    /// Block number, if typed (secondary check).
    pub number: Option<u32>,
    /// Free text.
    pub note: Option<String>,
}

/// The user-typed vendor-compare list (`logicproof.vendor-compare/1`; not a vendor format).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VendorCompare {
    /// Who typed it from what (free text).
    pub source: Option<String>,
    /// Filter used in the compare.
    pub filter: Filter,
    /// Blocks shown as changed, sorted by name.
    pub changed: Vec<VendorEntry>,
    /// Old and new collective F-signature, as typed from the printout (human-entered;
    /// research/02 §1.4).
    pub signatures: Option<(String, String)>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEntry {
    name: String,
    #[serde(default)]
    number: Option<u32>,
    #[serde(default)]
    note: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawInput {
    schema: String,
    #[serde(default)]
    source: Option<String>,
    filter: String,
    changed: Vec<RawEntry>,
    #[serde(default)]
    collective_signature_old: Option<String>,
    #[serde(default)]
    collective_signature_new: Option<String>,
}

fn check_text(errors: &mut Vec<String>, field: &str, value: &str, name: bool) {
    if value.trim().is_empty() {
        errors.push(format!(
            "{field}: must not be empty (omit the field instead)"
        ));
    } else if value.len() > MAX_TEXT_BYTES {
        errors.push(format!("{field}: longer than {MAX_TEXT_BYTES} bytes"));
    } else if value
        .chars()
        .any(|c| c.is_control() && (name || !matches!(c, '\n' | '\t')))
    {
        errors.push(format!("{field}: contains a control character"));
    }
}

/// Normalised collective signature for comparison: whitespace and `_` removed, ASCII
/// lowercase (RC-06).
fn norm_signature(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && *c != '_')
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

impl VendorCompare {
    /// Parses and validates a vendor-compare list (all-or-nothing, every error listed).
    ///
    /// # Errors
    /// Every problem found.
    pub fn parse(text: &str) -> Result<Self, Vec<String>> {
        if text.len() > MAX_INPUT_BYTES {
            return Err(vec![format!(
                "file is {} bytes; the limit is {MAX_INPUT_BYTES} bytes",
                text.len()
            )]);
        }
        let raw: RawInput = serde_json::from_str(text).map_err(|e| vec![e.to_string()])?;
        let mut errors = Vec::new();
        if raw.schema != INPUT_SCHEMA {
            errors.push(format!(
                "schema: {:?}, expected {INPUT_SCHEMA:?}",
                raw.schema
            ));
        }
        if let Some(s) = &raw.source {
            check_text(&mut errors, "source", s, false);
        }
        let filter = Filter::parse(&raw.filter);
        if filter.is_none() {
            errors.push(format!(
                "filter: {:?} is not one of f-blocks, f-blocks-relevant-for-certification, \
                 standard-blocks, all",
                raw.filter
            ));
        }
        if raw.changed.len() > MAX_ENTRIES {
            errors.push(format!("changed: more than {MAX_ENTRIES} entries"));
        }
        let mut names = BTreeSet::new();
        let mut changed = Vec::new();
        for (i, e) in raw.changed.into_iter().enumerate() {
            check_text(&mut errors, &format!("changed[{i}].name"), &e.name, true);
            if let Some(n) = &e.note {
                check_text(&mut errors, &format!("changed[{i}].note"), n, false);
            }
            if !names.insert(e.name.clone()) {
                errors.push(format!("changed[{i}].name: {} listed twice", e.name));
            }
            changed.push(VendorEntry {
                name: e.name,
                number: e.number,
                note: e.note,
            });
        }
        changed.sort();
        let signatures = match (raw.collective_signature_old, raw.collective_signature_new) {
            (None, None) => None,
            (Some(a), Some(b)) => {
                check_text(&mut errors, "collective_signature_old", &a, true);
                check_text(&mut errors, "collective_signature_new", &b, true);
                Some((a, b))
            }
            _ => {
                errors.push(String::from(
                    "collective_signature_old and collective_signature_new: give both or neither",
                ));
                None
            }
        };
        match (filter, errors.is_empty()) {
            (Some(filter), true) => Ok(Self {
                source: raw.source,
                filter,
                changed,
                signatures,
            }),
            _ => Err(errors),
        }
    }

    /// The canonical form: entries sorted by name, absent fields omitted.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("schema", INPUT_SCHEMA);
        if let Some(s) = &self.source {
            o.insert("source", s.as_str());
        }
        o.insert("filter", self.filter.as_str());
        let es: Vec<Value> = self
            .changed
            .iter()
            .map(|e| {
                let mut x = Object::new();
                x.insert("name", e.name.as_str());
                if let Some(n) = e.number {
                    x.insert("number", n);
                }
                if let Some(n) = &e.note {
                    x.insert("note", n.as_str());
                }
                Value::Object(x)
            })
            .collect();
        o.insert("changed", Value::Array(es));
        if let Some((a, b)) = &self.signatures {
            o.insert("collective_signature_old", a.as_str());
            o.insert("collective_signature_new", b.as_str());
        }
        Value::Object(o)
    }

    /// Hash of the canonical form (`analysis` kind; a user input, D-10), hex.
    pub fn hash(&self) -> String {
        hash_value(HashKind::Analysis, &self.to_value()).to_hex()
    }
}

/// Kind of a reconciliation finding (§i).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FindingKind {
    /// R1: the vendor reports a change LogicProof does not see (`V \ L`).
    R1,
    /// R2: LogicProof reports a change the vendor does not (`L \ V`).
    R2,
    /// R3: a listed name is ambiguous (or its block number does not match).
    R3,
    /// R4: the collective F-signatures disagree with LogicProof's F-unit changes.
    R4,
}

impl FindingKind {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::R1 => "R1",
            Self::R2 => "R2",
            Self::R3 => "R3",
            Self::R4 => "R4",
        }
    }
}

/// A blocking finding: it needs a disposition with a reason before the record can be
/// submitted (AN-10). Candidates are offered, never applied.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    /// Kind.
    pub kind: FindingKind,
    /// Block name (or `collective F-signature`).
    pub subject: String,
    /// What differs.
    pub text: String,
    /// Candidate explanations (never applied automatically).
    pub candidates: Vec<String>,
}

/// One unit pair (old/new) LogicProof considers.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent facts about one unit pair"
)]
struct UnitView {
    /// Display name (new version if present).
    name: String,
    /// SIK in the old version.
    old: Option<Sik>,
    /// SIK in the new version.
    new: Option<Sik>,
    /// Diff status.
    status: UnitStatus,
    /// F-unit (safety class or F-runtime group member) in either version.
    f_unit: bool,
    /// Within the scope of the compare filter.
    in_scope: bool,
    /// Why LogicProof counts it as changed (`L_body`, `L_dep`, `L_invisible`); empty = not in
    /// `L`.
    lp_reasons: Vec<String>,
    /// Content not visible in either version.
    invisible: bool,
    /// Named in the vendor list.
    named: bool,
}

/// The reconciliation result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reconciliation {
    /// Hash of the vendor-compare list.
    pub input_hash: String,
    /// The list.
    pub input: VendorCompare,
    /// Vendor entries resolved to a unit pair and also in `L` (no mismatch): name → reasons.
    pub matched: BTreeMap<String, Vec<String>>,
    /// Invisible-content units the vendor names as changed: their unchanged status is not
    /// established (they drive V3/V4, never *not affected* from LogicProof alone).
    pub invisible_named: BTreeSet<String>,
    /// Invisible-content units whose unchanged status the list establishes (§g.3, RC-07):
    /// SIK → source text.
    pub established: BTreeMap<String, String>,
    /// Blocking findings, sorted.
    pub findings: Vec<Finding>,
    /// Notes (why nothing is established, filter caveats).
    pub notes: Vec<String>,
}

/// Units of the model's device that count as F-units: safety class or F-runtime group
/// membership (as lp-graph and lp-safety do).
fn f_units(model: &ProjectModel) -> BTreeSet<Sik> {
    let mut out = BTreeSet::new();
    if let Some(dev) = model.project.devices.get(&model.device) {
        for (s, u) in &dev.units {
            if u.safety.class == lp_ir::SafetyClass::Safety {
                out.insert(s.clone());
            }
        }
    }
    for rg in model.tasks.runtime_groups.values() {
        out.extend(rg.members.iter().cloned());
    }
    for c in model.tasks.contexts.values() {
        if c.kind == ContextKind::RuntimeGroup {
            out.extend(c.reach.iter().cloned());
            out.extend(c.roots.iter().cloned());
        }
    }
    out
}

fn invisible_units(model: &ProjectModel) -> BTreeSet<Sik> {
    model
        .project
        .devices
        .get(&model.device)
        .map(|dev| {
            dev.units
                .iter()
                .filter(|(_, u)| {
                    matches!(&u.body, Some(Body::Opaque(o)) if o.content_status == ContentStatus::Invisible)
                })
                .map(|(s, _)| s.clone())
                .collect()
        })
        .unwrap_or_default()
}

/// `true` if two global locations may overlap: same root, and no selector pair that tells
/// them apart (fields, constant indices and bits must differ to separate them).
fn overlaps(a: &Location, b: &Location) -> bool {
    a.root == b.root
        && a.path.iter().zip(&b.path).all(|(x, y)| match (x, y) {
            (Sel::Field(p), Sel::Field(q)) => p == q,
            (Sel::Elem(p), Sel::Elem(q)) => p == q,
            (Sel::Bit(p), Sel::Bit(q)) => p == q,
            _ => true,
        })
}

fn record_label(r: &lp_diff::ChangeRecord) -> String {
    r.element_new
        .as_ref()
        .or(r.element_old.as_ref())
        .map(ElementRef::label)
        .unwrap_or_default()
}

/// `L_dep` of one version (§i): units whose ops read or write a global declaration whose
/// address, I/O binding or type changed, with the reason per unit (RC-03).
fn dep_units(
    model: &ProjectModel,
    changes: &ChangeSet,
    old: bool,
) -> BTreeMap<Sik, BTreeSet<String>> {
    let mut targets: Vec<(Location, String)> = Vec::new();
    for r in changes.semantic() {
        let what: BTreeSet<&str> = r
            .edits
            .iter()
            .map(|e| e.at.as_str())
            .filter(|a| matches!(*a, "address" | "io" | "type"))
            .collect();
        if what.is_empty() {
            continue;
        }
        let seeds = if old { &r.seeds_old } else { &r.seeds_new };
        for s in seeds {
            if let SeedRef::Io(LocRef::Global(l)) | SeedRef::Access(LocRef::Global(l)) = s
                && matches!(l.root, Root::Decl { .. } | Root::Db { .. })
            {
                let text = format!(
                    "accesses {} ({} changed)",
                    record_label(r),
                    what.iter().copied().collect::<Vec<_>>().join(", ")
                );
                if !targets.iter().any(|(x, t)| x == l && *t == text) {
                    targets.push((l.clone(), text));
                }
            }
        }
    }
    let mut out: BTreeMap<Sik, BTreeSet<String>> = BTreeMap::new();
    if targets.is_empty() {
        return out;
    }
    let Some(dev) = model.project.devices.get(&model.device) else {
        return out;
    };
    for (sik, u) in &dev.units {
        let Some(Body::Networks(nets)) = &u.body else {
            continue;
        };
        for net in nets {
            for op in &net.ops.ops {
                let a = lp_model::access::op_access(&net.ops, op);
                for l in a.reads.iter().chain(&a.writes) {
                    for (c, text) in &targets {
                        if overlaps(l, c) {
                            out.entry(sik.clone()).or_default().insert(text.clone());
                        }
                    }
                }
            }
        }
    }
    out
}

/// Artefact hashes of the files that contain a unit.
fn artefacts(model: &ProjectModel, sik: &Sik) -> BTreeSet<String> {
    model
        .project
        .devices
        .get(&model.device)
        .and_then(|d| d.units.get(sik))
        .map(|u| {
            u.provenance
                .iter()
                .map(|p| p.artefact_sha256.to_hex())
                .collect()
        })
        .unwrap_or_default()
}

fn units_named<'a>(model: &'a ProjectModel, name: &str, fold: bool) -> Vec<(&'a Sik, &'a str)> {
    model
        .project
        .devices
        .get(&model.device)
        .map(|d| {
            d.units
                .iter()
                .filter(|(_, u)| {
                    if fold {
                        u.name.eq_ignore_ascii_case(name)
                    } else {
                        u.name == name
                    }
                })
                .map(|(s, u)| (s, u.name.as_str()))
                .collect()
        })
        .unwrap_or_default()
}

fn unit_number(model: &ProjectModel, sik: &Sik) -> Option<i64> {
    model
        .project
        .devices
        .get(&model.device)
        .and_then(|d| d.units.get(sik))
        .and_then(|u| u.number.as_ref())
        .and_then(|f| f.value().copied())
}

const fn changed_status(s: UnitStatus) -> bool {
    matches!(
        s,
        UnitStatus::Modified
            | UnitStatus::RenamedModified
            | UnitStatus::Added
            | UnitStatus::Removed
    )
}

/// Reconciles LogicProof's change set with the vendor-compare list (§i). `attested` are
/// invisible units whose unchanged status a person attested (IM-07), by SIK or name.
#[allow(
    clippy::too_many_lines,
    reason = "the sets L_body, L_dep, L_invisible and the rules R1..R4 in specification order"
)]
pub fn reconcile(
    old: &ProjectModel,
    new: &ProjectModel,
    changes: &ChangeSet,
    input: &VendorCompare,
    attested: &BTreeSet<String>,
) -> Reconciliation {
    let input_hash = input.hash();
    let short = input_hash[..12].to_owned();
    let (f_old, f_new) = (f_units(old), f_units(new));
    let (inv_old, inv_new) = (invisible_units(old), invisible_units(new));
    let (dep_old, dep_new) = (
        dep_units(old, changes, true),
        dep_units(new, changes, false),
    );
    let name_of = |m: &ProjectModel, s: &Sik| {
        m.project
            .devices
            .get(&m.device)
            .and_then(|d| d.units.get(s))
            .map_or_else(|| lp_diff::sik_name(s.as_str()), |u| u.name.clone())
    };
    let is_attested = |m: &ProjectModel, s: &Sik| {
        attested.contains(s.as_str()) || attested.contains(&name_of(m, s))
    };
    let mut views: Vec<UnitView> = Vec::new();
    let mut by_old: BTreeMap<Sik, usize> = BTreeMap::new();
    let mut by_new: BTreeMap<Sik, usize> = BTreeMap::new();
    for m in &changes.units {
        let name = match (&m.new, &m.old) {
            (Some(n), _) => name_of(new, n),
            (None, Some(o)) => name_of(old, o),
            (None, None) => continue,
        };
        let f_unit = m.old.as_ref().is_some_and(|s| f_old.contains(s))
            || m.new.as_ref().is_some_and(|s| f_new.contains(s));
        let invisible = m.old.as_ref().is_some_and(|s| inv_old.contains(s))
            || m.new.as_ref().is_some_and(|s| inv_new.contains(s));
        let attested_here = m.old.as_ref().is_some_and(|s| is_attested(old, s))
            || m.new.as_ref().is_some_and(|s| is_attested(new, s));
        let mut lp_reasons = Vec::new();
        if changed_status(m.status) {
            lp_reasons.push(format!("body: {}", m.status.as_str()));
        }
        let mut dep: BTreeSet<String> = BTreeSet::new();
        if let Some(s) = &m.old
            && let Some(d) = dep_old.get(s)
        {
            dep.extend(d.iter().cloned());
        }
        if let Some(s) = &m.new
            && let Some(d) = dep_new.get(s)
        {
            dep.extend(d.iter().cloned());
        }
        lp_reasons.extend(dep.into_iter().map(|d| format!("dependency: {d}")));
        if invisible && !attested_here {
            lp_reasons.push(String::from(
                "content not visible; unchanged status not established",
            ));
        }
        let i = views.len();
        if let Some(s) = &m.old {
            by_old.insert(s.clone(), i);
        }
        if let Some(s) = &m.new {
            by_new.insert(s.clone(), i);
        }
        views.push(UnitView {
            name,
            old: m.old.clone(),
            new: m.new.clone(),
            status: m.status,
            f_unit,
            in_scope: input.filter.covers(f_unit),
            lp_reasons,
            invisible,
            named: false,
        });
    }

    let mut findings: BTreeSet<Finding> = BTreeSet::new();
    let mut matched: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut invisible_named: BTreeSet<String> = BTreeSet::new();
    let mut unresolved = false;
    let tag_note = String::from(
        "a tag-table change outside the export may affect the block (research/04 [S28] §10.5: \
         \"changes of addresses in the tag table … have an effect on this block\")",
    );
    let miss_note = String::from(
        "if this is confirmed as a change LogicProof missed, log it as a P0 product defect \
         (FR-040)",
    );
    for e in &input.changed {
        let (o, n) = (
            units_named(old, &e.name, false),
            units_named(new, &e.name, false),
        );
        if o.len() > 1 || n.len() > 1 {
            unresolved = true;
            findings.insert(Finding {
                kind: FindingKind::R3,
                subject: e.name.clone(),
                text: format!(
                    "the name matches {} units in the old and {} in the new version",
                    o.len(),
                    n.len()
                ),
                candidates: vec![String::from(
                    "blocks with the same name in different namespaces or folders; identify \
                     the block by its number",
                )],
            });
            continue;
        }
        let io = o.first().and_then(|(s, _)| by_old.get(*s)).copied();
        let inn = n.first().and_then(|(s, _)| by_new.get(*s)).copied();
        let idx = match (io, inn) {
            (Some(a), Some(b)) if a != b => {
                unresolved = true;
                findings.insert(Finding {
                    kind: FindingKind::R3,
                    subject: e.name.clone(),
                    text: String::from(
                        "the name refers to different blocks in the old and the new version",
                    ),
                    candidates: vec![String::from(
                        "a block was renamed and another block took its name; the vendor \
                         compare may pair them differently from LogicProof",
                    )],
                });
                continue;
            }
            (Some(a), _) | (None, Some(a)) => a,
            (None, None) => {
                unresolved = true;
                let near: BTreeSet<&str> = units_named(old, &e.name, true)
                    .into_iter()
                    .chain(units_named(new, &e.name, true))
                    .map(|(_, n)| n)
                    .collect();
                let mut candidates = vec![
                    String::from(
                        "a system-generated F-block or other block that is not in the export",
                    ),
                    String::from("the export of either version is incomplete (A-09)"),
                ];
                if !near.is_empty() {
                    candidates.push(format!(
                        "the name was typed differently: blocks with this name in another \
                         letter case: {}",
                        near.into_iter().collect::<Vec<_>>().join(", ")
                    ));
                }
                candidates.push(miss_note.clone());
                findings.insert(Finding {
                    kind: FindingKind::R1,
                    subject: e.name.clone(),
                    text: String::from(
                        "the vendor compare shows the block as changed, but no unit of this \
                         name is in either exported version",
                    ),
                    candidates,
                });
                continue;
            }
        };
        if let Some(num) = e.number {
            let nums: BTreeSet<i64> = [
                views[idx].old.as_ref().and_then(|s| unit_number(old, s)),
                views[idx].new.as_ref().and_then(|s| unit_number(new, s)),
            ]
            .into_iter()
            .flatten()
            .collect();
            if !nums.is_empty() && !nums.contains(&i64::from(num)) {
                unresolved = true;
                findings.insert(Finding {
                    kind: FindingKind::R3,
                    subject: e.name.clone(),
                    text: format!(
                        "block number {num} does not match the exported number(s) {}",
                        nums.iter()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    candidates: vec![String::from(
                        "the number was typed wrongly, or the name refers to another block",
                    )],
                });
                continue;
            }
        }
        let v = &mut views[idx];
        v.named = true;
        if v.invisible {
            invisible_named.insert(v.name.clone());
        }
        if v.in_scope && !v.lp_reasons.is_empty() {
            matched.insert(e.name.clone(), v.lp_reasons.clone());
            continue;
        }
        let mut candidates = Vec::new();
        if v.lp_reasons.is_empty() {
            let files_old = v
                .old
                .as_ref()
                .map(|s| artefacts(old, s))
                .unwrap_or_default();
            let files_new = v
                .new
                .as_ref()
                .map(|s| artefacts(new, s))
                .unwrap_or_default();
            if files_old == files_new {
                candidates.push(String::from(
                    "LogicProof finds equal semantics, and the export files that contain the \
                     block are byte-identical in both versions",
                ));
            } else {
                candidates.push(String::from(
                    "LogicProof finds equal semantics; the export files that contain the block \
                     differ only in what LogicProof treats as noise (comments, layout, ids; \
                     FR-032), or in other blocks of the same file",
                ));
            }
            let info: BTreeSet<&str> = changes
                .records
                .iter()
                .filter(|r| !r.semantic)
                .filter(|r| {
                    [&r.element_old, &r.element_new]
                        .into_iter()
                        .flatten()
                        .any(|el| {
                            element_unit(el).is_some_and(|u| {
                                v.old.as_ref() == Some(u) || v.new.as_ref() == Some(u)
                            })
                        })
                })
                .flat_map(|r| r.categories.iter().map(|c| c.as_str()))
                .collect();
            if !info.is_empty() {
                candidates.push(format!(
                    "LogicProof records only informational changes for the block: {}",
                    info.into_iter().collect::<Vec<_>>().join(", ")
                ));
            }
        } else {
            candidates.push(format!(
                "LogicProof sees a change ({}) but does not count the block as within the \
                 compare scope ({}): it classifies the block as {}; possible misclassification",
                v.lp_reasons.join("; "),
                input.filter.as_str(),
                if v.f_unit { "an F-unit" } else { "standard" }
            ));
        }
        candidates.push(tag_note.clone());
        candidates.push(String::from(
            "content the export does not contain (hardware configuration, F-I/O parameters, \
             system-generated parts; A-09)",
        ));
        candidates.push(miss_note.clone());
        findings.insert(Finding {
            kind: FindingKind::R1,
            subject: e.name.clone(),
            text: String::from(
                "the vendor compare shows the block as changed; LogicProof does not see a \
                 change within the compare scope",
            ),
            candidates,
        });
    }

    // RC-07: V4 source. Only when every listed name resolved to one block, the filter's
    // scope is known, and LogicProof sees no other change in the unit.
    let mut notes = Vec::new();
    let mut established: BTreeMap<String, String> = BTreeMap::new();
    let scope_known = input.filter != Filter::FBlocksCertification;
    if input.filter == Filter::FBlocksCertification {
        notes.push(String::from(
            "filter f-blocks-relevant-for-certification: which F-blocks it includes is \
             UNVERIFIED, so the list establishes no unchanged status and an F-unit it omits may \
             be outside the filter",
        ));
    }
    if unresolved {
        notes.push(String::from(
            "the list has names that do not resolve to exactly one block (R1/R3 above), so it \
             establishes no unchanged status",
        ));
    }
    for v in &mut views {
        let only_invisible = v.lp_reasons.len() == 1
            && v.invisible
            && matches!(v.status, UnitStatus::Unchanged | UnitStatus::Renamed);
        if scope_known && !unresolved && v.in_scope && !v.named && only_invisible {
            let src = format!(
                "vendor compare list {short} (filter {}) does not name it, and it is within \
                 the compare scope",
                input.filter.as_str()
            );
            for s in v.old.iter().chain(&v.new) {
                established.insert(s.as_str().to_owned(), src.clone());
            }
            v.lp_reasons.clear();
        }
    }

    // R2: L \ V.
    for v in views.iter().filter(|v| v.in_scope && !v.named) {
        if v.lp_reasons.is_empty() {
            continue;
        }
        let mut candidates = Vec::new();
        if input.filter != Filter::All {
            candidates.push(format!(
                "the change is outside the filter the compare used ({})",
                input.filter.as_str()
            ));
        }
        if input.filter == Filter::FBlocksCertification {
            candidates.push(String::from(
                "which F-blocks the filter \"relevant for certification\" includes is UNVERIFIED",
            ));
        }
        if v.status == UnitStatus::Unchanged || v.status == UnitStatus::Renamed {
            if v.lp_reasons.iter().any(|r| r.starts_with("dependency:")) {
                candidates.push(String::from(
                    "the block itself is unchanged; only a declaration it accesses changed \
                     (whether the vendor compare lists such blocks is UNVERIFIED)",
                ));
            }
            if v.invisible {
                candidates.push(String::from(
                    "content not visible: LogicProof cannot tell whether the block changed",
                ));
            }
        } else {
            candidates.push(String::from(
                "an attribute change LogicProof counts as semantic but the vendor compare does \
                 not (possible noise-rule gap, IR-08)",
            ));
        }
        candidates.push(String::from(
            "the typed vendor list is incomplete (a block was not copied from the compare)",
        ));
        if v.f_unit {
            candidates.push(String::from(
                "LogicProof classifies a standard block as an F-unit (safety class or \
                 F-runtime group membership)",
            ));
        }
        findings.insert(Finding {
            kind: FindingKind::R2,
            subject: v.name.clone(),
            text: format!(
                "LogicProof sees a change ({}) that the vendor compare list does not show",
                v.lp_reasons.join("; ")
            ),
            candidates,
        });
    }

    // R4: collective F-signatures against L restricted to F-units.
    if let Some((a, b)) = &input.signatures {
        let lf: Vec<&str> = views
            .iter()
            .filter(|v| v.f_unit && !v.lp_reasons.is_empty())
            .map(|v| v.name.as_str())
            .collect();
        let same = norm_signature(a) == norm_signature(b);
        if !same && lf.is_empty() {
            findings.insert(Finding {
                kind: FindingKind::R4,
                subject: String::from("collective F-signature"),
                text: format!(
                    "the collective F-signature changed ({a} → {b}), but LogicProof finds no \
                     F-unit change"
                ),
                candidates: vec![
                    String::from(
                        "a change outside the export (hardware configuration, F-I/O \
                         parameters, system-generated F-blocks; A-09)",
                    ),
                    String::from("the signatures were typed from printouts of other versions"),
                    miss_note.clone(),
                ],
            });
        } else if same && !lf.is_empty() {
            findings.insert(Finding {
                kind: FindingKind::R4,
                subject: String::from("collective F-signature"),
                text: format!(
                    "the collective F-signature is unchanged ({a}), but LogicProof finds F-unit \
                     changes: {}",
                    lf.join(", ")
                ),
                candidates: vec![
                    String::from("the signatures were typed from printouts of other versions"),
                    String::from(
                        "LogicProof counts a change the signature does not cover (possible \
                         noise-rule gap or F-unit misclassification)",
                    ),
                ],
            });
        }
    }

    Reconciliation {
        input_hash,
        input: input.clone(),
        matched,
        invisible_named,
        established,
        findings: findings.into_iter().collect(),
        notes,
    }
}

fn element_unit(e: &ElementRef) -> Option<&Sik> {
    match e {
        ElementRef::Unit { unit, .. }
        | ElementRef::Member { unit, .. }
        | ElementRef::Network { unit, .. }
        | ElementRef::Op { unit, .. } => Some(unit),
        _ => None,
    }
}

fn strs<'a>(v: impl IntoIterator<Item = &'a String>) -> Value {
    Value::Array(v.into_iter().map(|s| Value::from(s.as_str())).collect())
}

impl Reconciliation {
    /// `true` if a blocking finding exists (AN-10).
    pub fn blocking(&self) -> bool {
        !self.findings.is_empty()
    }

    /// The V4 evidence for [`crate::ImpactOptions::unchanged_evidence`] (RC-07).
    pub fn established_unchanged(&self) -> BTreeMap<String, String> {
        self.established.clone()
    }

    /// The canonical JSON value.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("schema", SCHEMA);
        o.insert("analysis_version", lp_ir::ANALYSIS_VERSION);
        o.insert("input", self.input.to_value());
        o.insert("input_hash", self.input_hash.as_str());
        let mut m = Object::new();
        for (k, v) in &self.matched {
            m.insert(k.as_str(), strs(v));
        }
        o.insert("matched", Value::Object(m));
        o.insert("invisible_named", strs(&self.invisible_named));
        let mut e = Object::new();
        for (k, v) in &self.established {
            e.insert(k.as_str(), v.as_str());
        }
        o.insert("established_unchanged", Value::Object(e));
        let fs: Vec<Value> = self
            .findings
            .iter()
            .map(|f| {
                let mut x = Object::new();
                x.insert("kind", f.kind.as_str());
                x.insert("subject", f.subject.as_str());
                x.insert("text", f.text.as_str());
                x.insert("candidates", strs(&f.candidates));
                x.insert("blocking", true);
                Value::Object(x)
            })
            .collect();
        o.insert("findings", Value::Array(fs));
        o.insert("notes", strs(&self.notes));
        Value::Object(o)
    }

    /// Canonical JSON text (RFC 8785).
    pub fn to_json(&self) -> String {
        to_canonical_string(&self.to_value())
    }

    /// Hash of the canonical JSON (`analysis` kind), hex.
    pub fn hash(&self) -> String {
        hash_value(HashKind::Analysis, &self.to_value()).to_hex()
    }

    /// Human-readable text.
    pub fn render_text(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(
            s,
            "Reconciliation with the vendor compare (the vendor compare stays the authority; \
             LogicProof flags every difference for a disposition by a person)."
        );
        let _ = writeln!(
            s,
            "Vendor list: {} ({}; typed by a person, not a vendor file), filter {}, {} \
             block(s). Reconciliation hash: {}.",
            self.input_hash,
            INPUT_SCHEMA,
            self.input.filter.as_str(),
            self.input.changed.len(),
            self.hash()
        );
        if let Some(src) = &self.input.source {
            let _ = writeln!(s, "Source: {src}");
        }
        if !self.matched.is_empty() {
            let _ = writeln!(s, "\nListed by the vendor and seen by LogicProof:");
            for (k, v) in &self.matched {
                let _ = writeln!(s, "  {k}: {}", v.join("; "));
            }
        }
        if !self.invisible_named.is_empty() {
            let _ = writeln!(
                s,
                "\nContent not visible and listed as changed by the vendor (unchanged status \
                 not established; functions whose slice contains them stay unknown):"
            );
            for n in &self.invisible_named {
                let _ = writeln!(s, "  {n}");
            }
        }
        if !self.established.is_empty() {
            let _ = writeln!(
                s,
                "\nContent not visible, within the compare scope and not listed (unchanged \
                 status established from the vendor list, rule V4):"
            );
            for (k, v) in &self.established {
                let _ = writeln!(s, "  {}: {v}", lp_diff::sik_name(k));
            }
        }
        if self.findings.is_empty() {
            let _ = writeln!(s, "\nNo differences found.");
        } else {
            let _ = writeln!(
                s,
                "\nBlocking findings ({}); each needs a disposition with a reason before the \
                 change record can be submitted:",
                self.findings.len()
            );
            for f in &self.findings {
                let _ = writeln!(s, "  [{}] {}: {}", f.kind.as_str(), f.subject, f.text);
                for c in &f.candidates {
                    let _ = writeln!(s, "      candidate: {c}");
                }
            }
        }
        for n in &self.notes {
            let _ = writeln!(s, "note: {n}");
        }
        s
    }
}
