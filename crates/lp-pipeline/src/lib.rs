//! The change-analysis pipeline, implemented once (`lp-evidence` EV-08; `services/api`
//! API-04) and used by `logicproof diff|impact|record|verify` and by `lp-server`:
//!
//! intake of both folders (`lp-intake` safe walk, model linking) → semantic diff (`lp-diff`)
//! → optional reconciliation with a typed vendor-compare list (`lp-impact::reconcile`, §i,
//! before §g so that its established unchanged status reaches rule V4, RC-07) → impact
//! verdicts (`lp-impact`) → optional revalidation-scope suggestion (`lp-impact::scope`) →
//! the result document (the JSON of `logicproof impact --json`) and the record [`Binding`]
//! (`lp-evidence`).
//!
//! Deterministic: no clock, no environment, no network, no randomness. Callers open the
//! folders (the CLI through its injected I/O, the server under its input root) and parse the
//! register, hints and vendor-compare files, because each reports those errors its own way.
//! Analysis behaviour lives in the analysis crates; this crate only wires them together with
//! the options every caller must use the same way.
#![forbid(unsafe_code)]

pub mod incr;
pub mod snapshot;

pub use lp_evidence::AnalysisLimits;
pub use snapshot::{Reuse, SNAPSHOT_META_SCHEMA, SnapshotMeta};

use lp_canon::{HashKind, Object, Sha256Digest, Value, semantic_hash, sha256, to_canonical_bytes};
use lp_catalog::Catalogue;
use lp_diff::{ChangeSet, DiffOptions};
use lp_evidence::{
    Binding, FunctionVerdict, InputVersion, RuleFindingBinding, RulesBinding, VendorCompareBinding,
};
use lp_impact::reconcile::{Reconciliation, VendorCompare};
use lp_impact::scope::{RevalidationScope, ValidationPlan};
use lp_impact::{ImpactOptions, ImpactReport, RuleOptions, Verdict};
use lp_intake::{IngestOptions, Ingested, Inventory, Source};
use lp_safety::{Hints, Register};
use lp_slice::SliceMode;

/// Version of the tool that builds records (the workspace version, as `logicproof --version`
/// prints it).
pub const TOOL_VERSION: &str = env!("CARGO_PKG_VERSION");

/// An error of the pipeline: an internal one (a graph or diff that cannot be built, an
/// inconsistent binding) or a graph over the size limit (ADR-0059). Input errors are reported
/// by the callers before the pipeline runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipelineError {
    /// What went wrong.
    pub message: String,
    /// Set when a graph was refused because it would exceed `analysis.max_counted_nodes`
    /// (ADR-0059): the input is too large for the mode, not an internal error.
    pub too_large: Option<lp_graph::GraphError>,
}

impl PipelineError {
    /// An internal error with this message.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            too_large: None,
        }
    }
}

impl std::fmt::Display for PipelineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for PipelineError {}

fn err(e: impl std::fmt::Display) -> PipelineError {
    PipelineError::new(e.to_string())
}

/// An impact error, with a refused graph kept apart from internal errors (ADR-0059).
fn impact_err(e: &lp_impact::ImpactError) -> PipelineError {
    let too_large = match e {
        lp_impact::ImpactError::Graph {
            error: g @ lp_graph::GraphError::TooLarge { .. },
            ..
        } => Some(g.clone()),
        _ => None,
    };
    PipelineError {
        message: e.to_string(),
        too_large,
    }
}

/// The analysis options a record binds (`binding.options`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// Slicing mode (default `ci+refine`).
    pub mode: SliceMode,
    /// Analysis option `analysis.kills` (default on).
    pub kills: bool,
    /// The graph size settings `analysis.max_counted_nodes` and `analysis.is_clone_budget`
    /// (ADR-0059, ADR-0060; default [`AnalysisLimits::DEFAULT`]). Outputs and the record
    /// binding name them only when they are not the defaults.
    pub limits: AnalysisLimits,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            mode: SliceMode::CiRefine,
            kills: true,
            limits: AnalysisLimits::DEFAULT,
        }
    }
}

impl Options {
    /// The graph construction options of these analysis options (the mode is set per graph).
    pub fn graph(&self) -> lp_graph::GraphOptions {
        graph_options(self.kills, self.limits)
    }
}

