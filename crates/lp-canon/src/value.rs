//! The canonical value model: JSON without floats.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::error::CanonError;

/// An integer in the range ±(2^53−1), the range that every JSON implementation (including
/// ECMAScript) represents exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Int(i64);

impl Int {
    /// Largest canonical integer, 2^53−1.
    pub const MAX: i64 = (1_i64 << 53) - 1;
    /// Smallest canonical integer, −(2^53−1).
    pub const MIN: i64 = -Self::MAX;

    /// Creates a canonical integer.
    ///
    /// # Errors
    /// [`CanonError::IntegerOutOfRange`] outside ±(2^53−1).
    pub fn new(value: i64) -> Result<Self, CanonError> {
        if (Self::MIN..=Self::MAX).contains(&value) {
            Ok(Self(value))
        } else {
            Err(CanonError::IntegerOutOfRange(value.to_string()))
        }
    }

    /// The integer value.
    pub const fn get(self) -> i64 {
        self.0
    }
}

macro_rules! int_from_small {
    ($($t:ty),*) => {$(
        impl From<$t> for Int {
            fn from(v: $t) -> Self { Self(i64::from(v)) }
        }
        impl From<$t> for Value {
            fn from(v: $t) -> Self { Value::Int(Int::from(v)) }
        }
    )*};
}
int_from_small!(i8, i16, i32, u8, u16, u32);

impl TryFrom<i64> for Int {
    type Error = CanonError;
    fn try_from(v: i64) -> Result<Self, CanonError> {
        Self::new(v)
    }
}

impl TryFrom<u64> for Int {
    type Error = CanonError;
    fn try_from(v: u64) -> Result<Self, CanonError> {
        i64::try_from(v)
            .map_err(|_| CanonError::IntegerOutOfRange(v.to_string()))
            .and_then(Self::new)
    }
}

impl TryFrom<usize> for Int {
    type Error = CanonError;
    fn try_from(v: usize) -> Result<Self, CanonError> {
        u64::try_from(v)
            .map_err(|_| CanonError::IntegerOutOfRange(v.to_string()))
            .and_then(Self::try_from)
    }
}

/// Object member name ordered by UTF-16 code units (RFC 8785 §3.2.3).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Key(String);

impl Ord for Key {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.encode_utf16().cmp(other.0.encode_utf16())
    }
}

impl PartialOrd for Key {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// A JSON object whose members iterate in canonical (UTF-16 code unit) order. Member names are
/// unique; inserting an existing name replaces its value.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Object(BTreeMap<Key, Value>);

impl Object {
    /// An empty object.
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts a member and returns the previous value for that name, if any.
    pub fn insert(&mut self, name: impl Into<String>, value: impl Into<Value>) -> Option<Value> {
        self.0.insert(Key(name.into()), value.into())
    }

    /// Value of the member with the given name.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.0.get(&Key(name.to_owned()))
    }

    /// Number of members.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// `true` if the object has no members.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Members in canonical order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.0.iter().map(|(k, v)| (k.0.as_str(), v))
    }
}

impl<K: Into<String>, V: Into<Value>> FromIterator<(K, V)> for Object {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        let mut object = Self::new();
        for (k, v) in iter {
            object.insert(k, v);
        }
        object
    }
}

/// A JSON value that can be serialised canonically. There is deliberately no float variant.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Value {
    /// `null`
    Null,
    /// `true` or `false`
    Bool(bool),
    /// An integer within ±(2^53−1).
    Int(Int),
    /// A string (any valid Unicode; Rust strings cannot hold lone surrogates).
    String(String),
    /// An array; element order is kept.
    Array(Vec<Value>),
    /// An object; members are serialised in canonical order.
    Object(Object),
}

