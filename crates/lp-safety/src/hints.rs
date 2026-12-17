//! The model-hints file: facts the vendor export does not contain, stated by a person or the
//! export agent (`IR_SPEC.md` §3.2 sources `user`/`agent`; `lp-model` lead decision 4).
//!
//! - OB kinds, priorities and startup-only flags, and F-runtime groups feed
//!   [`lp_model::ModelHints`]. A group named here is *confirmed* (source `user` or `agent`);
//!   groups `lp-model` infers stay unconfirmed until a person names them here.
//! - F-I/O channels (`f_io`) and standard I/O tags (`standard_io`) feed the safety boundary
//!   only: F-I/O identification is not in Siemens block exports (UNVERIFIED, IR §4.7).
//!
//! The format is strict JSON: unknown fields, duplicate fields, floats, duplicate entries and
//! empty names are rejected; every error is listed (nothing is half-loaded).

use std::collections::{BTreeMap, BTreeSet};

use lp_ir::{FactSource, IoDirection, TaskKind};
use lp_model::ModelHints;
use lp_model::tasks::{RuntimeGroupHint, TaskHint};
use serde::{Deserialize, Serialize};

use crate::text::{check_name, check_text, ensure_size};

/// The `schema` value of a hints file written by this version (ADR-0054: `/2` adds
/// `external_access.entries`). Every schema in [`HINTS_SCHEMAS`] is accepted.
pub const HINTS_SCHEMA: &str = "logicproof.model-hints/2";

/// The first hints schema; still accepted (everything but `external_access.entries`).
pub const HINTS_SCHEMA_V1: &str = "logicproof.model-hints/1";

/// Every accepted `schema` value, oldest first.
pub const HINTS_SCHEMAS: [&str; 2] = [HINTS_SCHEMA_V1, HINTS_SCHEMA];

/// Maximum size of a hints file.
pub const MAX_HINTS_BYTES: usize = 4 * 1024 * 1024;

/// Who states the hints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HintSource {
    /// A person (default).
    #[default]
    User,
    /// The export agent.
    Agent,
}

impl HintSource {
    /// As an IR fact source.
    pub const fn fact_source(self) -> FactSource {
        match self {
            Self::User => FactSource::User,
            Self::Agent => FactSource::Agent,
        }
    }
}

/// Task kinds as written in the hints file (the `lp_ir::TaskKind` spellings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HintTaskKind {
    /// Program cycle.
    ProgramCycle,
    /// Cyclic interrupt.
    Cyclic,
    /// Event.
    Event,
    /// Startup.
    Startup,
    /// Error handler.
    Error,
}

impl HintTaskKind {
    const fn task_kind(self) -> TaskKind {
        match self {
            Self::ProgramCycle => TaskKind::ProgramCycle,
            Self::Cyclic => TaskKind::Cyclic,
            Self::Event => TaskKind::Event,
            Self::Startup => TaskKind::Startup,
            Self::Error => TaskKind::Error,
        }
    }
}

/// One OB.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObHint {
    /// OB name.
    pub ob: String,
    /// Kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<HintTaskKind>,
    /// Priority.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<i64>,
    /// Runs only at restart.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub restart_only: bool,
}

/// One F-runtime group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroupHint {
    /// Group id.
    pub id: String,
    /// Name of the main safety block.
    pub main_block: String,
    /// Name of the calling OB.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calling_ob: Option<String>,
}

/// I/O direction as written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HintDirection {
    /// Input (sensor).
    In,
    /// Output (actuator).
    Out,
}

impl HintDirection {
    /// As an IR direction.
    pub const fn io(self) -> IoDirection {
        match self {
            Self::In => IoDirection::In,
            Self::Out => IoDirection::Out,
        }
    }
}

/// One F-I/O channel: a PLC tag that is an F-I/O channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FIoHint {
    /// PLC tag name.
    pub tag: String,
    /// Direction; absent = from the tag's address area (`I`/`Q`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<HintDirection>,
    /// F-I/O module (as entered).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
    /// Channel (as entered).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
}

