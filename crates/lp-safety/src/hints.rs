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

/// The `schema` value of a hints file.
pub const HINTS_SCHEMA: &str = "logicproof.model-hints/1";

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
        if h.schema != HINTS_SCHEMA {
            errors.push(format!("schema: {:?}, expected {HINTS_SCHEMA:?}", h.schema));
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
            let mut seen = BTreeSet::new();
            for (i, r) in x.writable.iter().enumerate() {
                check_name(&mut errors, &format!("external_access.writable[{i}]"), r);
                if !seen.insert(r.as_str()) {
                    errors.push(format!("external_access.writable[{i}]: {r} listed twice"));
                }
            }
            if let Some(n) = &x.note {
                check_text(&mut errors, "external_access.note", n);
            }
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

    /// F-I/O hints by tag name.
    pub fn f_io_by_tag(&self) -> BTreeMap<&str, &FIoHint> {
        self.f_io.iter().map(|f| (f.tag.as_str(), f)).collect()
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
            Hints::parse(r#"{"schema":"logicproof.model-hints/1"}"#).unwrap(),
            Hints::none()
        );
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
    fn strict_schema() {
        let cases = [
            r#"{"schema":"logicproof.model-hints/1","extra":1}"#,
            r#"{"schema":"logicproof.model-hints/2"}"#,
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
            "[]",
        ];
        for c in cases {
            assert!(Hints::parse(c).is_err(), "{c}");
        }
    }
}