impl Value {
    /// Converts a parsed `serde_json` value, rejecting floats and out-of-range integers.
    ///
    /// # Errors
    /// [`CanonError::FloatNotAllowed`] or [`CanonError::IntegerOutOfRange`].
    pub fn from_json(json: &serde_json::Value) -> Result<Self, CanonError> {
        Ok(match json {
            serde_json::Value::Null => Self::Null,
            serde_json::Value::Bool(b) => Self::Bool(*b),
            serde_json::Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    Self::Int(Int::new(i)?)
                } else if let Some(u) = n.as_u64() {
                    Self::Int(Int::try_from(u)?)
                } else {
                    return Err(CanonError::FloatNotAllowed(n.to_string()));
                }
            }
            serde_json::Value::String(s) => Self::String(s.clone()),
            serde_json::Value::Array(items) => Self::Array(
                items
                    .iter()
                    .map(Self::from_json)
                    .collect::<Result<_, _>>()?,
            ),
            serde_json::Value::Object(members) => {
                let mut object = Object::new();
                for (k, v) in members {
                    object.insert(k.clone(), Self::from_json(v)?);
                }
                Self::Object(object)
            }
        })
    }
}

/// Converts any `serde::Serialize` value (for example an IR or result struct) into a canonical
/// [`Value`], rejecting floats and out-of-range integers.
///
/// # Errors
/// [`CanonError::Serialize`] if `serde_json` cannot represent the value, or the errors of
/// [`Value::from_json`].
pub fn to_value<T: serde::Serialize + ?Sized>(value: &T) -> Result<Value, CanonError> {
    let json = serde_json::to_value(value).map_err(|e| CanonError::Serialize(e.to_string()))?;
    Value::from_json(&json)
}

impl From<bool> for Value {
    fn from(v: bool) -> Self {
        Self::Bool(v)
    }
}
impl From<Int> for Value {
    fn from(v: Int) -> Self {
        Self::Int(v)
    }
}
impl From<&str> for Value {
    fn from(v: &str) -> Self {
        Self::String(v.to_owned())
    }
}
impl From<String> for Value {
    fn from(v: String) -> Self {
        Self::String(v)
    }
}
impl From<Vec<Value>> for Value {
    fn from(v: Vec<Value>) -> Self {
        Self::Array(v)
    }
}
impl From<Object> for Value {
    fn from(v: Object) -> Self {
        Self::Object(v)
    }
}
impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(v: Option<T>) -> Self {
        v.map_or(Self::Null, Into::into)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_range_is_enforced() {
        assert!(Int::new(Int::MAX).is_ok());
        assert!(Int::new(Int::MIN).is_ok());
        assert!(Int::new(Int::MAX + 1).is_err());
        assert!(Int::new(Int::MIN - 1).is_err());
        assert!(Int::try_from(u64::MAX).is_err());
        assert_eq!(Int::try_from(42_usize).map(Int::get), Ok(42));
    }

    #[test]
    fn keys_sort_by_utf16_code_units() {
        // U+FB33 sorts after U+1F600 in UTF-16 (0xFB33 > 0xD83D), before it in UTF-8.
        let mut object = Object::new();
        object.insert("\u{FB33}", 1);
        object.insert("\u{1F600}", 2);
        let names: Vec<&str> = object.iter().map(|(k, _)| k).collect();
        assert_eq!(names, ["\u{1F600}", "\u{FB33}"]);
        assert!("\u{FB33}" < "\u{1F600}", "UTF-8 order differs");
    }

    #[test]
    fn insert_replaces_duplicates() {
        let mut object = Object::new();
        assert_eq!(object.insert("a", 1), None);
        assert_eq!(object.insert("a", 2), Some(Value::from(1)));
        assert_eq!(object.len(), 1);
        assert_eq!(object.get("a"), Some(&Value::from(2)));
    }

    #[test]
    fn floats_are_rejected_when_converting() {
        let json: serde_json::Value = serde_json::from_str("[1, 2.5]").unwrap();
        assert!(matches!(
            Value::from_json(&json),
            Err(CanonError::FloatNotAllowed(_))
        ));
        let json: serde_json::Value = serde_json::from_str("1.0").unwrap();
        assert!(matches!(
            Value::from_json(&json),
            Err(CanonError::FloatNotAllowed(_))
        ));
        assert!(matches!(
            to_value(&0.5_f64),
            Err(CanonError::FloatNotAllowed(_))
        ));
        assert!(matches!(
            to_value(&(1_u64 << 60)),
            Err(CanonError::IntegerOutOfRange(_))
        ));
    }
}
