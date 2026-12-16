//! The rule report (`logicproof.rules/1`, RULES.md §2): one status per rule and one finding
//! per violation, in a deterministic order, as canonical JSON and text.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use lp_canon::{HashKind, Object, Value, hash_value, to_canonical_string};

use crate::set::{RuleSet, Severity};

/// `schema` of the rule report.
pub const REPORT_SCHEMA: &str = "logicproof.rules/1";

/// Whether a rule could be checked (RULES.md §1.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Status {
    /// Checked everywhere the rule applies.
    Checked,
    /// Checked, but some parts could not be (listed under `not_checked`).
    Partial,
    /// Not checked at all (the reason says why).
    NotChecked,
}

impl Status {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Checked => "checked",
            Self::Partial => "partial",
            Self::NotChecked => "not-checked",
        }
    }
}

/// The result of one rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleResult {
    /// Rule id.
    pub id: String,
    /// Rule version.
    pub version: u32,
    /// Rule name.
    pub name: String,
    /// Status.
    pub status: Status,
    /// Why the rule is partial or not checked (empty when checked).
    pub reason: String,
    /// What could not be checked (sorted, unique).
    pub not_checked: Vec<String>,
}

/// The op that gives the evidence.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OpLoc {
    /// Unit SIK.
    pub unit: String,
    /// Unit name.
    pub unit_name: String,
    /// 1-based network ordinal (0: whole body).
    pub network: u32,
    /// Op index.
    pub op: u32,
}

/// One violation: a finding that needs a disposition (FR-041).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Id derived from the canonical identity of the violation (rule, rule version, function,
    /// location, op, change): the same violation gets the same id in every run.
    pub id: String,
    /// Rule id.
    pub rule: String,
    /// Rule version.
    pub rule_version: u32,
    /// Severity.
    pub severity: Severity,
    /// Needs a disposition before approval.
    pub blocking: bool,
    /// The safety function whose path the violation is on, if the rule is path-based.
    pub function: Option<String>,
    /// The location concerned (reference text or display form).
    pub location: String,
    /// The op that gives the evidence (the writer, the external read, the changed timer).
    pub op: Option<OpLoc>,
    /// Source references of the op (`path:line:col`).
    pub source: Vec<String>,
    /// The change record (RC-04).
    pub change: Option<String>,
    /// The explanation path (rendered hops from the location to an output of the function).
    pub path: Vec<String>,
    /// The path passes a widened construct (the dependence is possible, not shown precisely).
    pub path_widened: bool,
    /// Rule-specific facts (writability source, matched name token, ...), sorted by key.
    pub evidence: BTreeMap<String, String>,
    /// Message.
    pub message: String,
}

impl Finding {
    /// The identity the id is derived from.
    pub(crate) fn identity(&self) -> Value {
        let mut o = Object::new();
        o.insert("rule", self.rule.as_str());
        o.insert("rule_version", self.rule_version);
        if let Some(f) = &self.function {
            o.insert("function", f.as_str());
        }
        o.insert("location", self.location.as_str());
        if let Some(op) = &self.op {
            o.insert("unit", op.unit.as_str());
            o.insert("network", op.network);
            o.insert("op", op.op);
        }
        if let Some(c) = &self.change {
            o.insert("change", c.as_str());
        }
        Value::Object(o)
    }

    /// Sets [`Finding::id`] from the identity: `RF-` and the first 16 hex digits of its
    /// `analysis` hash.
    pub(crate) fn seal(mut self) -> Self {
        let h = hash_value(HashKind::Analysis, &self.identity()).to_hex();
        self.id = format!("RF-{}", h.get(..16).unwrap_or(&h));
        self
    }

    fn sort_key(&self) -> (String, String, String, Option<OpLoc>, Option<String>) {
        (
            self.rule.clone(),
            self.function.clone().unwrap_or_default(),
            self.location.clone(),
            self.op.clone(),
            self.change.clone(),
        )
    }

