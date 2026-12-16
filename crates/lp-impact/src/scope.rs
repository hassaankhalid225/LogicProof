//! Revalidation-scope suggestion (`ANALYSIS_SPEC.md` §h; F-035, FR-038).
//!
//! From the impact verdicts and the validation tests of the register, LogicProof **suggests**
//! which validation tests to re-run and says why, and **flags** functions that need
//! revalidation but have no test. Every test gets exactly one deciding rule (S1..S5) and the
//! reasons behind it; tests that are not suggested show why (S5). Items S6..S8 add wiring,
//! response-time and restart checks. The rules are deterministic and rule-based; the result
//! is a suggestion for a qualified person, who decides the final scope (recorded with the
//! evidence, M6). Decisions are RV-xx in `DESIGN_NOTES.md`.
//!
//! Monotonicity (RV-04): an *unknown* verdict suggests at least what an *affected* verdict
//! would for the same changes, and turning any verdict into *unknown* never removes a
//! suggested test, item or flag.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use lp_canon::{HashKind, Object, Value, hash_value, to_canonical_string};
use lp_diff::{Category, ChangeSet, ElementRef, Tag};
use lp_safety::register::Register;

use crate::{FunctionImpact, ImpactReport, Qualifier, Verdict};

/// Schema identifier of the revalidation-scope JSON.
pub const SCHEMA: &str = "logicproof.revalidation/1";

/// A tag of a validation test (§h inputs: `wiring`, `timing`, `restart`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TestTag {
    /// The test checks wiring / I/O assignment.
    Wiring,
    /// The test checks response or reaction time.
    Timing,
    /// The test checks restart behaviour.
    Restart,
}

impl TestTag {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Wiring => "wiring",
            Self::Timing => "timing",
            Self::Restart => "restart",
        }
    }
}

/// One test of the validation plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanTest {
    /// Test id.
    pub id: String,
    /// Title, if any.
    pub title: Option<String>,
    /// Linked safety functions `SF(t)`, by id.
    pub functions: BTreeSet<String>,
    /// Linked code elements `Code(t)`, by SIK (unit or tag).
    pub code: BTreeSet<String>,
    /// Tags.
    pub tags: BTreeSet<TestTag>,
}

/// The validation plan: tests by id (§h inputs).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ValidationPlan {
    /// Where the plan came from (shown in the evidence), e.g. `sf-register <hash>`.
    pub source: String,
    /// Tests by id.
    pub tests: BTreeMap<String, PlanTest>,
}

impl ValidationPlan {
    /// The plan held by the register: every `tests[]` entry of every function, whatever its
    /// status (RV-01). A test id listed under several functions is one test linked to all of
    /// them; its title is the first non-empty text in function-id order. The register has no
    /// code links and no tags, so `Code(t)` and the tags are empty.
    pub fn from_register(register: &Register) -> Self {
        let mut sfs: Vec<_> = register.safety_functions.iter().collect();
        sfs.sort_by(|a, b| a.id.cmp(&b.id));
        let mut tests: BTreeMap<String, PlanTest> = BTreeMap::new();
        for sf in sfs {
            for t in &sf.tests {
                let e = tests.entry(t.id.clone()).or_insert_with(|| PlanTest {
                    id: t.id.clone(),
                    title: None,
                    functions: BTreeSet::new(),
                    code: BTreeSet::new(),
                    tags: BTreeSet::new(),
                });
                e.functions.insert(sf.id.clone());
                if e.title.is_none() {
                    e.title.clone_from(&t.text);
                }
            }
        }
        Self {
            source: format!("sf-register {}", register.hash().to_hex()),
            tests,
        }
    }
}

