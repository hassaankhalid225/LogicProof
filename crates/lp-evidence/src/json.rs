//! Strict reading of canonical JSON documents (`THREAT_MODEL.md` SR-076): the bytes must be the
//! canonical form (so duplicate keys, whitespace and floats are refused) and every object must
//! have exactly the expected members.

use std::collections::BTreeSet;

use lp_canon::{Sha256Digest, Value, is_canonical};

use crate::EvidenceError;

/// Maximum size of a document this crate parses (records, checkpoints, log lines).
pub const MAX_DOC_BYTES: usize = 64 * 1024 * 1024;

/// Parses bytes that must be canonical JSON.
///
/// # Errors
/// [`EvidenceError::Format`] if they are not JSON, not canonical or too large.
pub fn parse_canonical(bytes: &[u8], what: &str) -> Result<Value, EvidenceError> {
    if bytes.len() > MAX_DOC_BYTES {
        return Err(EvidenceError::Format(format!(
            "{what}: larger than {MAX_DOC_BYTES} bytes"
        )));
    }
    match is_canonical(bytes) {
        Ok(true) => {}
        Ok(false) => {
            return Err(EvidenceError::Format(format!(
                "{what}: not in canonical JSON form (RFC 8785)"
            )));
        }
        Err(e) => return Err(EvidenceError::Format(format!("{what}: {e}"))),
    }
    let json: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| EvidenceError::Format(format!("{what}: {e}")))?;
    Value::from_json(&json).map_err(|e| EvidenceError::Format(format!("{what}: {e}")))
}

/// Strict member access to one JSON object.
pub struct Fields<'a> {
    obj: &'a lp_canon::Object,
    ctx: String,
    used: BTreeSet<&'a str>,
}

impl<'a> Fields<'a> {
    /// Wraps a value that must be an object.
    ///
    /// # Errors
    /// [`EvidenceError::Format`] if it is not an object.
    pub fn new(v: &'a Value, ctx: &str) -> Result<Self, EvidenceError> {
        match v {
            Value::Object(obj) => Ok(Self {
                obj,
                ctx: ctx.to_owned(),
                used: BTreeSet::new(),
            }),
            _ => Err(EvidenceError::Format(format!("{ctx}: expected an object"))),
        }
    }

    fn err(&self, name: &str, what: &str) -> EvidenceError {
        EvidenceError::Format(format!("{}.{name}: {what}", self.ctx))
    }

    /// A member that must be present.
    ///
    /// # Errors
    /// [`EvidenceError::Format`] if it is missing.
    pub fn get(&mut self, name: &str) -> Result<&'a Value, EvidenceError> {
        let Some((k, v)) = self.obj.iter().find(|(k, _)| *k == name) else {
            return Err(self.err(name, "missing"));
        };
        self.used.insert(k);
        Ok(v)
    }

    /// A member that may be absent.
    pub fn opt(&mut self, name: &str) -> Option<&'a Value> {
        let (k, v) = self.obj.iter().find(|(k, _)| *k == name)?;
        self.used.insert(k);
        Some(v)
    }

    /// A string member.
    ///
    /// # Errors
    /// [`EvidenceError::Format`] if missing or not a string.
    pub fn str(&mut self, name: &str) -> Result<&'a str, EvidenceError> {
        match self.get(name)? {
            Value::String(s) => Ok(s),
            _ => Err(self.err(name, "expected a string")),
        }
    }

    /// A boolean member.
    ///
    /// # Errors
    /// [`EvidenceError::Format`] if missing or not a boolean.
    pub fn bool(&mut self, name: &str) -> Result<bool, EvidenceError> {
        match self.get(name)? {
            Value::Bool(b) => Ok(*b),
            _ => Err(self.err(name, "expected true or false")),
        }
    }

    /// A non-negative integer member.
    ///
    /// # Errors
    /// [`EvidenceError::Format`] if missing or not a non-negative integer.
    pub fn uint(&mut self, name: &str) -> Result<u64, EvidenceError> {
        match self.get(name)? {
            Value::Int(i) => u64::try_from(i.get()).map_err(|_| self.err(name, "negative")),
            _ => Err(self.err(name, "expected an integer")),
        }
    }

    /// A SHA-256 hex member.
    ///
    /// # Errors
    /// [`EvidenceError::Format`] if missing or not 64 lowercase hex digits.
    pub fn digest(&mut self, name: &str) -> Result<Sha256Digest, EvidenceError> {
        self.str(name)?
            .parse()
            .map_err(|_| self.err(name, "expected 64 lowercase hex digits"))
    }

    /// An array member.
    ///
    /// # Errors
    /// [`EvidenceError::Format`] if missing or not an array.
    pub fn array(&mut self, name: &str) -> Result<&'a [Value], EvidenceError> {
        match self.get(name)? {
            Value::Array(a) => Ok(a),
            _ => Err(self.err(name, "expected an array")),
        }
    }

    /// Fails if the object has members that were not read.
    ///
    /// # Errors
    /// [`EvidenceError::Format`] naming the first unexpected member.
    pub fn done(self) -> Result<(), EvidenceError> {
        match self.obj.iter().find(|(k, _)| !self.used.contains(k)) {
            Some((k, _)) => Err(EvidenceError::Format(format!(
                "{}: unexpected member {k:?}",
                self.ctx
            ))),
            None => Ok(()),
        }
    }
}
