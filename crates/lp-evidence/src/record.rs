//! The change record (PRD F-050, M6-lite): one change analysis bound by hash to its inputs,
//! tool versions, options, change set and impact report, plus the human decision, as an
//! in-toto statement in a DSSE envelope (ADR-0009). Composition in `DESIGN_NOTES.md` EV-01..
//! EV-04.

use std::collections::{BTreeMap, BTreeSet};

use lp_canon::{HashKind, Object, Sha256Digest, Value, hash_value};
use lp_ir::{ArtefactPath, ToolVersions};

use crate::EvidenceError;
use crate::dsse::{Envelope, PAYLOAD_TYPE_IN_TOTO};
use crate::json::Fields;
use crate::keys::Signer;
use crate::statement::{PREDICATE_BASE, Statement, Subject};
use crate::time::check_rfc3339;

/// `schema` of the predicate.
pub const RECORD_SCHEMA: &str = "logicproof.change-record/1";
/// `schema` of the binding document (what the `record` hash covers) when no vendor-compare
/// list was used. Records of this schema stay valid and are still written in that case, so
/// their bytes and hashes do not change (EV-17).
pub const BINDING_SCHEMA: &str = "logicproof.record-binding/1";
/// `schema` of the binding document when a typed vendor-compare list was used: schema 1 plus
/// the member `vendor_compare` (ADR-0026 condition 1, EV-17).
pub const BINDING_SCHEMA_V2: &str = "logicproof.record-binding/2";
/// `schema` of the binding document when the safety rule checks ran (`lp-rules`, ADR-0036,
/// EV-24): schema 1 plus the member `rules`, and `vendor_compare` when a list was used.
/// Records without rule checks keep schema 1 or 2, so their bytes and hashes do not change.
pub const BINDING_SCHEMA_V3: &str = "logicproof.record-binding/3";
/// `schema` of the binding document when the analysis ran with graph limits other than the
/// defaults (ADR-0060, EV-28): schema 3 with `rules` optional, plus the members
/// `options.max_counted_nodes` and `options.is_clone_budget`. Records with the default limits
/// keep schema 1, 2 or 3, so their bytes and hashes do not change.
pub const BINDING_SCHEMA_V4: &str = "logicproof.record-binding/4";
/// `schema` of the vendor-compare list format bound by a schema-2 binding (a LogicProof file a
/// person types from the vendor compare; not a vendor format).
pub const VENDOR_COMPARE_SCHEMA: &str = "logicproof.vendor-compare/1";
/// Subject name of the vendor-compare list file.
pub const SUBJECT_VENDOR_COMPARE: &str = "vendor-compare";
/// Subject name of the safety-function register file.
pub const SUBJECT_REGISTER: &str = "register";
/// Subject name of the hints file.
pub const SUBJECT_HINTS: &str = "hints";
/// Subject name of the impact report (canonical JSON bytes of `logicproof.impact/1`).
pub const SUBJECT_REPORT: &str = "impact-report";

/// What a valid signature on a record shows and what it does not (EV-12). Part of every
/// signed record and of the `verify` output.
pub const NOTICE: &str = "This record is evidence for a review by a qualified person. A valid signature shows that the record has not changed since it was signed and that it was signed with the named key. It does not show that the analysis is correct or complete, and it does not replace the vendor compare, the safety printout or the functional tests. LogicProof flags and suggests; people decide.";

/// The graph limits of an analysis (`analysis.max_counted_nodes`, ADR-0059 AN-04a, and
/// `analysis.is_clone_budget`, AN-04; settable since ADR-0060, EV-28). A binding records them
/// only when they differ from [`AnalysisLimits::default`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AnalysisLimits {
    /// `analysis.max_counted_nodes`: the most counted nodes a graph may have.
    pub max_counted_nodes: u64,
    /// `analysis.is_clone_budget`: the most cloned ops in `is` mode.
    pub is_clone_budget: u64,
}

impl AnalysisLimits {
    /// Default of `analysis.max_counted_nodes` (the value of `lp_graph::DEFAULT_MAX_COUNTED_NODES`;
    /// a test in `lp-pipeline` keeps them equal).
    pub const DEFAULT_MAX_COUNTED_NODES: u64 = 5_000_000;
    /// Default of `analysis.is_clone_budget` (as `lp_graph::DEFAULT_IS_CLONE_BUDGET`).
    pub const DEFAULT_IS_CLONE_BUDGET: u64 = 5_000_000;
    /// Smallest value a setting accepts (ADR-0060): below it even small projects are refused,
    /// so a smaller value is taken for a typing error.
    pub const MIN: u64 = 1_000;
    /// Largest value a setting accepts (ADR-0060): 20 times the default. At the 1.1 to 5 KiB
    /// per counted node ADR-0059 measured, a graph of this size needs 110 GB or more, far
    /// beyond the 8 GB of NFR-003.
    pub const MAX: u64 = 100_000_000;

    /// The defaults.
    pub const DEFAULT: Self = Self {
        max_counted_nodes: Self::DEFAULT_MAX_COUNTED_NODES,
        is_clone_budget: Self::DEFAULT_IS_CLONE_BUDGET,
    };