/// Rule ids (§h). S1..S5 decide a test (first match); S6..S8 add items and reasons;
/// `no-test` flags a function that needs revalidation but has no test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Rule {
    /// A linked function is affected.
    S1,
    /// A linked function is unknown (or has no verdict).
    S2,
    /// A linked code element changed.
    S3,
    /// The test is linked to nothing: it cannot be excluded.
    S4,
    /// None of the above: not suggested.
    S5,
    /// Wiring: an address / I/O binding changed.
    S6,
    /// Timing: a timing change reaches a function.
    S7,
    /// Restart: a start-value / retain change reaches a function.
    S8,
    /// An affected or unknown function has no test in the plan.
    NoTest,
}

impl Rule {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::S1 => "S1",
            Self::S2 => "S2",
            Self::S3 => "S3",
            Self::S4 => "S4",
            Self::S5 => "S5",
            Self::S6 => "S6",
            Self::S7 => "S7",
            Self::S8 => "S8",
            Self::NoTest => "no-test",
        }
    }
}

/// One clause of an explanation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Reason {
    /// Rule.
    pub rule: Rule,
    /// Function the clause is about, if any.
    pub function: Option<String>,
    /// Text.
    pub text: String,
}

/// The suggestion for one test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestSuggestion {
    /// Test id.
    pub id: String,
    /// Title, if any.
    pub title: Option<String>,
    /// Linked functions.
    pub functions: BTreeSet<String>,
    /// `true` if LogicProof suggests re-running the test.
    pub suggested: bool,
    /// The deciding rule (S1..S5, first match).
    pub rule: Rule,
    /// Every clause that applies, in rule order (the deciding rule's clauses first).
    pub reasons: Vec<Reason>,
}

/// An additional item that is not a plan test (S6..S8).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Item {
    /// Rule (S6, S7 or S8).
    pub rule: Rule,
    /// Subject: the changed element (S6) or the function id (S7, S8).
    pub subject: String,
    /// Text.
    pub text: String,
    /// Functions concerned (S6: functions whose decisive changes include the record).
    pub functions: BTreeSet<String>,
    /// Change record ids behind the item.
    pub changes: BTreeSet<String>,
}

/// A flag: a function that needs revalidation but has no test in the plan.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Flag {
    /// Rule (`no-test`).
    pub rule: Rule,
    /// Function id.
    pub function: String,
    /// Text.
    pub text: String,
}

/// The suggested revalidation scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevalidationScope {
    /// Plan source.
    pub plan: String,
    /// Hash of the impact report the suggestion is based on.
    pub impact_hash: String,
    /// One suggestion per plan test, by test id.
    pub tests: Vec<TestSuggestion>,
    /// Items S6..S8, sorted.
    pub items: Vec<Item>,
    /// Flags, sorted.
    pub flags: Vec<Flag>,
}

/// The suggestion for an impact report (§h), using the report's hash as the analysis
/// reference.
pub fn suggest(report: &ImpactReport, plan: &ValidationPlan) -> RevalidationScope {
    suggest_from(
        &report.functions,
        &report.not_analysed,
        &report.changes,
        plan,
        &report.hash(),
    )
}

/// Status text of a function without a verdict, from the report's `not_analysed` list
/// (`"SF-2 (draft)"`).
fn no_verdict_text(id: &str, not_analysed: &[String]) -> String {
    let prefix = format!("{id} (");
    match not_analysed.iter().find(|s| s.starts_with(&prefix)) {
        Some(s) => format!(
            "{id} has no verdict: not analysed (status {}); LogicProof cannot exclude the test",
            s[prefix.len()..].trim_end_matches(')')
        ),
        None => format!(
            "{id} has no verdict: it is not a confirmed function of the analysed register; \
             LogicProof cannot exclude the test"
        ),
    }
}

/// The path of an affected verdict, shortened to its first and last hop.
fn path_text(f: &FunctionImpact) -> String {
    match &f.path {
        Some((side, lines)) if !lines.is_empty() => {
            let first = &lines[0];
            let last = &lines[lines.len() - 1];
            let hops = lines.len() - 1;
            if hops == 0 {
                format!("{first} ({} version, 0 hops)", side.as_str())
            } else {
                format!("{first} … {last} ({} version, {hops} hops)", side.as_str())
            }
        }
        _ => String::from("no explanation path recorded"),
    }
}

