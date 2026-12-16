//! Rule checks and dispositions (RP-06, ADR-0038): the producers of the optional report
//! sections `rule_set`, `rule_checks` and `dispositions`.
//!
//! - The rule checks come from the analysis result itself (`impact.rules`,
//!   `logicproof.rules/1`), which the record binds through the impact hash (and lists in
//!   `record-binding/3`). They are read leniently like the rest of the result: a missing
//!   member shows as empty, an unknown status is shown as recorded, never as "checked".
//! - The dispositions come from a signed `approval/3` statement. Each is linked to the finding
//!   it disposes of by the finding id (`f-…`, lp-evidence `finding_id`), so the report can show
//!   the rule finding id (`RF-…`) and the subject next to it.
//!
//! The JSON members reference the rule findings by id only: the findings themselves are in the
//! embedded result (`result.impact.rules.findings`), so nothing is stored twice.

use std::collections::BTreeMap;

use lp_canon::{Object, Value};
use lp_evidence::{Approval, FindingSource, finding_id, findings_of_result};

use crate::{field, int, list, opt_text, strings, text};

/// The rule set a result was checked with (`impact.rules.rule_set`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleSetId {
    /// Rule set id (`logicproof.safety-rules`).
    pub id: String,
    /// Rule set version (`2026.1`).
    pub version: String,
    /// Content hash of the rule set.
    pub content_hash: String,
}

impl RuleSetId {
    pub(crate) fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("id", self.id.as_str());
        o.insert("version", self.version.as_str());
        o.insert("content_hash", self.content_hash.as_str());
        Value::Object(o)
    }
}

/// One rule finding (`impact.rules.findings[]`), as the report shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleFinding {
    /// Rule finding id (`RF-` and 16 hex digits).
    pub id: String,
    /// Finding id the dispositions use (`f-` and 64 hex digits).
    pub finding_id: String,
    /// Severity (`high`, `medium`, `low`).
    pub severity: String,
    /// Needs a disposition before approval.
    pub blocking: bool,
    /// Safety function, for path-based rules.
    pub function: Option<String>,
    /// Flagged location.
    pub location: String,
    /// Block that holds the op giving the evidence.
    pub unit: Option<String>,
    /// Source references (`path:line:col`).
    pub source_refs: Vec<String>,
    /// Explanation path (rendered hops).
    pub path: Vec<String>,
    /// The path passes a widened construct.
    pub widened: bool,
    /// Rule-specific facts, sorted by key.
    pub evidence: Vec<(String, String)>,
    /// The engine's English message (as hashed).
    pub message: String,
}

impl RuleFinding {
    /// The Fluent arguments of the localized message (`rule-<id>-message`).
    pub(crate) fn args(&self) -> Vec<(&'static str, String)> {
        let mut a = vec![("location", self.location.clone())];
        if let Some(f) = &self.function {
            a.push(("function", f.clone()));
        }
        if let Some(u) = &self.unit {
            a.push(("unit", u.clone()));
        }
        a
    }

    /// `true` when the finding has every parameter the localized message of its rule uses
    /// (otherwise only the engine's English text is shown).
    pub(crate) fn has_message_params(&self, rule: &str) -> bool {
        let (function, unit) = match rule {
            "RC-01" | "RC-04" => (true, false),
            "RC-02" => (true, true),
            "RC-03" => (false, true),
            _ => return false,
        };
        (!function || self.function.is_some()) && (!unit || self.unit.is_some())
    }
}