/// How an external partner writes a location (as declared; LogicProof does not read HMI or
/// communication projects).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AccessChannel {
    /// An HMI or SCADA system.
    Hmi,
    /// An OPC UA client.
    OpcUa,
    /// Another communication partner (PLC-to-PLC, fieldbus master, web server, ...).
    Communication,
    /// Anything else, described in `source`.
    Other,
}

impl AccessChannel {
    /// The spelling in the hints file.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hmi => "hmi",
            Self::OpcUa => "opc-ua",
            Self::Communication => "communication",
            Self::Other => "other",
        }
    }
}

/// One declared externally writable location (`logicproof.model-hints/2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExternalWriter {
    /// Reference in register syntax (`"Tag"`, `"Db".member`).
    #[serde(rename = "ref")]
    pub reference: String,
    /// How it is written.
    pub channel: AccessChannel,
    /// Where this statement comes from (e.g. the HMI tag list and its date), as entered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// HMI / communication writability stated by a person (`REGISTER_FORMAT.md`, SB-17). Input of
/// the safety rule `RC-01` (`lp-rules`) only: it never changes the model, slices or verdicts
/// (the analysis keeps an external-writer source for every location of unknown writability,
/// `ANALYSIS_SPEC` A-07).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExternalAccessHint {
    /// References (register syntax, `"Tag"`, `"Db".member`) that an HMI, SCADA or
    /// communication partner can write.
    #[serde(default)]
    pub writable: Vec<String>,
    /// Declared writable locations with their channel (`logicproof.model-hints/2` only).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<ExternalWriter>,
    /// `true`: the list names **every** externally writable location, so every other location
    /// counts as not externally writable for `RC-01`. `false` (default): locations not listed
    /// keep the export's writability, or are "not checked" when the export states none.
    #[serde(default)]
    pub complete: bool,
    /// Where the list comes from (e.g. the HMI tag list and its date), as entered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// The hints file.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hints {
    /// [`HINTS_SCHEMA`].
    pub schema: String,
    /// Who states the hints.
    #[serde(default)]
    pub source: HintSource,
    /// OB facts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tasks: Vec<ObHint>,
    /// F-runtime groups (confirmed by being listed).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runtime_groups: Vec<GroupHint>,
    /// F-I/O channels.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub f_io: Vec<FIoHint>,
    /// Tags that are standard (non-safety) I/O, so not F-I/O candidates.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub standard_io: Vec<String>,
    /// HMI / communication writability (rule `RC-01` input only, SB-17).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_access: Option<ExternalAccessHint>,
}

impl Hints {
    /// No hints (every fact from the export or inferred).
    pub fn none() -> Self {
        Self {
            schema: HINTS_SCHEMA.to_owned(),
            ..Self::default()
        }
    }

