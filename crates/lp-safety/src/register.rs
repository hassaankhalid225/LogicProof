//! The safety-function (SF) register: a versioned, human-editable JSON file
//! (`REGISTER_FORMAT.md`; PRD F-020/F-022, FR-020, FR-022..FR-025, EP-04).
//!
//! The register is data the customer enters. LogicProof checks its *form* (strict schema,
//! unique ids, resolvable references) and compares it with the project (`check`); it does not
//! validate the content (PL/SIL targets are stored as entered). Confirmation (`status`,
//! `confirmed_by`, `confirmed_at`) is data entered by a person; LogicProof reads no clock.
//!
//! The register's identity is its canonical hash (`sf.register`): field order, whitespace,
//! `null` versus an absent field, and the order of functions, signals and tests do not change
//! it; any change of content does.

use std::collections::BTreeSet;

use lp_canon::{HashKind, Object, Sha256Digest, Value, hash_value};
use serde::{Deserialize, Serialize};

use crate::refs;
use crate::text::{check_name, check_text, ensure_size};

/// The `schema` value of a register file.
pub const REGISTER_SCHEMA: &str = "logicproof.sf-register/1";

/// Maximum size of a register file.
pub const MAX_REGISTER_BYTES: usize = 16 * 1024 * 1024;

/// Maximum number of safety functions.
pub const MAX_FUNCTIONS: usize = 10_000;

/// Maximum number of inputs, outputs or tests of one function.
pub const MAX_ITEMS: usize = 1_000;

/// Review state of a safety function (entered by a person).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Not reviewed; never used as a slicing criterion (FR-022).
    Draft,
    /// Confirmed by the person named in `confirmed_by`.
    Confirmed,
    /// Rejected suggestion, kept so it is not suggested again; never used.
    Rejected,
}

impl Status {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Confirmed => "confirmed",
            Self::Rejected => "rejected",
        }
    }
}

/// Confidence class of a suggestion (FR-022).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    /// High.
    High,
    /// Medium.
    Medium,
    /// Low.
    Low,
}

impl Confidence {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Medium => "medium",
            Self::Low => "low",
        }
    }
}

/// An input (sensor) or output (actuator) of a safety function.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Signal {
    /// Reference to project data (`"tag"`, `"DB".member`; `REGISTER_FORMAT.md`).
    #[serde(rename = "ref")]
    pub reference: String,
    /// Free text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A validation test linked to a safety function.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestRef {
    /// Test id in the customer's validation plan.
    pub id: String,
    /// Title or description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// Why a function was suggested: rule, confidence, rationale (FR-022). Informational.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SuggestionNote {
    /// Rule id (`SG-nn`).
    pub rule: String,
    /// Confidence class.
    pub confidence: Confidence,
    /// Rationale.
    pub rationale: String,
}

/// One safety function.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SafetyFunction {
    /// Id, unique in the register (`[A-Za-z0-9][A-Za-z0-9._-]{0,63}`).
    pub id: String,
    /// Name.
    pub name: String,
    /// Description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Required performance level, as entered (not validated).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plr: Option<String>,
    /// Required SIL, as entered (not validated).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sil: Option<String>,
    /// Inputs (sensors: F-I/O channels or tags).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<Signal>,
    /// Outputs (actuators).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<Signal>,
    /// Related validation tests.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tests: Vec<TestRef>,
    /// Owner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// Review state.
    pub status: Status,
    /// Who confirmed (required iff `confirmed`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmed_by: Option<String>,
    /// When, as entered (required iff `confirmed`; not parsed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmed_at: Option<String>,
    /// Suggestion notes, if the function came from `logicproof safety suggest`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suggested_by: Vec<SuggestionNote>,
}

/// The register file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Register {
    /// [`REGISTER_SCHEMA`].
    pub schema: String,
    /// Project or machine label, as entered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The safety functions.
    #[serde(default)]
    pub safety_functions: Vec<SafetyFunction>,
}

/// `[A-Za-z0-9][A-Za-z0-9._-]{0,63}`.
pub fn is_valid_id(id: &str) -> bool {
    let b = id.as_bytes();
    !b.is_empty()
        && b.len() <= 64
        && b[0].is_ascii_alphanumeric()
        && b.iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
}

fn opt(errors: &mut Vec<String>, field: &str, v: Option<&String>) {
    if let Some(v) = v {
        check_text(errors, field, v);
    }
}