/// Reads the rule set and the per-rule results of a result document. `None` when the rule
/// checks did not run (no `impact.rules`).
pub(crate) fn rule_checks_of(doc: &Value) -> Option<(RuleSetId, Vec<crate::RuleCheck>)> {
    let rules = field(field(doc, "impact")?, "rules")?;
    let set = field(rules, "rule_set").unwrap_or(&Value::Null);
    let set = RuleSetId {
        id: text(set, "id").to_owned(),
        version: text(set, "version").to_owned(),
        content_hash: text(set, "content_hash").to_owned(),
    };
    let mut by_rule: BTreeMap<String, Vec<RuleFinding>> = BTreeMap::new();
    for f in list(rules, "findings") {
        let op = field(f, "op");
        let path = field(f, "path");
        let evidence = match field(f, "evidence") {
            Some(Value::Object(o)) => o
                .iter()
                .map(|(k, v)| {
                    (
                        k.to_owned(),
                        match v {
                            Value::String(s) => s.clone(),
                            other => String::from_utf8(lp_canon::to_canonical_bytes(other))
                                .unwrap_or_default(),
                        },
                    )
                })
                .collect(),
            _ => Vec::new(),
        };
        by_rule
            .entry(text(f, "rule").to_owned())
            .or_default()
            .push(RuleFinding {
                id: text(f, "id").to_owned(),
                finding_id: finding_id(FindingSource::Rule, f),
                severity: text(f, "severity").to_owned(),
                // Anything but an explicit `false` is shown as blocking (fail closed).
                blocking: !matches!(field(f, "blocking"), Some(Value::Bool(false))),
                function: opt_text(f, "function").map(str::to_owned),
                location: text(f, "location").to_owned(),
                unit: op.and_then(|o| opt_text(o, "unit_name")).map(str::to_owned),
                source_refs: strings(f, "source_refs"),
                path: path.map(|p| strings(p, "hops")).unwrap_or_default(),
                widened: path
                    .is_some_and(|p| matches!(field(p, "widened"), Some(Value::Bool(true)))),
                evidence,
                message: text(f, "message").to_owned(),
            });
    }
    let mut checks = Vec::new();
    for r in list(rules, "rules") {
        let id = text(r, "id").to_owned();
        checks.push(crate::RuleCheck {
            findings: by_rule.remove(&id).unwrap_or_default(),
            result: text(r, "status").to_owned(),
            subject: text(r, "name").to_owned(),
            text: text(r, "reason").to_owned(),
            version: u32::try_from(int(r, "version")).unwrap_or(0),
            not_checked: strings(r, "not_checked"),
            rule: id,
        });
    }
    // Findings of a rule the rule list does not name are still shown (never dropped).
    for (id, findings) in by_rule {
        checks.push(crate::RuleCheck {
            rule: id,
            result: String::new(),
            subject: String::new(),
            text: String::new(),
            version: 0,
            not_checked: Vec::new(),
            findings,
        });
    }
    Some((set, checks))
}

/// The dispositions an approval binds (`approval/3`), linked to the findings of the result.
/// `None` for an approval without dispositions (`approval/1`, `/2`).
pub(crate) fn dispositions_of(a: &Approval, doc: &Value) -> Option<Vec<crate::Disposition>> {
    let entries = a.dispositions.as_ref()?;
    let known: BTreeMap<String, (String, Option<String>)> = findings_of_result(doc)
        .map(|fs| {
            fs.into_iter()
                .map(|f| (f.id, (f.subject, f.rule_finding_id)))
                .collect()
        })
        .unwrap_or_default();
    Some(
        entries
            .iter()
            .map(|e| {
                let (subject, rule_finding) = known
                    .get(&e.finding_id)
                    .map_or((None, None), |(s, r)| (Some(s.clone()), r.clone()));
                crate::Disposition {
                    finding: e.finding_id.clone(),
                    disposition: e.disposition.clone(),
                    by: e.by.clone(),
                    at: e.at.clone(),
                    reason: e.justification.clone(),
                    source: e.source.clone(),
                    finding_kind: e.finding_kind.clone(),
                    role: e.role.clone(),
                    subject,
                    rule_finding,
                }
            })
            .collect(),
    )
}

pub(crate) fn rule_check_value(c: &crate::RuleCheck) -> Value {
    let mut x = Object::new();
    x.insert("rule", c.rule.as_str());
    x.insert("result", c.result.as_str());
    x.insert("subject", c.subject.as_str());
    x.insert("text", c.text.as_str());
    x.insert("version", c.version);
    x.insert(
        "not_checked",
        Value::Array(
            c.not_checked
                .iter()
                .map(|s| Value::from(s.as_str()))
                .collect(),
        ),
    );
    x.insert(
        "findings",
        Value::Array(
            c.findings
                .iter()
                .map(|f| Value::from(f.id.as_str()))
                .collect(),
        ),
    );
    x.insert(
        "blocking",
        u32::try_from(c.findings.iter().filter(|f| f.blocking).count()).unwrap_or(u32::MAX),
    );
    Value::Object(x)
}

pub(crate) fn disposition_value(d: &crate::Disposition) -> Value {
    let mut x = Object::new();
    x.insert("finding", d.finding.as_str());
    x.insert("disposition", d.disposition.as_str());
    x.insert("by", d.by.as_str());
    x.insert("at", d.at.as_str());
    x.insert("reason", d.reason.as_str());
    x.insert("source", d.source.as_str());
    x.insert("finding_kind", d.finding_kind.as_str());
    x.insert("role", d.role.as_str());
    if let Some(s) = &d.subject {
        x.insert("subject", s.as_str());
    }
    if let Some(r) = &d.rule_finding {
        x.insert("rule_finding", r.as_str());
    }
    Value::Object(x)
}

/// Fluent id of a disposition label: on a rule finding, `confirmed` reads "Accepted
/// deviation" (ADR-0038).
pub(crate) fn disposition_label_id(source: &str, kind: &str) -> &'static str {
    match (source, kind) {
        ("rule", "confirmed") => "report-disp-accepted-deviation",
        (_, "confirmed") => "report-disp-confirmed",
        (_, "not-relevant") => "report-disp-not-relevant",
        (_, "product-defect") => "report-disp-product-defect",
        _ => "",
    }
}
