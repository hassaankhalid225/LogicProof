//! Task model, F-runtime groups and the tasks that can execute each POU (`IR_SPEC.md` §4.4,
//! §4.5; `ANALYSIS_SPEC.md` §a.2, §a.3; PRD FR-018; `DESIGN_NOTES.md` LM-08..LM-10).
//!
//! - Every OB is a task rooted at the OB. Its kind comes from the exported `SecondaryType`
//!   attribute when present (values observed in public exports: `ProgramCycle`,
//!   `CyclicInterrupt`, `Startup`; the mapping to task kinds is general knowledge,
//!   UNVERIFIED, so the facts are `inferred`). Priorities are recorded only when exported
//!   (`PriorityNumber`, attribute name UNVERIFIED) and never used to prune (A-01).
//! - F-runtime groups are not in block exports (research/08 §1.4). Unless the user or agent
//!   names them ([`ModelHints`]), every F-code block that no other F-block calls is the
//!   inferred main block of its own group (IR §4.4 unknown rule), each its own task (A-03).
//! - A call of an F-runtime group's main block is the group's activation: the group runs as
//!   its own task (A-03), so the calling OB's task does not also execute the group's code
//!   (`DESIGN_NOTES.md` LM-17).
//! - Code that no OB or group reaches is put in the pseudo-task `$unscheduled` (it may be
//!   called by an OB missing from the export, A-09), so it still gets cross-task edges —
//!   unless the hints confirm the task model (every OB of the export has a task hint, every
//!   hinted OB and group main block exists). Then such code is *not called* in this version
//!   and is not analysed as executing (`DESIGN_NOTES.md` LM-18).
//! - A context that may call unknown code (Top) may execute every code unit.
//! - Formats that declare their tasks (L5X `Tasks`, `DESIGN_NOTES.md` LM-19) give tasks rooted
//!   at their scheduled programs, with the exported kind, priority, rate and class. F-runtime
//!   groups are a Siemens concept: program, routine and AOI units are never inferred as group
//!   main blocks.

use std::collections::{BTreeMap, BTreeSet};

use lp_ir::{
    Diagnostic, Fact, FactSource, RuntimeGroup, SafetyClass, Severity, Sik, Task, TaskClass,
    TaskKind, Unit, UnitKind,
};

use crate::calls::{CallGraph, is_code};

/// Name of the pseudo-task for code no task or group reaches.
pub const UNSCHEDULED: &str = "$unscheduled";

/// What the user or the export agent states about one OB.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskHint {
    /// Task kind.
    pub kind: Option<TaskKind>,
    /// Priority.
    pub priority: Option<i64>,
    /// The OB runs only at restart (startup). Only a confirmed statement narrows the model.
    pub restart_only: bool,
}

/// An F-runtime group named by the user or agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeGroupHint {
    /// Group id.
    pub id: String,
    /// Name of the main safety block.
    pub main_block: String,
    /// Name of the calling OB, if known.
    pub calling_task: Option<String>,
}

/// Facts the export does not contain (`IR_SPEC.md` §3.2: source `user` or `agent`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelHints {
    /// Who states them.
    pub source: FactSource,
    /// Per OB name.
    pub tasks: BTreeMap<String, TaskHint>,
    /// F-runtime groups; empty = infer.
    pub runtime_groups: Vec<RuntimeGroupHint>,
}

impl Default for ModelHints {
    fn default() -> Self {
        Self {
            source: FactSource::User,
            tasks: BTreeMap::new(),
            runtime_groups: Vec::new(),
        }
    }
}

/// Whether a context is a task or a runtime group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ContextKind {
    /// An OB task.
    Task,
    /// An F-runtime group (its own task, A-03).
    RuntimeGroup,
    /// The `$unscheduled` pseudo-task.
    Unscheduled,
}

impl ContextKind {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::RuntimeGroup => "runtime-group",
            Self::Unscheduled => "unscheduled",
        }
    }
}