    /// Canonical JSON form. `source: "rule"` marks it for the review workflow (dispositions).
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("id", self.id.as_str());
        o.insert("source", "rule");
        o.insert("rule", self.rule.as_str());
        o.insert("rule_version", self.rule_version);
        o.insert("severity", self.severity.as_str());
        o.insert("blocking", self.blocking);
        if let Some(f) = &self.function {
            o.insert("function", f.as_str());
        }
        o.insert("location", self.location.as_str());
        if let Some(op) = &self.op {
            let mut x = Object::new();
            x.insert("unit", op.unit.as_str());
            x.insert("unit_name", op.unit_name.as_str());
            x.insert("network", op.network);
            x.insert("op", op.op);
            o.insert("op", Value::Object(x));
        }
        o.insert(
            "source_refs",
            Value::Array(
                self.source
                    .iter()
                    .map(|s| Value::from(s.as_str()))
                    .collect(),
            ),
        );
        if let Some(c) = &self.change {
            o.insert("change", c.as_str());
        }
        if !self.path.is_empty() {
            let mut p = Object::new();
            p.insert(
                "hops",
                Value::Array(self.path.iter().map(|s| Value::from(s.as_str())).collect()),
            );
            p.insert("widened", self.path_widened);
            o.insert("path", Value::Object(p));
        }
        let mut e = Object::new();
        for (k, v) in &self.evidence {
            e.insert(k.as_str(), v.as_str());
        }
        o.insert("evidence", Value::Object(e));
        o.insert("message", self.message.as_str());
        Value::Object(o)
    }
}

/// The rule report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleReport {
    /// Rule-set id.
    pub set_id: String,
    /// Rule-set version.
    pub set_version: String,
    /// Rule-set content hash (hex).
    pub set_hash: String,
    /// One result per rule, in rule order.
    pub rules: Vec<RuleResult>,
    /// Violations, sorted by rule, function, location, op and change; ids unique.
    pub findings: Vec<Finding>,
}

impl RuleReport {
    /// A report for `set` with the given results and findings (sorted and deduplicated here).
    pub(crate) fn new(set: &RuleSet, rules: Vec<RuleResult>, findings: Vec<Finding>) -> Self {
        let mut by_id: BTreeMap<String, Finding> = BTreeMap::new();
        for f in findings {
            let f = f.seal();
            by_id.entry(f.id.clone()).or_insert(f);
        }
        let mut findings: Vec<Finding> = by_id.into_values().collect();
        findings.sort_by_key(Finding::sort_key);
        Self {
            set_id: set.id.clone(),
            set_version: set.version.clone(),
            set_hash: set.content_hash.to_hex(),
            rules,
            findings,
        }
    }

    /// Number of blocking findings.
    pub fn blocking(&self) -> usize {
        self.findings.iter().filter(|f| f.blocking).count()
    }

    /// `true` if there is a finding, or a rule that was not fully checked.
    pub fn needs_review(&self) -> bool {
        !self.findings.is_empty() || self.rules.iter().any(|r| r.status != Status::Checked)
    }

