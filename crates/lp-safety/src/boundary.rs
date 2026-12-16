//! The safety boundary of a linked project (`ANALYSIS_SPEC.md` §c.1, §c.3; PRD F-021/FR-021;
//! `DESIGN_NOTES.md` SB-01..SB-09).
//!
//! Computed deterministically from the [`ProjectModel`] and the hints file, with evidence
//! (which op reads or writes what):
//!
//! - **F-units**: code units whose safety class is `safety` (SimaticML `F_LAD`/`F_FBD`, SD
//!   `S7_Safety`), plus members of an F-runtime group that does not call unknown code;
//! - **F-DBs**: data blocks whose class is `safety` (`F_DB`, SD `S7_Safety`), plus instance DBs
//!   of F-blocks (inferred);
//! - **F-I/O**: tags marked as F-I/O in the export, or named in the hints file; tags with an
//!   `I`/`Q` address that safety code accesses are *candidates* until a person confirms them
//!   (F-I/O identification in Siemens exports is UNVERIFIED);
//! - **F-runtime groups** from `lp-model`, with their confirmation state;
//! - **`B`**: standard data read by the safety program (§c.3): every location outside the
//!   safety domain that an op of an F-unit reads, plus actuals that standard code passes to
//!   F-block parameters. `B` is marked incomplete when safety code reads `Top` (AN-02).
//!
//! The boundary flags and lists; it never decides that something is safe.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use lp_canon::{Object, Value};
use lp_ir::{
    Body, Callee, ContentStatus, Declaration, Device, Diagnostic, Fact, FactSource, Form,
    IoDirection, LocalKey, Location, Nid, OpKind, PinIn, PinOut, PseudoKind, Root, SafetyClass,
    Severity, Sik, ToCanonical, Unit, UnitKind, VendorKey,
};
use lp_model::ProjectModel;
use lp_model::access::{expr_reads, op_access};
use lp_model::calls::{CallVia, Target, is_code};

use crate::class::{AliasBase, AliasInfo, AliasTable, ClassRule, alias_uses, is_module_tag};
use crate::hints::Hints;
use crate::refs::Resolver;

/// The `schema` value of the boundary JSON (`/2`: adds `class_isolation`, SB-13).
pub const BOUNDARY_SCHEMA: &str = "logicproof.safety-boundary/2";

/// How an access was found.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Via {
    /// An L3 op of the given kind.
    Op(&'static str),
    /// The operand set of an opaque unit body.
    OpaqueBody,
    /// A code unit without a body.
    MissingBody,
    /// An actual passed by standard code to this formal of an F-block.
    Parameter(String),
    /// A call found in an L2 graph (parameters not modelled).
    GraphCall,
}

impl Via {
    /// The display form.
    pub fn as_string(&self) -> String {
        match self {
            Self::Op(k) => (*k).to_owned(),
            Self::OpaqueBody => "opaque-body".to_owned(),
            Self::MissingBody => "no-body".to_owned(),
            Self::Parameter(f) => format!("parameter {f}"),
            Self::GraphCall => "graph-call".to_owned(),
        }
    }
}

/// Where an access happens: an op (unit, network ordinal, op index) or a whole body.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Access {
    /// The unit.
    pub unit: Sik,
    /// 1-based network ordinal; 0 for a whole body.
    pub network: u32,
    /// Op index in the network.
    pub index: u32,
    /// How it was found.
    pub via: Via,
}

impl Access {
    /// The node id (`IR_SPEC.md` §9.2) of the op, or the unit SIK for a whole body.
    pub fn at(&self) -> String {
        if self.network == 0 {
            self.unit.as_str().to_owned()
        } else {
            Nid {
                unit: self.unit.clone(),
                network: self.network,
                local: LocalKey::Op(self.index),
            }
            .to_string()
        }
    }

    fn value(&self) -> Value {
        let mut o = Object::new();
        o.insert("at", self.at());
        o.insert("via", self.via.as_string());
        Value::Object(o)
    }

    fn text(&self) -> String {
        format!("{} ({})", self.at(), self.via.as_string())
    }
}

/// An F-unit (safety code unit).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FUnit {
    /// Name as written.
    pub name: String,
    /// Kind.
    pub kind: UnitKind,
    /// Why it is an F-unit (the unit's safety reason, or `rtg-member:<id>`).
    pub reason: String,
    /// F-runtime groups it belongs to.
    pub groups: BTreeSet<Sik>,
}

/// An F-DB (safety data block).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FDb {
    /// Name as written (namespace-qualified).
    pub name: String,
    /// Why it is an F-DB.
    pub reason: String,
    /// `true` if inferred (instance DB of an F-block), not marked in the export.
    pub inferred: bool,
    /// Writes by code that is not F-code (RC-03 evidence): op and written location.
    pub standard_writes: BTreeSet<(Access, Location)>,
    /// Reads by code that is not F-code.
    pub standard_reads: BTreeSet<Access>,
}

/// How an F-I/O channel is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FIoStatus {
    /// Marked as F-I/O in the export (`IoBinding::is_f_io`).
    Export,
    /// Named in the hints file by a person.
    User,
    /// Named in the hints file by the export agent.
    Agent,
    /// An `I`/`Q` tag that safety code accesses; not confirmed (UNVERIFIED).
    Candidate,
}

impl FIoStatus {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Export => "export",
            Self::User => "user",
            Self::Agent => "agent",
            Self::Candidate => "candidate",
        }
    }

    /// `true` unless a candidate.
    pub const fn confirmed(self) -> bool {
        !matches!(self, Self::Candidate)
    }
}

/// An F-I/O channel (a PLC tag).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FIo {
    /// Tag name.
    pub name: String,
    /// Address as exported (`%I0.0`-like display), if known.
    pub address: Option<String>,
    /// Direction, if known.
    pub direction: Option<IoDirection>,
    /// How it is known.
    pub status: FIoStatus,
    /// F-I/O module (hints).
    pub module: Option<String>,
    /// Channel (hints).
    pub channel: Option<String>,
    /// Reads by safety code.
    pub read_by: BTreeSet<Access>,
    /// Writes by safety code.
    pub written_by: BTreeSet<Access>,
    /// Writes by code that is not F-code.
    pub standard_writes: BTreeSet<Access>,
}

/// An F-runtime group and its confirmation state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// Group id.
    pub id: String,
    /// Main safety block.
    pub main_block: Option<Sik>,
    /// Source of the main-block fact (`user`/`agent` = confirmed, `inferred` = not).
    pub source: Option<FactSource>,
    /// Calling task.
    pub calling_task: Option<Sik>,
    /// Confirmed by the hints file.
    pub confirmed: bool,
    /// Members (units reachable from the main block).
    pub members: BTreeSet<Sik>,
    /// The group may call unknown code.
    pub may_call_unknown: bool,
}

/// What kind of standard data a safety read touches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StdClass {
    /// A PLC tag (`B_tags`).
    Tag,
    /// A member of a standard data block (`B_db`).
    DbMember,
    /// An absolute address.
    Absolute,
    /// A local of the standard unit that passes it to an F-block parameter.
    CallerLocal,
}

impl StdClass {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Tag => "tag",
            Self::DbMember => "db-member",
            Self::Absolute => "absolute",
            Self::CallerLocal => "caller-local",
        }
    }
}

/// Key of an element of `B`: the location, and the frame for caller locals.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BKey {
    /// The location.
    pub location: Location,
    /// The unit whose local it is (`CallerLocal` only).
    pub frame: Option<Sik>,
}

/// One element of `B` with its evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StdRead {
    /// Class.
    pub class: StdClass,
    /// Safety class of the declaration or data block (`unknown` is treated as standard and
    /// flagged, IR §4.7).
    pub safety_class: SafetyClass,
    /// The tag has an `I`/`Q` address and is not confirmed as F-I/O or standard I/O: it may be
    /// an F-I/O channel rather than standard data.
    pub maybe_f_io: bool,
    /// The reading ops.
    pub read_by: BTreeSet<Access>,
}

/// Maximum number of units named in the text of the `CL-03` summary finding (the JSON lists
/// every unit).
pub const CL03_TEXT_UNITS: usize = 10;

/// A unit listed by the `CL-03` summary finding (SB-13): code not flagged as safety code that
/// may write any location.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MayWriteUnit {
    /// Display name (`Program/Routine` for L5X routines, else the unit name).
    pub name: String,
    /// The unit.
    pub unit: Sik,
    /// Its safety class.
    pub class: SafetyClass,
    /// Why it may write any location (`content-not-visible`, `opaque:<reason>`, `no-body`,
    /// `unresolved-or-opaque-write`).
    pub reason: String,
}

