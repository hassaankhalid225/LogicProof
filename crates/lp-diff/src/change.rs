//! Change records (`ANALYSIS_SPEC.md` §f.4), categories (§f.5), tags (§f.6) and seeds (§f.7).

use std::collections::BTreeSet;

use lp_canon::{HashKind, Object, Value, hash_value};
use lp_ir::{Form, Location, Sik, ToCanonical};

/// Change category (`ANALYSIS_SPEC.md` §f.5). A change can carry several.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    /// Op kind, operator or expression structure changed.
    Logic,
    /// Only literal constants changed (not at a timer preset).
    Parameter,
    /// Only the preset input of a timer changed.
    TimerPreset,
    /// An operand location, actual parameter or pin connection changed.
    Wiring,
    /// A declaration's I/O binding or address changed.
    IoAddress,
    /// A unit's interface changed (member added, removed, retyped, reordered).
    Interface,
    /// The callee of a call changed.
    CallTarget,
    /// The control-dependence parents of an otherwise unchanged op changed.
    ControlFlow,
    /// Evaluation order of an order-sensitive pair changed (IR-23).
    Order,
    /// A semantic or unknown attribute changed (start value, retain flag, safety class ...).
    Attribute,
    /// HMI exposure changed.
    HmiAccess,
    /// Element only in the new version.
    Added,
    /// Element only in the old version.
    Removed,
    /// Element matched under another name (informational unless other categories apply).
    Renamed,
    /// Network moved without changing the order of overlapping accesses (informational).
    Moved,
}

impl Category {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Logic => "logic",
            Self::Parameter => "parameter",
            Self::TimerPreset => "timer-preset",
            Self::Wiring => "wiring",
            Self::IoAddress => "io-address",
            Self::Interface => "interface",
            Self::CallTarget => "call-target",
            Self::ControlFlow => "control-flow",
            Self::Order => "order",
            Self::Attribute => "attribute",
            Self::HmiAccess => "hmi-access",
            Self::Added => "added",
            Self::Removed => "removed",
            Self::Renamed => "renamed",
            Self::Moved => "moved",
        }
    }
}

/// Tags of a change (`ANALYSIS_SPEC.md` §f.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tag {
    /// Only start values / retain flags, or code that only startup tasks run, changed: the
    /// change takes effect when start values are loaded (restart; DF-23, O-1 wording).
    RestartOnly,
    /// Only a timer preset changed.
    Timing,
}

impl Tag {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RestartOnly => "restart-only",
            Self::Timing => "timing",
        }
    }
}

/// Where a location seed lives.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LocRef {
    /// A global location (tag, DB member, absolute address).
    Global(Location),
    /// A location relative to a unit (`Root::Local`): its own variable.
    Local {
        /// The unit.
        unit: Sik,
        /// The local location.
        loc: Location,
    },
}

impl LocRef {
    fn to_value(&self) -> Value {
        let mut o = Object::new();
        match self {
            Self::Global(l) => {
                o.insert("loc", l.to_canonical(Form::Semantic));
            }
            Self::Local { unit, loc } => {
                o.insert("unit", unit.as_str());
                o.insert("loc", loc.to_canonical(Form::Semantic));
            }
        }
        Value::Object(o)
    }
}

/// A graph-independent seed (`ANALYSIS_SPEC.md` §f.7): what `lp-impact` maps to ScanDG nodes
/// of one version.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SeedRef {
    /// Every node of one op (all frames; its branch, parameter and linkage nodes).
    Op {
        /// Unit.
        unit: Sik,
        /// Network ordinal (1-based; 0 for an opaque body).
        net: u32,
        /// Op index.
        op: u32,
    },
    /// Every code node of a unit, plus its entry and exit values.
    Unit {
        /// Unit.
        unit: Sik,
    },
    /// Entry and exit values (`Fi`/`Fo`) of every frame of a unit (interface changes).
    Entry {
        /// Unit.
        unit: Sik,
    },
    /// `Init(l)`: start value / retained value at restart.
    Init(LocRef),
    /// `Ext(l)`: external writer.
    Ext(LocRef),
    /// `In(l)` / `Out(l)`: process image.
    Io(LocRef),
    /// Every node that reads or writes `l`, plus its `Init`, `Ext`, `In` and `Out` nodes.
    Access(LocRef),
    /// A device-level change that cannot be localised (every safety function: unknown).
    Device,
}

