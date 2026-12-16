//! Findings of an analysis result that need a human disposition, their stable ids, and the
//! disposition entries an `approval/v3` statement binds (ADR-0034; EV-23).
//!
//! A *finding* is one item of the analysis result a person has to answer before the record
//! can be submitted or approved (PRD FR-040, FR-052; `ANALYSIS_SPEC.md` AN-10):
//!
//! - `reconciliation`: every R1–R4 difference between the typed vendor-compare list and
//!   LogicProof's changes (`vendor_compare.findings`). Always blocking (RC-05).
//! - `verdict`: every safety function whose verdict is not `not affected`
//!   (`impact.functions`): affected, unknown, and any verdict this reader does not know
//!   (fail closed). Blocking (FR-052, J3 step 5).
//! - `rule`: every finding of the safety rule checks (`impact.rules.findings`, lp-rules,
//!   FR-041), blocking as the rule set says. Every disposition of a rule finding needs a
//!   justification: `confirmed` on a rule finding is an *accepted deviation* (the flag is
//!   right and the pattern is intended), which FR-041 requires to be justified (ADR-0038).
//!
//! The id is derived from canonical content, never from a database row: `f-` followed by the
//! hex SHA-256 of the canonical JSON `{"content": <the finding object exactly as it stands in
//! the result>, "domain": "logicproof.finding-id/1", "source": <source>}`. The same result
//! gives the same ids on every machine and in every run, so `logicproof verify` can derive
//! them again from a re-run analysis and compare them with the dispositions an approval binds
//! ([`check_dispositions`]).

use lp_canon::{Object, Sha256Digest, Value, sha256, to_canonical_bytes};

use crate::record::MAX_REASON_CHARS;
use crate::time::check_rfc3339;
use crate::verify::Verification;

/// Domain string of the finding id (`domain` member of the hashed object).
pub const FINDING_ID_DOMAIN: &str = "logicproof.finding-id/1";
/// `schema` of the canonical disposition list ([`dispositions_sha256`]).
pub const DISPOSITIONS_SCHEMA: &str = "logicproof.dispositions/1";
/// Prefix of a finding id.
pub const FINDING_ID_PREFIX: &str = "f-";
/// Maximum length of a disposition justification, in characters (same as a reason).
pub const MAX_JUSTIFICATION_CHARS: usize = MAX_REASON_CHARS;

/// Where a finding comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FindingSource {
    /// A difference between the typed vendor-compare list and LogicProof (R1–R4).
    Reconciliation,
    /// A safety-function verdict other than `not affected`.
    Verdict,
    /// A safety rule-check finding (FR-041; `impact.rules.findings`, ADR-0038).
    Rule,
}

impl FindingSource {
    /// Every source.
    pub const ALL: [Self; 3] = [Self::Reconciliation, Self::Verdict, Self::Rule];

    /// The stable spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Reconciliation => "reconciliation",
            Self::Verdict => "verdict",
            Self::Rule => "rule",
        }
    }

    /// Parses the stable spelling.
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|x| x.as_str() == s)
    }
}

/// One finding that needs a disposition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Stable id ([`finding_id`]).
    pub id: String,
    /// Source.
    pub source: FindingSource,
    /// Kind within the source: `R1`..`R4` for reconciliation, the verdict (`affected`,
    /// `unknown`) for verdicts, the rule id (`RC-01`..) for rule findings.
    pub kind: String,
    /// What it is about: the block name (or `collective F-signature`), the function id, or
    /// the flagged location of a rule finding.
    pub subject: String,
    /// What the analysis says (engine text, English).
    pub text: String,
    /// Candidate explanations (RC-05): offered to the person, never applied.
    pub candidates: Vec<String>,
    /// Submission and approval are refused while it has no disposition.
    pub blocking: bool,
    /// For a rule finding: its own id in the rule report (`RF-` and 16 hex digits), which
    /// `record-binding/3` lists (EV-24). `None` for the other sources.
    pub rule_finding_id: Option<String>,
}

/// The stable id of a finding: see the module documentation.
pub fn finding_id(source: FindingSource, content: &Value) -> String {
    let mut o = Object::new();
    o.insert("content", content.clone());
    o.insert("domain", FINDING_ID_DOMAIN);
    o.insert("source", source.as_str());
    format!(
        "{FINDING_ID_PREFIX}{}",
        sha256(&to_canonical_bytes(&Value::Object(o))).to_hex()
    )
}

