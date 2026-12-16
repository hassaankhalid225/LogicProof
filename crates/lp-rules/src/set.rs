//! The versioned rule set (`rulesets/safety-rules.json`, RULES.md §1): rule-set id, version and
//! one entry per rule (id, version, severity, blocking, parameters). The file is embedded in
//! the binary, so the tool never reads a rule set at run time; its identity in every output
//! is `(id, version, content_hash)`.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::sync::OnceLock;

use lp_canon::{HashKind, Object, Sha256Digest, Value, hash_value, to_value};
use serde::{Deserialize, Serialize};

/// `schema` of a rule-set file.
pub const RULE_SET_SCHEMA: &str = "logicproof.rule-set/1";

/// The text of the built-in rule set.
pub const BUILTIN: &str = include_str!("../../../rulesets/safety-rules.json");

/// The ids of the v1 rules, in order. A rule-set file must define exactly these: the checks
/// are code, the file only carries their versions, severities and parameters.
pub const RULE_IDS: [&str; 4] = ["RC-01", "RC-02", "RC-03", "RC-04"];

/// Severity of a rule (RULES.md §1.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Review before approval; a deviation needs a written justification.
    High,
    /// As high, for findings that are usually intended (e.g. a timer preset change).
    Medium,
    /// Information.
    Low,
}

impl Severity {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Medium => "medium",
            Self::Low => "low",
        }
    }
}

/// One rule of the set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleDef {
    /// Rule id (`RC-01` ..).
    pub id: String,
    /// Rule version: incremented whenever the rule's specification or parameters change.
    pub version: u32,
    /// Short machine name (`external-write-on-safety-path` ..).
    pub name: String,
    /// One-line title.
    pub title: String,
    /// Severity.
    pub severity: Severity,
    /// A violation is a blocking finding: it needs a disposition (fixed, or accepted with a
    /// written justification) before the record can be approved.
    pub blocking: bool,
    /// What the rule needs to be checked (shown by `logicproof rules list`).
    #[serde(default)]
    pub needs: Vec<String>,
    /// RC-02: name stems (a name token that starts with a stem matches).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub name_stems: Vec<String>,
    /// RC-02: whole name tokens.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub name_tokens: Vec<String>,
}

/// The rule-set file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    schema: String,
    id: String,
    version: String,
    spec: String,
    rules: Vec<RuleDef>,
}

/// A loaded rule set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleSet {
    /// Rule-set id (`logicproof.safety-rules`).
    pub id: String,
    /// Rule-set version (`YYYY.N`, ARCHITECTURE §19).
    pub version: String,
    /// The specification document.
    pub spec: String,
    /// Rules, in [`RULE_IDS`] order.
    pub rules: Vec<RuleDef>,
    /// `analysis` hash of the canonical form of the file (identity in outputs and records).
    pub content_hash: Sha256Digest,
}

fn valid_version(v: &str) -> bool {
    let mut it = v.split('.');
    let (Some(y), Some(n), None) = (it.next(), it.next(), it.next()) else {
        return false;
    };
    y.len() == 4
        && y.bytes().all(|b| b.is_ascii_digit())
        && !n.is_empty()
        && n.len() <= 4
        && n.bytes().all(|b| b.is_ascii_digit())
        && !n.starts_with('0')
}