/// One execution context (a task or an F-runtime group).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    /// Kind.
    pub kind: ContextKind,
    /// Root units.
    pub roots: BTreeSet<Sik>,
    /// Units it may execute (roots included; every code unit when `may_call_unknown`).
    pub reach: BTreeSet<Sik>,
    /// Units it executes through known calls (roots included): `reach` without the every-code-
    /// unit widening of `may_call_unknown`. A unit in `reach` but not here runs in this context
    /// only if some unknown callee calls it (ADR-0057, holdout3 F-4).
    pub known_reach: BTreeSet<Sik>,
    /// Some reached unit may call unknown code.
    pub may_call_unknown: bool,
}

/// The task model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskModel {
    /// Tasks (OBs and `$unscheduled`), for `Device::tasks`.
    pub tasks: BTreeMap<Sik, Task>,
    /// F-runtime groups, for `Device::runtime_groups`.
    pub runtime_groups: BTreeMap<Sik, RuntimeGroup>,
    /// Every context (tasks and groups) by SIK.
    pub contexts: BTreeMap<Sik, Context>,
    /// FR-018: the contexts that can execute each code unit.
    pub pou_contexts: BTreeMap<Sik, BTreeSet<Sik>>,
    /// Contexts that may call unknown code.
    pub unknown_contexts: BTreeSet<Sik>,
    /// The hints confirm the task model (LM-18): `Ok`, or why not.
    pub confirmed: Result<(), String>,
    /// Code units (not OBs) that no task or F-runtime group executes, with a confirmed task
    /// model (LM-18). They are not analysed as executing; a change inside them is reported
    /// as "not called in this version". Empty when the task model is not confirmed (such
    /// code then runs in `$unscheduled`).
    pub not_called: BTreeSet<Sik>,
    /// Code units in `$unscheduled` of an export that declares its tasks (L5X, LM-20): no
    /// declared task, program main or fault routine, or JSR reaches them. Rockwell is
    /// understood not to execute such code, but that is UNVERIFIED (manuals not read, L-45),
    /// so it stays analysed as possibly executing and lp-graph widens its nodes
    /// (`not-scheduled`): a change in it gives at most `unknown`, never `affected`.
    pub not_scheduled: BTreeSet<Sik>,
    /// Diagnostics.
    pub diagnostics: Vec<Diagnostic>,
}

impl Default for TaskModel {
    fn default() -> Self {
        Self {
            tasks: BTreeMap::new(),
            runtime_groups: BTreeMap::new(),
            contexts: BTreeMap::new(),
            pou_contexts: BTreeMap::new(),
            unknown_contexts: BTreeSet::new(),
            confirmed: Err("not built".to_owned()),
            not_called: BTreeSet::new(),
            not_scheduled: BTreeSet::new(),
            diagnostics: Vec::new(),
        }
    }
}

fn diag(code: &str, severity: Severity, message: String) -> Diagnostic {
    Diagnostic {
        code: code.to_owned(),
        severity,
        message,
        source: None,
    }
}

/// Task kind from a SimaticML `SecondaryType` value. Only the first three values were seen in
/// public exports; the others are general knowledge of TIA OB types (UNVERIFIED).
fn kind_from_secondary_type(v: &str) -> Option<TaskKind> {
    Some(match v {
        "ProgramCycle" => TaskKind::ProgramCycle,
        "CyclicInterrupt" => TaskKind::Cyclic,
        "Startup" => TaskKind::Startup,
        "TimeOfDay"
        | "TimeDelayInterrupt"
        | "HardwareInterrupt"
        | "StatusInterrupt"
        | "UpdateInterrupt"
        | "ProfileInterrupt"
        | "SynchronousCycle"
        | "IsochronousMode"
        | "MotionControlInterpolator"
        | "MotionControlServo" => TaskKind::Event,
        "TimeError"
        | "DiagnosticErrorInterrupt"
        | "PullOrPlugOfModules"
        | "RackOrStationFailure"
        | "ProgrammingError"
        | "IOAccessError" => TaskKind::Error,
        _ => return None,
    })
}