/// `true` for a well-formed finding id (`f-` and 64 lowercase hex digits).
pub fn finding_id_ok(id: &str) -> bool {
    id.strip_prefix(FINDING_ID_PREFIX).is_some_and(|h| {
        h.len() == 64
            && h.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

fn member<'a>(o: &'a Object, name: &str) -> Option<&'a Value> {
    o.iter().find(|(k, _)| *k == name).map(|(_, v)| v)
}

fn string(o: &Object, name: &str, ctx: &str) -> Result<String, String> {
    match member(o, name) {
        Some(Value::String(s)) => Ok(s.clone()),
        _ => Err(format!("{ctx}.{name}: expected a string")),
    }
}

fn strings(o: &Object, name: &str, ctx: &str) -> Result<Vec<String>, String> {
    match member(o, name) {
        Some(Value::Array(a)) => a
            .iter()
            .map(|v| match v {
                Value::String(s) => Ok(s.clone()),
                _ => Err(format!("{ctx}.{name}: expected strings")),
            })
            .collect(),
        None => Ok(Vec::new()),
        Some(_) => Err(format!("{ctx}.{name}: expected an array")),
    }
}

fn object<'a>(v: &'a Value, ctx: &str) -> Result<&'a Object, String> {
    match v {
        Value::Object(o) => Ok(o),
        _ => Err(format!("{ctx}: expected an object")),
    }
}

/// `true` for a rule finding id of the rule report (`RF-` and 16 lowercase hex digits).
pub fn rule_finding_id_ok(id: &str) -> bool {
    id.strip_prefix("RF-").is_some_and(|h| {
        h.len() == 16
            && h.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// The findings of the rule report `impact.rules` (`logicproof.rules/1`), in report order.
fn rule_findings(rules: &Value, out: &mut Vec<Finding>) -> Result<(), String> {
    let rules = object(rules, "result.impact.rules")?;
    let Some(Value::Array(fs)) = member(rules, "findings") else {
        return Err("result.impact.rules.findings: expected an array".to_owned());
    };
    for (i, f) in fs.iter().enumerate() {
        let ctx = format!("result.impact.rules.findings[{i}]");
        let o = object(f, &ctx)?;
        if string(o, "source", &ctx)? != "rule" {
            return Err(format!("{ctx}.source: expected \"rule\""));
        }
        let id = string(o, "id", &ctx)?;
        if !rule_finding_id_ok(&id) {
            return Err(format!("{ctx}.id: expected RF- and 16 hex digits"));
        }
        let Some(Value::Bool(blocking)) = member(o, "blocking") else {
            return Err(format!("{ctx}.blocking: expected a boolean"));
        };
        out.push(Finding {
            id: finding_id(FindingSource::Rule, f),
            source: FindingSource::Rule,
            kind: string(o, "rule", &ctx)?,
            subject: string(o, "location", &ctx)?,
            text: string(o, "message", &ctx)?,
            candidates: Vec::new(),
            blocking: *blocking,
            rule_finding_id: Some(id),
        });
    }
    Ok(())
}

/// Every finding of an analysis result (the document of `logicproof impact --json` and of the
/// server): reconciliation findings in result order, then verdict findings in report order,
/// then rule findings (when the rule checks ran, `impact.rules`) in report order.
///
/// # Errors
/// The result lacks `impact.functions`, or a finding is not in the expected form, or two
/// findings get the same id. The caller fails closed (a result it cannot read has findings
/// nobody can disposition, so nothing is submitted or approved).
pub fn findings_of_result(result: &Value) -> Result<Vec<Finding>, String> {
    let root = object(result, "result")?;
    let mut out = Vec::new();
    if let Some(vc) = member(root, "vendor_compare") {
        let vc = object(vc, "result.vendor_compare")?;
        let Some(Value::Array(fs)) = member(vc, "findings") else {
            return Err("result.vendor_compare.findings: expected an array".to_owned());
        };
        for (i, f) in fs.iter().enumerate() {
            let ctx = format!("result.vendor_compare.findings[{i}]");
            let o = object(f, &ctx)?;
            out.push(Finding {
                id: finding_id(FindingSource::Reconciliation, f),
                source: FindingSource::Reconciliation,
                kind: string(o, "kind", &ctx)?,
                subject: string(o, "subject", &ctx)?,
                text: string(o, "text", &ctx)?,
                candidates: strings(o, "candidates", &ctx)?,
                // RC-05: R1..R4 are always blocking, whatever the member says.
                blocking: true,
                rule_finding_id: None,
            });
        }
    }
    let impact = member(root, "impact").ok_or("result.impact: missing")?;
    let impact = object(impact, "result.impact")?;
    let Some(Value::Array(fs)) = member(impact, "functions") else {
        return Err("result.impact.functions: expected an array".to_owned());
    };
    for (i, f) in fs.iter().enumerate() {
        let ctx = format!("result.impact.functions[{i}]");
        let o = object(f, &ctx)?;
        let verdict = string(o, "verdict", &ctx)?;
        if verdict == "not affected" {
            continue;
        }
        let name = string(o, "name", &ctx)?;
        let reason = string(o, "reason", &ctx)?;
        out.push(Finding {
            id: finding_id(FindingSource::Verdict, f),
            source: FindingSource::Verdict,
            kind: verdict,
            subject: string(o, "id", &ctx)?,
            text: if reason.is_empty() {
                name
            } else {
                format!("{name}: {reason}")
            },
            candidates: Vec::new(),
            blocking: true,
            rule_finding_id: None,
        });
    }
    if let Some(rules) = member(impact, "rules") {
        rule_findings(rules, &mut out)?;
    }
    let mut ids: Vec<&str> = out.iter().map(|f| f.id.as_str()).collect();
    ids.sort_unstable();
    if ids.windows(2).any(|w| w[0] == w[1]) {
        return Err("two findings have the same content".to_owned());
    }
    Ok(out)
}

/// One disposition as an `approval/v3` statement binds it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DispositionEntry {
    /// The finding id ([`finding_id`]).
    pub finding_id: String,
    /// The finding's source (`reconciliation`, `verdict`, `rule`).
    pub source: String,
    /// The finding's kind (`R1`, `affected`, ...).
    pub finding_kind: String,
    /// The disposition (`confirmed`, `not-relevant`, `product-defect`).
    pub disposition: String,
    /// The justification as entered (may be empty where the rules allow it).
    pub justification: String,
    /// Pseudonymous id of the person who recorded it.
    pub by: String,
    /// The role they acted in.
    pub role: String,
    /// When (RFC 3339, server clock).
    pub at: String,
}

fn code_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
}

fn plain_ok(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control)
}