impl SeedRef {
    /// Canonical JSON form.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        let (k, v) = match self {
            Self::Op { unit, net, op } => {
                o.insert("unit", unit.as_str());
                o.insert("net", *net);
                o.insert("op", *op);
                ("op", None)
            }
            Self::Unit { unit } => {
                o.insert("unit", unit.as_str());
                ("unit", None)
            }
            Self::Entry { unit } => {
                o.insert("unit", unit.as_str());
                ("entry", None)
            }
            Self::Init(l) => ("init", Some(l)),
            Self::Ext(l) => ("ext", Some(l)),
            Self::Io(l) => ("io", Some(l)),
            Self::Access(l) => ("access", Some(l)),
            Self::Device => ("device", None),
        };
        o.insert("k", k);
        if let Some(l) = v {
            o.insert("at", l.to_value());
        }
        Value::Object(o)
    }
}

/// What a change is about, in one version.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ElementRef {
    /// The device (process image model, safety level ...).
    Device,
    /// A task.
    Task {
        /// Task SIK.
        sik: Sik,
    },
    /// An F-runtime group.
    RuntimeGroup {
        /// Group SIK.
        sik: Sik,
    },
    /// A global tag.
    Tag {
        /// Tag SIK.
        sik: Sik,
        /// Name.
        name: String,
    },
    /// A unit as a whole.
    Unit {
        /// Unit SIK.
        unit: Sik,
        /// Display name.
        name: String,
    },
    /// A member of a unit's interface (DB member, FB/FC parameter or variable).
    Member {
        /// Unit SIK.
        unit: Sik,
        /// Unit display name.
        name: String,
        /// Member name.
        member: String,
    },
    /// A network of a unit.
    Network {
        /// Unit SIK.
        unit: Sik,
        /// Unit display name.
        name: String,
        /// Network ordinal (1-based).
        net: u32,
    },
    /// One op.
    Op {
        /// Unit SIK.
        unit: Sik,
        /// Unit display name.
        name: String,
        /// Network ordinal (1-based).
        net: u32,
        /// Op index in the network.
        op: u32,
        /// Op kind.
        kind: &'static str,
    },
}

impl ElementRef {
    /// Canonical JSON form.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        let k = match self {
            Self::Device => "device",
            Self::Task { sik } => {
                o.insert("sik", sik.as_str());
                "task"
            }
            Self::RuntimeGroup { sik } => {
                o.insert("sik", sik.as_str());
                "runtime-group"
            }
            Self::Tag { sik, name } => {
                o.insert("sik", sik.as_str());
                o.insert("name", name.as_str());
                "tag"
            }
            Self::Unit { unit, name } => {
                o.insert("unit", unit.as_str());
                o.insert("name", name.as_str());
                "unit"
            }
            Self::Member { unit, name, member } => {
                o.insert("unit", unit.as_str());
                o.insert("name", name.as_str());
                o.insert("member", member.as_str());
                "member"
            }
            Self::Network { unit, name, net } => {
                o.insert("unit", unit.as_str());
                o.insert("name", name.as_str());
                o.insert("net", *net);
                "network"
            }
            Self::Op {
                unit,
                name,
                net,
                op,
                kind,
            } => {
                o.insert("unit", unit.as_str());
                o.insert("name", name.as_str());
                o.insert("net", *net);
                o.insert("op", *op);
                o.insert("op_kind", *kind);
                "op"
            }
        };
        o.insert("k", k);
        Value::Object(o)
    }

    /// A short human-readable label.
    pub fn label(&self) -> String {
        match self {
            Self::Device => "device".to_owned(),
            Self::Task { sik } => format!("task {sik}"),
            Self::RuntimeGroup { sik } => format!("F-runtime group {sik}"),
            Self::Tag { name, .. } => format!("tag \"{name}\""),
            Self::Unit { name, .. } => format!("unit \"{name}\""),
            Self::Member { name, member, .. } => format!("\"{name}\".{member}"),
            Self::Network { name, net, .. } => format!("\"{name}\" network {net}"),
            Self::Op {
                name,
                net,
                op,
                kind,
                ..
            } => format!("\"{name}\" network {net} op {op} ({kind})"),
        }
    }
}

/// One localised difference inside a changed element (FR-033): what changed, old and new.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Edit {
    /// Path inside the element (e.g. `value.args`, `in.PT`, `start`).
    pub at: String,
    /// Category of this edit.
    pub category: Category,
    /// Old value (rendered), if any.
    pub old: Option<String>,
    /// New value (rendered), if any.
    pub new: Option<String>,
}

impl Edit {
    fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("at", self.at.as_str());
        o.insert("category", self.category.as_str());
        if let Some(v) = &self.old {
            o.insert("old", v.as_str());
        }
        if let Some(v) = &self.new {
            o.insert("new", v.as_str());
        }
        Value::Object(o)
    }
}