/// Graph construction options with `analysis.kills` and the size settings (ADR-0060): the one
/// place that turns [`AnalysisLimits`] into [`lp_graph::GraphOptions`], so every caller (CLI
/// `impact`, `record`, `verify`, `slice`, `rules check`; the analyzer) builds the same graphs.
pub fn graph_options(kills: bool, limits: AnalysisLimits) -> lp_graph::GraphOptions {
    lp_graph::GraphOptions {
        kills,
        is_clone_budget: limits.is_clone_budget,
        max_counted_nodes: limits.max_counted_nodes,
        ..lp_graph::GraphOptions::default()
    }
}

/// The built-in instruction catalogue.
///
/// # Errors
/// The catalogue does not load (an internal error).
pub fn catalogue() -> Result<&'static Catalogue, PipelineError> {
    Catalogue::builtin().map_err(err)
}

fn ingest_options(hints: &Hints) -> IngestOptions {
    IngestOptions {
        hints: hints.model_hints(),
        ..IngestOptions::default()
    }
}

/// Ingests one folder with the hints (both versions use the same hints, so
/// `ANALYSIS_SPEC.md` §f.1 holds by construction). The same as [`walk`] followed by
/// [`ingest_inventory`].
pub fn ingest(source: &dyn Source, hints: &Hints) -> Ingested {
    ingest_inventory(walk(source), hints)
}

/// Walks one folder (reads and hashes every file, `lp-intake` limits) without linking it:
/// the first half of [`ingest`]. The inventory names every input byte of the analysis by its
/// SHA-256, so its hash is the input hash of a cached query ([`incr`]).
pub fn walk(source: &dyn Source) -> Inventory {
    lp_intake::walk(source, IngestOptions::default().limits)
}

/// Links a walked folder with the hints: the second half of [`ingest`].
pub fn ingest_inventory(inventory: Inventory, hints: &Hints) -> Ingested {
    lp_intake::ingest_inventory(inventory, &ingest_options(hints))
}

/// Both versions and the change set between them.
#[derive(Debug)]
pub struct Pair {
    /// The old version.
    pub old: Ingested,
    /// The new version.
    pub new: Ingested,
    /// Semantic changes old → new.
    pub changes: ChangeSet,
}

impl Pair {
    /// Diffs two ingested versions.
    ///
    /// # Errors
    /// The diff cannot be built (an internal error).
    pub fn new(old: Ingested, new: Ingested) -> Result<Self, PipelineError> {
        let changes = lp_diff::diff(
            &old.model,
            &new.model,
            catalogue()?,
            &DiffOptions::default(),
        )
        .map_err(err)?;
        Ok(Self { old, new, changes })
    }

    /// `project.sem` of both versions.
    ///
    /// # Errors
    /// A hash cannot be computed (an internal error).
    pub fn project_sems(&self) -> Result<(Sha256Digest, Sha256Digest), PipelineError> {
        Ok((
            self.old.project_sem().map_err(PipelineError::new)?,
            self.new.project_sem().map_err(PipelineError::new)?,
        ))
    }

    /// Either version has blocking diagnostics.
    pub fn has_blocking(&self) -> bool {
        self.old.has_blocking() || self.new.has_blocking()
    }
}

/// Verdict counts over the confirmed functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Counts {
    /// Affected.
    pub affected: usize,
    /// Not affected.
    pub not_affected: usize,
    /// Unknown.
    pub unknown: usize,
}

/// One run of the impact analysis.
#[derive(Debug)]
pub struct Analysis {
    /// Both versions and the change set.
    pub pair: Pair,
    /// The register.
    pub register: Register,
    /// The typed vendor-compare list, if one was given.
    pub vendor_compare: Option<VendorCompare>,
    /// The reconciliation with it.
    pub reconciliation: Option<Reconciliation>,
    /// The impact report.
    pub report: ImpactReport,
    /// The options used.
    pub options: Options,
    /// Catalogue version.
    pub catalogue_version: String,
    /// Catalogue content hash.
    pub catalogue_hash: Sha256Digest,
}