    /// Parses and validates a hints file.
    ///
    /// # Errors
    /// Every problem found, one message each.
    pub fn parse(text: &str) -> Result<Self, Vec<String>> {
        ensure_size(text, MAX_HINTS_BYTES)?;
        let h: Self = serde_json::from_str(text).map_err(|e| vec![e.to_string()])?;
        let mut errors = Vec::new();
        if !HINTS_SCHEMAS.contains(&h.schema.as_str()) {
            errors.push(format!(
                "schema: {:?}, expected one of {HINTS_SCHEMAS:?}",
                h.schema
            ));
        }
        let mut obs = BTreeSet::new();
        for (i, t) in h.tasks.iter().enumerate() {
            check_name(&mut errors, &format!("tasks[{i}].ob"), &t.ob);
            if !obs.insert(t.ob.as_str()) {
                errors.push(format!("tasks[{i}].ob: {} listed twice", t.ob));
            }
            if t.restart_only && t.kind.is_some_and(|k| k != HintTaskKind::Startup) {
                errors.push(format!(
                    "tasks[{i}]: restart_only is only allowed for kind startup"
                ));
            }
        }
        let mut ids = BTreeSet::new();
        let mut mains = BTreeSet::new();
        for (i, g) in h.runtime_groups.iter().enumerate() {
            check_name(&mut errors, &format!("runtime_groups[{i}].id"), &g.id);
            check_name(
                &mut errors,
                &format!("runtime_groups[{i}].main_block"),
                &g.main_block,
            );
            if let Some(ob) = &g.calling_ob {
                check_name(&mut errors, &format!("runtime_groups[{i}].calling_ob"), ob);
            }
            if !ids.insert(g.id.as_str()) {
                errors.push(format!("runtime_groups[{i}].id: {} listed twice", g.id));
            }
            if !mains.insert(g.main_block.as_str()) {
                errors.push(format!(
                    "runtime_groups[{i}].main_block: {} is the main block of two groups",
                    g.main_block
                ));
            }
        }
        let mut f_io = BTreeSet::new();
        for (i, f) in h.f_io.iter().enumerate() {
            check_name(&mut errors, &format!("f_io[{i}].tag"), &f.tag);
            for (field, v) in [("module", &f.module), ("channel", &f.channel)] {
                if let Some(v) = v {
                    check_name(&mut errors, &format!("f_io[{i}].{field}"), v);
                }
            }
            if !f_io.insert(f.tag.as_str()) {
                errors.push(format!("f_io[{i}].tag: {} listed twice", f.tag));
            }
        }
        let mut std_io = BTreeSet::new();
        for (i, t) in h.standard_io.iter().enumerate() {
            check_name(&mut errors, &format!("standard_io[{i}]"), t);
            if !std_io.insert(t.as_str()) {
                errors.push(format!("standard_io[{i}]: {t} listed twice"));
            }
            if f_io.contains(t.as_str()) {
                errors.push(format!("standard_io[{i}]: {t} is also listed as F-I/O"));
            }
        }
        if let Some(x) = &h.external_access {
            check_external_access(&mut errors, &h.schema, x);
        }
        if errors.is_empty() {
            Ok(h)
        } else {
            Err(errors)
        }
    }

    /// The hints `lp-model` uses (OBs and F-runtime groups).
    pub fn model_hints(&self) -> ModelHints {
        let tasks: BTreeMap<String, TaskHint> = self
            .tasks
            .iter()
            .map(|t| {
                (
                    t.ob.clone(),
                    TaskHint {
                        kind: t.kind.map(HintTaskKind::task_kind),
                        priority: t.priority,
                        restart_only: t.restart_only,
                    },
                )
            })
            .collect();
        ModelHints {
            source: self.source.fact_source(),
            tasks,
            runtime_groups: self
                .runtime_groups
                .iter()
                .map(|g| RuntimeGroupHint {
                    id: g.id.clone(),
                    main_block: g.main_block.clone(),
                    calling_task: g.calling_ob.clone(),
                })
                .collect(),
        }
    }

    /// Every declared externally writable reference with its channel and source (`None` for
    /// the plain `writable` list), in file order: `writable` first, then `entries`.
    pub fn external_writers(&self) -> Vec<(&str, Option<AccessChannel>, Option<&str>)> {
        let Some(x) = &self.external_access else {
            return Vec::new();
        };
        x.writable
            .iter()
            .map(|r| (r.as_str(), None, None))
            .chain(
                x.entries
                    .iter()
                    .map(|e| (e.reference.as_str(), Some(e.channel), e.source.as_deref())),
            )
            .collect()
    }

    /// F-I/O hints by tag name.
    pub fn f_io_by_tag(&self) -> BTreeMap<&str, &FIoHint> {
        self.f_io.iter().map(|f| (f.tag.as_str(), f)).collect()
    }
}