    /// Both settings are the defaults.
    pub fn is_default(&self) -> bool {
        *self == Self::DEFAULT
    }

    /// `None` for the defaults, else the limits: what a binding, a job or a report records.
    pub fn non_default(self) -> Option<Self> {
        (!self.is_default()).then_some(self)
    }

    /// Checks both settings against [`Self::MIN`] and [`Self::MAX`].
    ///
    /// # Errors
    /// One message per setting out of range, naming it.
    pub fn check(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        for (name, v) in [
            ("analysis.max_counted_nodes", self.max_counted_nodes),
            ("analysis.is_clone_budget", self.is_clone_budget),
        ] {
            if !(Self::MIN..=Self::MAX).contains(&v) {
                errors.push(format!(
                    "{name}: {v} is outside {} to {}",
                    Self::MIN,
                    Self::MAX
                ));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// The canonical JSON object `{is_clone_budget, max_counted_nodes}` (impact report, slice
    /// output, server views).
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("max_counted_nodes", count(self.max_counted_nodes));
        o.insert("is_clone_budget", count(self.is_clone_budget));
        Value::Object(o)
    }

    /// Reads [`Self::to_value`]'s form strictly (both members, non-negative integers, no
    /// other member). The range is not checked here: a verifier reads what an older or newer
    /// tool recorded.
    ///
    /// # Errors
    /// [`EvidenceError::Format`] naming the problem.
    pub fn from_value(v: &Value, ctx: &str) -> Result<Self, EvidenceError> {
        let mut f = Fields::new(v, ctx)?;
        let l = Self {
            max_counted_nodes: f.uint("max_counted_nodes")?,
            is_clone_budget: f.uint("is_clone_budget")?,
        };
        f.done()?;
        Ok(l)
    }
}

impl Default for AnalysisLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Maximum length of the reviewer field, in characters.
pub const MAX_REVIEWER_CHARS: usize = 200;
/// Maximum length of the `typed_by` field of a vendor-compare list, in characters.
pub const MAX_TYPED_BY_CHARS: usize = 200;
/// Maximum length of the reason field, in characters.
pub const MAX_REASON_CHARS: usize = 4000;

/// The predicate type of a change record.
pub fn change_record_type() -> String {
    format!("{PREDICATE_BASE}/change-record/v1")
}

/// One version of the project as analysed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputVersion {
    /// Every file read, as (normalised relative path, plain SHA-256), sorted by path bytes.
    pub files: Vec<(String, Sha256Digest)>,
    /// The `snapshot` hash over `files` (FR-008).
    pub snapshot_id: Sha256Digest,
    /// The `project.sem` hash of the linked project.
    pub project_sem: Sha256Digest,
    /// `true` if intake or linking reported blocking diagnostics.
    pub blocking: bool,
}

/// The verdict of one confirmed safety function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionVerdict {
    /// Safety-function id from the register.
    pub id: String,
    /// Verdict as spelled in the impact report.
    pub verdict: String,
}

/// The typed vendor-compare list an analysis used (ADR-0026 condition 1, EV-17).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VendorCompareBinding {
    /// Plain SHA-256 of the list file.
    pub sha256: Sha256Digest,
    /// Hash of the canonical form of the list (`analysis` kind, as `lp-impact` computes it).
    pub content_hash: Sha256Digest,
    /// Who typed the list from the vendor compare, as stated (a pseudonymous person id is
    /// recommended); not authenticated by the record.
    pub typed_by: String,
}

/// One rule finding a record binds (EV-24): its content-derived id, rule and whether it needs
/// a disposition before approval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleFindingBinding {
    /// Finding id (`RF-…`, derived from the canonical identity of the violation).
    pub id: String,
    /// Rule id (`RC-01` …).
    pub rule: String,
    /// Needs a disposition before approval.
    pub blocking: bool,
}

/// The safety rule checks an analysis ran (`lp-rules`, EV-24): which rule set, and its
/// findings. The full rule report is part of the bound impact report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulesBinding {
    /// Rule-set id (`logicproof.safety-rules`).
    pub set_id: String,
    /// Rule-set version (`YYYY.N`).
    pub set_version: String,
    /// Rule-set content hash.
    pub content_hash: Sha256Digest,
    /// Number of rules that were not fully checked (`partial` or `not-checked`).
    pub not_fully_checked: u64,
    /// Findings, in report order.
    pub findings: Vec<RuleFindingBinding>,
}