/// The files a record binds besides the input folders: their exact bytes.
#[derive(Debug, Clone, Copy)]
pub struct BoundFiles<'a> {
    /// Register file bytes.
    pub register: &'a [u8],
    /// Hints file bytes, if hints were used.
    pub hints: Option<&'a [u8]>,
    /// The vendor-compare list file bytes and who typed it, if a list was used.
    pub vendor_compare: Option<(&'a [u8], &'a str)>,
}

/// Runs reconciliation (if a list is given) and the impact analysis on a diffed pair, without
/// the safety rule checks (outputs and records as before the checks existed).
///
/// # Errors
/// A graph cannot be built (an internal error).
pub fn analyse(
    pair: Pair,
    register: Register,
    vendor_compare: Option<VendorCompare>,
    options: Options,
) -> Result<Analysis, PipelineError> {
    analyse_with_rules(pair, register, vendor_compare, options, None)
}

/// [`analyse`], and with `rules = Some(hints)` the safety rule checks (`lp-rules`, ADR-0036)
/// on the new version, with the hints file the versions were ingested with. The rule report
/// is part of the impact report (`impact.rules`) and of the record binding (schema 3); it
/// changes no verdict.
///
/// # Errors
/// A graph cannot be built, or the built-in rule set does not load (internal errors).
pub fn analyse_with_rules(
    pair: Pair,
    register: Register,
    vendor_compare: Option<VendorCompare>,
    options: Options,
    rules: Option<&Hints>,
) -> Result<Analysis, PipelineError> {
    let catalog = catalogue()?;
    // §i before §g: a protected block the vendor list does not name, within the compare
    // scope, has an established unchanged status (§g.3 V4, lp-impact RC-07).
    let reconciliation = vendor_compare.as_ref().map(|v| {
        lp_impact::reconcile::reconcile(
            &pair.old.model,
            &pair.new.model,
            &pair.changes,
            v,
            &std::collections::BTreeSet::new(),
        )
    });
    let opts = ImpactOptions {
        mode: options.mode,
        graph: options.graph(),
        unchanged_evidence: reconciliation
            .as_ref()
            .map(Reconciliation::established_unchanged)
            .unwrap_or_default(),
        rules: rules.map(|hints| RuleOptions {
            hints: hints.clone(),
        }),
        ..ImpactOptions::default()
    };
    let report = lp_impact::impact(
        &pair.old.model,
        &pair.new.model,
        &pair.changes,
        &register,
        catalog,
        &opts,
    )
    .map_err(|e| impact_err(&e))?;
    Ok(Analysis {
        pair,
        register,
        vendor_compare,
        reconciliation,
        report,
        options,
        catalogue_version: catalog.version().to_owned(),
        catalogue_hash: catalog.content_hash(),
    })
}

fn input_version(i: &Ingested) -> Result<InputVersion, PipelineError> {
    let snapshot_id = i.inventory.snapshot_id.ok_or_else(|| {
        PipelineError::new("a folder has no snapshot id (see `logicproof inventory`)".to_owned())
    })?;
    Ok(InputVersion {
        files: files_of(i),
        snapshot_id,
        project_sem: i.project_sem().map_err(PipelineError::new)?,
        blocking: i.has_blocking(),
    })
}

/// Every file intake read and hashed, as (path, SHA-256), in inventory order.
pub fn files_of(i: &Ingested) -> Vec<(String, Sha256Digest)> {
    i.inventory
        .entries
        .iter()
        .filter_map(|e| e.sha256.map(|h| (e.path.clone(), h)))
        .collect()
}

fn digest(s: &str) -> Result<Sha256Digest, PipelineError> {
    s.parse()
        .map_err(|_| PipelineError::new(format!("not a SHA-256 hex digest: {s:?}")))
}

impl Analysis {
    /// The revalidation-scope suggestion for the register's validation plan (§h).
    pub fn revalidation(&self) -> RevalidationScope {
        lp_impact::scope::suggest(&self.report, &ValidationPlan::from_register(&self.register))
    }

    /// The canonical bytes of the impact report (the `impact-report` subject of a record).
    pub fn report_bytes(&self) -> Vec<u8> {
        to_canonical_bytes(&self.report.to_value())
    }

