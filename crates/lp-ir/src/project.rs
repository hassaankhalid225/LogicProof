//! Project, device, task model and F-runtime groups (`IR_SPEC.md` §4.2–§4.5).

use std::collections::{BTreeMap, BTreeSet};

use lp_canon::Sha256Digest;

use crate::decl::Declaration;
use crate::fact::Fact;
use crate::ident::Sik;
use crate::provenance::SourceRef;
use crate::unit::Unit;

/// PLC vendor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Vendor {
    /// Siemens.
    Siemens,
    /// Rockwell.
    Rockwell,
}

impl Vendor {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Siemens => "siemens",
            Self::Rockwell => "rockwell",
        }
    }
}

/// Task kind (`IR_SPEC.md` §4.5). Unknown → treated as cyclic, may preempt and be preempted by
/// every other task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TaskKind {
    /// Program cycle (e.g. OB1).
    ProgramCycle,
    /// Cyclic interrupt.
    Cyclic,
    /// Event.
    Event,
    /// Startup (feeds restart edges only).
    Startup,
    /// Error handler.
    Error,
    /// Safety task.
    Safety,
    /// L5X continuous.
    Continuous,
    /// L5X periodic.
    Periodic,
}

impl TaskKind {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ProgramCycle => "program-cycle",
            Self::Cyclic => "cyclic",
            Self::Event => "event",
            Self::Startup => "startup",
            Self::Error => "error",
            Self::Safety => "safety",
            Self::Continuous => "continuous",
            Self::Periodic => "periodic",
        }
    }
}

/// Task class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TaskClass {
    /// Safety task.
    Safety,
    /// Standard task.
    Standard,
}

impl TaskClass {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Safety => "safety",
            Self::Standard => "standard",
        }
    }
}

/// A task (`IR_SPEC.md` §4.5). Its SIK is the key in [`Device::tasks`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Task {
    /// Name (OB name, L5X `Task Name`).
    pub name: String,
    /// Kind.
    pub kind: Fact<TaskKind>,
    /// Priority (recorded only; never used to prune dependence in v1).
    pub priority: Fact<i64>,
    /// Period in nanoseconds (informational).
    pub period_ns: Fact<i64>,
    /// Root units. Unknown (L5X) → every program is assumed scheduled in every task.
    pub roots: Fact<BTreeSet<Sik>>,
    /// Class.
    pub class: Fact<TaskClass>,
    /// Startup task: feeds restart edges only.
    pub restart_only: bool,
    /// Provenance (presentation).
    pub provenance: Vec<SourceRef>,
}

impl Task {
    /// A task with all facts `not-recorded`.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            kind: Fact::not_recorded(),
            priority: Fact::not_recorded(),
            period_ns: Fact::not_recorded(),
            roots: Fact::not_recorded(),
            class: Fact::not_recorded(),
            restart_only: false,
            provenance: Vec::new(),
        }
    }
}

/// F-runtime group (Siemens) or safety task (Rockwell) (`IR_SPEC.md` §4.4). Its SIK is the key
/// in [`Device::runtime_groups`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuntimeGroup {
    /// Id.
    pub id: String,
    /// Calling task. Unknown → the group is its own task that may preempt and be preempted by
    /// every task.
    pub calling_task: Fact<Sik>,
    /// Main safety block. Unknown → every F-block not called by another F-block is a
    /// candidate root, each flagged.
    pub main_block: Fact<Sik>,
    /// Cycle time in nanoseconds (informational).
    pub cycle_time_ns: Fact<i64>,
    /// F-monitoring time in nanoseconds (informational).
    pub f_monitoring_time_ns: Fact<i64>,
    /// Members: units reachable from the main block (computed).
    pub members: BTreeSet<Sik>,
    /// Group signature (human-entered or agent; informational).
    pub group_signature: Fact<String>,
    /// Provenance (presentation).
    pub provenance: Vec<SourceRef>,
}

impl RuntimeGroup {
    /// A group with all facts `not-recorded` and no members.
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            calling_task: Fact::not_recorded(),
            main_block: Fact::not_recorded(),
            cycle_time_ns: Fact::not_recorded(),
            f_monitoring_time_ns: Fact::not_recorded(),
            members: BTreeSet::new(),
            group_signature: Fact::not_recorded(),
            provenance: Vec::new(),
        }
    }
}

/// Process-image model (`IR_SPEC.md` §4.3).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProcessImageModel {
    /// Inputs read at scan start, outputs written at scan end (the PRD L2 default).
    ScanStartInScanEndOut,
    /// Another model, by name.
    Other(String),
}

impl ProcessImageModel {
    /// The canonical spelling.
    pub fn as_str(&self) -> &str {
        match self {
            Self::ScanStartInScanEndOut => "scan-start-in/scan-end-out",
            Self::Other(s) => s,
        }
    }
}

/// A device / CPU (`IR_SPEC.md` §4.3). Its SIK is the key in [`Project::devices`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Device {
    /// Name (default `cpu0`).
    pub name: String,
    /// Processor type (informational).
    pub processor_type: Fact<String>,
    /// Safety level, e.g. `SIL2/PLd` (informational).
    pub safety_level: Fact<String>,
    /// L5X `SafetyInfo` attributes (FR-006).
    pub safety_info: BTreeMap<String, String>,
    /// Signatures (human-entered or agent; never used for identity alone).
    pub signatures: Vec<Fact<String>>,
    /// Tasks by SIK.
    pub tasks: BTreeMap<Sik, Task>,
    /// F-runtime groups / safety tasks by SIK.
    pub runtime_groups: BTreeMap<Sik, RuntimeGroup>,
    /// Units by SIK.
    pub units: BTreeMap<Sik, Unit>,
    /// Global tags (tag-table tags, controller tags) by SIK. The tag-table name is an
    /// attribute of the declaration (`DESIGN_NOTES.md` D-17).
    pub tags: BTreeMap<Sik, Declaration>,
    /// Process-image model (default + reported).
    pub process_image_model: Fact<ProcessImageModel>,
    /// Provenance (presentation).
    pub provenance: Vec<SourceRef>,
}

impl Device {
    /// An empty device; the process-image model is the reported PRD L2 default.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            processor_type: Fact::not_recorded(),
            safety_level: Fact::not_recorded(),
            safety_info: BTreeMap::new(),
            signatures: Vec::new(),
            tasks: BTreeMap::new(),
            runtime_groups: BTreeMap::new(),
            units: BTreeMap::new(),
            tags: BTreeMap::new(),
            process_image_model: Fact::known(
                ProcessImageModel::ScanStartInScanEndOut,
                crate::fact::FactSource::Default,
            ),
            provenance: Vec::new(),
        }
    }
}

/// A project (`IR_SPEC.md` §4.2).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Project {
    /// Vendor.
    pub vendor: Vendor,
    /// Engineering version (informational; presentation).
    pub engineering_version: Fact<String>,
    /// Installed products (presentation).
    pub installed_products: Vec<String>,
    /// Devices by SIK.
    pub devices: BTreeMap<Sik, Device>,
    /// The confirmed safety-function mapping version, if any (an analysis input, not part of
    /// `project.sem`; `DESIGN_NOTES.md` D-17).
    pub safety_function_map_ref: Option<Sha256Digest>,
}

impl Project {
    /// An empty project.
    pub fn new(vendor: Vendor) -> Self {
        Self {
            vendor,
            engineering_version: Fact::not_recorded(),
            installed_products: Vec::new(),
            devices: BTreeMap::new(),
            safety_function_map_ref: None,
        }
    }
}