/// One class-isolation finding (`class` rules `CL-01`..`CL-09`, SB-13) with its evidence.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClassFinding {
    /// The rule.
    pub rule: ClassRule,
    /// The tag concerned (the base for aliases resolved by the reader; the alias declaration
    /// for alias rules), if any.
    pub tag: Option<Location>,
    /// A name for findings without a tag location (alias, Add-On Instruction).
    pub name: Option<String>,
    /// The op that gives the evidence, if any.
    pub at: Option<Access>,
    /// The unit, for findings at network or unit level.
    pub unit: Option<Sik>,
    /// 1-based network ordinal, for findings at network level.
    pub network: Option<u32>,
    /// The rung (`rung <Number>`) or ST line (`line <Number>`) when known.
    pub statement: Option<String>,
    /// Safety class of the unit whose code accesses the tag.
    pub unit_class: Option<SafetyClass>,
    /// Safety class of the tag (by its base, for aliases).
    pub tag_class: Option<SafetyClass>,
    /// The alias chain as written, when an alias names the tag.
    pub alias_chain: Vec<String>,
    /// Further detail (classes of an alias and its base, why a base is unresolved).
    pub detail: Option<String>,
    /// `CL-03` only: every unit concerned, sorted by name (the text names at most
    /// [`CL03_TEXT_UNITS`]; the JSON lists all).
    pub units: Vec<MayWriteUnit>,
}

impl ClassFinding {
    fn new(rule: ClassRule) -> Self {
        Self {
            rule,
            tag: None,
            name: None,
            at: None,
            unit: None,
            network: None,
            statement: None,
            unit_class: None,
            tag_class: None,
            alias_chain: Vec::new(),
            detail: None,
            units: Vec::new(),
        }
    }

    /// The tag, alias, Add-On Instruction or unit the finding is about.
    pub fn subject(&self, resolver: &Resolver<'_>) -> String {
        if let Some(t) = &self.tag {
            return resolver.display_or_fmt(t);
        }
        if let Some(n) = &self.name {
            return n.clone();
        }
        self.unit
            .as_ref()
            .map_or_else(String::new, |u| u.as_str().to_owned())
    }

    /// Where: the op (with how it was found), the network, or the unit.
    pub fn position(&self) -> Option<String> {
        if let Some(a) = &self.at {
            return Some(a.text());
        }
        let u = self.unit.as_ref()?;
        Some(match self.network {
            Some(n) => format!("{}/n{n}", u.as_str()),
            None => u.as_str().to_owned(),
        })
    }

    /// The evidence as one line: position, statement, classes, alias chain, detail.
    pub fn evidence(&self) -> String {
        let mut parts = Vec::new();
        if let Some(p) = self.position() {
            parts.push(format!("at {p}"));
        }
        if let Some(s) = &self.statement {
            parts.push(s.clone());
        }
        if let Some(c) = self.unit_class {
            parts.push(format!("unit class {}", c.as_str()));
        }
        if let Some(c) = self.tag_class {
            parts.push(format!("tag class {}", c.as_str()));
        }
        if !self.alias_chain.is_empty() {
            parts.push(format!("alias chain {}", self.alias_chain.join(" -> ")));
        }
        if let Some(d) = &self.detail {
            parts.push(d.clone());
        }
        parts.join("; ")
    }

    fn value(&self, resolver: &Resolver<'_>) -> Value {
        let mut o = Object::new();
        o.insert("rule", self.rule.id());
        o.insert("code", self.rule.code());
        o.insert("severity", self.rule.severity().as_str());
        o.insert("subject", self.subject(resolver));
        if let Some(t) = &self.tag {
            o.insert("location", t.to_canonical(Form::Semantic));
        }
        if let Some(n) = &self.name {
            o.insert("name", n.as_str());
        }
        if let Some(a) = &self.at {
            o.insert("at", a.value());
        }
        if let Some(u) = &self.unit {
            o.insert("unit", u.as_str());
        }
        if let Some(n) = self.network {
            o.insert("network", n);
        }
        if let Some(s) = &self.statement {
            o.insert("statement", s.as_str());
        }
        if let Some(c) = self.unit_class {
            o.insert("unit_class", c.as_str());
        }
        if let Some(c) = self.tag_class {
            o.insert("tag_class", c.as_str());
        }
        o.insert(
            "alias_chain",
            Value::Array(
                self.alias_chain
                    .iter()
                    .map(|c| Value::from(c.as_str()))
                    .collect(),
            ),
        );
        if let Some(d) = &self.detail {
            o.insert("detail", d.as_str());
        }
        if !self.units.is_empty() {
            o.insert(
                "units",
                Value::Array(
                    self.units
                        .iter()
                        .map(|u| {
                            let mut o = Object::new();
                            o.insert("name", u.name.as_str());
                            o.insert("unit", u.unit.as_str());
                            o.insert("class", u.class.as_str());
                            o.insert("reason", u.reason.as_str());
                            Value::Object(o)
                        })
                        .collect(),
                ),
            );
        }
        Value::Object(o)
    }
}

/// The safety boundary.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Boundary {
    /// F-units by SIK.
    pub f_units: BTreeMap<Sik, FUnit>,
    /// F-DBs by SIK.
    pub f_dbs: BTreeMap<Sik, FDb>,
    /// F-I/O channels by tag SIK.
    pub f_io: BTreeMap<Sik, FIo>,
    /// F-runtime groups by SIK.
    pub runtime_groups: BTreeMap<Sik, Group>,
    /// `B`: standard data read by the safety program (§c.3).
    pub standard_reads: BTreeMap<BKey, StdRead>,
    /// Why `B` (or the safety domain) is incomplete, with the op (AN-02).
    pub incomplete: BTreeSet<(String, Option<Access>)>,
    /// Standard data written by safety code (K2 input).
    pub safety_writes_to_standard: BTreeMap<Location, BTreeSet<Access>>,
    /// Non-F units that may write anything (`Top`), so possibly safety data.
    pub standard_top_writers: BTreeSet<Sik>,
    /// Safety-class tags (L5X `Class="Safety"`, safety module connection tags) read by the
    /// safety program, directly or as an actual of an F-block or safety AOI call (SB-16). Not
    /// part of `B` (they are not standard data); used by `check` (`register.input-not-read-
    /// by-safety`). Empty for projects without safety-class tags (Siemens).
    pub safety_class_reads: BTreeMap<Location, BTreeSet<Access>>,
    /// Safety-class tags written by the safety program (SB-16); used by `check`
    /// (`register.output-outside-safety-domain`). Empty without safety-class tags.
    pub safety_class_writes: BTreeMap<Location, BTreeSet<Access>>,
    /// Alias tags with their ultimate base (L5X `AliasFor`, SB-14).
    pub aliases: BTreeMap<Sik, AliasInfo>,
    /// Class-isolation findings (`CL-01`..`CL-09`, SB-13). Flags only: never an input to
    /// slicing or verdicts (AL-11).
    pub class_findings: BTreeSet<ClassFinding>,
    /// Diagnostics (flags for review).
    pub diagnostics: Vec<Diagnostic>,
}

fn diag(code: &str, severity: Severity, message: String) -> Diagnostic {
    Diagnostic {
        code: code.to_owned(),
        severity,
        message,
        source: None,
    }
}

fn address_text(d: &Declaration) -> Option<String> {
    let a = d.address.as_ref()?.value()?;
    if a.bit_width == 1 {
        Some(format!(
            "%{}{}.{}",
            a.area,
            a.bit_offset / 8,
            a.bit_offset % 8
        ))
    } else {
        Some(format!("%{}@{}:{}", a.area, a.bit_offset, a.bit_width))
    }
}

fn area_direction(area: &str) -> Option<IoDirection> {
    if area.starts_with('I') {
        Some(IoDirection::In)
    } else if area.starts_with('Q') {
        Some(IoDirection::Out)
    } else {
        None
    }
}

/// The I/O direction of a tag from its address area (`I`/`Q`) or I/O binding.
pub fn tag_direction(d: &Declaration) -> Option<IoDirection> {
    if let Some(dir) = d
        .address
        .as_ref()
        .and_then(Fact::value)
        .and_then(|a| area_direction(&a.area))
    {
        return Some(dir);
    }
    d.io_binding
        .as_ref()
        .and_then(Fact::value)
        .map(|b| b.direction)
}