    /// The result document of `logicproof impact --json` (and of the server): project.sem of
    /// both versions, register hash, impact report and hash, and, when present, the
    /// reconciliation and the revalidation scope with their hashes. Without them the document
    /// is the same as before those options existed. It always carries the traceability graphs
    /// (`trace`, `logicproof.trace/2`: shared tables, ADR-0045; bound to `impact_hash`) and
    /// their hash (`trace_hash`; FR-055, IM-23); they are not part of the impact report, its
    /// hash or any record.
    ///
    /// # Errors
    /// A hash cannot be computed (an internal error).
    pub fn result_value(&self, scope: Option<&RevalidationScope>) -> Result<Value, PipelineError> {
        let (sem_old, sem_new) = self.pair.project_sems()?;
        let mut o = Object::new();
        o.insert("old_project_sem", sem_old.to_hex());
        o.insert("new_project_sem", sem_new.to_hex());
        o.insert("register_hash", self.register.hash().to_hex());
        o.insert("impact", self.report.to_value());
        let impact_hash = self.report.hash();
        o.insert("trace", self.report.trace.to_value(&impact_hash));
        o.insert("trace_hash", self.report.trace.hash(&impact_hash));
        o.insert("impact_hash", impact_hash);
        if let Some(r) = &self.reconciliation {
            o.insert("vendor_compare", r.to_value());
            o.insert("vendor_compare_hash", r.hash());
        }
        if let Some(sc) = scope {
            o.insert("revalidation", sc.to_value());
            o.insert("revalidation_hash", sc.hash());
        }
        Ok(Value::Object(o))
    }

    /// The result document as canonical JSON bytes.
    ///
    /// # Errors
    /// See [`Analysis::result_value`].
    pub fn result_bytes(
        &self,
        scope: Option<&RevalidationScope>,
    ) -> Result<Vec<u8>, PipelineError> {
        Ok(to_canonical_bytes(&self.result_value(scope)?))
    }

    /// The safety rule findings (empty when the checks did not run), in report order. Each
    /// has a content-derived id, `source: "rule"` and a blocking flag, for the review
    /// workflow's dispositions.
    pub fn rule_findings(&self) -> &[lp_rules::Finding] {
        self.report
            .rules
            .as_ref()
            .map_or(&[], |r| r.findings.as_slice())
    }

    /// Findings to review (`logicproof impact` exit code 1): blocking diagnostics, calls of
    /// unknown code, any verdict other than not affected, a reconciliation finding, a
    /// suggested test or check or flagged function, or (when the rule checks ran) a rule
    /// finding or a rule that was not fully checked.
    pub fn has_findings(&self, scope: Option<&RevalidationScope>) -> bool {
        self.report
            .rules
            .as_ref()
            .is_some_and(lp_rules::RuleReport::needs_review)
            || self.pair.has_blocking()
            || self.report.unresolved_calls() > 0
            || self
                .report
                .functions
                .iter()
                .any(|f| f.verdict != Verdict::NotAffected)
            || self
                .reconciliation
                .as_ref()
                .is_some_and(Reconciliation::blocking)
            || scope.is_some_and(RevalidationScope::has_findings)
    }

    /// Verdict counts.
    pub fn counts(&self) -> Counts {
        let n = |v: Verdict| {
            self.report
                .functions
                .iter()
                .filter(|f| f.verdict == v)
                .count()
        };
        Counts {
            affected: n(Verdict::Affected),
            not_affected: n(Verdict::NotAffected),
            unknown: n(Verdict::Unknown),
        }
    }