fn qualifier_note(q: Qualifier) -> &'static str {
    match q {
        Qualifier::RestartOnly => {
            "restart-only: only start values, retain flags or startup code changed; the change \
             takes effect when start values are loaded (at a restart, or by a download that \
             loads them; vendor-specific, UNVERIFIED). A location no code writes then keeps the \
             new value in every scan"
        }
        Qualifier::Timing => "timing: only a timer preset or time setting changed",
        Qualifier::ContextMerged => {
            "context-merged: the path merges call contexts and may not exist for this instance"
        }
        Qualifier::Coarse => {
            "coarse: the path passes an instruction whose pin-level semantics is UNVERIFIED"
        }
    }
}

/// The SIKs a change record is about (unit or tag), for S3.
fn element_siks(r: &lp_diff::ChangeRecord) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for e in [&r.element_old, &r.element_new].into_iter().flatten() {
        match e {
            ElementRef::Tag { sik, .. }
            | ElementRef::Task { sik }
            | ElementRef::RuntimeGroup { sik }
            | ElementRef::Unit { unit: sik, .. }
            | ElementRef::Member { unit: sik, .. }
            | ElementRef::Network { unit: sik, .. }
            | ElementRef::Op { unit: sik, .. } => {
                out.insert(sik.as_str().to_owned());
            }
            ElementRef::Device => {}
        }
    }
    out
}

fn record_label(r: &lp_diff::ChangeRecord) -> String {
    r.element_new
        .as_ref()
        .or(r.element_old.as_ref())
        .map(ElementRef::label)
        .unwrap_or_default()
}

/// `true` for verdicts that need revalidation (affected, unknown).
const fn needs(v: Verdict) -> bool {
    matches!(v, Verdict::Affected | Verdict::Unknown)
}