/// A change record (`ANALYSIS_SPEC.md` §f.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeRecord {
    /// Hash (`analysis` kind, see `DESIGN_NOTES.md` DF-12) of the canonical record without id.
    pub id: String,
    /// Categories (§f.5).
    pub categories: BTreeSet<Category>,
    /// Tags (§f.6).
    pub tags: BTreeSet<Tag>,
    /// `false` for informational records (rename without content change, a move that does not
    /// change the order of overlapping accesses). Informational records have no seeds.
    pub semantic: bool,
    /// The element in the old version.
    pub element_old: Option<ElementRef>,
    /// The element in the new version.
    pub element_new: Option<ElementRef>,
    /// Old value (rendered element), if any.
    pub value_old: Option<String>,
    /// New value (rendered element), if any.
    pub value_new: Option<String>,
    /// Localised edits.
    pub edits: Vec<Edit>,
    /// Source references in the old version.
    pub source_old: Vec<String>,
    /// Source references in the new version.
    pub source_new: Vec<String>,
    /// Seeds in the old graph (§f.7).
    pub seeds_old: BTreeSet<SeedRef>,
    /// Seeds in the new graph (§f.7).
    pub seeds_new: BTreeSet<SeedRef>,
    /// Explanation.
    pub note: Option<String>,
}

impl ChangeRecord {
    /// An empty record for the given elements; fill the fields, then call
    /// [`ChangeRecord::seal`].
    pub fn new(element_old: Option<ElementRef>, element_new: Option<ElementRef>) -> Self {
        Self {
            id: String::new(),
            categories: BTreeSet::new(),
            tags: BTreeSet::new(),
            semantic: true,
            element_old,
            element_new,
            value_old: None,
            value_new: None,
            edits: Vec::new(),
            source_old: Vec::new(),
            source_new: Vec::new(),
            seeds_old: BTreeSet::new(),
            seeds_new: BTreeSet::new(),
            note: None,
        }
    }

    /// The canonical form without `id`.
    fn body_value(&self) -> Object {
        let strs = |v: &[String]| Value::Array(v.iter().map(|s| Value::from(s.as_str())).collect());
        let mut o = Object::new();
        o.insert(
            "categories",
            Value::Array(
                self.categories
                    .iter()
                    .map(|c| Value::from(c.as_str()))
                    .collect(),
            ),
        );
        o.insert(
            "tags",
            Value::Array(self.tags.iter().map(|t| Value::from(t.as_str())).collect()),
        );
        o.insert("semantic", self.semantic);
        if let Some(e) = &self.element_old {
            o.insert("element_old", e.to_value());
        }
        if let Some(e) = &self.element_new {
            o.insert("element_new", e.to_value());
        }
        if let Some(v) = &self.value_old {
            o.insert("value_old", v.as_str());
        }
        if let Some(v) = &self.value_new {
            o.insert("value_new", v.as_str());
        }
        o.insert(
            "edits",
            Value::Array(self.edits.iter().map(Edit::to_value).collect()),
        );
        o.insert("source_old", strs(&self.source_old));
        o.insert("source_new", strs(&self.source_new));
        o.insert(
            "seeds_old",
            Value::Array(self.seeds_old.iter().map(SeedRef::to_value).collect()),
        );
        o.insert(
            "seeds_new",
            Value::Array(self.seeds_new.iter().map(SeedRef::to_value).collect()),
        );
        if let Some(n) = &self.note {
            o.insert("note", n.as_str());
        }
        o
    }

    /// Normalises the record (sorted, unique edits and sources; tags from the categories;
    /// informational records lose their seeds) and computes its id (§f.4).
    #[must_use]
    pub fn seal(mut self) -> Self {
        self.edits.sort();
        self.edits.dedup();
        for v in [&mut self.source_old, &mut self.source_new] {
            v.sort();
            v.dedup();
        }
        if !self.semantic {
            self.seeds_old.clear();
            self.seeds_new.clear();
        }
        let mut wrapped = Object::new();
        wrapped.insert("schema", "logicproof.diff-change/1");
        wrapped.insert("change", self.body_value());
        self.id = hash_value(HashKind::Analysis, &Value::Object(wrapped)).to_hex();
        self
    }

    /// The canonical JSON form (with `id`).
    pub fn to_value(&self) -> Value {
        let mut o = self.body_value();
        o.insert("id", self.id.as_str());
        Value::Object(o)
    }

    /// Sort key: the element (old if present, else new), then the id.
    pub(crate) fn sort_key(&self) -> (Option<ElementRef>, Option<ElementRef>, String) {
        (
            self.element_old.clone(),
            self.element_new.clone(),
            self.id.clone(),
        )
    }
}