fn dir_str(d: Option<IoDirection>) -> &'static str {
    match d {
        Some(IoDirection::In) => "in",
        Some(IoDirection::Out) => "out",
        None => "unknown",
    }
}

struct Builder<'a> {
    model: &'a ProjectModel,
    dev: &'a Device,
    standard_io: BTreeSet<Sik>,
    aliases: AliasTable,
    b: Boundary,
}

impl Boundary {
    /// Computes the boundary of the model's device. `hints` supplies F-I/O and standard-I/O
    /// statements; OB and group hints must already be in the model (`Hints::model_hints`).
    pub fn compute(model: &ProjectModel, hints: &Hints) -> Self {
        let Some(dev) = model.project.devices.get(&model.device) else {
            let mut b = Self::default();
            b.diagnostics.push(diag(
                "boundary.no-device",
                Severity::Blocking,
                "the project has no device".to_owned(),
            ));
            return b;
        };
        let mut x = Builder {
            model,
            dev,
            standard_io: BTreeSet::new(),
            aliases: AliasTable::new(dev),
            b: Self::default(),
        };
        x.groups();
        x.f_units();
        x.f_dbs();
        x.f_io(hints);
        x.scan_f_units();
        x.standard_call_sites();
        x.scan_standard_units();
        x.class_rules();
        x.finish();
        let class = x.class_diagnostics();
        x.b.diagnostics.extend(class);
        x.b.aliases = std::mem::take(&mut x.aliases.aliases);
        x.b
    }

    /// Safety outputs: F-I/O channels whose direction is `out` (confirmed and candidates).
    pub fn outputs(&self) -> impl Iterator<Item = (&Sik, &FIo)> {
        self.f_io
            .iter()
            .filter(|(_, f)| f.direction == Some(IoDirection::Out))
    }

    /// Safety inputs: F-I/O channels whose direction is `in` (confirmed and candidates).
    pub fn inputs(&self) -> impl Iterator<Item = (&Sik, &FIo)> {
        self.f_io
            .iter()
            .filter(|(_, f)| f.direction == Some(IoDirection::In))
    }

    /// `true` if `B` is complete (no `Top` read in safety code, every group modelled).
    pub fn complete(&self) -> bool {
        self.incomplete.is_empty()
    }

    /// `true` if every F-runtime group is confirmed (lead decision: verdicts are final only
    /// then).
    pub fn groups_confirmed(&self) -> bool {
        self.runtime_groups.values().all(|g| g.confirmed)
    }

    /// `B_tags` (§c.3): elements of `B` that are PLC tags.
    pub fn b_tags(&self) -> impl Iterator<Item = (&BKey, &StdRead)> {
        self.standard_reads
            .iter()
            .filter(|(_, r)| r.class == StdClass::Tag)
    }

    /// `B_db` (§c.3): elements of `B` that are standard DB members.
    pub fn b_db(&self) -> impl Iterator<Item = (&BKey, &StdRead)> {
        self.standard_reads
            .iter()
            .filter(|(_, r)| r.class == StdClass::DbMember)
    }

    /// The canonical JSON form (deterministic).
    pub fn to_value(&self, resolver: &Resolver<'_>) -> Value {
        let mut o = Object::new();
        o.insert("schema", BOUNDARY_SCHEMA);
        o.insert("f_units", self.f_units_value());
        o.insert("f_dbs", self.f_dbs_value(resolver));
        o.insert("f_io", self.f_io_value());
        o.insert("runtime_groups", self.groups_value());
        let mut std = Object::new();
        std.insert("complete", self.complete());
        std.insert(
            "incomplete",
            Value::Array(
                self.incomplete
                    .iter()
                    .map(|(r, a)| {
                        let mut o = Object::new();
                        o.insert("reason", r.as_str());
                        if let Some(a) = a {
                            o.insert("at", a.value());
                        }
                        Value::Object(o)
                    })
                    .collect(),
            ),
        );
        std.insert(
            "reads",
            Value::Array(
                self.standard_reads
                    .iter()
                    .map(|(k, r)| {
                        let mut o = Object::new();
                        o.insert("location", k.location.to_canonical(Form::Semantic));
                        if let Some(f) = &k.frame {
                            o.insert("frame", f.as_str());
                        }
                        if let Some(text) = resolver.display(&k.location) {
                            o.insert("ref", text);
                        }
                        o.insert("class", r.class.as_str());
                        o.insert("safety_class", r.safety_class.as_str());
                        o.insert("maybe_f_io", r.maybe_f_io);
                        o.insert("read_by", accesses(&r.read_by));
                        Value::Object(o)
                    })
                    .collect(),
            ),
        );
        o.insert("standard_read_by_safety", Value::Object(std));
        o.insert(
            "safety_writes_to_standard",
            Value::Array(
                self.safety_writes_to_standard
                    .iter()
                    .map(|(l, a)| {
                        let mut o = Object::new();
                        o.insert("location", l.to_canonical(Form::Semantic));
                        if let Some(text) = resolver.display(l) {
                            o.insert("ref", text);
                        }
                        o.insert("written_by", accesses(a));
                        Value::Object(o)
                    })
                    .collect(),
            ),
        );
        // Only present when safety code reads or writes safety-class tags (SB-16), so the
        // output of projects without them (Siemens) is unchanged.
        for (name, map, by) in [
            ("safety_class_reads", &self.safety_class_reads, "read_by"),
            (
                "safety_class_writes",
                &self.safety_class_writes,
                "written_by",
            ),
        ] {
            if map.is_empty() {
                continue;
            }
            o.insert(
                name,
                Value::Array(
                    map.iter()
                        .map(|(l, a)| {
                            let mut o = Object::new();
                            o.insert("location", l.to_canonical(Form::Semantic));
                            if let Some(text) = resolver.display(l) {
                                o.insert("ref", text);
                            }
                            o.insert(by, accesses(a));
                            Value::Object(o)
                        })
                        .collect(),
                ),
            );
        }
        o.insert(
            "standard_top_writers",
            Value::Array(
                self.standard_top_writers
                    .iter()
                    .map(|s| Value::from(s.as_str()))
                    .collect(),
            ),
        );
        o.insert("class_isolation", self.class_value(resolver));
        o.insert(
            "diagnostics",
            Value::Array(
                self.diagnostics
                    .iter()
                    .map(|d| d.to_canonical(Form::Semantic))
                    .collect(),
            ),
        );
        Value::Object(o)
    }

    fn class_value(&self, resolver: &Resolver<'_>) -> Value {
        let mut o = Object::new();
        o.insert(
            "aliases",
            Value::Array(
                self.aliases
                    .iter()
                    .map(|(s, a)| {
                        let mut o = Object::new();
                        o.insert("tag", s.as_str());
                        o.insert("name", a.name.as_str());
                        o.insert(
                            "chain",
                            Value::Array(a.chain.iter().map(|c| Value::from(c.as_str())).collect()),
                        );
                        o.insert("status", a.base.status());
                        if let AliasBase::Resolved { sik, .. } = &a.base {
                            o.insert("base", sik.as_str());
                        }
                        o.insert("declared_class", a.declared_class.as_str());
                        o.insert("class", a.class().as_str());
                        Value::Object(o)
                    })
                    .collect(),
            ),
        );
        o.insert(
            "findings",
            Value::Array(
                self.class_findings
                    .iter()
                    .map(|f| f.value(resolver))
                    .collect(),
            ),
        );
        Value::Object(o)
    }

    fn f_units_value(&self) -> Value {
        Value::Array(
            self.f_units
                .iter()
                .map(|(s, u)| {
                    let mut o = Object::new();
                    o.insert("unit", s.as_str());
                    o.insert("name", u.name.as_str());
                    o.insert("kind", u.kind.as_str());
                    o.insert("reason", u.reason.as_str());
                    o.insert("groups", siks(&u.groups));
                    Value::Object(o)
                })
                .collect(),
        )
    }

    fn f_dbs_value(&self, resolver: &Resolver<'_>) -> Value {
        Value::Array(
            self.f_dbs
                .iter()
                .map(|(s, d)| {
                    let mut o = Object::new();
                    o.insert("unit", s.as_str());
                    o.insert("name", d.name.as_str());
                    o.insert("reason", d.reason.as_str());
                    o.insert("inferred", d.inferred);
                    o.insert(
                        "standard_writes",
                        Value::Array(
                            d.standard_writes
                                .iter()
                                .map(|(a, l)| {
                                    let mut o = Object::new();
                                    o.insert("at", a.value());
                                    o.insert("location", l.to_canonical(Form::Semantic));
                                    o.insert("ref", resolver.display_or_fmt(l));
                                    Value::Object(o)
                                })
                                .collect(),
                        ),
                    );
                    o.insert("standard_reads", accesses(&d.standard_reads));
                    Value::Object(o)
                })
                .collect(),
        )
    }