fn signals(errors: &mut Vec<String>, at: &str, list: &[Signal]) {
    if list.len() > MAX_ITEMS {
        errors.push(format!("{at}: more than {MAX_ITEMS} entries"));
    }
    let mut seen = BTreeSet::new();
    for (i, s) in list.iter().enumerate() {
        let f = format!("{at}[{i}].ref");
        match refs::parse(&s.reference) {
            Ok(r) => {
                if !seen.insert(r) {
                    errors.push(format!("{f}: {} listed twice", s.reference));
                }
            }
            Err(e) => errors.push(format!("{f}: {:?} is not a reference: {e}", s.reference)),
        }
        opt(errors, &format!("{at}[{i}].note"), s.note.as_ref());
    }
}

impl Register {
    /// An empty register.
    pub fn new() -> Self {
        Self {
            schema: REGISTER_SCHEMA.to_owned(),
            project: None,
            safety_functions: Vec::new(),
        }
    }

    /// Parses and validates a register (all-or-nothing: FR-020).
    ///
    /// # Errors
    /// Every problem found, each with the function id and field.
    pub fn parse(text: &str) -> Result<Self, Vec<String>> {
        ensure_size(text, MAX_REGISTER_BYTES)?;
        let r: Self = serde_json::from_str(text).map_err(|e| vec![e.to_string()])?;
        r.validate()?;
        Ok(r)
    }

    /// Checks the rules a parsed register must meet.
    ///
    /// # Errors
    /// Every problem found.
    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        if self.schema != REGISTER_SCHEMA {
            errors.push(format!(
                "schema: {:?}, expected {REGISTER_SCHEMA:?}",
                self.schema
            ));
        }
        opt(&mut errors, "project", self.project.as_ref());
        if self.safety_functions.len() > MAX_FUNCTIONS {
            errors.push(format!("more than {MAX_FUNCTIONS} safety functions"));
        }
        let mut ids = BTreeSet::new();
        for (i, sf) in self.safety_functions.iter().enumerate() {
            let at = if is_valid_id(&sf.id) {
                format!("safety_functions[{i}] ({})", sf.id)
            } else {
                errors.push(format!(
                    "safety_functions[{i}].id: {:?} is not a valid id ([A-Za-z0-9][A-Za-z0-9._-]{{0,63}})",
                    sf.id
                ));
                format!("safety_functions[{i}]")
            };
            if !ids.insert(sf.id.to_ascii_lowercase()) {
                errors.push(format!(
                    "{at}.id: {} is used twice (ids compare ignoring ASCII case)",
                    sf.id
                ));
            }
            check_name(&mut errors, &format!("{at}.name"), &sf.name);
            opt(
                &mut errors,
                &format!("{at}.description"),
                sf.description.as_ref(),
            );
            opt(&mut errors, &format!("{at}.plr"), sf.plr.as_ref());
            opt(&mut errors, &format!("{at}.sil"), sf.sil.as_ref());
            opt(&mut errors, &format!("{at}.owner"), sf.owner.as_ref());
            signals(&mut errors, &format!("{at}.inputs"), &sf.inputs);
            signals(&mut errors, &format!("{at}.outputs"), &sf.outputs);
            if sf.tests.len() > MAX_ITEMS {
                errors.push(format!("{at}.tests: more than {MAX_ITEMS} entries"));
            }
            let mut tests = BTreeSet::new();
            for (j, t) in sf.tests.iter().enumerate() {
                check_name(&mut errors, &format!("{at}.tests[{j}].id"), &t.id);
                opt(
                    &mut errors,
                    &format!("{at}.tests[{j}].text"),
                    t.text.as_ref(),
                );
                if !tests.insert(t.id.as_str()) {
                    errors.push(format!("{at}.tests[{j}].id: {} listed twice", t.id));
                }
            }
            for (j, n) in sf.suggested_by.iter().enumerate() {
                check_name(
                    &mut errors,
                    &format!("{at}.suggested_by[{j}].rule"),
                    &n.rule,
                );
                check_text(
                    &mut errors,
                    &format!("{at}.suggested_by[{j}].rationale"),
                    &n.rationale,
                );
            }
            match (sf.status, &sf.confirmed_by, &sf.confirmed_at) {
                (Status::Confirmed, Some(by), Some(when)) => {
                    check_name(&mut errors, &format!("{at}.confirmed_by"), by);
                    check_name(&mut errors, &format!("{at}.confirmed_at"), when);
                }
                (Status::Confirmed, _, _) => errors.push(format!(
                    "{at}: status confirmed needs confirmed_by and confirmed_at"
                )),
                (_, None, None) => {}
                (s, _, _) => errors.push(format!(
                    "{at}: status {} must not have confirmed_by or confirmed_at",
                    s.as_str()
                )),
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// The canonical form: functions sorted by id, signals by reference, tests by id; absent,
    /// `null` and empty fields omitted.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("schema", self.schema.as_str());
        if let Some(p) = &self.project {
            o.insert("project", p.as_str());
        }
        let mut sfs: Vec<&SafetyFunction> = self.safety_functions.iter().collect();
        sfs.sort_by(|a, b| a.id.cmp(&b.id));
        o.insert(
            "safety_functions",
            Value::Array(sfs.into_iter().map(sf_value).collect()),
        );
        Value::Object(o)
    }

    /// The register hash (`sf.register`): the mapping version identity (FR-024, EP-04).
    pub fn hash(&self) -> Sha256Digest {
        hash_value(HashKind::SfRegister, &self.to_value())
    }

    /// Pretty JSON for people to edit (field order of the format; deterministic).
    ///
    /// # Errors
    /// Only if serialisation fails (not expected).
    pub fn to_pretty_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }

