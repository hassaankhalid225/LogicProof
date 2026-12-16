//! in-toto Statement v1 (ADR-0009 decision 1): `_type`, `subject[]` (`name` + `digest.sha256`),
//! `predicateType`, `predicate`. The payload bytes are canonical JSON (ADR-0005).

use std::collections::BTreeSet;

use lp_canon::{Object, Sha256Digest, Value, to_canonical_bytes};

use crate::EvidenceError;
use crate::json::{Fields, parse_canonical};

/// `_type` of an in-toto Statement v1.
pub const STATEMENT_TYPE: &str = "https://in-toto.io/Statement/v1";

/// Base of LogicProof predicate type URIs (ADR-0009 decision 2: "base URI fixed once the
/// product domain is registered"). Until then a reserved `.invalid` host (RFC 6761) is used so
/// that no real domain is claimed (EV-03).
pub const PREDICATE_BASE: &str = "https://logicproof.invalid/attestation";

/// One subject: an artefact name and its plain SHA-256.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subject {
    /// Name (for input files: `old/<path>` or `new/<path>`).
    pub name: String,
    /// Plain SHA-256 of the artefact bytes (recomputable with `sha256sum`).
    pub sha256: Sha256Digest,
}

/// An in-toto Statement v1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statement {
    /// Subjects in a fixed order.
    pub subjects: Vec<Subject>,
    /// Predicate type URI.
    pub predicate_type: String,
    /// Predicate (canonical JSON object).
    pub predicate: Value,
}

impl Statement {
    /// The canonical JSON value.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("_type", STATEMENT_TYPE);
        o.insert(
            "subject",
            Value::Array(
                self.subjects
                    .iter()
                    .map(|s| {
                        let mut d = Object::new();
                        d.insert("sha256", s.sha256.to_hex());
                        let mut x = Object::new();
                        x.insert("name", s.name.as_str());
                        x.insert("digest", Value::Object(d));
                        Value::Object(x)
                    })
                    .collect(),
            ),
        );
        o.insert("predicateType", self.predicate_type.as_str());
        o.insert("predicate", self.predicate.clone());
        Value::Object(o)
    }

    /// Canonical payload bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        to_canonical_bytes(&self.to_value())
    }

    /// Parses payload bytes strictly (canonical JSON, exactly the members above, unique subject
    /// names, only `sha256` digests).
    ///
    /// # Errors
    /// [`EvidenceError::Format`] naming the first problem.
    pub fn parse(bytes: &[u8]) -> Result<Self, EvidenceError> {
        let doc = parse_canonical(bytes, "statement")?;
        let mut f = Fields::new(&doc, "statement")?;
        let kind = f.str("_type")?;
        if kind != STATEMENT_TYPE {
            return Err(EvidenceError::Format(format!(
                "statement._type: {kind:?}, expected {STATEMENT_TYPE:?}"
            )));
        }
        let mut subjects = Vec::new();
        let mut names = BTreeSet::new();
        for (i, s) in f.array("subject")?.iter().enumerate() {
            let ctx = format!("statement.subject[{i}]");
            let mut sf = Fields::new(s, &ctx)?;
            let name = sf.str("name")?.to_owned();
            let mut df = Fields::new(sf.get("digest")?, &format!("{ctx}.digest"))?;
            let sha256 = df.digest("sha256")?;
            df.done()?;
            sf.done()?;
            if !names.insert(name.clone()) {
                return Err(EvidenceError::Format(format!(
                    "{ctx}.name: {name:?} listed twice"
                )));
            }
            subjects.push(Subject { name, sha256 });
        }
        let predicate_type = f.str("predicateType")?.to_owned();
        let predicate = f.get("predicate")?.clone();
        f.done()?;
        Ok(Self {
            subjects,
            predicate_type,
            predicate,
        })
    }
}