    fn f_io_value(&self) -> Value {
        Value::Array(
            self.f_io
                .iter()
                .map(|(s, f)| {
                    let mut o = Object::new();
                    o.insert("tag", s.as_str());
                    o.insert("name", f.name.as_str());
                    if let Some(a) = &f.address {
                        o.insert("address", a.as_str());
                    }
                    o.insert("direction", dir_str(f.direction));
                    o.insert("status", f.status.as_str());
                    if let Some(m) = &f.module {
                        o.insert("module", m.as_str());
                    }
                    if let Some(c) = &f.channel {
                        o.insert("channel", c.as_str());
                    }
                    o.insert("read_by", accesses(&f.read_by));
                    o.insert("written_by", accesses(&f.written_by));
                    o.insert("standard_writes", accesses(&f.standard_writes));
                    Value::Object(o)
                })
                .collect(),
        )
    }

    fn groups_value(&self) -> Value {
        Value::Array(
            self.runtime_groups
                .iter()
                .map(|(s, g)| {
                    let mut o = Object::new();
                    o.insert("group", s.as_str());
                    o.insert("id", g.id.as_str());
                    if let Some(m) = &g.main_block {
                        o.insert("main_block", m.as_str());
                    }
                    o.insert("source", g.source.map_or("unknown", FactSource::as_str));
                    if let Some(t) = &g.calling_task {
                        o.insert("calling_task", t.as_str());
                    }
                    o.insert("confirmed", g.confirmed);
                    o.insert("may_call_unknown", g.may_call_unknown);
                    o.insert("members", siks(&g.members));
                    Value::Object(o)
                })
                .collect(),
        )
    }

    /// A human-readable listing (deterministic).
    #[allow(clippy::too_many_lines, reason = "one listing, section by section")]
    pub fn text(&self, resolver: &Resolver<'_>) -> String {
        let mut s = String::new();
        s.push_str("# F-runtime groups\n");
        for (k, g) in &self.runtime_groups {
            let _ = writeln!(
                s,
                "group {} id={} main={} source={} calling_task={} {}{}",
                k.as_str(),
                g.id,
                g.main_block.as_ref().map_or("unknown", Sik::as_str),
                g.source.map_or("unknown", FactSource::as_str),
                g.calling_task.as_ref().map_or("unknown", Sik::as_str),
                if g.confirmed {
                    "confirmed"
                } else {
                    "NOT CONFIRMED"
                },
                if g.may_call_unknown {
                    " may-call-unknown"
                } else {
                    ""
                }
            );
        }
        s.push_str("# F-units\n");
        for (k, u) in &self.f_units {
            let _ = writeln!(
                s,
                "f-unit {} {} reason={} groups={}",
                u.kind.as_str(),
                k.as_str(),
                u.reason,
                join(&u.groups)
            );
        }
        s.push_str("# F-DBs\n");
        for (k, d) in &self.f_dbs {
            let _ = writeln!(
                s,
                "f-db {} reason={}{}",
                k.as_str(),
                d.reason,
                if d.inferred { " (inferred)" } else { "" }
            );
            for (a, l) in &d.standard_writes {
                let _ = writeln!(
                    s,
                    "  written by standard code: {} at {}",
                    resolver.display_or_fmt(l),
                    a.text()
                );
            }
            for a in &d.standard_reads {
                let _ = writeln!(s, "  read by standard code at {}", a.text());
            }
        }
        s.push_str("# F-I/O\n");
        for f in self.f_io.values() {
            let _ = writeln!(
                s,
                "f-io \"{}\" {} dir={} status={}{}{}",
                f.name,
                f.address.as_deref().unwrap_or("-"),
                dir_str(f.direction),
                f.status.as_str(),
                f.module
                    .as_ref()
                    .map_or(String::new(), |m| format!(" module={m}")),
                f.channel
                    .as_ref()
                    .map_or(String::new(), |c| format!(" channel={c}")),
            );
            for a in &f.read_by {
                let _ = writeln!(s, "  read at {}", a.text());
            }
            for a in &f.written_by {
                let _ = writeln!(s, "  written at {}", a.text());
            }
            for a in &f.standard_writes {
                let _ = writeln!(s, "  written by standard code at {}", a.text());
            }
        }
        let _ = writeln!(
            s,
            "# standard data read by the safety program (B, ANALYSIS_SPEC c.3): {}",
            if self.complete() {
                "complete"
            } else {
                "INCOMPLETE"
            }
        );
        for (k, r) in &self.standard_reads {
            let _ = writeln!(
                s,
                "read {} {}{} class={}{}",
                r.class.as_str(),
                resolver.display_or_fmt(&k.location),
                k.frame
                    .as_ref()
                    .map_or(String::new(), |f| format!(" in {}", f.as_str())),
                r.safety_class.as_str(),
                if r.maybe_f_io { " maybe-f-io" } else { "" }
            );
            for a in &r.read_by {
                let _ = writeln!(s, "  at {}", a.text());
            }
        }
        for (reason, a) in &self.incomplete {
            let _ = writeln!(
                s,
                "incomplete {reason}{}",
                a.as_ref()
                    .map_or(String::new(), |a| format!(" at {}", a.text()))
            );
        }
        s.push_str("# standard data written by safety code\n");
        for (l, a) in &self.safety_writes_to_standard {
            let _ = writeln!(s, "write {}", resolver.display_or_fmt(l));
            for a in a {
                let _ = writeln!(s, "  at {}", a.text());
            }
        }
        for u in &self.standard_top_writers {
            let _ = writeln!(s, "standard-top-writer {}", u.as_str());
        }
        for (title, verb, map) in [
            ("read by", "read", &self.safety_class_reads),
            ("written by", "write", &self.safety_class_writes),
        ] {
            if map.is_empty() {
                continue;
            }
            let _ = writeln!(s, "# safety-class tags {title} the safety program");
            for (l, a) in map {
                let _ = writeln!(s, "{verb} {}", resolver.display_or_fmt(l));
                for a in a {
                    let _ = writeln!(s, "  at {}", a.text());
                }
            }
        }
        s.push_str(
            "# class isolation (safety/standard tag classes; flags only, vendor behaviour \
             UNVERIFIED)\n",
        );
        for a in self.aliases.values() {
            let _ = writeln!(
                s,
                "alias {} {} class={} declared={}",
                a.chain_text(),
                a.base.status(),
                a.class().as_str(),
                a.declared_class.as_str()
            );
        }
        for f in &self.class_findings {
            let _ = writeln!(
                s,
                "{} {} {} {}",
                f.rule.id(),
                f.rule.severity().as_str(),
                f.subject(resolver),
                f.evidence()
            );
        }
        s.push_str("# diagnostics\n");
        for d in &self.diagnostics {
            let _ = writeln!(s, "{} {} {}", d.severity.as_str(), d.code, d.message);
        }
        s
    }
}

fn join(set: &BTreeSet<Sik>) -> String {
    if set.is_empty() {
        "-".to_owned()
    } else {
        set.iter().map(Sik::as_str).collect::<Vec<_>>().join(",")
    }
}

fn siks(set: &BTreeSet<Sik>) -> Value {
    Value::Array(set.iter().map(|s| Value::from(s.as_str())).collect())
}

fn accesses(set: &BTreeSet<Access>) -> Value {
    Value::Array(set.iter().map(Access::value).collect())
}