impl RuleSet {
    /// The built-in rule set.
    ///
    /// # Errors
    /// The embedded file is invalid (a build defect; a test checks it).
    pub fn builtin() -> Result<&'static Self, String> {
        static SET: OnceLock<Result<RuleSet, String>> = OnceLock::new();
        SET.get_or_init(|| Self::parse(BUILTIN).map_err(|e| e.join("; ")))
            .as_ref()
            .map_err(Clone::clone)
    }

    /// Parses and validates a rule-set file (strict: unknown or duplicate fields, floats,
    /// unknown or missing rules are errors; every error is listed).
    ///
    /// # Errors
    /// Every problem found.
    pub fn parse(text: &str) -> Result<Self, Vec<String>> {
        let f: File = serde_json::from_str(text).map_err(|e| vec![e.to_string()])?;
        let mut errors = Vec::new();
        if f.schema != RULE_SET_SCHEMA {
            errors.push(format!(
                "schema: {:?}, expected {RULE_SET_SCHEMA:?}",
                f.schema
            ));
        }
        if f.id.is_empty()
            || !f
                .id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b == b'.' || b == b'-')
        {
            errors.push(format!("id: {:?} is not a lower-case dotted name", f.id));
        }
        if !valid_version(&f.version) {
            errors.push(format!("version: {:?} is not YYYY.N", f.version));
        }
        let ids: Vec<&str> = f.rules.iter().map(|r| r.id.as_str()).collect();
        if ids != RULE_IDS {
            errors.push(format!(
                "rules: expected exactly {RULE_IDS:?} in that order, found {ids:?}"
            ));
        }
        let mut names = BTreeSet::new();
        for r in &f.rules {
            if r.version == 0 {
                errors.push(format!("{}: version must be at least 1", r.id));
            }
            if !names.insert(r.name.as_str()) {
                errors.push(format!("{}: name {} used twice", r.id, r.name));
            }
            for (field, list) in [
                ("name_stems", &r.name_stems),
                ("name_tokens", &r.name_tokens),
            ] {
                if !list.is_empty() && r.id != "RC-02" {
                    errors.push(format!("{}: {field} is an RC-02 parameter", r.id));
                }
                for s in list {
                    if s.chars().count() < 3 || s.chars().any(|c| !c.is_alphanumeric()) {
                        errors.push(format!("{}: {field} entry {s:?} must be 3+ letters", r.id));
                    }
                    if s.to_lowercase() != *s {
                        errors.push(format!("{}: {field} entry {s:?} must be lower case", r.id));
                    }
                }
            }
            if r.id == "RC-02" && r.name_stems.is_empty() && r.name_tokens.is_empty() {
                errors.push("RC-02: needs name_stems or name_tokens".to_owned());
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        let content_hash = to_value(&f)
            .map(|v| hash_value(HashKind::Analysis, &v))
            .map_err(|e| vec![e.to_string()])?;
        Ok(Self {
            id: f.id,
            version: f.version,
            spec: f.spec,
            rules: f.rules,
            content_hash,
        })
    }

    /// A rule by id.
    pub fn rule(&self, id: &str) -> Option<&RuleDef> {
        self.rules.iter().find(|r| r.id == id)
    }

    /// The identity object `{id, version, content_hash}` (in reports and records).
    pub fn identity(&self) -> Value {
        let mut o = Object::new();
        o.insert("id", self.id.as_str());
        o.insert("version", self.version.as_str());
        o.insert("content_hash", self.content_hash.to_hex());
        Value::Object(o)
    }

    /// The catalogue as canonical JSON (`logicproof rules list --json`).
    ///
    /// # Errors
    /// A rule cannot be serialised (an internal error).
    pub fn catalogue_value(&self) -> Result<Value, String> {
        let mut o = Object::new();
        o.insert("rule_set", self.identity());
        o.insert("spec", self.spec.as_str());
        o.insert("rules", to_value(&self.rules).map_err(|e| e.to_string())?);
        Ok(Value::Object(o))
    }

    /// The catalogue as text (`logicproof rules list`).
    pub fn catalogue_text(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(
            s,
            "rule set {} {} ({})",
            self.id,
            self.version,
            self.content_hash.to_hex()
        );
        let _ = writeln!(s, "specification: {}", self.spec);
        for r in &self.rules {
            let _ = writeln!(
                s,
                "{} v{} {} severity={} {}",
                r.id,
                r.version,
                r.name,
                r.severity.as_str(),
                if r.blocking {
                    "blocking"
                } else {
                    "non-blocking"
                }
            );
            let _ = writeln!(s, "  {}", r.title);
            if !r.needs.is_empty() {
                let _ = writeln!(s, "  needs: {}", r.needs.join("; "));
            }
            if !r.name_tokens.is_empty() {
                let _ = writeln!(s, "  name tokens: {}", r.name_tokens.join(", "));
            }
            if !r.name_stems.is_empty() {
                let _ = writeln!(s, "  name stems: {}", r.name_stems.join(", "));
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "unit tests")]

    use super::*;

    #[test]
    fn builtin_loads() {
        let s = RuleSet::builtin().unwrap();
        assert_eq!(s.id, "logicproof.safety-rules");
        assert_eq!(s.version, "2026.1");
        assert_eq!(
            s.rules.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            RULE_IDS
        );
        assert!(s.rules.iter().all(|r| r.blocking));
    }

    #[test]
    fn content_hash_ignores_layout_but_not_content() {
        let a = RuleSet::parse(BUILTIN).unwrap();
        let compact: serde_json::Value = serde_json::from_str(BUILTIN).unwrap();
        let b = RuleSet::parse(&compact.to_string()).unwrap();
        assert_eq!(a.content_hash, b.content_hash);
        let c = RuleSet::parse(&BUILTIN.replace("\"medium\"", "\"high\"")).unwrap();
        assert_ne!(a.content_hash, c.content_hash);
    }

    #[test]
    fn strict() {
        let bad = [
            BUILTIN.replace("logicproof.rule-set/1", "logicproof.rule-set/2"),
            BUILTIN.replace("\"2026.1\"", "\"2026\""),
            BUILTIN.replace("\"2026.1\"", "\"2026.01\""),
            BUILTIN.replace("\"RC-04\"", "\"RC-05\""),
            BUILTIN.replace("\"version\": 1,", "\"version\": 1.5,"),
            BUILTIN.replace("\"version\": 1,", "\"version\": 0,"),
            BUILTIN.replace("\"blocking\": true,", "\"blocking\": true, \"extra\": 1,"),
            BUILTIN.replace("\"severity\": \"high\"", "\"severity\": \"critical\""),
            BUILTIN.replace("\"overrid\"", "\"Ov\""),
            BUILTIN.replace("\"overrid\"", "\"over-rid\""),
            "{}".to_owned(),
        ];
        for b in &bad {
            assert!(RuleSet::parse(b).is_err(), "{b}");
        }
    }

    #[test]
    fn catalogue_lists_every_rule() {
        let s = RuleSet::builtin().unwrap();
        let t = s.catalogue_text();
        for id in RULE_IDS {
            assert!(t.contains(id), "{t}");
        }
        assert!(s.catalogue_value().is_ok());
    }
}