impl DispositionEntry {
    /// Checks the fields; `ctx` names the entry in messages.
    pub fn check(&self, ctx: &str, errors: &mut Vec<String>) {
        if !finding_id_ok(&self.finding_id) {
            errors.push(format!("{ctx}.finding_id: expected f- and 64 hex digits"));
        }
        if FindingSource::parse(&self.source).is_none() {
            errors.push(format!("{ctx}.source: unknown source {:?}", self.source));
        }
        if !plain_ok(&self.finding_kind, 64) {
            errors.push(format!("{ctx}.finding_kind: 1 to 64 characters"));
        }
        if !DISPOSITION_KINDS.contains(&self.disposition.as_str()) {
            errors.push(format!(
                "{ctx}.disposition: one of {}",
                DISPOSITION_KINDS.join(", ")
            ));
        }
        if self.justification.chars().count() > MAX_JUSTIFICATION_CHARS
            || self
                .justification
                .chars()
                .any(|c| c.is_control() && c != '\n')
        {
            errors.push(format!(
                "{ctx}.justification: at most {MAX_JUSTIFICATION_CHARS} characters, no control characters"
            ));
        }
        if !plain_ok(&self.by, crate::record::MAX_REVIEWER_CHARS) {
            errors.push(format!("{ctx}.by: 1 to 200 characters"));
        }
        if !code_ok(&self.role) {
            errors.push(format!("{ctx}.role: 1 to 64 characters a-z and '-'"));
        }
        if let Err(e) = check_rfc3339(&self.at) {
            errors.push(format!("{ctx}.at: {e}"));
        }
    }