    /// The function with this id.
    pub fn get(&self, id: &str) -> Option<&SafetyFunction> {
        self.safety_functions.iter().find(|s| s.id == id)
    }
}

impl Default for Register {
    fn default() -> Self {
        Self::new()
    }
}

fn put_opt(o: &mut Object, k: &str, v: Option<&String>) {
    if let Some(v) = v {
        o.insert(k, v.as_str());
    }
}

/// The reference in its normal spelling (`estop_ch` and `"estop_ch"` are the same reference).
pub fn normal_ref(text: &str) -> String {
    refs::parse(text)
        .ok()
        .and_then(|r| refs::display(&r.base, &r.path))
        .unwrap_or_else(|| text.to_owned())
}

fn signals_value(list: &[Signal]) -> Value {
    let mut list: Vec<(String, Option<&String>)> = list
        .iter()
        .map(|s| (normal_ref(&s.reference), s.note.as_ref()))
        .collect();
    list.sort();
    Value::Array(
        list.into_iter()
            .map(|(r, note)| {
                let mut o = Object::new();
                o.insert("ref", r);
                put_opt(&mut o, "note", note);
                Value::Object(o)
            })
            .collect(),
    )
}

fn sf_value(sf: &SafetyFunction) -> Value {
    let mut o = Object::new();
    o.insert("id", sf.id.as_str());
    o.insert("name", sf.name.as_str());
    put_opt(&mut o, "description", sf.description.as_ref());
    put_opt(&mut o, "plr", sf.plr.as_ref());
    put_opt(&mut o, "sil", sf.sil.as_ref());
    if !sf.inputs.is_empty() {
        o.insert("inputs", signals_value(&sf.inputs));
    }
    if !sf.outputs.is_empty() {
        o.insert("outputs", signals_value(&sf.outputs));
    }
    if !sf.tests.is_empty() {
        let mut tests: Vec<&TestRef> = sf.tests.iter().collect();
        tests.sort();
        o.insert(
            "tests",
            Value::Array(
                tests
                    .into_iter()
                    .map(|t| {
                        let mut o = Object::new();
                        o.insert("id", t.id.as_str());
                        put_opt(&mut o, "text", t.text.as_ref());
                        Value::Object(o)
                    })
                    .collect(),
            ),
        );
    }
    put_opt(&mut o, "owner", sf.owner.as_ref());
    o.insert("status", sf.status.as_str());
    put_opt(&mut o, "confirmed_by", sf.confirmed_by.as_ref());
    put_opt(&mut o, "confirmed_at", sf.confirmed_at.as_ref());
    if !sf.suggested_by.is_empty() {
        let mut notes: Vec<&SuggestionNote> = sf.suggested_by.iter().collect();
        notes.sort();
        o.insert(
            "suggested_by",
            Value::Array(
                notes
                    .into_iter()
                    .map(|n| {
                        let mut o = Object::new();
                        o.insert("rule", n.rule.as_str());
                        o.insert("confidence", n.confidence.as_str());
                        o.insert("rationale", n.rationale.as_str());
                        Value::Object(o)
                    })
                    .collect(),
            ),
        );
    }
    Value::Object(o)
}