    /// The record binding (`lp-evidence` EV-02, EV-17, EV-24): what `logicproof record` and
    /// the server's approval sign. Schema 3 when the rule checks ran, else schema 2 with a
    /// vendor-compare list, else schema 1.
    ///
    /// # Errors
    /// The versions were read with different tool versions, a folder has no snapshot id, the
    /// vendor-compare list was given to the analysis but not here (or the reverse), or the
    /// binding is inconsistent.
    pub fn binding(&self, files: &BoundFiles<'_>) -> Result<Binding, PipelineError> {
        let (old, new) = (&self.pair.old, &self.pair.new);
        if old.tool_versions != new.tool_versions {
            return Err(PipelineError::new(
                "the two versions were read with different tool versions".to_owned(),
            ));
        }
        let vendor_compare = match (&self.vendor_compare, files.vendor_compare) {
            (None, None) => None,
            (Some(list), Some((bytes, typed_by))) => Some(VendorCompareBinding {
                sha256: sha256(bytes),
                content_hash: digest(&list.hash())?,
                typed_by: typed_by.to_owned(),
            }),
            _ => {
                return Err(PipelineError::new(
                    "the vendor-compare list must be given to both the analysis and the binding"
                        .to_owned(),
                ));
            }
        };
        let rules = match &self.report.rules {
            None => None,
            Some(r) => Some(RulesBinding {
                set_id: r.set_id.clone(),
                set_version: r.set_version.clone(),
                content_hash: digest(&r.set_hash)?,
                not_fully_checked: u64::try_from(
                    r.rules
                        .iter()
                        .filter(|x| x.status != lp_rules::Status::Checked)
                        .count(),
                )
                .unwrap_or(u64::MAX),
                findings: r
                    .findings
                    .iter()
                    .map(|f| RuleFindingBinding {
                        id: f.id.clone(),
                        rule: f.rule.clone(),
                        blocking: f.blocking,
                    })
                    .collect(),
            }),
        };
        let rbytes = self.report_bytes();
        let binding = Binding {
            tool_version: TOOL_VERSION.to_owned(),
            tool_versions: old.tool_versions.clone(),
            catalogue_version: self.catalogue_version.clone(),
            catalogue_hash: self.catalogue_hash,
            mode: self.options.mode.as_str().to_owned(),
            kills: self.options.kills,
            old: input_version(old)?,
            new: input_version(new)?,
            register_sha256: sha256(files.register),
            register_hash: self.register.hash(),
            hints_sha256: files.hints.map(sha256),
            diff_hash: digest(&self.pair.changes.hash())?,
            impact_schema: lp_impact::SCHEMA.to_owned(),
            impact_sha256: sha256(&rbytes),
            impact_hash: semantic_hash(HashKind::Analysis, &rbytes),
            functions: self
                .report
                .functions
                .iter()
                .map(|f| FunctionVerdict {
                    id: f.id.clone(),
                    verdict: f.verdict.as_str().to_owned(),
                })
                .collect(),
            unresolved_calls: u64::try_from(self.report.unresolved_calls()).unwrap_or(u64::MAX),
            vendor_compare,
            rules,
            limits: self.options.limits.non_default(),
        };
        binding
            .check()
            .map_err(|e| PipelineError::new(format!("binding: {}", e.join("; "))))?;
        Ok(binding)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bound_vendor_compare_schema_is_the_list_format() {
        assert_eq!(
            lp_evidence::VENDOR_COMPARE_SCHEMA,
            lp_impact::reconcile::INPUT_SCHEMA
        );
    }

    #[test]
    fn default_options_are_the_cli_defaults() {
        let o = Options::default();
        assert_eq!(o.mode, SliceMode::CiRefine);
        assert!(o.kills);
        assert!(o.limits.is_default());
        assert_eq!(o.graph(), lp_graph::GraphOptions::default());
    }

    #[test]
    fn the_recorded_default_limits_are_the_graph_defaults() {
        assert_eq!(
            AnalysisLimits::DEFAULT_MAX_COUNTED_NODES,
            lp_graph::DEFAULT_MAX_COUNTED_NODES
        );
        assert_eq!(
            AnalysisLimits::DEFAULT_IS_CLONE_BUDGET,
            lp_graph::DEFAULT_IS_CLONE_BUDGET
        );
        let g = lp_graph::GraphOptions::default();
        assert_eq!(g.non_default_limits(), None);
        let l = AnalysisLimits {
            max_counted_nodes: 6_000_000,
            ..AnalysisLimits::DEFAULT
        };
        let g = graph_options(true, l);
        assert_eq!(
            g.non_default_limits(),
            Some(lp_graph::GraphLimits {
                max_counted_nodes: 6_000_000,
                is_clone_budget: AnalysisLimits::DEFAULT_IS_CLONE_BUDGET,
            })
        );
        // The impact report and the record write the same JSON object for the limits.
        assert_eq!(
            g.non_default_limits().map(|x| x.to_value()),
            Some(l.to_value())
        );
    }
}