/// Checks `external_access`: unique, well-formed references across `writable` and `entries`,
/// `entries` only with schema 2, `other` channels with a source.
fn check_external_access(errors: &mut Vec<String>, schema: &str, x: &ExternalAccessHint) {
    let mut seen = BTreeSet::new();
    for (i, r) in x.writable.iter().enumerate() {
        check_name(errors, &format!("external_access.writable[{i}]"), r);
        if !seen.insert(r.as_str()) {
            errors.push(format!("external_access.writable[{i}]: {r} listed twice"));
        }
    }
    if !x.entries.is_empty() && schema == HINTS_SCHEMA_V1 {
        errors.push(format!(
            "external_access.entries: needs schema {HINTS_SCHEMA:?} (the file says {schema:?})"
        ));
    }
    for (i, e) in x.entries.iter().enumerate() {
        let at = format!("external_access.entries[{i}]");
        check_name(errors, &format!("{at}.ref"), &e.reference);
        if let Some(src) = &e.source {
            check_text(errors, &format!("{at}.source"), src);
        }
        if e.channel == AccessChannel::Other && e.source.is_none() {
            errors.push(format!(
                "{at}: channel \"other\" needs a source that says what writes it"
            ));
        }
        if !seen.insert(e.reference.as_str()) {
            errors.push(format!("{at}.ref: {} listed twice", e.reference));
        }
    }
    if let Some(n) = &x.note {
        check_text(errors, "external_access.note", n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: &str = r#"{
        "schema": "logicproof.model-hints/1",
        "source": "user",
        "tasks": [{"ob": "Startup", "kind": "startup", "restart_only": true},
                  {"ob": "Cyclic", "kind": "cyclic", "priority": 8}],
        "runtime_groups": [{"id": "RTG1", "main_block": "SafetyMain", "calling_ob": "Cyclic"}],
        "f_io": [{"tag": "estop_ch", "direction": "in", "module": "F-DI", "channel": "0"}],
        "standard_io": ["lamp"]
    }"#;

    #[test]
    fn parses_and_converts() {
        let h = Hints::parse(OK).unwrap();
        let m = h.model_hints();
        assert_eq!(m.source, FactSource::User);
        assert_eq!(m.tasks["Cyclic"].priority, Some(8));
        assert!(m.tasks["Startup"].restart_only);
        assert_eq!(m.runtime_groups[0].calling_task.as_deref(), Some("Cyclic"));
        assert_eq!(h.f_io_by_tag()["estop_ch"].channel.as_deref(), Some("0"));
        assert_eq!(
            Hints::parse(r#"{"schema":"logicproof.model-hints/2"}"#).unwrap(),
            Hints::none()
        );
        let mut v1 = Hints::parse(r#"{"schema":"logicproof.model-hints/1"}"#).unwrap();
        v1.schema = HINTS_SCHEMA.to_owned();
        assert_eq!(v1, Hints::none());
    }

    #[test]
    fn external_access_is_optional_and_not_a_model_hint() {
        let h = Hints::parse(
            r#"{"schema":"logicproof.model-hints/1",
                "external_access":{"writable":["\"HMI\".bypass","speed_sp"],"complete":true,
                                   "note":"HMI tag list 2026-12-01"}}"#,
        )
        .unwrap();
        let x = h.external_access.as_ref().unwrap();
        assert!(x.complete);
        assert_eq!(x.writable.len(), 2);
        assert_eq!(h.model_hints(), Hints::none().model_hints());
    }

    #[test]
    fn schema_2_declares_channels_and_keeps_schema_1() {
        let h = Hints::parse(
            r#"{"schema":"logicproof.model-hints/2",
                "external_access":{"writable":["speed_sp"],
                  "entries":[{"ref":"\"HMI\".bypass","channel":"hmi","source":"WinCC tag list 2026-12-01"},
                             {"ref":"\"Line\".mode","channel":"opc-ua"},
                             {"ref":"\"Gw\".cmd","channel":"other","source":"Modbus TCP gateway"}],
                  "complete":true}}"#,
        )
        .unwrap();
        let w = h.external_writers();
        assert_eq!(w.len(), 4);
        assert_eq!(w[0], ("speed_sp", None, None));
        assert_eq!(
            w[1],
            (
                "\"HMI\".bypass",
                Some(AccessChannel::Hmi),
                Some("WinCC tag list 2026-12-01")
            )
        );
        assert_eq!(w[2].1.map(AccessChannel::as_str), Some("opc-ua"));
        assert_eq!(h.model_hints(), Hints::none().model_hints());
        // Every schema-1 file still parses, with the same meaning.
        let v1 = Hints::parse(OK).unwrap();
        assert_eq!(v1.schema, HINTS_SCHEMA_V1);
        assert!(v1.external_writers().is_empty());
        // Round trip: serialisation keeps `entries` and omits it when empty.
        let back = Hints::parse(&serde_json::to_string(&h).unwrap()).unwrap();
        assert_eq!(back, h);
        assert!(!serde_json::to_string(&v1).unwrap().contains("entries"));
    }

    #[test]
    fn strict_schema() {
        let cases = [
            r#"{"schema":"logicproof.model-hints/1","extra":1}"#,
            r#"{"schema":"logicproof.model-hints/3"}"#,
            r#"{"schema":"logicproof.model-hints/1","schema":"logicproof.model-hints/1"}"#,
            r#"{"schema":"logicproof.model-hints/1","tasks":[{"ob":"A","priority":1.5}]}"#,
            r#"{"schema":"logicproof.model-hints/1","tasks":[{"ob":"A","kind":"often"}]}"#,
            r#"{"schema":"logicproof.model-hints/1","tasks":[{"ob":"A"},{"ob":"A"}]}"#,
            r#"{"schema":"logicproof.model-hints/1","tasks":[{"ob":"A","kind":"cyclic","restart_only":true}]}"#,
            r#"{"schema":"logicproof.model-hints/1","runtime_groups":[{"id":"","main_block":"M"}]}"#,
            r#"{"schema":"logicproof.model-hints/1","runtime_groups":[{"id":"a","main_block":"M"},{"id":"a","main_block":"N"}]}"#,
            r#"{"schema":"logicproof.model-hints/1","runtime_groups":[{"id":"a","main_block":"M"},{"id":"b","main_block":"M"}]}"#,
            r#"{"schema":"logicproof.model-hints/1","f_io":[{"tag":"x","direction":"both"}]}"#,
            r#"{"schema":"logicproof.model-hints/1","f_io":[{"tag":"x"}],"standard_io":["x"]}"#,
            r#"{"schema":"logicproof.model-hints/1","standard_io":["x","x"]}"#,
            r#"{"schema":"logicproof.model-hints/1","f_io":[{"tag":"a\u0001"}]}"#,
            r#"{"schema":"logicproof.model-hints/1","source":"robot"}"#,
            r#"{"schema":"logicproof.model-hints/1","external_access":{"writable":["a","a"]}}"#,
            r#"{"schema":"logicproof.model-hints/1","external_access":{"writable":[""]}}"#,
            r#"{"schema":"logicproof.model-hints/1","external_access":{"readable":["a"]}}"#,
            r#"{"schema":"logicproof.model-hints/1","external_access":{"complete":"yes"}}"#,
            // `entries` needs schema /2; channels are a closed list; refs unique across both
            // lists; `other` needs a source.
            r#"{"schema":"logicproof.model-hints/1","external_access":{"entries":[{"ref":"a","channel":"hmi"}]}}"#,
            r#"{"schema":"logicproof.model-hints/2","external_access":{"entries":[{"ref":"a","channel":"modbus"}]}}"#,
            r#"{"schema":"logicproof.model-hints/2","external_access":{"entries":[{"ref":"a"}]}}"#,
            r#"{"schema":"logicproof.model-hints/2","external_access":{"writable":["a"],"entries":[{"ref":"a","channel":"hmi"}]}}"#,
            r#"{"schema":"logicproof.model-hints/2","external_access":{"entries":[{"ref":"a","channel":"hmi"},{"ref":"a","channel":"opc-ua"}]}}"#,
            r#"{"schema":"logicproof.model-hints/2","external_access":{"entries":[{"ref":"a","channel":"other"}]}}"#,
            r#"{"schema":"logicproof.model-hints/2","external_access":{"entries":[{"ref":"","channel":"hmi"}]}}"#,
            r#"{"schema":"logicproof.model-hints/2","external_access":{"entries":[{"ref":"a","channel":"hmi","source":"x\u0001"}]}}"#,
            r#"{"schema":"logicproof.model-hints/2","external_access":{"entries":[{"ref":"a","channel":"hmi","port":502}]}}"#,
            "[]",
        ];
        for c in cases {
            assert!(Hints::parse(c).is_err(), "{c}");
        }
    }
}