fn idx(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

impl Builder<'_> {
    fn groups(&mut self) {
        for (gsik, g) in &self.dev.runtime_groups {
            let (main_block, source) = match &g.main_block {
                Fact::Known { value, source, .. } => (Some(value.clone()), Some(*source)),
                Fact::Unknown { .. } => (None, None),
            };
            let confirmed = matches!(source, Some(FactSource::User | FactSource::Agent));
            let may_call_unknown = self
                .model
                .tasks
                .contexts
                .get(gsik)
                .is_some_and(|c| c.may_call_unknown);
            self.b.runtime_groups.insert(
                gsik.clone(),
                Group {
                    id: g.id.clone(),
                    main_block,
                    source,
                    calling_task: g.calling_task.value().cloned(),
                    confirmed,
                    members: g.members.clone(),
                    may_call_unknown,
                },
            );
        }
    }

    fn f_units(&mut self) {
        for (sik, u) in &self.dev.units {
            if is_code(u.kind) && u.safety.class == SafetyClass::Safety {
                self.b.f_units.insert(
                    sik.clone(),
                    FUnit {
                        name: u.name.clone(),
                        kind: u.kind,
                        reason: u.safety.reason.clone(),
                        groups: BTreeSet::new(),
                    },
                );
            }
        }
        for (gsik, g) in &self.b.runtime_groups {
            if g.may_call_unknown {
                self.b
                    .incomplete
                    .insert((format!("rtg-calls-unknown:{}", g.id), None));
            }
            for m in &g.members {
                if let Some(f) = self.b.f_units.get_mut(m) {
                    f.groups.insert(gsik.clone());
                } else if !g.may_call_unknown
                    && let Some(u) = self.dev.units.get(m)
                {
                    self.b.f_units.insert(
                        m.clone(),
                        FUnit {
                            name: u.name.clone(),
                            kind: u.kind,
                            reason: format!("rtg-member:{}", g.id),
                            groups: [gsik.clone()].into(),
                        },
                    );
                }
            }
        }
    }

    fn f_dbs(&mut self) {
        for (sik, u) in &self.dev.units {
            if !matches!(u.kind, UnitKind::GlobalDb | UnitKind::InstanceDb) {
                continue;
            }
            let name = crate::refs::qualified_name(u);
            if u.safety.class == SafetyClass::Safety {
                self.b.f_dbs.insert(
                    sik.clone(),
                    FDb {
                        name,
                        reason: u.safety.reason.clone(),
                        inferred: false,
                        standard_writes: BTreeSet::new(),
                        standard_reads: BTreeSet::new(),
                    },
                );
            } else if u.kind == UnitKind::InstanceDb
                && let Some(fb) = self.model.aliases.instance_dbs.get(sik)
                && let Some(f) = self.b.f_units.get(fb)
            {
                self.b.f_dbs.insert(
                    sik.clone(),
                    FDb {
                        name,
                        reason: format!("instance-of-f-block:{}", f.name),
                        inferred: true,
                        standard_writes: BTreeSet::new(),
                        standard_reads: BTreeSet::new(),
                    },
                );
            }
        }
    }

    fn f_io(&mut self, hints: &Hints) {
        for (sik, d) in &self.dev.tags {
            if let Some(Fact::Known { value: b, .. }) = &d.io_binding
                && b.is_f_io.value() == Some(&true)
            {
                let mut f = Self::new_f_io(d, FIoStatus::Export);
                f.direction = Some(b.direction);
                f.channel = b.f_channel.value().cloned();
                self.b.f_io.insert(sik.clone(), f);
            }
        }
        let status = match hints.source {
            crate::hints::HintSource::User => FIoStatus::User,
            crate::hints::HintSource::Agent => FIoStatus::Agent,
        };
        for h in &hints.f_io {
            let sik = Sik::tag(&self.model.device, &h.tag);
            let Some(d) = self.dev.tags.get(&sik) else {
                self.b.diagnostics.push(diag(
                    "boundary.hint-unknown-tag",
                    Severity::Warning,
                    format!("hints f_io: no PLC tag named \"{}\" in the project", h.tag),
                ));
                continue;
            };
            let mut f = Self::new_f_io(d, status);
            if let Some(dir) = h.direction {
                f.direction = Some(dir.io());
            }
            f.module.clone_from(&h.module);
            f.channel.clone_from(&h.channel);
            if let Some(prev) = self.b.f_io.get(&sik) {
                // The export already marks it; keep the export fact, add the hint's details.
                f.status = prev.status;
                if f.channel.is_none() {
                    f.channel.clone_from(&prev.channel);
                }
            }
            self.b.f_io.insert(sik, f);
        }
        for name in &hints.standard_io {
            let sik = Sik::tag(&self.model.device, name);
            if self.dev.tags.contains_key(&sik) {
                if self
                    .b
                    .f_io
                    .get(&sik)
                    .is_some_and(|f| f.status == FIoStatus::Export)
                {
                    self.b.diagnostics.push(diag(
                        "boundary.hint-contradicts-export",
                        Severity::Warning,
                        format!(
                            "hints standard_io: \"{name}\" is marked as F-I/O in the export; the \
                             export is kept"
                        ),
                    ));
                } else {
                    self.standard_io.insert(sik);
                }
            } else {
                self.b.diagnostics.push(diag(
                    "boundary.hint-unknown-tag",
                    Severity::Warning,
                    format!("hints standard_io: no PLC tag named \"{name}\" in the project"),
                ));
            }
        }
    }

    fn new_f_io(d: &Declaration, status: FIoStatus) -> FIo {
        FIo {
            name: d.name.clone(),
            address: address_text(d),
            direction: tag_direction(d),
            status,
            module: None,
            channel: None,
            read_by: BTreeSet::new(),
            written_by: BTreeSet::new(),
            standard_writes: BTreeSet::new(),
        }
    }

    /// An `I`/`Q` tag that is not confirmed either way: an F-I/O candidate.
    fn candidate(&mut self, sik: &Sik) -> Option<&mut FIo> {
        if self.standard_io.contains(sik) {
            return None;
        }
        if !self.b.f_io.contains_key(sik) {
            let d = self.dev.tags.get(sik)?;
            let io = d
                .address
                .as_ref()
                .and_then(Fact::value)
                .is_some_and(|a| area_direction(&a.area).is_some())
                || d.io_binding.is_some();
            if !io {
                return None;
            }
            let f = Self::new_f_io(d, FIoStatus::Candidate);
            self.b.f_io.insert(sik.clone(), f);
        }
        self.b.f_io.get_mut(sik)
    }

    fn std_read(&mut self, key: BKey, class: StdClass, safety_class: SafetyClass, a: Access) {
        let maybe_f_io = match (&key.location.root, class) {
            (Root::Decl { sik }, StdClass::Tag) => self
                .b
                .f_io
                .get(sik)
                .is_some_and(|f| f.status == FIoStatus::Candidate),
            (Root::Abs { area, .. }, StdClass::Absolute) => area_direction(area).is_some(),
            _ => false,
        };
        self.b
            .standard_reads
            .entry(key)
            .or_insert_with(|| StdRead {
                class,
                safety_class,
                maybe_f_io,
                read_by: BTreeSet::new(),
            })
            .read_by
            .insert(a);
    }

    /// A read by safety code (or an actual passed to an F-block by `frame`'s code).
    fn safety_read(&mut self, loc: &Location, frame: Option<&Sik>, a: Access) {
        match &loc.root {
            Root::Local { .. } => {
                if let Some(f) = frame {
                    let key = BKey {
                        location: loc.clone(),
                        frame: Some(f.clone()),
                    };
                    let class = self
                        .dev
                        .units
                        .get(f)
                        .map_or(SafetyClass::Unknown, |u| u.safety.class);
                    self.std_read(key, StdClass::CallerLocal, class, a);
                }
            }
            Root::Pseudo {
                kind: PseudoKind::Top,
                ..
            } => {
                self.b.incomplete.insert(("reads-top".to_owned(), Some(a)));
            }
            Root::Pseudo {
                kind: PseudoKind::Unresolved,
                key,
            } => {
                self.b
                    .incomplete
                    .insert((format!("unresolved-symbol:{key}"), Some(a)));
            }
            Root::Pseudo { .. } | Root::Inst { .. } | Root::InstT { .. } => {}
            Root::Decl { sik } => {
                let class = self
                    .dev
                    .tags
                    .get(sik)
                    .map_or(SafetyClass::Unknown, |d| d.safety.class);
                // Only reads by F-unit ops; actuals passed by standard code to an F-block are
                // the caller's (CL-06 for a safety AOI).
                if frame.is_none()
                    && class == SafetyClass::Standard
                    && !self.aliases.aliases.contains_key(sik)
                {
                    let f = self.op_finding(ClassRule::SafetyReadsStandardTag, &a, loc, class);
                    self.b.class_findings.insert(f);
                }
                if class == SafetyClass::Safety {
                    // SB-16: a safety-class tag is not standard data (not in `B`), but the read
                    // is recorded so that `check` sees that safety code reads it.
                    if let Some(f) = self.b.f_io.get_mut(sik)
                        && f.status.confirmed()
                    {
                        f.read_by.insert(a);
                    } else {
                        self.b
                            .safety_class_reads
                            .entry(loc.clone())
                            .or_default()
                            .insert(a);
                    }
                    return;
                }
                if let Some(f) = self.b.f_io.get_mut(sik)
                    && f.status.confirmed()
                {
                    f.read_by.insert(a);
                    return;
                }
                if let Some(f) = self.candidate(sik) {
                    f.read_by.insert(a.clone());
                }
                let key = BKey {
                    location: loc.clone(),
                    frame: None,
                };
                self.std_read(key, StdClass::Tag, class, a);
            }
            Root::Db { sik } => {
                if self.b.f_dbs.contains_key(sik) {
                    return;
                }
                let class = self
                    .dev
                    .units
                    .get(sik)
                    .map_or(SafetyClass::Unknown, |u| u.safety.class);
                let key = BKey {
                    location: loc.clone(),
                    frame: None,
                };
                self.std_read(key, StdClass::DbMember, class, a);
            }
            Root::Abs { .. } => {
                let key = BKey {
                    location: loc.clone(),
                    frame: None,
                };
                self.std_read(key, StdClass::Absolute, SafetyClass::Unknown, a);
            }
        }
    }

    fn safety_write(&mut self, loc: &Location, a: Access) {
        match &loc.root {
            Root::Pseudo {
                kind: PseudoKind::Top,
                ..
            } => {
                self.b.incomplete.insert(("writes-top".to_owned(), Some(a)));
            }
            Root::Local { .. } | Root::Pseudo { .. } | Root::Inst { .. } | Root::InstT { .. } => {}
            Root::Decl { sik } => {
                let class = self
                    .dev
                    .tags
                    .get(sik)
                    .map_or(SafetyClass::Unknown, |d| d.safety.class);
                if class == SafetyClass::Standard && !self.aliases.aliases.contains_key(sik) {
                    let f = self.op_finding(ClassRule::SafetyWritesStandardTag, &a, loc, class);
                    self.b.class_findings.insert(f);
                }
                if class == SafetyClass::Safety {
                    // SB-16: recorded for `check`; a safety-class tag is not standard data.
                    if let Some(f) = self.b.f_io.get_mut(sik)
                        && f.status.confirmed()
                    {
                        f.written_by.insert(a);
                    } else {
                        self.b
                            .safety_class_writes
                            .entry(loc.clone())
                            .or_default()
                            .insert(a);
                    }
                    return;
                }
                if let Some(f) = self.b.f_io.get_mut(sik)
                    && f.status.confirmed()
                {
                    f.written_by.insert(a);
                    return;
                }
                if let Some(f) = self.candidate(sik) {
                    f.written_by.insert(a);
                    return;
                }
                self.b
                    .safety_writes_to_standard
                    .entry(loc.clone())
                    .or_default()
                    .insert(a);
            }
            Root::Db { sik } => {
                if !self.b.f_dbs.contains_key(sik) {
                    self.b
                        .safety_writes_to_standard
                        .entry(loc.clone())
                        .or_default()
                        .insert(a);
                }
            }
            Root::Abs { .. } => {
                self.b
                    .safety_writes_to_standard
                    .entry(loc.clone())
                    .or_default()
                    .insert(a);
            }
        }
    }

    /// The rung (`rung <Number>`) or ST line (`line <Number>`) of an op, from its provenance
    /// or its network's; for a whole network (`index` `None`) only a rung.
    fn statement(&self, unit: &Sik, network: u32, index: Option<u32>) -> Option<String> {
        let u = self.dev.units.get(unit)?;
        let net = crate::class::networks(u)
            .iter()
            .find(|n| n.ordinal == network)?;
        let op = index
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| net.ops.ops.get(i));
        op.map(|o| o.provenance.as_slice())
            .unwrap_or_default()
            .iter()
            .chain(&net.provenance)
            .find_map(|r| match r.vendor_key {
                VendorKey::Rung(Some(n)) => Some(format!("rung {n}")),
                VendorKey::Line(n) if op.is_some() => Some(format!("line {n}")),
                _ => None,
            })
    }

    /// A class finding about an op's access of `loc`, with the alias chain that names it.
    fn op_finding(
        &self,
        rule: ClassRule,
        a: &Access,
        loc: &Location,
        tag_class: SafetyClass,
    ) -> ClassFinding {
        let mut f = ClassFinding::new(rule);
        f.statement = (a.network != 0)
            .then(|| self.statement(&a.unit, a.network, Some(a.index)))
            .flatten();
        f.unit_class = self.dev.units.get(&a.unit).map(|u| u.safety.class);
        f.tag = Some(loc.clone());
        f.tag_class = Some(tag_class);
        f.alias_chain = self.chain_of(a, loc);
        f.at = Some(a.clone());
        f
    }

    /// The alias chain that names `loc` in the op's network (or the chain of `loc` itself when
    /// it is an alias the reader could not replace).
    fn chain_of(&self, a: &Access, loc: &Location) -> Vec<String> {
        if let Root::Decl { sik } = &loc.root
            && let Some(i) = self.aliases.aliases.get(sik)
        {
            return i.chain.clone();
        }
        self.dev
            .units
            .get(&a.unit)
            .and_then(|u| self.aliases.chain_for(u, a.network, loc))
            .map(|i| i.chain.clone())
            .unwrap_or_default()
    }

    /// `CL-01`/`CL-02`/`CL-09`: a write by code that is not safety code, classified by the
    /// tag's ultimate base.
    fn class_standard_write(&mut self, loc: &Location, a: &Access) {
        let Root::Decl { sik } = &loc.root else {
            return;
        };
        let Some(d) = self.dev.tags.get(sik) else {
            return;
        };
        let base = match self.aliases.aliases.get(sik).map(|i| &i.base) {
            Some(AliasBase::Resolved { sik: b, .. }) => self.dev.tags.get(b),
            Some(other) => {
                let mut f =
                    self.op_finding(ClassRule::AliasUnresolved, a, loc, SafetyClass::Unknown);
                f.detail = Some(other.detail());
                self.b.class_findings.insert(f);
                return;
            }
            None => Some(d),
        };
        let Some(base) = base else {
            return;
        };
        if base.safety.class != SafetyClass::Safety {
            return;
        }
        let rule = if is_module_tag(base) {
            ClassRule::StandardWritesSafetyIo
        } else {
            ClassRule::StandardWritesSafetyTag
        };
        let f = self.op_finding(rule, a, loc, SafetyClass::Safety);
        self.b.class_findings.insert(f);
    }

    /// `CL-06`: code that is not safety code calls a safety Add-On Instruction.
    fn safety_aoi_call(&mut self, callee: &Sik, instance: Option<&Location>, a: &Access) {
        let Some(aoi) = self
            .dev
            .units
            .get(callee)
            .filter(|u| u.kind == UnitKind::Aoi)
        else {
            return;
        };
        let mut f = ClassFinding::new(ClassRule::SafetyAoiInStandardCode);
        f.name = Some(aoi.name.clone());
        f.statement = self.statement(&a.unit, a.network, Some(a.index));
        f.unit_class = self.dev.units.get(&a.unit).map(|u| u.safety.class);
        f.at = Some(a.clone());
        if let Some(inst) = instance {
            if let Root::Decl { sik } = &inst.root {
                f.tag_class = self.dev.tags.get(sik).map(|d| d.safety.class);
            }
            f.detail = Some(format!(
                "instance {}",
                Resolver::new(self.model).display_or_fmt(inst)
            ));
        }
        self.b.class_findings.insert(f);
    }

    /// `CL-03`, `CL-07`, `CL-08` and `CL-09` (declarations); run after the scans.
    fn class_rules(&mut self) {
        let mut out = self.may_write_safety_tags();
        out.extend(self.alias_use_findings());
        out.extend(self.alias_declaration_findings());
        self.b.class_findings.extend(out);
    }

    /// `CL-03`: one summary finding per project listing the units not flagged as safety code
    /// that may write anything, when safety-class tags exist (open question 10).
    fn may_write_safety_tags(&self) -> Vec<ClassFinding> {
        let dev = self.dev;
        let safety_tags = dev
            .tags
            .iter()
            .any(|(s, d)| self.aliases.class_of(s, d) == SafetyClass::Safety);
        if !safety_tags || self.b.standard_top_writers.is_empty() {
            return Vec::new();
        }
        let mut units: Vec<MayWriteUnit> = self
            .b
            .standard_top_writers
            .iter()
            .map(|u| {
                let x = dev.units.get(u);
                let name = x.map_or_else(
                    || u.as_str().to_owned(),
                    |x| match x.attributes.get("l5x.program") {
                        Some(p) if x.kind == UnitKind::Routine => {
                            format!("{}/{}", p.value, x.name)
                        }
                        _ => x.name.clone(),
                    },
                );
                let reason = match x.and_then(|x| x.body.as_ref()) {
                    Some(Body::Opaque(b)) if b.content_status == ContentStatus::Invisible => {
                        "content-not-visible".to_owned()
                    }
                    Some(Body::Opaque(b)) => format!("opaque:{}", b.reason.as_str()),
                    Some(_) => "unresolved-or-opaque-write".to_owned(),
                    None => "no-body".to_owned(),
                };
                MayWriteUnit {
                    name,
                    unit: u.clone(),
                    class: x.map_or(SafetyClass::Unknown, |x| x.safety.class),
                    reason,
                }
            })
            .collect();
        units.sort();
        let n = units.len();
        let mut f = ClassFinding::new(ClassRule::StandardMayWriteSafetyTag);
        f.name = Some(format!(
            "{n} unit{} not flagged as safety code",
            if n == 1 { "" } else { "s" }
        ));
        let mut listed: Vec<String> = units
            .iter()
            .take(CL03_TEXT_UNITS)
            .map(|u| format!("{} ({}, class {})", u.name, u.reason, u.class.as_str()))
            .collect();
        if n > CL03_TEXT_UNITS {
            listed.push(format!(
                "and {} more (every unit is listed in the JSON output)",
                n - CL03_TEXT_UNITS
            ));
        }
        f.detail = Some(format!("units: {}", listed.join(", ")));
        f.units = units;
        vec![f]
    }

    /// `CL-07` and network-level `CL-09`: aliases named by standard code (lp-l5x L5-21).
    fn alias_use_findings(&self) -> Vec<ClassFinding> {
        let mut out = Vec::new();
        let cited: BTreeSet<(&Sik, u32, &Vec<String>)> = self
            .b
            .class_findings
            .iter()
            .filter(|f| {
                matches!(
                    f.rule,
                    ClassRule::StandardWritesSafetyTag
                        | ClassRule::StandardWritesSafetyIo
                        | ClassRule::AliasUnresolved
                )
            })
            .filter_map(|f| f.at.as_ref().map(|a| (&a.unit, a.network, &f.alias_chain)))
            .collect();
        for (usik, u) in &self.dev.units {
            if !is_code(u.kind) || self.b.f_units.contains_key(usik) {
                continue;
            }
            for (n, name) in alias_uses(u) {
                let Some((asik, info)) = self.aliases.alias_in(u, &name) else {
                    continue;
                };
                // A safety base: CL-07. An unresolved base: CL-09 at the network, because the
                // reader may have read the access as something else (lp-l5x L5-21).
                let rule = match &info.base {
                    AliasBase::Resolved { .. } if info.class() == SafetyClass::Safety => {
                        ClassRule::StandardUsesSafetyAlias
                    }
                    AliasBase::Resolved { .. } => continue,
                    _ => ClassRule::AliasUnresolved,
                };
                if cited.contains(&(usik, n, &info.chain)) {
                    continue;
                }
                let mut f = ClassFinding::new(rule);
                if rule == ClassRule::AliasUnresolved {
                    f.detail = Some(info.base.detail());
                }
                f.tag = Some(Location::decl(asik.clone(), &[]));
                f.unit = Some(usik.clone());
                f.network = Some(n);
                f.statement = self.statement(usik, n, None);
                f.unit_class = Some(u.safety.class);
                f.tag_class = Some(info.class());
                f.alias_chain.clone_from(&info.chain);
                out.push(f);
            }
        }
        out
    }

    /// `CL-08` and declaration-level `CL-09`.
    fn alias_declaration_findings(&self) -> Vec<ClassFinding> {
        let mut out = Vec::new();
        for (sik, info) in &self.aliases.aliases {
            let mut f = match &info.base {
                AliasBase::Resolved { .. } => {
                    if info.declared_class == SafetyClass::Unknown
                        || info.base_class == SafetyClass::Unknown
                        || info.declared_class == info.base_class
                    {
                        continue;
                    }
                    let mut f = ClassFinding::new(ClassRule::AliasClassMismatch);
                    f.detail = Some(format!(
                        "declared class {}, base class {}",
                        info.declared_class.as_str(),
                        info.base_class.as_str()
                    ));
                    f
                }
                other => {
                    let mut f = ClassFinding::new(ClassRule::AliasUnresolved);
                    f.detail = Some(other.detail());
                    f
                }
            };
            f.tag = Some(Location::decl(sik.clone(), &[]));
            f.tag_class = Some(info.class());
            f.alias_chain.clone_from(&info.chain);
            out.push(f);
        }
        out
    }

    fn scan_f_units(&mut self) {
        let dev = self.dev;
        let units: Vec<(&Sik, &Unit)> = self
            .b
            .f_units
            .keys()
            .filter_map(|s| dev.units.get_key_value(s))
            .collect();
        for (sik, u) in units {
            match &u.body {
                Some(Body::Networks(nets)) => {
                    for net in nets {
                        for (i, op) in net.ops.ops.iter().enumerate() {
                            let acc = op_access(&net.ops, op);
                            let a = Access {
                                unit: sik.clone(),
                                network: net.ordinal,
                                index: idx(i),
                                via: Via::Op(op.kind.name()),
                            };
                            for r in &acc.reads {
                                self.safety_read(r, None, a.clone());
                            }
                            for w in &acc.writes {
                                self.safety_write(w, a.clone());
                            }
                        }
                    }
                }
                Some(Body::Opaque(b)) => {
                    let a = Access {
                        unit: sik.clone(),
                        network: 0,
                        index: 0,
                        via: Via::OpaqueBody,
                    };
                    if let Some(ops) = b.operand_set.value() {
                        for l in ops {
                            self.safety_read(l, None, a.clone());
                            self.safety_write(l, a.clone());
                        }
                    }
                    if b.content_status == ContentStatus::Invisible || !b.operand_set.is_known() {
                        self.b
                            .incomplete
                            .insert((format!("opaque-body:{}", b.reason.as_str()), Some(a)));
                    }
                }
                None => {
                    let a = Access {
                        unit: sik.clone(),
                        network: 0,
                        index: 0,
                        via: Via::MissingBody,
                    };
                    self.b.incomplete.insert(("no-body".to_owned(), Some(a)));
                }
            }
        }
    }

    /// Actuals passed by standard code to F-block parameters.
    fn standard_call_sites(&mut self) {
        let dev = self.dev;
        let edges: Vec<_> = self
            .model
            .calls
            .edges
            .iter()
            .filter(|e| {
                matches!(&e.target, Target::Unit(c) if self.b.f_units.contains_key(c))
                    && !self.b.f_units.contains_key(&e.site.unit)
            })
            .cloned()
            .collect();
        for e in edges {
            let site = &e.site;
            let op = (e.via == CallVia::Op)
                .then(|| dev.units.get(&site.unit))
                .flatten()
                .and_then(|u| match &u.body {
                    Some(Body::Networks(nets)) => nets.iter().find(|n| n.ordinal == site.network),
                    _ => None,
                })
                .and_then(|n| {
                    usize::try_from(site.index)
                        .ok()
                        .and_then(|i| n.ops.ops.get(i))
                        .map(|op| (n, op))
                });
            let Some((net, op)) = op else {
                let a = Access {
                    unit: site.unit.clone(),
                    network: site.network,
                    index: site.index,
                    via: Via::GraphCall,
                };
                self.b.incomplete.insert((
                    "parameters-from-standard-code-not-modelled".to_owned(),
                    Some(a),
                ));
                continue;
            };
            let OpKind::Call {
                in_bind,
                inout_bind,
                out_bind,
                instance,
                ..
            } = &op.kind
            else {
                continue;
            };
            let access = |formal: &str| Access {
                unit: site.unit.clone(),
                network: site.network,
                index: site.index,
                via: Via::Parameter(formal.to_owned()),
            };
            for (formal, p) in in_bind {
                if let PinIn::Expr(x) = p {
                    let mut reads = BTreeSet::new();
                    expr_reads(&net.ops, *x, &mut reads);
                    for r in &reads {
                        self.safety_read(r, Some(&site.unit), access(formal));
                    }
                }
            }
            for (formal, p) in inout_bind {
                if let PinOut::Loc(l) = p {
                    self.safety_read(l, Some(&site.unit), access(formal));
                    self.passed_out(l, access(formal));
                }
            }
            for (formal, p) in out_bind {
                if let PinOut::Loc(l) = p {
                    self.passed_out(l, access(formal));
                    if let Some(Location {
                        root: Root::Db { sik },
                        ..
                    }) = instance
                        && let Some(d) = self.b.f_dbs.get_mut(sik)
                    {
                        d.standard_reads.insert(access(formal));
                    }
                }
            }
        }
    }

    /// An F-block output (or in-out) copied to `loc` by the standard caller: safety data
    /// leaving the safety domain (K2).
    fn passed_out(&mut self, loc: &Location, a: Access) {
        match &loc.root {
            Root::Decl { sik } => {
                if let Some(f) = self.b.f_io.get_mut(sik)
                    && f.status.confirmed()
                {
                    f.standard_writes.insert(a);
                } else {
                    self.b
                        .safety_writes_to_standard
                        .entry(loc.clone())
                        .or_default()
                        .insert(a);
                }
            }
            Root::Db { sik } if self.b.f_dbs.contains_key(sik) => {}
            Root::Db { .. } | Root::Abs { .. } => {
                self.b
                    .safety_writes_to_standard
                    .entry(loc.clone())
                    .or_default()
                    .insert(a);
            }
            _ => {}
        }
    }

    fn standard_access(&mut self, loc: &Location, write: bool, a: &Access) {
        if write {
            self.class_standard_write(loc, a);
        }
        match &loc.root {
            Root::Db { sik } => {
                if let Some(d) = self.b.f_dbs.get_mut(sik) {
                    if write {
                        d.standard_writes.insert((a.clone(), loc.clone()));
                    } else {
                        d.standard_reads.insert(a.clone());
                    }
                }
            }
            Root::Decl { sik } if write => {
                if let Some(f) = self.b.f_io.get_mut(sik)
                    && f.status.confirmed()
                {
                    f.standard_writes.insert(a.clone());
                }
            }
            Root::Pseudo {
                kind: PseudoKind::Top | PseudoKind::Unresolved,
                ..
            } if write => {
                self.b.standard_top_writers.insert(a.unit.clone());
            }
            _ => {}
        }
    }

    fn scan_standard_units(&mut self) {
        let dev = self.dev;
        for (sik, u) in &dev.units {
            if !is_code(u.kind) || self.b.f_units.contains_key(sik) {
                continue;
            }
            match &u.body {
                Some(Body::Networks(nets)) => {
                    for net in nets {
                        for (i, op) in net.ops.ops.iter().enumerate() {
                            let mut acc = op_access(&net.ops, op);
                            let a = Access {
                                unit: sik.clone(),
                                network: net.ordinal,
                                index: idx(i),
                                via: Via::Op(op.kind.name()),
                            };
                            // Calling an F-block passes data through its instance; the
                            // parameters are handled in `standard_call_sites`.
                            if let OpKind::Call {
                                callee: Callee::Unit(c),
                                instance,
                                ..
                            } = &op.kind
                                && self.b.f_units.contains_key(c)
                            {
                                if let Some(inst) = instance {
                                    acc.reads.remove(inst);
                                    acc.writes.remove(inst);
                                }
                                self.safety_aoi_call(c, instance.as_ref(), &a);
                            }
                            for r in &acc.reads {
                                self.standard_access(r, false, &a);
                            }
                            for w in &acc.writes {
                                self.standard_access(w, true, &a);
                            }
                        }
                    }
                }
                Some(Body::Opaque(b)) => {
                    let a = Access {
                        unit: sik.clone(),
                        network: 0,
                        index: 0,
                        via: Via::OpaqueBody,
                    };
                    if let Some(ops) = b.operand_set.value() {
                        for l in ops {
                            self.standard_access(l, false, &a);
                            self.standard_access(l, true, &a);
                        }
                    }
                    if b.content_status == ContentStatus::Invisible || !b.operand_set.is_known() {
                        self.b.standard_top_writers.insert(sik.clone());
                    }
                }
                None => {
                    self.b.standard_top_writers.insert(sik.clone());
                }
            }
        }
    }

    /// One diagnostic per class rule and subject, with every position.
    fn class_diagnostics(&self) -> Vec<Diagnostic> {
        let mut d = Vec::new();
        let resolver = Resolver::new(self.model);
        let mut grouped: BTreeMap<(ClassRule, String), Vec<String>> = BTreeMap::new();
        let mut summary = String::new();
        for f in &self.b.class_findings {
            grouped
                .entry((f.rule, f.subject(&resolver)))
                .or_default()
                .extend(f.position());
            if f.rule == ClassRule::StandardMayWriteSafetyTag
                && let Some(d) = &f.detail
            {
                // The summary has no position; its unit list is the evidence.
                summary = format!(" ({d})");
            }
        }
        for ((rule, subject), at) in grouped {
            let at: Vec<String> = at
                .into_iter()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            d.push(diag(
                rule.code(),
                rule.severity(),
                format!(
                    "{} {subject}: {}{}",
                    rule.id(),
                    rule.message(),
                    if rule == ClassRule::StandardMayWriteSafetyTag {
                        summary.clone()
                    } else if at.is_empty() {
                        String::new()
                    } else {
                        format!(" (at {})", at.join(", "))
                    }
                ),
            ));
        }
        d
    }

    fn finish(&mut self) {
        let mut d = Vec::new();
        if self.b.f_units.is_empty() {
            d.push(diag(
                "boundary.no-safety-program",
                Severity::Info,
                "no F-unit found (no unit is flagged as safety code in the export)".to_owned(),
            ));
        }
        for g in self.b.runtime_groups.values() {
            if !g.confirmed {
                d.push(diag(
                    "boundary.rtg-unconfirmed",
                    Severity::Warning,
                    format!(
                        "F-runtime group {} (main block {}) is inferred, not confirmed: results \
                         that depend on it are provisional; confirm it in the hints file \
                         (runtime_groups: {{\"id\": \"{}\", \"main_block\": \"{}\"}})",
                        g.id,
                        g.main_block.as_ref().map_or("unknown", Sik::as_str),
                        g.id,
                        g.main_block
                            .as_ref()
                            .and_then(|m| self.dev.units.get(m))
                            .map_or("?", |u| u.name.as_str())
                    ),
                ));
            }
        }
        for f in self.b.f_io.values() {
            if f.status == FIoStatus::Candidate {
                d.push(diag(
                    "boundary.f-io-candidate",
                    Severity::Info,
                    format!(
                        "tag \"{}\" ({}) is accessed by safety code and has an I/O address; F-I/O \
                         identification is not in the export (UNVERIFIED): confirm it in the \
                         hints file as f_io or standard_io",
                        f.name,
                        f.address.as_deref().unwrap_or("no address")
                    ),
                ));
            }
            if !f.standard_writes.is_empty() {
                d.push(diag(
                    "boundary.standard-writes-f-io",
                    Severity::Warning,
                    format!(
                        "F-I/O \"{}\" may be written by code not flagged as safety code: {}",
                        f.name,
                        f.standard_writes
                            .iter()
                            .map(Access::at)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                ));
            }
        }
        for db in self.b.f_dbs.values() {
            if !db.standard_writes.is_empty() {
                d.push(diag(
                    "boundary.standard-writes-safety-data",
                    Severity::Warning,
                    format!(
                        "F-DB \"{}\" may be written by code not flagged as safety code (RC-03): {}",
                        db.name,
                        db.standard_writes
                            .iter()
                            .map(|(a, _)| a.at())
                            .collect::<BTreeSet<_>>()
                            .into_iter()
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                ));
            }
        }
        if !self.b.standard_top_writers.is_empty() && !self.b.f_dbs.is_empty() {
            d.push(diag(
                "boundary.standard-may-write-safety-data",
                Severity::Warning,
                format!(
                    "code not flagged as safety code may write any location (unresolved or \
                     invisible accesses), including safety data: {}",
                    join(&self.b.standard_top_writers)
                ),
            ));
        }
        if !self.b.incomplete.is_empty() {
            d.push(diag(
                "boundary.incomplete",
                Severity::Warning,
                format!(
                    "the list of standard data read by the safety program is incomplete \
                     (AN-02): {} reason(s), see `incomplete`",
                    self.b.incomplete.len()
                ),
            ));
        }
        self.b.diagnostics.extend(d);
    }
}