/// The suggestion from its parts (§h). `functions` are the verdicts of the confirmed
/// functions; a plan function without a verdict counts as unknown (RV-03).
#[allow(
    clippy::too_many_lines,
    reason = "the rules S1..S8 and the flags in specification order"
)]
pub fn suggest_from(
    functions: &[FunctionImpact],
    not_analysed: &[String],
    changes: &ChangeSet,
    plan: &ValidationPlan,
    impact_hash: &str,
) -> RevalidationScope {
    let by_id: BTreeMap<&str, &FunctionImpact> =
        functions.iter().map(|f| (f.id.as_str(), f)).collect();
    let records: BTreeMap<&str, &lp_diff::ChangeRecord> =
        changes.semantic().map(|r| (r.id.as_str(), r)).collect();
    let mut seeds: BTreeSet<String> = BTreeSet::new();
    for r in changes.semantic() {
        for s in r.seeds_old.iter().chain(&r.seeds_new) {
            seeds.insert(to_canonical_string(&s.to_value()));
        }
    }
    let k = seeds.len();
    let short = &impact_hash[..12.min(impact_hash.len())];

    // Items S6..S8 (RV-05, RV-06).
    let mut items: BTreeSet<Item> = BTreeSet::new();
    for r in changes.semantic() {
        if !r.categories.contains(&Category::IoAddress) {
            continue;
        }
        let what: Vec<String> = r
            .edits
            .iter()
            .filter(|e| e.category == Category::IoAddress)
            .map(|e| {
                format!(
                    "{} {} → {}",
                    e.at,
                    e.old.as_deref().unwrap_or("(none)"),
                    e.new.as_deref().unwrap_or("(none)")
                )
            })
            .collect();
        let label = record_label(r);
        let fs: BTreeSet<String> = functions
            .iter()
            .filter(|f| f.changes.contains(&r.id))
            .map(|f| f.id.clone())
            .collect();
        items.insert(Item {
            rule: Rule::S6,
            subject: label.clone(),
            text: if what.is_empty() {
                format!("wiring test suggested for {label}: address or I/O binding changed")
            } else {
                format!(
                    "wiring test suggested for {label}: address or I/O binding changed ({})",
                    what.join("; ")
                )
            },
            functions: fs,
            changes: [r.id.clone()].into(),
        });
    }
    let wiring_item = items.iter().any(|i| i.rule == Rule::S6);
    let tagged = |f: &FunctionImpact, t: Tag| -> BTreeSet<String> {
        f.changes
            .iter()
            .filter(|id| {
                records
                    .get(id.as_str())
                    .is_some_and(|r| r.tags.contains(&t))
            })
            .cloned()
            .collect()
    };
    let mut timing_fns: BTreeSet<String> = BTreeSet::new();
    let mut restart_fns: BTreeSet<String> = BTreeSet::new();
    for f in functions.iter().filter(|f| needs(f.verdict)) {
        let t = tagged(f, Tag::Timing);
        if f.qualifiers.contains(&Qualifier::Timing) || !t.is_empty() {
            timing_fns.insert(f.id.clone());
            items.insert(Item {
                rule: Rule::S7,
                subject: f.id.clone(),
                text: format!(
                    "check the response / reaction time of {} ({}): a timing change (timer \
                     preset or F-runtime group time) is among the changes that reach it",
                    f.id,
                    f.verdict.as_str()
                ),
                functions: [f.id.clone()].into(),
                changes: t,
            });
        }
        let r = tagged(f, Tag::RestartOnly);
        if f.qualifiers.contains(&Qualifier::RestartOnly) || !r.is_empty() {
            restart_fns.insert(f.id.clone());
            items.insert(Item {
                rule: Rule::S8,
                subject: f.id.clone(),
                text: format!(
                    "restart behaviour test suggested for {} ({}): a start-value, retain \
                     or startup-code change is among the changes that reach it",
                    f.id,
                    f.verdict.as_str()
                ),
                functions: [f.id.clone()].into(),
                changes: r,
            });
        }
    }

    // Tests S1..S5 (RV-02, RV-03).
    let changed_siks: BTreeMap<String, BTreeSet<String>> = {
        let mut m: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for r in changes.semantic() {
            for s in element_siks(r) {
                m.entry(s).or_default().insert(record_label(r));
            }
        }
        m
    };
    let mut tests = Vec::new();
    let mut linked: BTreeSet<&str> = BTreeSet::new();
    for t in plan.tests.values() {
        let mut reasons: BTreeSet<Reason> = BTreeSet::new();
        for id in &t.functions {
            linked.insert(id.as_str());
            match by_id.get(id.as_str()) {
                Some(f) if f.verdict == Verdict::Affected => {
                    let q: Vec<&str> = f.qualifiers.iter().map(|q| qualifier_note(*q)).collect();
                    reasons.insert(Reason {
                        rule: Rule::S1,
                        function: Some(id.clone()),
                        text: format!(
                            "{id} affected{}: {}",
                            if q.is_empty() {
                                String::new()
                            } else {
                                format!(" ({})", q.join("; "))
                            },
                            path_text(f)
                        ),
                    });
                }
                Some(f) if f.verdict == Verdict::Unknown => {
                    reasons.insert(Reason {
                        rule: Rule::S2,
                        function: Some(id.clone()),
                        text: format!("{id} unknown: rule {}: {}", f.rule, f.reason),
                    });
                }
                Some(_) => {}
                None => {
                    reasons.insert(Reason {
                        rule: Rule::S2,
                        function: Some(id.clone()),
                        text: no_verdict_text(id, not_analysed),
                    });
                }
            }
            if let Some(f) = by_id.get(id.as_str())
                && needs(f.verdict)
            {
                for (tag, rule, set, what) in [
                    (
                        TestTag::Wiring,
                        Rule::S6,
                        wiring_item,
                        "a wiring item exists",
                    ),
                    (
                        TestTag::Timing,
                        Rule::S7,
                        timing_fns.contains(id),
                        "a timing change reaches it",
                    ),
                    (
                        TestTag::Restart,
                        Rule::S8,
                        restart_fns.contains(id),
                        "a restart-relevant change reaches it",
                    ),
                ] {
                    if set && t.tags.contains(&tag) {
                        reasons.insert(Reason {
                            rule,
                            function: Some(id.clone()),
                            text: format!(
                                "test tagged {} for {id} ({}): {what}",
                                tag.as_str(),
                                f.verdict.as_str()
                            ),
                        });
                    }
                }
            }
        }
        for c in &t.code {
            if let Some(labels) = changed_siks.get(c) {
                for l in labels {
                    reasons.insert(Reason {
                        rule: Rule::S3,
                        function: None,
                        text: format!("test exercises changed element {l} ({c})"),
                    });
                }
            }
        }
        let deciding = [Rule::S1, Rule::S2, Rule::S3]
            .into_iter()
            .find(|r| reasons.iter().any(|x| x.rule == *r));
        let (suggested, rule) = match deciding {
            Some(r) => (true, r),
            None if t.functions.is_empty() && t.code.is_empty() => {
                reasons.insert(Reason {
                    rule: Rule::S4,
                    function: None,
                    text: String::from(
                        "test not linked to any safety function or code element; it cannot be \
                         excluded",
                    ),
                });
                (true, Rule::S4)
            }
            None => {
                for id in &t.functions {
                    reasons.insert(Reason {
                        rule: Rule::S5,
                        function: Some(id.clone()),
                        text: format!(
                            "no dependence path from any of the {k} change seeds to the outputs \
                             of {id} (rule V5; impact {short})"
                        ),
                    });
                }
                if !t.code.is_empty() {
                    reasons.insert(Reason {
                        rule: Rule::S5,
                        function: None,
                        text: format!("none of the {} linked code elements changed", t.code.len()),
                    });
                }
                (false, Rule::S5)
            }
        };
        tests.push(TestSuggestion {
            id: t.id.clone(),
            title: t.title.clone(),
            functions: t.functions.clone(),
            suggested,
            rule,
            reasons: reasons.into_iter().collect(),
        });
    }

    // Flags.
    let mut flags: BTreeSet<Flag> = BTreeSet::new();
    for f in functions.iter().filter(|f| needs(f.verdict)) {
        if !linked.contains(f.id.as_str()) {
            flags.insert(Flag {
                rule: Rule::NoTest,
                function: f.id.clone(),
                text: format!(
                    "{} is {} and needs revalidation, but the plan has no test linked to it",
                    f.id,
                    f.verdict.as_str()
                ),
            });
        }
    }
    RevalidationScope {
        plan: plan.source.clone(),
        impact_hash: impact_hash.to_owned(),
        tests,
        items: items.into_iter().collect(),
        flags: flags.into_iter().collect(),
    }
}

