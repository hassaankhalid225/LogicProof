//! Abstract locations (`IR_SPEC.md` §5).
//!
//! In stored IR, a location inside a unit's body refers to the unit's own variables by name
//! ([`Root::Local`]) and to everything outside the unit by SIK. Semantic hashes therefore
//! contain no NIDs and do not change when the containing unit is renamed (`DESIGN_NOTES.md`
//! D-02). Instance-sensitive roots ([`Root::Inst`], [`Root::InstT`]) are for analysis views.

use crate::ident::Sik;

/// Kinds of pseudo-location (`IR_SPEC.md` §5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PseudoKind {
    /// Overlaps every location (unknown pointer targets, invisible bodies).
    Top,
    /// F-I/O status of a module.
    FioStatus,
    /// An external writer (HMI, OPC UA ...).
    ExtWriter,
    /// Undefined initial value for a task.
    Undef,
    /// Time as an environment input (timers read it).
    Clock,
    /// Implicit persistent location that breaks a wire feedback cycle (§7.1 step 7).
    Feedback,
    /// Fresh persistent state of an opaque op (IR-21).
    State,
    /// A symbol that could not be resolved. The key holds the source text. Analysis treats it
    /// as widened (`DESIGN_NOTES.md` D-05).
    Unresolved,
}

impl PseudoKind {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::FioStatus => "fio-status",
            Self::ExtWriter => "ext-writer",
            Self::Undef => "undef",
            Self::Clock => "clock",
            Self::Feedback => "feedback",
            Self::State => "state",
            Self::Unresolved => "unresolved",
        }
    }
}

/// The root of a location.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Root {
    /// A declaration outside the current unit, by SIK: global PLC tag, L5X controller or
    /// program tag (`Tag(device, name)` in the spec; `DESIGN_NOTES.md` D-03).
    Decl {
        /// The declaration's SIK.
        sik: Sik,
    },
    /// A global DB or single-instance DB, by unit SIK.
    Db {
        /// The DB unit.
        sik: Sik,
    },
    /// Instance-sensitive analysis: an instance path from a task root.
    Inst {
        /// Path segments.
        path: Vec<String>,
    },
    /// Context-insensitive analysis: all instances of one FB type merged.
    InstT {
        /// The FB unit.
        fb: Sik,
    },
    /// A variable of the unit that contains this location (any section: temp, static,
    /// parameter, constant). The first segment of the variable's path.
    Local {
        /// Variable name.
        name: String,
    },
    /// An absolute address (encoding `UNVERIFIED`).
    Abs {
        /// Device.
        device: Sik,
        /// Area (`I`, `Q`, `M`, `DB5` ...).
        area: String,
        /// Bit offset.
        bit_offset: u64,
        /// Bit width.
        bit_width: u32,
    },
    /// A pseudo-location.
    Pseudo {
        /// Kind.
        kind: PseudoKind,
        /// Key (module, task, op ... depending on the kind).
        key: String,
    },
}

/// A selector applied to a root.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Sel {
    /// A struct/UDT/DB member (one segment; never split on `.`, IR-03).
    Field(String),
    /// Array element with constant indices.
    Elem(Vec<i64>),
    /// Any element (non-constant index): widened (IR-17).
    AnyElem,
    /// A bit of a word (`Tag.0`).
    Bit(u32),
    /// The whole value.
    Whole,
}

/// An abstract location: root plus selector path (`IR_SPEC.md` §5).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Location {
    /// Root.
    pub root: Root,
    /// Selector path.
    pub path: Vec<Sel>,
}

impl Location {
    /// A local variable of the containing unit, with member path.
    pub fn local(name: impl Into<String>, fields: &[&str]) -> Self {
        Self {
            root: Root::Local { name: name.into() },
            path: fields.iter().map(|f| Sel::Field((*f).to_owned())).collect(),
        }
    }

    /// A declaration outside the unit (global tag ...), with member path.
    pub fn decl(sik: Sik, fields: &[&str]) -> Self {
        Self {
            root: Root::Decl { sik },
            path: fields.iter().map(|f| Sel::Field((*f).to_owned())).collect(),
        }
    }

    /// A member of a global or instance DB.
    pub fn db(sik: Sik, fields: &[&str]) -> Self {
        Self {
            root: Root::Db { sik },
            path: fields.iter().map(|f| Sel::Field((*f).to_owned())).collect(),
        }
    }

    /// A pseudo-location.
    pub fn pseudo(kind: PseudoKind, key: impl Into<String>) -> Self {
        Self {
            root: Root::Pseudo {
                kind,
                key: key.into(),
            },
            path: Vec::new(),
        }
    }

    /// `Pseudo(Top)`.
    pub fn top() -> Self {
        Self::pseudo(PseudoKind::Top, "")
    }

    /// Appends a selector.
    #[must_use]
    pub fn with(mut self, sel: Sel) -> Self {
        self.path.push(sel);
        self
    }
}