/// Everything the `record` hash covers (EV-02).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    /// Version of the `logicproof` tool that ran the analysis.
    pub tool_version: String,
    /// Versions of the IR, canonical form, catalogue, attribute table, hash and analysis.
    pub tool_versions: ToolVersions,
    /// Instruction catalogue version (e.g. `2026.12.1`).
    pub catalogue_version: String,
    /// Instruction catalogue `content_hash`.
    pub catalogue_hash: Sha256Digest,
    /// Slicing mode (`ci`, `is`, `ci+refine`).
    pub mode: String,
    /// Analysis option `analysis.kills`.
    pub kills: bool,
    /// The old version.
    pub old: InputVersion,
    /// The new version.
    pub new: InputVersion,
    /// Plain SHA-256 of the register file.
    pub register_sha256: Sha256Digest,
    /// `sf.register` hash of the parsed register (normalised content).
    pub register_hash: Sha256Digest,
    /// Plain SHA-256 of the hints file, if one was used.
    pub hints_sha256: Option<Sha256Digest>,
    /// Change-set hash (`logicproof.diff/1`).
    pub diff_hash: Sha256Digest,
    /// `schema` of the impact report.
    pub impact_schema: String,
    /// Plain SHA-256 of the canonical impact-report bytes.
    pub impact_sha256: Sha256Digest,
    /// `analysis` hash of the impact report (the analysis output hash, EP-13).
    pub impact_hash: Sha256Digest,
    /// Verdict per confirmed function, in report order.
    pub functions: Vec<FunctionVerdict>,
    /// Number of calls of unknown code that limit verdicts.
    pub unresolved_calls: u64,
    /// The vendor-compare list, if the analysis used one (then the binding is schema 2, or 3
    /// with rule checks).
    pub vendor_compare: Option<VendorCompareBinding>,
    /// The safety rule checks, if the analysis ran them (then the binding is schema 3, or 4
    /// with limits).
    pub rules: Option<RulesBinding>,
    /// The graph limits, when they are not the defaults (then the binding is schema 4,
    /// ADR-0060 EV-28). `None`: the defaults of the recorded tool version.
    pub limits: Option<AnalysisLimits>,
}

/// The human decision on the record (EV-04). Supplied by the caller; the CLI does not
/// authenticate the reviewer, and the record says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DecisionKind {
    /// The reviewer accepts the impact analysis as the basis for revalidation.
    Approved,
    /// The reviewer rejects the analysis (rework needed).
    Rejected,
    /// The reviewer needs more analysis before deciding.
    NeedsAnalysis,
}

impl DecisionKind {
    /// Every kind.
    pub const ALL: [Self; 3] = [Self::Approved, Self::Rejected, Self::NeedsAnalysis];

    /// Canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Approved => "approved",
            Self::Rejected => "rejected",
            Self::NeedsAnalysis => "needs-analysis",
        }
    }

    /// Parses the canonical spelling.
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == s)
    }
}

/// The human decision section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    /// Reviewer identifier as given (a pseudonymous person id is recommended, ADR-0010).
    pub reviewer: String,
    /// The decision.
    pub decision: DecisionKind,
    /// The reason given.
    pub reason: String,
    /// When the decision was taken (RFC 3339, supplied by the caller).
    pub at: String,
}