fn ob_task(ob: &Unit, hint: Option<&TaskHint>, source: FactSource) -> Task {
    let mut t = Task::new(ob.name.clone());
    t.provenance.clone_from(&ob.provenance);
    t.roots = Fact::known([ob.sik.clone()].into_iter().collect(), FactSource::Export);
    t.kind = match (
        hint.and_then(|h| h.kind),
        ob.attributes.get("SecondaryType"),
    ) {
        (Some(k), _) => Fact::known(k, source),
        (None, Some(a)) => kind_from_secondary_type(&a.value).map_or_else(
            || Fact::unknown(format!("secondary-type-not-in-table:{}", a.value)),
            |k| Fact::known(k, FactSource::Inferred),
        ),
        (None, None) => Fact::unknown("ob-kind-not-in-export"),
    };
    t.priority = match (
        hint.and_then(|h| h.priority),
        ob.attributes.get("PriorityNumber"),
    ) {
        (Some(p), _) => Fact::known(p, source),
        (None, Some(a)) => a.value.trim().parse::<i64>().map_or_else(
            |_| Fact::unknown(format!("priority-not-an-integer:{}", a.value)),
            |p| Fact::known(p, FactSource::Export),
        ),
        (None, None) => Fact::unknown("not-in-export"),
    };
    t.period_ns = Fact::unknown("not-in-export");
    t.restart_only = hint.is_some_and(|h| h.restart_only);
    t
}

fn code_units(units: &BTreeMap<Sik, Unit>) -> BTreeSet<Sik> {
    units
        .iter()
        .filter(|(_, u)| is_code(u.kind) && u.kind != UnitKind::Ob)
        .map(|(s, _)| s.clone())
        .collect()
}

fn is_safety(u: &Unit) -> bool {
    u.safety.class == SafetyClass::Safety && is_code(u.kind) && u.kind != UnitKind::Ob
}

impl TaskModel {
    /// Builds tasks, F-runtime groups and the per-POU contexts.
    pub fn build(
        device: &Sik,
        units: &BTreeMap<Sik, Unit>,
        calls: &CallGraph,
        hints: &ModelHints,
    ) -> Self {
        Self::build_with_declared(device, units, &BTreeMap::new(), calls, hints)
    }

    /// [`Self::build`] with tasks declared by the export (L5X), keyed by SIK (LM-19).
    pub fn build_with_declared(
        device: &Sik,
        units: &BTreeMap<Sik, Unit>,
        declared: &BTreeMap<Sik, Task>,
        calls: &CallGraph,
        hints: &ModelHints,
    ) -> Self {
        let mut m = Self::default();
        let all_code = code_units(units);
        let by_name: BTreeMap<&str, &Sik> = units
            .iter()
            .filter(|(_, u)| is_code(u.kind))
            .map(|(s, u)| (u.name.as_str(), s))
            .collect();

        // Tasks: one per OB.
        for (sik, u) in units.iter().filter(|(_, u)| u.kind == UnitKind::Ob) {
            let task = ob_task(u, hints.tasks.get(&u.name), hints.source);
            if task.kind.value().is_none() {
                m.diagnostics.push(diag(
                    "model.task-kind-unknown",
                    Severity::Info,
                    format!(
                        "kind of OB {} is not in the export; treated as a cyclic task that may \
                         preempt and be preempted by every other task (A-01)",
                        u.name
                    ),
                ));
            }
            let tsik = Sik::task(device, &u.name);
            m.add_context(
                tsik.clone(),
                ContextKind::Task,
                [sik.clone()].into(),
                calls,
                &all_code,
            );
            m.tasks.insert(tsik, task);
        }
        for name in hints.tasks.keys() {
            if !units
                .values()
                .any(|u| u.kind == UnitKind::Ob && &u.name == name)
            {
                m.diagnostics.push(diag(
                    "model.hint-unknown-ob",
                    Severity::Warning,
                    format!("task hint for {name}: no OB with this name"),
                ));
            }
        }

        m.declared_tasks(units, declared, calls, &all_code);

        // F-runtime groups.
        m.runtime_groups(device, units, calls, hints, &by_name, &all_code);

        m.assign_classes(units);

        m.cut_group_entries(calls, &all_code);

        m.confirmed = m.confirmation(device, units, hints);

        m.unscheduled(device, &all_code, calls, !declared.is_empty());

        for (ctx, c) in &m.contexts {
            if c.may_call_unknown {
                m.unknown_contexts.insert(ctx.clone());
            }
            for u in &c.reach {
                m.pou_contexts
                    .entry(u.clone())
                    .or_default()
                    .insert(ctx.clone());
            }
        }
        for scc in &calls.recursive {
            m.diagnostics.push(diag(
                "model.recursion",
                Severity::Warning,
                format!(
                    "call cycle (IR-11; analysed context-insensitively): {}",
                    scc.iter().map(Sik::as_str).collect::<Vec<_>>().join(", ")
                ),
            ));
        }
        m
    }