    /// The canonical JSON object.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("finding_id", self.finding_id.as_str());
        o.insert("source", self.source.as_str());
        o.insert("finding_kind", self.finding_kind.as_str());
        o.insert("disposition", self.disposition.as_str());
        o.insert("justification", self.justification.as_str());
        o.insert("by", self.by.as_str());
        o.insert("role", self.role.as_str());
        o.insert("at", self.at.as_str());
        Value::Object(o)
    }
}

/// Checks a disposition list: every entry, and strictly ascending, unique finding ids.
pub fn check_entries(items: &[DispositionEntry], errors: &mut Vec<String>) {
    for (i, d) in items.iter().enumerate() {
        d.check(&format!("dispositions[{i}]"), errors);
    }
    if items.windows(2).any(|w| w[0].finding_id >= w[1].finding_id) {
        errors.push("dispositions: finding ids must be unique and in ascending order".to_owned());
    }
}

/// The canonical array of a disposition list.
pub fn dispositions_value(items: &[DispositionEntry]) -> Value {
    Value::Array(items.iter().map(DispositionEntry::to_value).collect())
}

/// Plain SHA-256 of the canonical `{"items": [...], "schema": "logicproof.dispositions/1"}`:
/// what the server shows the approver and compares before signing.
pub fn dispositions_sha256(items: &[DispositionEntry]) -> Sha256Digest {
    let mut o = Object::new();
    o.insert("items", dispositions_value(items));
    o.insert("schema", DISPOSITIONS_SCHEMA);
    sha256(&to_canonical_bytes(&Value::Object(o)))
}

/// The disposition kinds an `approval/v3` statement may carry (ADR-0034 decision 1).
pub const DISPOSITION_KINDS: [&str; 3] = ["confirmed", "not-relevant", "product-defect"];

/// Compares the dispositions an approval binds with the findings derived from the analysis
/// result (a re-run, in `logicproof verify`): every blocking finding has an entry, every entry
/// names a finding of this result, source and kind agree, an R1 finding is not `confirmed`,
/// and a justification is present where ADR-0034 and ADR-0038 require one (every kind but
/// `confirmed`, and every reconciliation and every rule finding). The policy's minimum sentence length is the server's
/// rule and is not re-checked here. Check `approval.dispositions-
/// complete`; skipped for approvals that bind no dispositions (`approval/v1`, `/v2`).
pub fn check_dispositions(
    v: &mut Verification,
    dispositions: Option<&[DispositionEntry]>,
    result: &Value,
) {
    let name = "approval.dispositions-complete";
    let Some(items) = dispositions else {
        v.skipped(
            name,
            "this approval version binds no dispositions (approval/v1 or approval/v2)",
        );
        return;
    };
    let findings = match findings_of_result(result) {
        Ok(f) => f,
        Err(e) => {
            v.failed(name, format!("the re-run result cannot be read: {e}"));
            return;
        }
    };
    let mut problems = Vec::new();
    for f in findings.iter().filter(|f| f.blocking) {
        if !items.iter().any(|d| d.finding_id == f.id) {
            problems.push(format!(
                "no disposition for {} {} {:?} ({})",
                f.source.as_str(),
                f.kind,
                f.subject,
                f.id
            ));
        }
    }
    for d in items {
        match findings.iter().find(|f| f.id == d.finding_id) {
            None => problems.push(format!(
                "disposition for {} names no finding of this analysis",
                d.finding_id
            )),
            Some(f) if f.source.as_str() != d.source || f.kind != d.finding_kind => {
                problems.push(format!(
                    "disposition for {} states another source or kind",
                    d.finding_id
                ));
            }
            Some(f) => {
                let reconciliation = f.source == FindingSource::Reconciliation;
                let always = reconciliation || f.source == FindingSource::Rule;
                if reconciliation && f.kind == "R1" && d.disposition == "confirmed" {
                    problems.push(format!(
                        "disposition for {} confirms an R1 finding (a change LogicProof does not see)",
                        d.finding_id
                    ));
                }
                if (always || d.disposition != "confirmed") && d.justification.trim().is_empty() {
                    problems.push(format!(
                        "disposition {} for {} has no justification",
                        d.disposition, d.finding_id
                    ));
                }
            }
        }
    }
    if problems.is_empty() {
        v.ok(
            name,
            format!(
                "every finding of the re-run analysis ({}) has the disposition this approval binds",
                findings.len()
            ),
        );
    } else {
        v.failed(name, problems.join("; "));
    }
}