impl Decision {
    /// Checks the fields.
    ///
    /// # Errors
    /// Every problem, one message each.
    pub fn check(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        text_field(
            &mut errors,
            "reviewer",
            &self.reviewer,
            MAX_REVIEWER_CHARS,
            false,
        );
        text_field(&mut errors, "reason", &self.reason, MAX_REASON_CHARS, true);
        if let Err(e) = check_rfc3339(&self.at) {
            errors.push(format!("at: {e}"));
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

pub(crate) fn text_field(
    errors: &mut Vec<String>,
    name: &str,
    v: &str,
    max: usize,
    newlines: bool,
) {
    if v.trim().is_empty() {
        errors.push(format!("{name}: must not be empty"));
    }
    if v.chars().count() > max {
        errors.push(format!("{name}: longer than {max} characters"));
    }
    if v.chars()
        .any(|c| c.is_control() && !(newlines && c == '\n'))
    {
        errors.push(format!("{name}: contains control characters"));
    }
}

/// A change record: the binding plus the decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeRecord {
    /// What the record hash covers.
    pub binding: Binding,
    /// The decision.
    pub decision: Decision,
}

fn digest_value(d: &Sha256Digest) -> Value {
    Value::from(d.to_hex())
}

/// A count as a canonical integer (`null` if out of range; `Binding::check` refuses that).
fn count<T>(n: T) -> Value
where
    lp_canon::Int: TryFrom<T>,
{
    lp_canon::Int::try_from(n).map_or(Value::Null, Value::Int)
}

fn tool_versions_value(t: &ToolVersions) -> Value {
    let mut o = Object::new();
    o.insert("lpir_schema", t.lpir_schema.as_str());
    o.insert("canon", t.canon.as_str());
    o.insert("catalogue", t.catalogue.as_str());
    o.insert("attr_table", t.attr_table.as_str());
    o.insert("hash_alg", t.hash_alg.as_str());
    o.insert("analysis", t.analysis.as_str());
    let mut c = Object::new();
    for (k, v) in &t.components {
        c.insert(k.as_str(), v.as_str());
    }
    o.insert("components", Value::Object(c));
    Value::Object(o)
}

fn parse_tool_versions(v: &Value) -> Result<ToolVersions, EvidenceError> {
    let mut f = Fields::new(v, "binding.tool_versions")?;
    let mut components = BTreeMap::new();
    let Value::Object(cs) = f.get("components")? else {
        return Err(EvidenceError::Format(
            "binding.tool_versions.components: expected an object".to_owned(),
        ));
    };
    for (k, v) in cs.iter() {
        let Value::String(s) = v else {
            return Err(EvidenceError::Format(format!(
                "binding.tool_versions.components.{k}: expected a string"
            )));
        };
        components.insert(k.to_owned(), s.clone());
    }
    let t = ToolVersions {
        lpir_schema: f.str("lpir_schema")?.to_owned(),
        canon: f.str("canon")?.to_owned(),
        catalogue: f.str("catalogue")?.to_owned(),
        attr_table: f.str("attr_table")?.to_owned(),
        hash_alg: f.str("hash_alg")?.to_owned(),
        analysis: f.str("analysis")?.to_owned(),
        components,
    };
    f.done()?;
    Ok(t)
}

fn version_value(v: &InputVersion) -> Value {
    let mut o = Object::new();
    o.insert("snapshot_id", digest_value(&v.snapshot_id));
    o.insert("project_sem", digest_value(&v.project_sem));
    o.insert("files", count(v.files.len()));
    o.insert("blocking", v.blocking);
    Value::Object(o)
}

impl Binding {
    /// The binding schema: [`BINDING_SCHEMA_V4`] with graph limits other than the defaults,
    /// else [`BINDING_SCHEMA_V3`] with rule checks, else [`BINDING_SCHEMA_V2`] with a
    /// vendor-compare list, else [`BINDING_SCHEMA`].
    pub const fn schema(&self) -> &'static str {
        if self.limits.is_some() {
            BINDING_SCHEMA_V4
        } else if self.rules.is_some() {
            BINDING_SCHEMA_V3
        } else if self.vendor_compare.is_some() {
            BINDING_SCHEMA_V2
        } else {
            BINDING_SCHEMA
        }
    }

    /// The binding document (canonical JSON value). The `record` hash is taken over it.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("schema", self.schema());
        let mut tool = Object::new();
        tool.insert("name", "logicproof");
        tool.insert("version", self.tool_version.as_str());
        o.insert("tool", Value::Object(tool));
        o.insert("analysis_version", self.tool_versions.analysis.as_str());
        o.insert("tool_versions", tool_versions_value(&self.tool_versions));
        let mut cat = Object::new();
        cat.insert("version", self.catalogue_version.as_str());
        cat.insert("content_hash", digest_value(&self.catalogue_hash));
        o.insert("catalogue", Value::Object(cat));
        let mut opts = Object::new();
        opts.insert("mode", self.mode.as_str());
        opts.insert("kills", self.kills);
        if let Some(l) = &self.limits {
            opts.insert("max_counted_nodes", count(l.max_counted_nodes));
            opts.insert("is_clone_budget", count(l.is_clone_budget));
        }
        o.insert("options", Value::Object(opts));
        let mut inputs = Object::new();
        inputs.insert("old", version_value(&self.old));
        inputs.insert("new", version_value(&self.new));
        o.insert("inputs", Value::Object(inputs));
        let mut reg = Object::new();
        reg.insert("sha256", digest_value(&self.register_sha256));
        reg.insert("sf_register_hash", digest_value(&self.register_hash));
        o.insert("register", Value::Object(reg));
        let mut hints = Object::new();
        hints.insert("given", self.hints_sha256.is_some());
        if let Some(h) = &self.hints_sha256 {
            hints.insert("sha256", digest_value(h));
        }
        o.insert("hints", Value::Object(hints));
        if let Some(vc) = &self.vendor_compare {
            let mut v = Object::new();
            v.insert("schema", VENDOR_COMPARE_SCHEMA);
            v.insert("sha256", digest_value(&vc.sha256));
            v.insert("content_hash", digest_value(&vc.content_hash));
            v.insert("typed_by", vc.typed_by.as_str());
            o.insert("vendor_compare", Value::Object(v));
        }
        if let Some(r) = &self.rules {
            o.insert("rules", rules_value(r));
        }
        o.insert("diff_hash", digest_value(&self.diff_hash));
        let mut imp = Object::new();
        imp.insert("schema", self.impact_schema.as_str());
        imp.insert("sha256", digest_value(&self.impact_sha256));
        imp.insert("analysis_hash", digest_value(&self.impact_hash));
        imp.insert(
            "functions",
            Value::Array(
                self.functions
                    .iter()
                    .map(|f| {
                        let mut x = Object::new();
                        x.insert("id", f.id.as_str());
                        x.insert("verdict", f.verdict.as_str());
                        Value::Object(x)
                    })
                    .collect(),
            ),
        );
        imp.insert("unresolved_calls", count(self.unresolved_calls));
        o.insert("impact", Value::Object(imp));
        Value::Object(o)
    }

    /// The `record` hash (`IR_SPEC.md` §11; ADR-0011): what a decision or approval binds to.
    pub fn record_hash(&self) -> Sha256Digest {
        hash_value(HashKind::Record, &self.to_value())
    }