    /// Declared tasks (LM-19): rooted at their scheduled programs. A task whose program list
    /// is not known may run every program; a scheduled program that is not in the export is
    /// reported (its code is unknown to this analysis).
    fn declared_tasks(
        &mut self,
        units: &BTreeMap<Sik, Unit>,
        declared: &BTreeMap<Sik, Task>,
        calls: &CallGraph,
        all_code: &BTreeSet<Sik>,
    ) {
        let programs: BTreeSet<Sik> = units
            .iter()
            .filter(|(_, u)| u.kind == UnitKind::Program)
            .map(|(s, _)| s.clone())
            .collect();
        for (tsik, t) in declared {
            let roots: BTreeSet<Sik> = if let Some(r) = t.roots.value() {
                for missing in r.iter().filter(|s| !units.contains_key(*s)) {
                    self.diagnostics.push(diag(
                        "model.task-program-missing",
                        Severity::Warning,
                        format!(
                            "task {} schedules {}, which is not in the export",
                            t.name,
                            missing.as_str()
                        ),
                    ));
                }
                r.iter()
                    .filter(|s| units.contains_key(*s))
                    .cloned()
                    .collect()
            } else {
                self.diagnostics.push(diag(
                    "model.task-roots-unknown",
                    Severity::Warning,
                    format!(
                        "the programs of task {} are not known; it may run every program",
                        t.name
                    ),
                ));
                programs.clone()
            };
            self.add_context(tsik.clone(), ContextKind::Task, roots, calls, all_code);
            self.tasks.insert(tsik.clone(), t.clone());
        }
    }

    /// Task classes (after groups: a task that reaches safety code is a safety task, §4.5).
    /// A class the export states (L5X `Class`) is kept; a standard task that reaches safety
    /// code is reported.
    fn assign_classes(&mut self, units: &BTreeMap<Sik, Unit>) {
        let mut reports = Vec::new();
        let classes: Vec<(Sik, Fact<TaskClass>)> = self
            .tasks
            .iter()
            .map(|(t, task)| {
                let c = &self.contexts[t];
                // Safety code reached only through unknown code does not make the task a
                // safety task: the class is then unknown (below), never inferred from a
                // possibility (ADR-0057, holdout3 F-4).
                let safety = c
                    .known_reach
                    .iter()
                    .filter_map(|s| units.get(s))
                    .any(is_safety);
                if let Fact::Known {
                    value,
                    source: FactSource::Export,
                    ..
                } = &task.class
                {
                    if safety && !c.may_call_unknown && *value == TaskClass::Standard {
                        reports.push(diag(
                            "model.standard-task-runs-safety-code",
                            Severity::Warning,
                            format!(
                                "task {} has Class=Standard in the export but reaches \
                                 safety-class code",
                                task.name
                            ),
                        ));
                    }
                    return (t.clone(), task.class.clone());
                }
                let class = if safety {
                    Fact::known(TaskClass::Safety, FactSource::Inferred)
                } else if c.may_call_unknown {
                    Fact::unknown("may-call-unknown-code")
                } else {
                    Fact::known(TaskClass::Standard, FactSource::Inferred)
                };
                (t.clone(), class)
            })
            .collect();
        for (t, c) in classes {
            if let Some(task) = self.tasks.get_mut(&t) {
                task.class = c;
            }
        }
        self.diagnostics.extend(reports);
    }

