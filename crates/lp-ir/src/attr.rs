//! Raw vendor attributes with their class (`IR_SPEC.md` §4.6, IR-08) and multilingual texts.

use std::collections::BTreeMap;

/// Attribute class from the versioned attribute-class table (`IR_SPEC.md` §4.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AttrClass {
    /// Changes behaviour or safety status; part of semantic hashes.
    Semantic,
    /// Layout or bookkeeping only; excluded from semantic hashes.
    Presentation,
    /// Not in the table. Treated like `Semantic` for hashing, so a change is always reported
    /// (IR-08).
    Unknown,
}

impl AttrClass {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Semantic => "semantic",
            Self::Presentation => "presentation",
            Self::Unknown => "unknown",
        }
    }

    /// `true` if attributes of this class are part of the semantic form.
    pub const fn is_hashed(self) -> bool {
        !matches!(self, Self::Presentation)
    }
}

/// One raw attribute value with its class.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Attr {
    /// The raw value as found in the source.
    pub value: String,
    /// Its class.
    pub class: AttrClass,
}

/// Vendor attributes by name. An attribute not classified by the producer must be inserted
/// with [`AttrClass::Unknown`], never dropped (IR-08).
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Attributes(pub BTreeMap<String, Attr>);

impl Attributes {
    /// No attributes.
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts or replaces an attribute.
    pub fn insert(&mut self, name: impl Into<String>, value: impl Into<String>, class: AttrClass) {
        self.0.insert(
            name.into(),
            Attr {
                value: value.into(),
                class,
            },
        );
    }

    /// Looks up an attribute.
    pub fn get(&self, name: &str) -> Option<&Attr> {
        self.0.get(name)
    }
}

/// Text per culture (e.g. `en-US` → "Emergency stop"). Always presentation (IR-32).
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MultilingualText(pub BTreeMap<String, String>);

impl MultilingualText {
    /// No text.
    pub fn new() -> Self {
        Self::default()
    }

    /// `true` if there is no text in any culture.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