#[cfg(test)]
#[allow(clippy::many_single_char_names, reason = "short names in tests")]
mod tests {
    use super::*;

    fn result(json: &str) -> Value {
        let j: serde_json::Value = serde_json::from_str(json).unwrap();
        Value::from_json(&j).unwrap()
    }

    const RESULT: &str = r#"{
      "impact": {"functions": [
        {"id": "SF-01", "name": "Guard", "verdict": "not affected", "rule": "V5", "reason": "no change"},
        {"id": "SF-03", "name": "Press", "verdict": "affected", "rule": "V2", "reason": "path"},
        {"id": "SF-04", "name": "Door", "verdict": "unknown", "rule": "V3", "reason": ""}
      ]},
      "vendor_compare": {"findings": [
        {"kind": "R1", "subject": "Ghost", "text": "listed, not seen", "candidates": ["a", "b"], "blocking": true}
      ]}
    }"#;

    #[test]
    fn findings_and_stable_ids() {
        let r = result(RESULT);
        let f = findings_of_result(&r).unwrap();
        assert_eq!(f.len(), 3);
        assert_eq!(f[0].source, FindingSource::Reconciliation);
        assert_eq!(f[0].kind, "R1");
        assert_eq!(f[0].candidates, vec!["a", "b"]);
        assert_eq!(f[1].subject, "SF-03");
        assert_eq!(f[1].text, "Press: path");
        assert_eq!(f[2].kind, "unknown");
        assert_eq!(f[2].text, "Door");
        assert!(f.iter().all(|x| x.blocking && finding_id_ok(&x.id)));
        // Deterministic.
        assert_eq!(f, findings_of_result(&result(RESULT)).unwrap());
        // Content-derived: another reason gives another id, same content the same id.
        let other = result(&RESULT.replace("\"path\"", "\"other path\""));
        let g = findings_of_result(&other).unwrap();
        assert_eq!(f[0].id, g[0].id);
        assert_ne!(f[1].id, g[1].id);
        // Source is part of the id.
        let c = Value::from("x");
        assert_ne!(
            finding_id(FindingSource::Verdict, &c),
            finding_id(FindingSource::Rule, &c)
        );
    }

    #[test]
    fn pinned_id() {
        // Golden value: changing the derivation changes every stored disposition reference.
        let id = finding_id(FindingSource::Verdict, &Value::from("x"));
        let mut o = Object::new();
        o.insert("content", "x");
        o.insert("domain", FINDING_ID_DOMAIN);
        o.insert("source", "verdict");
        let bytes = to_canonical_bytes(&Value::Object(o));
        assert_eq!(
            bytes,
            br#"{"content":"x","domain":"logicproof.finding-id/1","source":"verdict"}"#
        );
        assert_eq!(id, format!("f-{}", sha256(&bytes).to_hex()));
    }

    #[test]
    fn unreadable_results_fail_closed() {
        for bad in [
            "{}",
            r#"{"impact": {}}"#,
            r#"{"impact": {"functions": [{"id": "SF-1"}]}}"#,
            r#"{"impact": {"functions": []}, "vendor_compare": {}}"#,
            r#"{"impact": {"functions": []}, "vendor_compare": {"findings": [{"kind": "R1"}]}}"#,
        ] {
            assert!(findings_of_result(&result(bad)).is_err(), "{bad}");
        }
        // An unknown verdict is a finding (fail closed), not skipped.
        let r = result(
            r#"{"impact": {"functions": [{"id": "SF-1", "name": "n", "verdict": "maybe", "reason": "r"}]}}"#,
        );
        assert_eq!(findings_of_result(&r).unwrap().len(), 1);
    }

    const RULES: &str = r#"{
      "impact": {"functions": [
        {"id": "SF-01", "name": "Guard", "verdict": "not affected", "rule": "V5", "reason": "no change"}
      ],
      "rules": {"schema": "logicproof.rules/1", "rules": [], "summary": {},
        "rule_set": {"id": "logicproof.safety-rules", "version": "2026.1", "content_hash": "ab"},
        "findings": [
          {"id": "RF-7c851d3e81238956", "source": "rule", "rule": "RC-03", "rule_version": 1,
           "severity": "high", "blocking": true, "location": "\"SafeData\".release",
           "source_refs": ["blocks/Line.scl:11:2"], "evidence": {"written": "F-DB member"},
           "message": "\"SafeData\".release is written by standard code (Line)"},
          {"id": "RF-0000000000000001", "source": "rule", "rule": "RC-04", "rule_version": 1,
           "severity": "medium", "blocking": false, "function": "SF-01", "location": "PT",
           "source_refs": [], "evidence": {}, "message": "a timer preset changed"}
        ]}
    }}"#;

    #[test]
    fn rule_findings_are_read_with_their_blocking_flag() {
        let r = result(RULES);
        let f = findings_of_result(&r).unwrap();
        assert_eq!(f.len(), 2);
        assert!(f.iter().all(|x| x.source == FindingSource::Rule));
        assert_eq!(f[0].kind, "RC-03");
        assert_eq!(f[0].subject, "\"SafeData\".release");
        assert_eq!(f[0].rule_finding_id.as_deref(), Some("RF-7c851d3e81238956"));
        assert!(f[0].blocking);
        assert!(!f[1].blocking, "blocking as the rule set says");
        assert!(f.iter().all(|x| finding_id_ok(&x.id)));
        // The id covers the whole finding object, as for the other sources.
        let other = result(&RULES.replace("(Line)", "(Line, network 1)"));
        let g = findings_of_result(&other).unwrap();
        assert_ne!(f[0].id, g[0].id);
        assert_eq!(f[1].id, g[1].id);
        // Without the rules section nothing changes for the other sources.
        assert_eq!(findings_of_result(&result(RESULT)).unwrap().len(), 3);
        assert!(rule_finding_id_ok("RF-0123456789abcdef"));
        for bad in [
            "RF-0123",
            "rf-0123456789abcdef",
            "RF-0123456789ABCDEF",
            "f-00",
        ] {
            assert!(!rule_finding_id_ok(bad), "{bad}");
        }
    }

    #[test]
    fn unreadable_rule_sections_fail_closed() {
        for (from, to) in [
            (r#""findings": ["#, r#""findings": 1, "x": ["#),
            (
                r#""source": "rule", "rule": "RC-03""#,
                r#""source": "verdict", "rule": "RC-03""#,
            ),
            ("RF-7c851d3e81238956", "RF-7C851D3E81238956"),
            (r#""blocking": true"#, r#""blocking": "yes""#),
            (r#""rule": "RC-03""#, r#""rule": 3"#),
            (r#""location": "PT""#, r#""place": "PT""#),
        ] {
            let bad = RULES.replacen(from, to, 1);
            assert_ne!(bad, RULES, "{from}");
            assert!(findings_of_result(&result(&bad)).is_err(), "{from} -> {to}");
        }
        // Two findings with the same content.
        let twice = RULES.replace(
            r#""severity": "medium", "blocking": false, "function": "SF-01", "location": "PT",
           "source_refs": [], "evidence": {}, "message": "a timer preset changed""#,
            r#""severity": "medium", "blocking": false, "function": "SF-01", "location": "PT",
           "source_refs": [], "evidence": {}, "message": "a timer preset changed"},
          {"id": "RF-0000000000000001", "source": "rule", "rule": "RC-04", "rule_version": 1,
           "severity": "medium", "blocking": false, "function": "SF-01", "location": "PT",
           "source_refs": [], "evidence": {}, "message": "a timer preset changed""#,
        );
        assert_ne!(twice, RULES);
        assert!(findings_of_result(&result(&twice)).is_err());
    }

    #[test]
    fn every_rule_disposition_needs_a_justification() {
        let r = result(RULES);
        let f = findings_of_result(&r).unwrap();
        let mut items: Vec<DispositionEntry> = f
            .iter()
            .filter(|x| x.blocking)
            .map(|x| DispositionEntry {
                source: "rule".to_owned(),
                finding_kind: x.kind.clone(),
                disposition: "confirmed".to_owned(),
                justification: "Accepted: the line program writes it on purpose.".to_owned(),
                ..entry(&x.id)
            })
            .collect();
        items.sort();
        let mut v = Verification::default();
        check_dispositions(&mut v, Some(&items), &r);
        assert!(v.passed(), "{}", v.render_text());
        // An accepted deviation without a justification is refused (FR-041).
        items[0].justification = " ".to_owned();
        let mut v = Verification::default();
        check_dispositions(&mut v, Some(&items), &r);
        assert!(!v.passed());
        // The non-blocking finding needs no disposition; a disposition for it is accepted.
        let mut v = Verification::default();
        check_dispositions(&mut v, Some(&[]), &r);
        assert!(!v.passed(), "the blocking rule finding has none");
    }

    fn entry(id: &str) -> DispositionEntry {
        DispositionEntry {
            finding_id: id.to_owned(),
            source: "verdict".to_owned(),
            finding_kind: "affected".to_owned(),
            disposition: "confirmed".to_owned(),
            justification: String::new(),
            by: "p-1".to_owned(),
            role: "author".to_owned(),
            at: "2026-12-16T09:30:00Z".to_owned(),
        }
    }

    #[test]
    fn entries_are_checked_and_hashed() {
        let r = result(RESULT);
        let f = findings_of_result(&r).unwrap();
        let mut items: Vec<DispositionEntry> = f
            .iter()
            .map(|x| {
                let r1 = x.source == FindingSource::Reconciliation;
                DispositionEntry {
                    source: x.source.as_str().to_owned(),
                    finding_kind: x.kind.clone(),
                    disposition: if r1 { "not-relevant" } else { "confirmed" }.to_owned(),
                    justification: if r1 { "Generated by the system." } else { "" }.to_owned(),
                    ..entry(&x.id)
                }
            })
            .collect();
        items.sort();
        let ghost = items
            .iter()
            .position(|d| d.source == "reconciliation")
            .unwrap();
        let mut e = Vec::new();
        check_entries(&items, &mut e);
        assert!(e.is_empty(), "{e:?}");
        let mut v = Verification::default();
        check_dispositions(&mut v, Some(&items), &r);
        assert!(v.passed(), "{}", v.render_text());
        // One missing.
        let mut v = Verification::default();
        check_dispositions(&mut v, Some(&items[1..]), &r);
        assert!(!v.passed());
        // A foreign one.
        let mut more = items.clone();
        more.push(entry(&format!("f-{}", "f".repeat(64))));
        let mut v = Verification::default();
        check_dispositions(&mut v, Some(&more), &r);
        assert!(!v.passed());
        // Another kind.
        let mut kind = items.clone();
        kind[0].finding_kind = "R2".to_owned();
        let mut v = Verification::default();
        check_dispositions(&mut v, Some(&kind), &r);
        assert!(!v.passed());
        // R1 confirmed, or a reconciliation disposition without a reason.
        for (kind, why) in [("confirmed", "Seen."), ("not-relevant", " ")] {
            let mut bad = items.clone();
            bad[ghost].disposition = kind.to_owned();
            bad[ghost].justification = why.to_owned();
            let mut v = Verification::default();
            check_dispositions(&mut v, Some(&bad), &r);
            assert!(!v.passed(), "{kind} {why:?}");
        }
        // An unknown kind is refused by the form check.
        let mut odd = items.clone();
        odd[0].disposition = "agree".to_owned();
        let mut e = Vec::new();
        check_entries(&odd, &mut e);
        assert!(e.iter().any(|x| x.contains("disposition")), "{e:?}");
        // None: skipped, not failed.
        let mut v = Verification::default();
        check_dispositions(&mut v, None, &r);
        assert!(v.passed());
        // Hash depends on every member.
        let h = dispositions_sha256(&items);
        let mut changed = items.clone();
        changed[0].justification = "x".to_owned();
        assert_ne!(h, dispositions_sha256(&changed));
        // Order and format rules.
        let mut e = Vec::new();
        let mut rev = items.clone();
        rev.reverse();
        check_entries(&rev, &mut e);
        assert!(!e.is_empty());
        let mut e = Vec::new();
        check_entries(
            &[DispositionEntry {
                finding_id: "f-x".to_owned(),
                role: "Author".to_owned(),
                at: "now".to_owned(),
                justification: "a\u{7}".to_owned(),
                ..entry("f-x")
            }],
            &mut e,
        );
        assert_eq!(e.len(), 4, "{e:?}");
    }
}