    /// Canonical JSON form.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("schema", REPORT_SCHEMA);
        let mut set = Object::new();
        set.insert("id", self.set_id.as_str());
        set.insert("version", self.set_version.as_str());
        set.insert("content_hash", self.set_hash.as_str());
        o.insert("rule_set", Value::Object(set));
        o.insert(
            "rules",
            Value::Array(
                self.rules
                    .iter()
                    .map(|r| {
                        let mut x = Object::new();
                        x.insert("id", r.id.as_str());
                        x.insert("version", r.version);
                        x.insert("name", r.name.as_str());
                        x.insert("status", r.status.as_str());
                        x.insert("reason", r.reason.as_str());
                        x.insert(
                            "not_checked",
                            Value::Array(
                                r.not_checked
                                    .iter()
                                    .map(|s| Value::from(s.as_str()))
                                    .collect(),
                            ),
                        );
                        Value::Object(x)
                    })
                    .collect(),
            ),
        );
        o.insert(
            "findings",
            Value::Array(self.findings.iter().map(Finding::to_value).collect()),
        );
        let mut s = Object::new();
        s.insert(
            "findings",
            u32::try_from(self.findings.len()).unwrap_or(u32::MAX),
        );
        s.insert(
            "blocking",
            u32::try_from(self.blocking()).unwrap_or(u32::MAX),
        );
        s.insert(
            "rules_not_fully_checked",
            u32::try_from(
                self.rules
                    .iter()
                    .filter(|r| r.status != Status::Checked)
                    .count(),
            )
            .unwrap_or(u32::MAX),
        );
        o.insert("summary", Value::Object(s));
        Value::Object(o)
    }

    /// Canonical JSON text.
    pub fn to_json(&self) -> String {
        to_canonical_string(&self.to_value())
    }

    /// `analysis` hash of the canonical form, hex.
    pub fn hash(&self) -> String {
        hash_value(HashKind::Analysis, &self.to_value()).to_hex()
    }

    /// Human-readable text.
    pub fn render_text(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(
            s,
            "# safety rule checks (rule set {} {}; flags for review, never a verdict)",
            self.set_id, self.set_version
        );
        for r in &self.rules {
            let _ = writeln!(
                s,
                "{} v{} {}: {}{}",
                r.id,
                r.version,
                r.name,
                r.status.as_str(),
                if r.reason.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", r.reason)
                }
            );
            for n in &r.not_checked {
                let _ = writeln!(s, "  not checked: {n}");
            }
        }
        if self.findings.is_empty() {
            s.push_str("no rule findings\n");
        }
        for f in &self.findings {
            let _ = writeln!(
                s,
                "{} {} {}{}{}: {}",
                f.id,
                f.rule,
                f.severity.as_str(),
                if f.blocking { " blocking" } else { "" },
                f.function
                    .as_deref()
                    .map_or(String::new(), |x| format!(" [{x}]")),
                f.message
            );
            if let Some(op) = &f.op {
                let _ = writeln!(
                    s,
                    "  at {} network {} op {}{}",
                    op.unit_name,
                    op.network,
                    op.op,
                    if f.source.is_empty() {
                        String::new()
                    } else {
                        format!(" @{}", f.source.join(";"))
                    }
                );
            }
            for (k, v) in &f.evidence {
                let _ = writeln!(s, "  {k}: {v}");
            }
            if !f.path.is_empty() {
                let _ = writeln!(
                    s,
                    "  path{}:",
                    if f.path_widened { " (widened)" } else { "" }
                );
                for h in &f.path {
                    let _ = writeln!(s, "    {h}");
                }
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]
    use super::*;
    use proptest::prelude::*;

    fn finding(rule: &str, function: Option<&str>, location: &str, op: Option<u32>) -> Finding {
        Finding {
            id: String::new(),
            rule: rule.to_owned(),
            rule_version: 1,
            severity: Severity::High,
            blocking: true,
            function: function.map(str::to_owned),
            location: location.to_owned(),
            op: op.map(|op| OpLoc {
                unit: "u".to_owned(),
                unit_name: "U".to_owned(),
                network: 1,
                op,
            }),
            source: Vec::new(),
            change: None,
            path: Vec::new(),
            path_widened: false,
            evidence: BTreeMap::new(),
            message: format!("m {location}"),
        }
    }

    #[test]
    fn the_id_covers_the_identity_only() {
        let a = finding("RC-02", Some("SF-1"), "\"x\"", Some(0)).seal();
        let mut b = finding("RC-02", Some("SF-1"), "\"x\"", Some(0));
        b.message = "other".to_owned();
        b.path = vec!["p".to_owned()];
        assert_eq!(a.id, b.seal().id);
        for c in [
            finding("RC-01", Some("SF-1"), "\"x\"", Some(0)),
            finding("RC-02", Some("SF-2"), "\"x\"", Some(0)),
            finding("RC-02", Some("SF-1"), "\"y\"", Some(0)),
            finding("RC-02", Some("SF-1"), "\"x\"", Some(1)),
            finding("RC-02", None, "\"x\"", Some(0)),
        ] {
            assert_ne!(a.id, c.seal().id);
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

        /// The report is the same whatever order the checks produced the findings in, and a
        /// finding found twice is listed once.
        #[test]
        fn order_and_duplicates_do_not_change_the_report(
            items in proptest::collection::vec(
                (0_usize..4, proptest::option::of(0_u8..3), "[a-c]{1,2}", proptest::option::of(0_u32..3)),
                0..12,
            ),
            seed in any::<u64>(),
        ) {
            let set = RuleSet::builtin().unwrap();
            let rules = ["RC-01", "RC-02", "RC-03", "RC-04"];
            let fs: Vec<Finding> = items
                .iter()
                .map(|(r, f, l, op)| {
                    let f = f.map(|x| format!("SF-{x}"));
                    finding(rules[*r], f.as_deref(), l, *op)
                })
                .collect();
            let mut shuffled = fs.clone();
            shuffled.extend(fs.iter().cloned());
            // Deterministic permutation from the seed.
            let n = shuffled.len();
            if n > 1 {
                let mut x = seed;
                for i in (1..n).rev() {
                    x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    let j = usize::try_from(x >> 33).unwrap_or(0) % (i + 1);
                    shuffled.swap(i, j);
                }
            }
            let a = RuleReport::new(set, Vec::new(), fs);
            let b = RuleReport::new(set, Vec::new(), shuffled);
            prop_assert_eq!(a.to_json(), b.to_json());
            let ids: std::collections::BTreeSet<&str> = a.findings.iter().map(|f| f.id.as_str()).collect();
            prop_assert_eq!(ids.len(), a.findings.len());
        }
    }
}