    /// LM-17: a call of an F-runtime group's main block is the group's activation (A-03: the
    /// group is its own task "even if it is called from a standard OB"). The task of an OB that
    /// calls a main block therefore does not execute the group's code; the group context does.
    /// Without this cut the group's code ran in two contexts, and the cross-task edges between
    /// its own ops in those contexts ignored the kills inside the group (A-08; finding F-4).
    /// The call op of the OB still links to the main block (parameters, implicit globals), and
    /// the OB task and the group still get cross-task edges for every shared location (A-01).
    fn cut_group_entries(&mut self, calls: &CallGraph, all_code: &BTreeSet<Sik>) {
        let mains: BTreeSet<Sik> = self
            .runtime_groups
            .values()
            .filter_map(|g| g.main_block.value().cloned())
            .collect();
        if mains.is_empty() {
            return;
        }
        let mut cut: Vec<String> = Vec::new();
        for (sik, c) in &mut self.contexts {
            if c.kind != ContextKind::Task || c.roots.iter().any(|r| mains.contains(r)) {
                continue;
            }
            let (mut reach, unknown) = calls.reach_until(c.roots.iter(), &mains);
            let known_reach = reach.clone();
            if unknown {
                // Unknown code may call anything, including a main block (LM-10).
                reach.extend(all_code.iter().cloned());
            }
            c.known_reach = known_reach;
            if reach != c.reach {
                let entered: Vec<&str> = mains
                    .iter()
                    .filter(|m| c.reach.contains(*m) && !reach.contains(*m))
                    .map(Sik::as_str)
                    .collect();
                if !entered.is_empty() {
                    cut.push(format!("{} -> {}", sik.as_str(), entered.join(" ")));
                }
                c.reach = reach;
                c.may_call_unknown = unknown;
            }
        }
        if !cut.is_empty() {
            self.diagnostics.push(diag(
                "model.rtg-activation",
                Severity::Info,
                format!(
                    "calls of F-runtime group main blocks are group activations: the group \
                     runs as its own task (A-03), not inside the calling task: {}",
                    cut.join(", ")
                ),
            ));
        }
    }

    /// LM-18: whether the hints confirm the task model, so that code no OB or group reaches
    /// can be treated as not called. Requires: at least one OB, a task hint for every OB of the
    /// export, every hinted OB present, and every hinted F-runtime group resolved (main
    /// block and, if given, calling OB present). Anything else keeps `$unscheduled`.
    fn confirmation(
        &self,
        device: &Sik,
        units: &BTreeMap<Sik, Unit>,
        hints: &ModelHints,
    ) -> Result<(), String> {
        if self.tasks.is_empty() {
            return Err("no OB in the export".to_owned());
        }
        if hints.tasks.is_empty() {
            return Err("no task hints".to_owned());
        }
        let obs: BTreeSet<&str> = units
            .values()
            .filter(|u| u.kind == UnitKind::Ob)
            .map(|u| u.name.as_str())
            .collect();
        if let Some(ob) = obs.iter().find(|o| !hints.tasks.contains_key(**o)) {
            return Err(format!("OB {ob} has no task hint"));
        }
        if let Some(h) = hints.tasks.keys().find(|h| !obs.contains(h.as_str())) {
            return Err(format!("hinted OB {h} is not in the export"));
        }
        for g in &hints.runtime_groups {
            let main_ok = units
                .values()
                .any(|u| is_code(u.kind) && u.name == g.main_block);
            if !main_ok {
                return Err(format!(
                    "F-runtime group {}: main block {} is not in the export",
                    g.id, g.main_block
                ));
            }
            if let Some(t) = &g.calling_task
                && !self.tasks.contains_key(&Sik::task(device, t))
            {
                return Err(format!(
                    "F-runtime group {}: calling OB {t} is not in the export",
                    g.id
                ));
            }
        }
        Ok(())
    }