fn strs<'a>(v: impl IntoIterator<Item = &'a String>) -> Value {
    Value::Array(v.into_iter().map(|s| Value::from(s.as_str())).collect())
}

fn count(n: usize) -> Value {
    Value::from(u32::try_from(n).unwrap_or(u32::MAX))
}

impl RevalidationScope {
    /// Suggested test ids.
    pub fn suggested(&self) -> BTreeSet<&str> {
        self.tests
            .iter()
            .filter(|t| t.suggested)
            .map(|t| t.id.as_str())
            .collect()
    }

    /// `true` if anything is suggested or flagged.
    pub fn has_findings(&self) -> bool {
        self.tests.iter().any(|t| t.suggested) || !self.items.is_empty() || !self.flags.is_empty()
    }

    /// The canonical JSON value.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("schema", SCHEMA);
        o.insert("analysis_version", lp_ir::ANALYSIS_VERSION);
        o.insert("plan", self.plan.as_str());
        o.insert("impact_hash", self.impact_hash.as_str());
        let reason = |r: &Reason| {
            let mut x = Object::new();
            x.insert("rule", r.rule.as_str());
            if let Some(f) = &r.function {
                x.insert("function", f.as_str());
            }
            x.insert("text", r.text.as_str());
            Value::Object(x)
        };
        let tests: Vec<Value> = self
            .tests
            .iter()
            .map(|t| {
                let mut x = Object::new();
                x.insert("id", t.id.as_str());
                if let Some(title) = &t.title {
                    x.insert("title", title.as_str());
                }
                x.insert("functions", strs(&t.functions));
                x.insert("suggested", t.suggested);
                x.insert("rule", t.rule.as_str());
                x.insert(
                    "reasons",
                    Value::Array(t.reasons.iter().map(reason).collect()),
                );
                Value::Object(x)
            })
            .collect();
        o.insert("tests", Value::Array(tests));
        let items: Vec<Value> = self
            .items
            .iter()
            .map(|i| {
                let mut x = Object::new();
                x.insert("rule", i.rule.as_str());
                x.insert("subject", i.subject.as_str());
                x.insert("text", i.text.as_str());
                x.insert("functions", strs(&i.functions));
                x.insert("changes", strs(&i.changes));
                Value::Object(x)
            })
            .collect();
        o.insert("items", Value::Array(items));
        let flags: Vec<Value> = self
            .flags
            .iter()
            .map(|f| {
                let mut x = Object::new();
                x.insert("rule", f.rule.as_str());
                x.insert("function", f.function.as_str());
                x.insert("text", f.text.as_str());
                Value::Object(x)
            })
            .collect();
        o.insert("flags", Value::Array(flags));
        let mut s = Object::new();
        let n = self.tests.iter().filter(|t| t.suggested).count();
        s.insert("suggested", count(n));
        s.insert("not_suggested", count(self.tests.len() - n));
        s.insert("items", count(self.items.len()));
        s.insert("flags", count(self.flags.len()));
        o.insert("summary", Value::Object(s));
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
            "Revalidation scope suggested by LogicProof (decision support: a qualified person \
             decides the final scope and records every addition or removal with a justification)."
        );
        let _ = writeln!(
            s,
            "Plan: {}. Impact hash: {}. Revalidation hash: {}.",
            self.plan,
            self.impact_hash,
            self.hash()
        );
        let line = |s: &mut String, t: &TestSuggestion| {
            let title = t
                .title
                .as_deref()
                .map_or(String::new(), |x| format!(" {x}"));
            let _ = writeln!(s, "  {}{title} [{}]", t.id, t.rule.as_str());
            for r in &t.reasons {
                let _ = writeln!(s, "    {} {}", r.rule.as_str(), r.text);
            }
        };
        let (yes, no): (Vec<&TestSuggestion>, Vec<&TestSuggestion>) =
            self.tests.iter().partition(|t| t.suggested);
        let _ = writeln!(s, "\nSuggested for re-run ({}):", yes.len());
        if yes.is_empty() {
            let _ = writeln!(s, "  none");
        }
        for t in yes {
            line(&mut s, t);
        }
        let _ = writeln!(
            s,
            "\nNot suggested ({}); the reason is shown for review:",
            no.len()
        );
        if no.is_empty() {
            let _ = writeln!(s, "  none");
        }
        for t in no {
            line(&mut s, t);
        }
        if self.tests.is_empty() {
            let _ = writeln!(s, "\nThe plan has no tests.");
        }
        if !self.items.is_empty() {
            let _ = writeln!(s, "\nAdditional checks suggested:");
            for i in &self.items {
                let _ = writeln!(s, "  [{}] {}", i.rule.as_str(), i.text);
            }
        }
        if !self.flags.is_empty() {
            let _ = writeln!(s, "\nFlags:");
            for f in &self.flags {
                let _ = writeln!(s, "  [{}] {}", f.rule.as_str(), f.text);
            }
        }
        s
    }
}