    /// Checks the binding before it is signed.
    ///
    /// # Errors
    /// Every problem, one message each.
    pub fn check(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        for (side, v) in [("old", &self.old), ("new", &self.new)] {
            match snapshot_of(&v.files) {
                Ok(s) if s == v.snapshot_id => {}
                Ok(_) => errors.push(format!(
                    "inputs.{side}: snapshot id does not match the files"
                )),
                Err(e) => errors.push(format!("inputs.{side}: {e}")),
            }
        }
        for (side, v) in [("old", &self.old), ("new", &self.new)] {
            if v.files
                .windows(2)
                .any(|w| w[0].0.as_bytes() >= w[1].0.as_bytes())
            {
                errors.push(format!(
                    "inputs.{side}: files must be sorted by path bytes without duplicates"
                ));
            }
        }
        if lp_canon::Int::try_from(self.unresolved_calls).is_err() {
            errors.push("impact.unresolved_calls: out of range".to_owned());
        }
        if let Some(vc) = &self.vendor_compare {
            text_field(
                &mut errors,
                "vendor_compare.typed_by",
                &vc.typed_by,
                MAX_TYPED_BY_CHARS,
                false,
            );
        }
        if let Some(l) = &self.limits {
            if l.is_default() {
                errors.push(
                    "options: the graph limits are the defaults; a binding records only other values"
                        .to_owned(),
                );
            }
            if let Err(e) = l.check() {
                errors.extend(e.into_iter().map(|m| format!("options: {m}")));
            }
        }
        if let Some(r) = &self.rules {
            if lp_canon::Int::try_from(r.not_fully_checked).is_err() {
                errors.push("rules.not_fully_checked: out of range".to_owned());
            }
            for (k, v) in [("set_id", &r.set_id), ("set_version", &r.set_version)] {
                if v.is_empty() || v.chars().any(char::is_control) {
                    errors.push(format!("rules.{k}: empty or control characters"));
                }
            }
            let mut ids = BTreeSet::new();
            for f in &r.findings {
                if !ids.insert(f.id.as_str()) {
                    errors.push(format!("rules.findings: {} listed twice", f.id));
                }
                if f.id.is_empty() || f.rule.is_empty() {
                    errors.push("rules.findings: empty id or rule".to_owned());
                }
            }
        }
        let mut ids = BTreeSet::new();
        for f in &self.functions {
            if !ids.insert(f.id.as_str()) {
                errors.push(format!("impact.functions: {} listed twice", f.id));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

/// The `snapshot` hash of a file list (`IR_SPEC.md` §11, `lp_ir::snapshot_id`).
///
/// # Errors
/// A message for an invalid or duplicate path.
pub fn snapshot_of(files: &[(String, Sha256Digest)]) -> Result<Sha256Digest, String> {
    let paths: Vec<(ArtefactPath, Sha256Digest)> = files
        .iter()
        .map(|(p, h)| {
            let ap = ArtefactPath::new(p).map_err(|e| e.to_string())?;
            if ap.as_str() == p {
                Ok((ap, *h))
            } else {
                Err(format!("{p:?} is not a normalised path"))
            }
        })
        .collect::<Result<_, String>>()?;
    lp_ir::snapshot_id(paths.iter().map(|(p, h)| (p, h))).map_err(|e| e.to_string())
}

/// `schema` of the binding transfer document ([`Binding::to_transfer_value`], EV-21).
pub const BINDING_TRANSFER_SCHEMA: &str = "logicproof.binding-transfer/1";

impl Binding {
    /// The binding with its subjects as one canonical document, for handing a binding from one
    /// process to another (`lp-analyzer` → `lp-server`, EV-21): `{schema, binding, subjects}`,
    /// where `subjects` is the list a record would carry (`[{name, sha256}]`). Not signed and
    /// not evidence by itself: the server signs a record built from it.
    pub fn to_transfer_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("schema", BINDING_TRANSFER_SCHEMA);
        o.insert("binding", self.to_value());
        o.insert(
            "subjects",
            Value::Array(
                binding_subjects(self)
                    .iter()
                    .map(|s| {
                        let mut x = Object::new();
                        x.insert("name", s.name.as_str());
                        x.insert("sha256", digest_value(&s.sha256));
                        Value::Object(x)
                    })
                    .collect(),
            ),
        );
        Value::Object(o)
    }

    /// Reads a transfer document back, strictly: unknown members are refused, the binding must
    /// pass [`Binding::check`] and the document must be exactly what the binding re-serialises
    /// to (so the subjects are exactly the ones the binding implies).
    ///
    /// # Errors
    /// [`EvidenceError::Format`] or [`EvidenceError::Invalid`] naming the problem.
    pub fn from_transfer_value(v: &Value) -> Result<Self, EvidenceError> {
        let fmt = |m: String| EvidenceError::Format(m);
        let mut f = Fields::new(v, "transfer")?;
        let schema = f.str("schema")?;
        if schema != BINDING_TRANSFER_SCHEMA {
            return Err(fmt(format!(
                "transfer.schema {schema:?}, expected {BINDING_TRANSFER_SCHEMA:?}"
            )));
        }
        let mut subjects = Vec::new();
        for (i, x) in f.array("subjects")?.iter().enumerate() {
            let mut g = Fields::new(x, &format!("transfer.subjects[{i}]"))?;
            subjects.push(Subject {
                name: g.str("name")?.to_owned(),
                sha256: g.digest("sha256")?,
            });
            g.done()?;
        }
        let binding = parse_binding(f.get("binding")?, &subjects)?;
        f.done()?;
        binding.check().map_err(EvidenceError::Invalid)?;
        if binding.to_transfer_value() != *v {
            return Err(fmt(
                "transfer: not the form the binding re-serialises to (subjects or member order)"
                    .to_owned(),
            ));
        }
        Ok(binding)
    }
}

/// The subjects a record of this binding carries: input files (`old/…`, `new/…`), the
/// register, the hints file (if any), the vendor-compare list (if any) and the impact report.
fn binding_subjects(b: &Binding) -> Vec<Subject> {
    let mut out = Vec::new();
    for (side, v) in [("old", &b.old), ("new", &b.new)] {
        for (p, h) in &v.files {
            out.push(Subject {
                name: format!("{side}/{p}"),
                sha256: *h,
            });
        }
    }
    out.push(Subject {
        name: SUBJECT_REGISTER.to_owned(),
        sha256: b.register_sha256,
    });
    if let Some(h) = b.hints_sha256 {
        out.push(Subject {
            name: SUBJECT_HINTS.to_owned(),
            sha256: h,
        });
    }
    if let Some(vc) = &b.vendor_compare {
        out.push(Subject {
            name: SUBJECT_VENDOR_COMPARE.to_owned(),
            sha256: vc.sha256,
        });
    }
    out.push(Subject {
        name: SUBJECT_REPORT.to_owned(),
        sha256: b.impact_sha256,
    });
    out
}

impl ChangeRecord {
    /// The subjects: input files (`old/…`, `new/…`), the register, the hints file (if any), the
    /// vendor-compare list (if any) and the impact report, in that order.
    pub fn subjects(&self) -> Vec<Subject> {
        binding_subjects(&self.binding)
    }

    /// The predicate.
    pub fn predicate(&self) -> Value {
        let mut o = Object::new();
        o.insert("schema", RECORD_SCHEMA);
        o.insert("binding", self.binding.to_value());
        o.insert("record_hash", digest_value(&self.binding.record_hash()));
        let d = &self.decision;
        let mut x = Object::new();
        x.insert("reviewer", d.reviewer.as_str());
        x.insert("reviewer_authenticated", false);
        x.insert("decision", d.decision.as_str());
        x.insert("reason", d.reason.as_str());
        x.insert("at", d.at.as_str());
        o.insert("decision", Value::Object(x));
        o.insert("notice", NOTICE);
        Value::Object(o)
    }

    /// The in-toto statement.
    pub fn statement(&self) -> Statement {
        Statement {
            subjects: self.subjects(),
            predicate_type: change_record_type(),
            predicate: self.predicate(),
        }
    }

    /// Checks the record and signs it: the DSSE envelope file bytes. Deterministic: the same
    /// record and key give the same bytes (Ed25519 signatures are deterministic, RFC 8032).
    ///
    /// # Errors
    /// [`EvidenceError::Invalid`] for an invalid record, or the signer's error.
    pub fn sign(&self, signer: &dyn Signer) -> Result<Vec<u8>, EvidenceError> {
        let mut errors = Vec::new();
        if let Err(e) = self.binding.check() {
            errors.extend(e);
        }
        if let Err(e) = self.decision.check() {
            errors.extend(e);
        }
        if !errors.is_empty() {
            return Err(EvidenceError::Invalid(errors));
        }
        let env = Envelope::sign(PAYLOAD_TYPE_IN_TOTO, self.statement().to_bytes(), signer)?;
        Ok(env.to_bytes())
    }

    /// Reads a record back from a statement. Returns the record and the `record_hash` as
    /// stated in it (checked separately by `verify`).
    ///
    /// # Errors
    /// [`EvidenceError::Format`] if the statement is not a change record of this schema.
    pub fn from_statement(st: &Statement) -> Result<(Self, Sha256Digest), EvidenceError> {
        let fmt = |m: String| EvidenceError::Format(m);
        if st.predicate_type != change_record_type() {
            return Err(fmt(format!(
                "predicateType {:?}, expected {:?}",
                st.predicate_type,
                change_record_type()
            )));
        }
        let mut p = Fields::new(&st.predicate, "predicate")?;
        let schema = p.str("schema")?;
        if schema != RECORD_SCHEMA {
            return Err(fmt(format!(
                "predicate.schema {schema:?}, expected {RECORD_SCHEMA:?}"
            )));
        }
        let stated_hash = p.digest("record_hash")?;
        let notice = p.str("notice")?;
        if notice != NOTICE {
            return Err(fmt("predicate.notice: not the expected text".to_owned()));
        }
        let mut d = Fields::new(p.get("decision")?, "predicate.decision")?;
        if d.bool("reviewer_authenticated")? {
            return Err(fmt(
                "predicate.decision.reviewer_authenticated: this tool never authenticates reviewers"
                    .to_owned(),
            ));
        }
        let kind = d.str("decision")?;
        let decision = Decision {
            reviewer: d.str("reviewer")?.to_owned(),
            decision: DecisionKind::parse(kind)
                .ok_or_else(|| fmt(format!("predicate.decision.decision: unknown {kind:?}")))?,
            reason: d.str("reason")?.to_owned(),
            at: d.str("at")?.to_owned(),
        };
        d.done()?;
        let binding = parse_binding(p.get("binding")?, &st.subjects)?;
        p.done()?;
        Ok((Self { binding, decision }, stated_hash))
    }
}

fn parse_version(
    v: &Value,
    side: &str,
    subjects: &[Subject],
) -> Result<InputVersion, EvidenceError> {
    let mut f = Fields::new(v, &format!("binding.inputs.{side}"))?;
    let prefix = format!("{side}/");
    let files: Vec<(String, Sha256Digest)> = subjects
        .iter()
        .filter_map(|s| {
            s.name
                .strip_prefix(&prefix)
                .map(|p| (p.to_owned(), s.sha256))
        })
        .collect();
    let count = f.uint("files")?;
    if u64::try_from(files.len()).ok() != Some(count) {
        return Err(EvidenceError::Format(format!(
            "binding.inputs.{side}.files: {count} files recorded, {} subjects named {prefix}…",
            files.len()
        )));
    }
    let out = InputVersion {
        files,
        snapshot_id: f.digest("snapshot_id")?,
        project_sem: f.digest("project_sem")?,
        blocking: f.bool("blocking")?,
    };
    f.done()?;
    Ok(out)
}

fn subject(subjects: &[Subject], name: &str) -> Option<Sha256Digest> {
    subjects.iter().find(|s| s.name == name).map(|s| s.sha256)
}

fn parse_vendor_compare(v: &Value) -> Result<VendorCompareBinding, EvidenceError> {
    let mut vc = Fields::new(v, "binding.vendor_compare")?;
    let vs = vc.str("schema")?;
    if vs != VENDOR_COMPARE_SCHEMA {
        return Err(EvidenceError::Format(format!(
            "binding.vendor_compare.schema {vs:?}, expected {VENDOR_COMPARE_SCHEMA:?}"
        )));
    }
    let out = VendorCompareBinding {
        sha256: vc.digest("sha256")?,
        content_hash: vc.digest("content_hash")?,
        typed_by: vc.str("typed_by")?.to_owned(),
    };
    vc.done()?;
    Ok(out)
}

type ImpactParts = (
    String,
    Sha256Digest,
    Sha256Digest,
    u64,
    Vec<FunctionVerdict>,
);

fn parse_impact(v: &Value) -> Result<ImpactParts, EvidenceError> {
    let mut imp = Fields::new(v, "binding.impact")?;
    let impact_schema = imp.str("schema")?.to_owned();
    let impact_sha256 = imp.digest("sha256")?;
    let impact_hash = imp.digest("analysis_hash")?;
    let unresolved_calls = imp.uint("unresolved_calls")?;
    let mut functions = Vec::new();
    for (i, x) in imp.array("functions")?.iter().enumerate() {
        let mut g = Fields::new(x, &format!("binding.impact.functions[{i}]"))?;
        functions.push(FunctionVerdict {
            id: g.str("id")?.to_owned(),
            verdict: g.str("verdict")?.to_owned(),
        });
        g.done()?;
    }
    imp.done()?;
    Ok((
        impact_schema,
        impact_sha256,
        impact_hash,
        unresolved_calls,
        functions,
    ))
}

fn rules_value(r: &RulesBinding) -> Value {
    let mut o = Object::new();
    o.insert("set_id", r.set_id.as_str());
    o.insert("set_version", r.set_version.as_str());
    o.insert("content_hash", digest_value(&r.content_hash));
    o.insert("not_fully_checked", count(r.not_fully_checked));
    o.insert(
        "blocking",
        count(u64::try_from(r.findings.iter().filter(|f| f.blocking).count()).unwrap_or(u64::MAX)),
    );
    o.insert(
        "findings",
        Value::Array(
            r.findings
                .iter()
                .map(|f| {
                    let mut x = Object::new();
                    x.insert("id", f.id.as_str());
                    x.insert("rule", f.rule.as_str());
                    x.insert("blocking", f.blocking);
                    Value::Object(x)
                })
                .collect(),
        ),
    );
    Value::Object(o)
}

fn parse_rules(v: &Value) -> Result<RulesBinding, EvidenceError> {
    let mut r = Fields::new(v, "binding.rules")?;
    let set_id = r.str("set_id")?.to_owned();
    let set_version = r.str("set_version")?.to_owned();
    let content_hash = r.digest("content_hash")?;
    let not_fully_checked = r.uint("not_fully_checked")?;
    let blocking = r.uint("blocking")?;
    let mut findings = Vec::new();
    for (i, x) in r.array("findings")?.iter().enumerate() {
        let mut g = Fields::new(x, &format!("binding.rules.findings[{i}]"))?;
        findings.push(RuleFindingBinding {
            id: g.str("id")?.to_owned(),
            rule: g.str("rule")?.to_owned(),
            blocking: g.bool("blocking")?,
        });
        g.done()?;
    }
    r.done()?;
    let counted = u64::try_from(findings.iter().filter(|f| f.blocking).count()).unwrap_or(u64::MAX);
    if blocking != counted {
        return Err(EvidenceError::Format(format!(
            "binding.rules.blocking {blocking} does not match the findings ({counted})"
        )));
    }
    Ok(RulesBinding {
        set_id,
        set_version,
        content_hash,
        not_fully_checked,
        findings,
    })
}

/// The version number of a binding schema name.
fn binding_version(schema: &str) -> Result<u8, EvidenceError> {
    match schema {
        BINDING_SCHEMA => Ok(1),
        BINDING_SCHEMA_V2 => Ok(2),
        BINDING_SCHEMA_V3 => Ok(3),
        BINDING_SCHEMA_V4 => Ok(4),
        _ => Err(EvidenceError::Format(format!(
            "binding.schema {schema:?}, expected {BINDING_SCHEMA:?}, {BINDING_SCHEMA_V2:?}, \
             {BINDING_SCHEMA_V3:?} or {BINDING_SCHEMA_V4:?}"
        ))),
    }
}

/// `options`: mode, kills and, in schema 4 only (both required there), the graph limits
/// (EV-28).
fn parse_options(
    v: &Value,
    version: u8,
) -> Result<(String, bool, Option<AnalysisLimits>), EvidenceError> {
    let mut opts = Fields::new(v, "binding.options")?;
    let mode = opts.str("mode")?.to_owned();
    let kills = opts.bool("kills")?;
    let limits = if version == 4 {
        Some(AnalysisLimits {
            max_counted_nodes: opts.uint("max_counted_nodes")?,
            is_clone_budget: opts.uint("is_clone_budget")?,
        })
    } else {
        None
    };
    opts.done()?;
    Ok((mode, kills, limits))
}

fn parse_binding(v: &Value, subjects: &[Subject]) -> Result<Binding, EvidenceError> {
    let fmt = |m: String| EvidenceError::Format(m);
    let mut f = Fields::new(v, "binding")?;
    let version = binding_version(f.str("schema")?)?;
    let mut tool = Fields::new(f.get("tool")?, "binding.tool")?;
    if tool.str("name")? != "logicproof" {
        return Err(fmt("binding.tool.name: expected \"logicproof\"".to_owned()));
    }
    let tool_version = tool.str("version")?.to_owned();
    tool.done()?;
    let tool_versions = parse_tool_versions(f.get("tool_versions")?)?;
    if f.str("analysis_version")? != tool_versions.analysis {
        return Err(fmt(
            "binding.analysis_version differs from tool_versions.analysis".to_owned(),
        ));
    }
    let mut cat = Fields::new(f.get("catalogue")?, "binding.catalogue")?;
    let catalogue_version = cat.str("version")?.to_owned();
    let catalogue_hash = cat.digest("content_hash")?;
    cat.done()?;
    let (mode, kills, limits) = parse_options(f.get("options")?, version)?;
    let mut inputs = Fields::new(f.get("inputs")?, "binding.inputs")?;
    let old = parse_version(inputs.get("old")?, "old", subjects)?;
    let new = parse_version(inputs.get("new")?, "new", subjects)?;
    inputs.done()?;
    let mut reg = Fields::new(f.get("register")?, "binding.register")?;
    let register_sha256 = reg.digest("sha256")?;
    let register_hash = reg.digest("sf_register_hash")?;
    reg.done()?;
    let mut hints = Fields::new(f.get("hints")?, "binding.hints")?;
    let hints_sha256 = if hints.bool("given")? {
        Some(hints.digest("sha256")?)
    } else {
        None
    };
    hints.done()?;
    // Schema 1 has no `vendor_compare` member (`done` refuses one); schema 2 needs it;
    // schemas 3 and 4 may have it.
    let vendor_compare = match version {
        2 => Some(parse_vendor_compare(f.get("vendor_compare")?)?),
        3 | 4 => f
            .opt("vendor_compare")
            .map(parse_vendor_compare)
            .transpose()?,
        _ => None,
    };
    // Schema 3 has `rules` and needs it; schema 4 may have it.
    let rules = match version {
        3 => Some(parse_rules(f.get("rules")?)?),
        4 => f.opt("rules").map(parse_rules).transpose()?,
        _ => None,
    };
    let diff_hash = f.digest("diff_hash")?;
    let (impact_schema, impact_sha256, impact_hash, unresolved_calls, functions) =
        parse_impact(f.get("impact")?)?;
    f.done()?;
    // Subjects must be exactly what the binding implies (checked by re-serialisation in
    // `verify`); here only the named subjects are cross-checked.
    for (name, want) in [
        (SUBJECT_REGISTER, Some(register_sha256)),
        (SUBJECT_HINTS, hints_sha256),
        (
            SUBJECT_VENDOR_COMPARE,
            vendor_compare.as_ref().map(|v| v.sha256),
        ),
        (SUBJECT_REPORT, Some(impact_sha256)),
    ] {
        if subject(subjects, name) != want {
            return Err(fmt(format!("subject {name:?} does not match the binding")));
        }
    }
    Ok(Binding {
        tool_version,
        tool_versions,
        catalogue_version,
        catalogue_hash,
        mode,
        kills,
        old,
        new,
        register_sha256,
        register_hash,
        hints_sha256,
        diff_hash,
        impact_schema,
        impact_sha256,
        impact_hash,
        functions,
        unresolved_calls,
        vendor_compare,
        rules,
        limits,
    })
}
