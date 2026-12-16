//! Query keys (`DESIGN_NOTES.md` IN-02): a canonical JSON document naming the query, every
//! version that shapes its result and the hashes of its inputs. The key id is the SHA-256 of
//! the canonical bytes, so two keys are equal exactly when their documents are.

use lp_canon::{Object, Sha256Digest, Value, sha256, to_canonical_bytes};

/// `schema` of a key document.
pub const KEY_SCHEMA: &str = "logicproof.incr-key/1";

/// Longest query name.
const MAX_QUERY: usize = 64;

/// Why a key could not be built (a programming error of the caller).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyError(pub String);

impl std::fmt::Display for KeyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for KeyError {}

/// Builds a [`Key`]. Members are canonical JSON values; names must be unique within
/// `versions` and within `inputs`.
///
/// Rule (IN-02): inputs are hashes, flags and short option values, never file contents or
/// paths; versions name every tool, schema and data version that shapes the result.
#[derive(Debug, Clone)]
pub struct KeyBuilder {
    query: String,
    versions: Object,
    inputs: Object,
    errors: Vec<String>,
}

impl KeyBuilder {
    /// A key for `query` (e.g. `cli.impact/1`: name and result-layout version).
    pub fn new(query: &str) -> Self {
        let mut errors = Vec::new();
        if query.is_empty()
            || query.len() > MAX_QUERY
            || !query
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"./-_".contains(&b))
        {
            errors.push(format!("query name {query:?} is not [a-z0-9./_-]{{1,64}}"));
        }
        Self {
            query: query.to_owned(),
            versions: Object::new(),
            inputs: Object::new(),
            errors,
        }
    }

    /// Adds a version that shapes the result.
    #[must_use]
    pub fn version(mut self, name: &str, value: impl Into<Value>) -> Self {
        if self.versions.insert(name, value).is_some() {
            self.errors.push(format!("version {name:?} given twice"));
        }
        self
    }

    /// Adds an input (a hash, a flag or a short option value).
    #[must_use]
    pub fn input(mut self, name: &str, value: impl Into<Value>) -> Self {
        if self.inputs.insert(name, value).is_some() {
            self.errors.push(format!("input {name:?} given twice"));
        }
        self
    }

    /// The key.
    ///
    /// # Errors
    /// The query name is invalid, a member was given twice, or no version was given (a key
    /// without versions could reuse results of another tool).
    pub fn build(self) -> Result<Key, KeyError> {
        let mut errors = self.errors;
        if self.versions.is_empty() {
            errors.push("a key needs at least one version".to_owned());
        }
        if !errors.is_empty() {
            return Err(KeyError(errors.join("; ")));
        }
        let mut doc = Object::new();
        doc.insert("schema", KEY_SCHEMA);
        doc.insert("query", self.query.as_str());
        doc.insert("versions", Value::Object(self.versions));
        doc.insert("inputs", Value::Object(self.inputs));
        let doc = to_canonical_bytes(&Value::Object(doc));
        Ok(Key {
            id: sha256(&doc),
            query: self.query,
            doc,
        })
    }
}

/// A query key: its id (the store's entry name), the query name and the canonical document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    id: Sha256Digest,
    query: String,
    doc: Vec<u8>,
}

impl Key {
    /// SHA-256 of the canonical key document.
    pub const fn id(&self) -> &Sha256Digest {
        &self.id
    }

    /// The query name.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// The canonical key document.
    pub fn document(&self) -> &[u8] {
        &self.doc
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> KeyBuilder {
        KeyBuilder::new("test.q/1").version("tool", "1")
    }

    #[test]
    fn equal_documents_give_equal_ids_whatever_the_order() {
        let a = base().input("x", "a").input("y", 1_u32).build().unwrap();
        let b = KeyBuilder::new("test.q/1")
            .input("y", 1_u32)
            .version("tool", "1")
            .input("x", "a")
            .build()
            .unwrap();
        assert_eq!(a, b);
        assert_eq!(a.id(), &sha256(a.document()));
        assert_eq!(a.query(), "test.q/1");
        let text = String::from_utf8(a.document().to_vec()).unwrap();
        assert_eq!(
            text,
            r#"{"inputs":{"x":"a","y":1},"query":"test.q/1","schema":"logicproof.incr-key/1","versions":{"tool":"1"}}"#
        );
    }

    #[test]
    fn every_member_changes_the_id() {
        let a = base().input("x", "a").build().unwrap();
        for other in [
            base().input("x", "b"),
            base().input("x", "a").input("y", "a"),
            base().version("analysis", "2").input("x", "a"),
            KeyBuilder::new("test.q/1")
                .version("tool", "2")
                .input("x", "a"),
            KeyBuilder::new("test.q/2")
                .version("tool", "1")
                .input("x", "a"),
            // A version and an input with the same name and value are different keys.
            KeyBuilder::new("test.q/1")
                .version("tool", "1")
                .version("x", "a"),
        ] {
            assert_ne!(other.build().unwrap().id(), a.id());
        }
    }

    #[test]
    fn invalid_keys_are_refused() {
        assert!(KeyBuilder::new("t/1").input("x", "a").build().is_err());
        assert!(base().input("x", "a").input("x", "b").build().is_err());
        assert!(base().version("tool", "2").build().is_err());
        for q in ["", "Upper/1", "a b", &"x".repeat(65)] {
            assert!(
                KeyBuilder::new(q).version("t", "1").build().is_err(),
                "{q:?}"
            );
        }
    }
}