    /// Code no context reaches goes into the pseudo-task `$unscheduled`.
    fn unscheduled(
        &mut self,
        device: &Sik,
        all_code: &BTreeSet<Sik>,
        calls: &CallGraph,
        declared_tasks: bool,
    ) {
        // Code no context reaches.
        let reached: BTreeSet<Sik> = self
            .contexts
            .values()
            .flat_map(|c| c.reach.iter().cloned())
            .collect();
        let unreached: BTreeSet<Sik> = all_code.difference(&reached).cloned().collect();
        if !unreached.is_empty() && self.confirmed.is_ok() {
            // LM-18: with a confirmed task model, code no OB or group reaches never runs.
            self.diagnostics.push(diag(
                "model.not-called",
                Severity::Info,
                format!(
                    "{} code unit(s) are not called from any OB or F-runtime group in this \
                     version (task model confirmed by the hints); they are not analysed as \
                     executing: {}",
                    unreached.len(),
                    unreached
                        .iter()
                        .map(Sik::as_str)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ));
            self.not_called = unreached;
            return;
        }
        if self.tasks.is_empty() {
            self.diagnostics.push(diag(
                "model.no-tasks",
                Severity::Warning,
                "no OB in the export: no task is known; all code is put in the pseudo-task \
                 $unscheduled"
                    .to_owned(),
            ));
        }
        if !unreached.is_empty() && declared_tasks {
            // LM-20: the export declares its tasks, so no task is missing from it; the code
            // runs only if the vendor executes unreached code. Conservatively analysed as
            // executing, but widened (holdout2 F-4).
            self.diagnostics.push(diag(
                "model.not-scheduled",
                Severity::Warning,
                format!(
                    "{} code unit(s) are not reached from any task declared in the export \
                     (no scheduled program, main or fault routine, or JSR reaches them); \
                     whether they execute is UNVERIFIED, so they are analysed in \
                     {UNSCHEDULED} and a change in them gives at most unknown: {}",
                    unreached.len(),
                    unreached
                        .iter()
                        .map(Sik::as_str)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ));
            self.not_scheduled.clone_from(&unreached);
        }
        if !unreached.is_empty() {
            let tsik = Sik::task(device, UNSCHEDULED);
            self.diagnostics.push(diag(
                "model.unscheduled",
                Severity::Warning,
                format!(
                    "{} code unit(s) are not reached from any OB or F-runtime group (an OB may \
                     be missing from the export); they form the pseudo-task {UNSCHEDULED}: {}",
                    unreached.len(),
                    unreached
                        .iter()
                        .map(Sik::as_str)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ));
            let mut task = Task::new(UNSCHEDULED);
            task.kind = Fact::unknown("unscheduled-code");
            task.priority = Fact::unknown("unscheduled-code");
            task.period_ns = Fact::unknown("unscheduled-code");
            task.roots = Fact::known(unreached.clone(), FactSource::Inferred);
            task.class = Fact::unknown("unscheduled-code");
            self.add_context(
                tsik.clone(),
                ContextKind::Unscheduled,
                unreached,
                calls,
                all_code,
            );
            self.tasks.insert(tsik, task);
        }
    }

    fn add_context(
        &mut self,
        sik: Sik,
        kind: ContextKind,
        roots: BTreeSet<Sik>,
        calls: &CallGraph,
        all_code: &BTreeSet<Sik>,
    ) {
        let (mut reach, unknown) = calls.reach(roots.iter());
        let known_reach = reach.clone();
        if unknown {
            reach.extend(all_code.iter().cloned());
        }
        self.contexts.insert(
            sik,
            Context {
                kind,
                roots,
                reach,
                known_reach,
                may_call_unknown: unknown,
            },
        );
    }

    fn runtime_groups(
        &mut self,
        device: &Sik,
        units: &BTreeMap<Sik, Unit>,
        calls: &CallGraph,
        hints: &ModelHints,
        by_name: &BTreeMap<&str, &Sik>,
        all_code: &BTreeSet<Sik>,
    ) {
        let safety: BTreeSet<&Sik> = units
            .iter()
            .filter(|(_, u)| is_safety(u))
            .map(|(s, _)| s)
            .collect();
        // Candidate roots: F-code blocks that no other F-block calls (IR §4.4). Logix
        // programs, routines and AOIs are not F-blocks: their safety task is declared (LM-19).
        let candidates: Vec<&Sik> = safety
            .iter()
            .copied()
            .filter(|s| {
                !units.get(*s).is_some_and(|u| {
                    matches!(
                        u.kind,
                        UnitKind::Program | UnitKind::Routine | UnitKind::Aoi
                    )
                })
            })
            .filter(|s| {
                !calls
                    .callers
                    .get(*s)
                    .is_some_and(|cs| cs.iter().any(|c| c != *s && safety.contains(c)))
            })
            .collect();
        let mut groups: Vec<(String, Sik, Fact<Sik>, FactSource)> = Vec::new();
        let mut covered: BTreeSet<Sik> = BTreeSet::new();
        // IR §4.4: candidate roots stand in for an unknown main block. When the hints name the
        // groups (and every named main block exists), an F-block that no task reaches is not
        // a candidate: a group's main block is activated from its calling OB (TIA inserts that
        // call; general knowledge, UNVERIFIED), so an uncalled F-block is uncalled code
        // (LM-18; finding F-2). An F-block that an OB reaches stays a candidate.
        let hinted = !hints.runtime_groups.is_empty()
            && hints
                .runtime_groups
                .iter()
                .all(|h| by_name.contains_key(h.main_block.as_str()));
        for h in &hints.runtime_groups {
            let Some(main) = by_name.get(h.main_block.as_str()) else {
                self.diagnostics.push(diag(
                    "model.hint-unknown-block",
                    Severity::Warning,
                    format!(
                        "F-runtime group {}: main block {} is not in the export",
                        h.id, h.main_block
                    ),
                ));
                continue;
            };
            let calling = match &h.calling_task {
                Some(t) if self.tasks.contains_key(&Sik::task(device, t)) => {
                    Fact::known(Sik::task(device, t), hints.source)
                }
                Some(t) => Fact::unknown(format!("hinted-task-not-in-export:{t}")),
                None => Fact::unknown("not-stated"),
            };
            covered.extend(calls.reach([*main]).0);
            groups.push((h.id.clone(), (*main).clone(), calling, hints.source));
        }
        for root in candidates {
            if covered.contains(root) {
                continue;
            }
            if hinted
                && !self
                    .contexts
                    .values()
                    .any(|c| c.kind == ContextKind::Task && c.reach.contains(root))
            {
                continue;
            }
            let name = units.get(root).map_or("", |u| u.name.as_str());
            let calling: Vec<&Sik> = self
                .contexts
                .iter()
                .filter(|(_, c)| c.kind == ContextKind::Task && c.reach.contains(root))
                .map(|(s, _)| s)
                .collect();
            let calling = match calling.as_slice() {
                [one] => Fact::known((*one).clone(), FactSource::Inferred),
                [] => Fact::unknown("no-calling-ob-in-export"),
                many => Fact::unknown(format!(
                    "called-from-several-tasks:{}",
                    many.iter()
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(",")
                )),
            };
            self.diagnostics.push(diag(
                "model.rtg-inferred",
                Severity::Warning,
                format!(
                    "F-runtime group {name}: main block {} inferred (an F-block no other \
                     F-block calls; F-runtime groups are not in block exports); confirm it",
                    root.as_str()
                ),
            ));
            groups.push((name.to_owned(), root.clone(), calling, FactSource::Inferred));
        }
        for (id, main, calling, source) in groups {
            self.add_group(device, units, calls, all_code, &id, &main, calling, source);
        }
        self.standard_callers(units, calls, &safety);
    }

    #[allow(clippy::too_many_arguments, reason = "one group's facts")]
    fn add_group(
        &mut self,
        device: &Sik,
        units: &BTreeMap<Sik, Unit>,
        calls: &CallGraph,
        all_code: &BTreeSet<Sik>,
        id: &str,
        main: &Sik,
        calling: Fact<Sik>,
        source: FactSource,
    ) {
        let gsik = Sik::runtime_group(device, id);
        let mut g = RuntimeGroup::new(id);
        g.main_block = Fact::known(main.clone(), source);
        g.calling_task = calling;
        g.cycle_time_ns = Fact::unknown("not-in-export");
        g.f_monitoring_time_ns = Fact::unknown("not-in-export");
        g.group_signature = Fact::unknown("not-in-export");
        if let Some(u) = units.get(main) {
            g.provenance.clone_from(&u.provenance);
        }
        self.add_context(
            gsik.clone(),
            ContextKind::RuntimeGroup,
            [main.clone()].into(),
            calls,
            all_code,
        );
        let c = &self.contexts[&gsik];
        g.members.clone_from(&c.reach);
        if c.may_call_unknown {
            self.diagnostics.push(diag(
                "model.rtg-calls-unknown",
                Severity::Warning,
                format!(
                    "F-runtime group {id} may call unknown code; every code unit is a \
                     possible member"
                ),
            ));
        }
        let standard: Vec<&str> = c
            .reach
            .iter()
            .filter(|s| units.get(*s).is_some_and(|u| !is_safety(u)))
            .map(Sik::as_str)
            .collect();
        if !standard.is_empty() && !c.may_call_unknown {
            self.diagnostics.push(diag(
                "model.rtg-reaches-non-f-code",
                Severity::Warning,
                format!(
                    "F-runtime group {id} reaches units not classified as F-code: {}",
                    standard.join(", ")
                ),
            ));
        }
        if self.runtime_groups.insert(gsik, g).is_some() {
            self.diagnostics.push(diag(
                "model.rtg-duplicate-id",
                Severity::Blocking,
                format!("two F-runtime groups have the id {id}"),
            ));
        }
    }

    /// F-blocks called from standard code other than an OB.
    fn standard_callers(
        &mut self,
        units: &BTreeMap<Sik, Unit>,
        calls: &CallGraph,
        safety: &BTreeSet<&Sik>,
    ) {
        for s in safety {
            let std_callers: Vec<&str> = calls
                .callers
                .get(*s)
                .into_iter()
                .flatten()
                .filter(|c| {
                    units
                        .get(*c)
                        .is_some_and(|u| !is_safety(u) && u.kind != UnitKind::Ob)
                })
                .map(Sik::as_str)
                .collect();
            if !std_callers.is_empty() {
                self.diagnostics.push(diag(
                    "model.f-block-called-from-standard",
                    Severity::Warning,
                    format!(
                        "F-block {} is called from units not classified as F-code: {}",
                        s.as_str(),
                        std_callers.join(", ")
                    ),
                ));
            }
        }
    }
}
