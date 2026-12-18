//! The checks of rule set `logicproof.safety-rules` (RULES.md). Everything here reads the
//! new version only: its project model, its context-insensitive ScanDG (an over-approximation
//! of every instance-sensitive slice, AN-03, so a rule never misses a dependence that `is`
//! would show), its safety boundary and, for RC-04, the change records mapped to its nodes.
//! The checks only flag; nothing here is an input to a verdict.

use std::collections::{BTreeMap, BTreeSet};

use lp_graph::{ExtClass, NodeKind, ScanDg};
use lp_ir::{Location, Root};
use lp_model::ProjectModel;
use lp_safety::boundary::{Access, Boundary};
use lp_safety::class::ClassRule;
use lp_safety::hints::ExternalAccessHint;
use lp_safety::refs::{Resolver, overlaps};
use lp_slice::{Criterion, CriterionKind, Direction, Seed, Tier, WitnessTree};

use crate::names;
use crate::report::{Finding, OpLoc, RuleReport, RuleResult, Status};
use crate::set::{RuleDef, RuleSet};

/// At most this many "not checked" entries are listed per rule; the rest are counted.
pub const MAX_NOT_CHECKED: usize = 50;

/// One confirmed safety function of the new version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionInput {
    /// Function id.
    pub id: String,
    /// Output locations in the new version, or why they do not resolve.
    pub outputs: Result<Vec<Location>, String>,
}

/// A change record that changes a timer preset (lp-diff category `timer-preset`), with its
/// seed nodes in the new version's graph (RC-04).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimerChange {
    /// Change record id.
    pub id: String,
    /// Element label.
    pub element: String,
    /// Old and new value, when the record has them.
    pub values: Option<(String, String)>,
    /// Seed nodes in the new version's graph.
    pub nodes: Vec<u32>,
}

/// What the checks read.
#[derive(Debug, Clone, Copy)]
pub struct Input<'a> {
    /// The new version's project model.
    pub model: &'a ProjectModel,
    /// The new version's ScanDG, mode `ci`, built with the function outputs interned.
    pub graph: &'a ScanDg,
    /// The new version's safety boundary (with the same hints as the analysis).
    pub boundary: &'a Boundary,
    /// Confirmed functions, sorted by id.
    pub functions: &'a [FunctionInput],
    /// HMI / communication writability stated in the hints file, if any (RC-01).
    pub external: Option<&'a ExternalAccessHint>,
    /// Timer-preset changes, or `None` when no change set is available (RC-04 not checked).
    pub timer_changes: Option<&'a [TimerChange]>,
}

/// The backward slice of one function.
struct FnSlice {
    id: String,
    seeds: Vec<Seed>,
    best: Vec<Option<Tier>>,
}

impl FnSlice {
    fn contains(&self, n: u32) -> bool {
        self.best.get(n as usize).is_some_and(Option::is_some)
    }
}

/// A finding that still needs its explanation path (function index, start node).
struct Pending {
    finding: Finding,
    path_from: Option<(usize, u32)>,
    /// Writability text for the first hop when it is an `Ext` node whose writability the
    /// export does not state but the hints file does (holdout3 O-1, ADR-0057): the graph
    /// labels such a hop "(writability unknown)", which contradicted the finding's evidence.
    ext_writable: Option<&'static str>,
}

/// The suffix lp-graph gives an `Ext` hop whose writability the export does not state.
const EXT_UNKNOWN_SUFFIX: &str = "(writability unknown)";

/// Lists entries, capped at [`MAX_NOT_CHECKED`] plus a count of the rest.
fn capped(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v.dedup();
    if v.len() > MAX_NOT_CHECKED {
        let rest = v.len() - MAX_NOT_CHECKED;
        v.truncate(MAX_NOT_CHECKED);
        v.push(format!("... and {rest} more"));
    }
    v
}

struct Ctx<'a> {
    set: &'a RuleSet,
    input: Input<'a>,
    resolver: Resolver<'a>,
    slices: Vec<FnSlice>,
    /// Functions whose outputs do not resolve: "id: reason".
    unresolved: Vec<String>,
    /// First frame of each unit (for source references of an op).
    frame_of_unit: BTreeMap<String, u32>,
}

impl<'a> Ctx<'a> {
    fn new(set: &'a RuleSet, input: Input<'a>) -> Self {
        let g = input.graph;
        let mut slices = Vec::new();
        let mut unresolved = Vec::new();
        for f in input.functions {
            match &f.outputs {
                Ok(locs) => {
                    let c = Criterion {
                        id: f.id.clone(),
                        locations: locs.clone(),
                        kind: CriterionKind::SafetyOutput,
                    };
                    let s = lp_slice::seeds(g, &c);
                    let best = lp_slice::tiers(g, &s.seeds, Direction::Backward);
                    slices.push(FnSlice {
                        id: f.id.clone(),
                        seeds: s.seeds,
                        best,
                    });
                }
                Err(e) => unresolved.push(format!("{}: outputs do not resolve ({e})", f.id)),
            }
        }
        let mut frame_of_unit = BTreeMap::new();
        for (i, fr) in g.frames().iter().enumerate() {
            if let Ok(i) = u32::try_from(i) {
                frame_of_unit
                    .entry(fr.unit.as_str().to_owned())
                    .or_insert(i);
            }
        }
        Self {
            set,
            input,
            resolver: Resolver::new(input.model),
            slices,
            unresolved,
            frame_of_unit,
        }
    }

    fn def(&self, id: &str) -> &'a RuleDef {
        // RuleSet::parse guarantees every rule of RULE_IDS.
        self.set.rule(id).unwrap_or_else(|| &self.set.rules[0])
    }

    fn finding(&self, id: &str, function: Option<&str>, location: String) -> Finding {
        let d = self.def(id);
        Finding {
            id: String::new(),
            rule: d.id.clone(),
            rule_version: d.version,
            severity: d.severity,
            blocking: d.blocking,
            function: function.map(str::to_owned),
            location,
            op: None,
            source: Vec::new(),
            change: None,
            path: Vec::new(),
            path_widened: false,
            evidence: BTreeMap::new(),
            message: String::new(),
        }
    }

    fn result(
        &self,
        id: &str,
        status: Status,
        reason: String,
        not_checked: Vec<String>,
    ) -> RuleResult {
        let d = self.def(id);
        RuleResult {
            id: d.id.clone(),
            version: d.version,
            name: d.name.clone(),
            status,
            reason,
            not_checked: capped(not_checked),
        }
    }

    /// Status of a path-based rule from the functions alone.
    fn path_status(&self) -> Option<(Status, String)> {
        if self.slices.is_empty() {
            return Some((
                Status::NotChecked,
                "no confirmed safety function with outputs that resolve in the new version"
                    .to_owned(),
            ));
        }
        if self.unresolved.is_empty() {
            None
        } else {
            Some((
                Status::Partial,
                "some confirmed functions have outputs that do not resolve".to_owned(),
            ))
        }
    }

    fn unit_name(&self, unit: &str) -> String {
        if let Some(f) = self.frame_of_unit.get(unit)
            && let Some(fr) = self.input.graph.frames().get(*f as usize)
        {
            return fr.unit_name.clone();
        }
        self.input
            .model
            .project
            .devices
            .get(&self.input.model.device)
            .and_then(|d| d.units.iter().find(|(s, _)| s.as_str() == unit))
            .map_or_else(|| unit.to_owned(), |(_, u)| u.name.clone())
    }

    /// The op of a code node, with its source references.
    fn op_of_node(&self, n: u32) -> Option<(OpLoc, Vec<String>)> {
        let g = self.input.graph;
        let op = g.op_ref(n)?;
        let unit_name = g
            .frame_of(n)
            .map(|f| f.unit_name.clone())
            .unwrap_or_default();
        let src = self.op_source(op.unit.as_str(), op.net, op.op);
        Some((
            OpLoc {
                unit: op.unit.as_str().to_owned(),
                unit_name,
                network: op.net,
                op: op.op,
            },
            src,
        ))
    }

    /// Source references of op `(unit, net, op)` from its node in the unit's first frame.
    fn op_source(&self, unit: &str, net: u32, op: u32) -> Vec<String> {
        let g = self.input.graph;
        let Some(&frame) = self.frame_of_unit.get(unit) else {
            return Vec::new();
        };
        [
            NodeKind::Op { frame, net, op },
            NodeKind::Br { frame, net, op },
        ]
        .iter()
        .find_map(|k| g.find(k))
        .and_then(|n| g.node(n))
        .map(|x| x.source().to_vec())
        .unwrap_or_default()
    }

    fn op_of_access(&self, a: &Access) -> (OpLoc, Vec<String>) {
        let unit = a.unit.as_str().to_owned();
        (
            OpLoc {
                unit_name: self.unit_name(&unit),
                network: a.network,
                op: a.index,
                unit: unit.clone(),
            },
            self.op_source(&unit, a.network, a.index),
        )
    }

    /// The reference text of a location; a member of the merged instances of an FB type
    /// (`ci` graph) as `<member> (any instance of <FB>)`.
    fn display(&self, loc: &Location) -> String {
        let raw = self.resolver.display_or_fmt(loc);
        if let Root::InstT { fb } = &loc.root
            && let Some(i) = raw.find(").")
        {
            let member = raw.get(i + 2..).unwrap_or_default();
            return format!("{member} (any instance of {})", self.unit_name(fb.as_str()));
        }
        raw
    }

    /// The writers declared in the hints file: the plain `writable` list, then the `entries`
    /// of hints schema 2 with their channel and source (ADR-0054). References that do not
    /// resolve are listed in `not_checked`.
    fn declared_writers(
        &self,
        not_checked: &mut Vec<String>,
    ) -> Vec<(Location, Option<&'a lp_safety::ExternalWriter>)> {
        let mut user = Vec::new();
        let Some(x) = self.input.external else {
            return user;
        };
        let plain = x
            .writable
            .iter()
            .enumerate()
            .map(|(i, r)| (format!("writable[{i}]"), r.as_str(), None));
        let entries = x
            .entries
            .iter()
            .enumerate()
            .map(|(i, e)| (format!("entries[{i}]"), e.reference.as_str(), Some(e)));
        for (at, r, entry) in plain.chain(entries) {
            match self.resolver.resolve_text(r) {
                Ok(res) => user.push((res.location, entry)),
                Err(e) => not_checked.push(format!(
                    "hints external_access.{at} {r}: does not resolve ({})",
                    e.message()
                )),
            }
        }
        user
    }

    // ---------------------------------------------------------------- RC-01

    fn rc01(&self, out: &mut Vec<Pending>) -> RuleResult {
        let id = "RC-01";
        let g = self.input.graph;
        let mut not_checked = self.unresolved.clone();
        let user = self.declared_writers(&mut not_checked);
        let complete = self.input.external.is_some_and(|x| x.complete);
        let mut unknown = Vec::new();
        let mut export_facts = false;
        for (l, key) in g.locs().iter() {
            if key.frame.is_some() {
                continue;
            }
            let loc = &key.loc;
            let ext = g.locs().info(l).map_or(ExtClass::Unknown, |i| i.ext);
            export_facts |= ext == ExtClass::Writable;
            let declared = user.iter().find(|(u, _)| overlaps(u, loc));
            let source = if declared.is_some() {
                "hints external_access (stated by a person)"
            } else if ext == ExtClass::Writable {
                "export attribute (e.g. L5X ExternalAccess=\"Read/Write\"; its meaning is \
                 UNVERIFIED)"
            } else if ext == ExtClass::Unknown && !complete {
                ""
            } else {
                continue;
            };
            // Where an external write enters: the Ext node (A-07), else the reads of the
            // location (a location the export calls not writable, listed in the hints).
            let starts: Vec<u32> = match g.find(&NodeKind::Ext(l)) {
                Some(e) => vec![e],
                None => g.uses_of(l).to_vec(),
            };
            for (fi, s) in self.slices.iter().enumerate() {
                let Some(&n) = starts.iter().find(|n| s.contains(**n)) else {
                    continue;
                };
                let name = self.display(loc);
                if source.is_empty() {
                    unknown.push(format!("{name} (writability unknown)"));
                    continue;
                }
                let mut f = self.finding(id, Some(&s.id), name);
                f.evidence.insert("writable".to_owned(), source.to_owned());
                if let Some((_, Some(e))) = declared {
                    f.evidence
                        .insert("channel".to_owned(), e.channel.as_str().to_owned());
                    if let Some(src) = &e.source {
                        f.evidence.insert("declared-in".to_owned(), src.clone());
                    }
                }
                f.message = format!(
                    "{} can be written from outside the PLC (HMI, SCADA or a communication \
                     partner) and reaches an output of {} (ANALYSIS_SPEC A-07: an external \
                     write may happen at any time)",
                    f.location, s.id
                );
                out.push(Pending {
                    finding: f,
                    path_from: Some((fi, n)),
                    ext_writable: (declared.is_some() && ext == ExtClass::Unknown)
                        .then_some("(writable: hints external_access)"),
                });
            }
        }
        let any_fact = self.input.external.is_some() || export_facts;
        let (status, reason) = if let Some(x) = self
            .path_status()
            .filter(|(st, _)| *st == Status::NotChecked)
        {
            x
        } else if !unknown.is_empty() && !any_fact {
            (
                Status::NotChecked,
                "no writability facts: neither the export nor the hints file states which \
                 locations an HMI or communication partner can write; add external_access to \
                 the hints file"
                    .to_owned(),
            )
        } else if !unknown.is_empty() || !not_checked.is_empty() {
            (
                Status::Partial,
                "some locations on safety paths have unknown writability, or some functions or \
                 hint entries do not resolve"
                    .to_owned(),
            )
        } else {
            (Status::Checked, String::new())
        };
        not_checked.extend(unknown);
        self.result(id, status, reason, not_checked)
    }

    // ---------------------------------------------------------------- RC-02

    /// The text of a location's declaration comment (tags and top-level DB members).
    fn comment(&self, loc: &Location) -> String {
        let Some(dev) = self
            .input
            .model
            .project
            .devices
            .get(&self.input.model.device)
        else {
            return String::new();
        };
        let decl = match &loc.root {
            Root::Decl { sik } => dev.tags.get(sik),
            Root::Db { sik } => {
                let field = loc.path.first().and_then(|s| match s {
                    lp_ir::Sel::Field(f) => Some(f.as_str()),
                    _ => None,
                });
                dev.units
                    .get(sik)
                    .and_then(|u| field.and_then(|f| u.interface.iter().find(|d| d.name == f)))
            }
            _ => None,
        };
        decl.map(|d| d.comment.0.values().cloned().collect::<Vec<_>>().join(" "))
            .unwrap_or_default()
    }

    fn rc02(&self, out: &mut Vec<Pending>) -> RuleResult {
        let id = "RC-02";
        let g = self.input.graph;
        let d = self.def(id);
        for (l, key) in g.locs().iter() {
            if key.frame.is_some() {
                continue;
            }
            let loc = &key.loc;
            let name = self.display(loc);
            let (matched, field) = match names::matches(&name, &d.name_stems, &d.name_tokens) {
                Some(m) => (m, "name"),
                None => match names::matches(&self.comment(loc), &d.name_stems, &d.name_tokens) {
                    Some(m) => (m, "comment"),
                    None => continue,
                },
            };
            let writers: Vec<u32> = g
                .defs_of(l)
                .iter()
                .copied()
                .filter(|n| g.frame_of(*n).is_some_and(|f| !f.f_unit))
                .collect();
            for (fi, s) in self.slices.iter().enumerate() {
                let mut seen_ops = BTreeSet::new();
                for &w in &writers {
                    if !s.contains(w) {
                        continue;
                    }
                    let Some((op, src)) = self.op_of_node(w) else {
                        continue;
                    };
                    if !seen_ops.insert(op.clone()) {
                        continue;
                    }
                    let mut f = self.finding(id, Some(&s.id), name.clone());
                    f.evidence.insert(
                        "matched".to_owned(),
                        format!("{field} token {:?} (entry {})", matched.0, matched.1),
                    );
                    f.message = format!(
                        "{name} looks like a bypass, muting or override signal (its {field} \
                         matches {}) and is written in standard code ({}), on a path to an \
                         output of {}",
                        matched.1, op.unit_name, s.id
                    );
                    f.op = Some(op);
                    f.source = src;
                    out.push(Pending {
                        finding: f,
                        path_from: Some((fi, w)),
                        ext_writable: None,
                    });
                }
            }
        }
        let (status, reason) = self
            .path_status()
            .unwrap_or((Status::Checked, String::new()));
        self.result(id, status, reason, self.unresolved.clone())
    }

    // ---------------------------------------------------------------- RC-03

    fn rc03(&self, out: &mut Vec<Pending>) -> RuleResult {
        let id = "RC-03";
        let b = self.input.boundary;
        let mut covered: BTreeSet<(String, u32, u32)> = BTreeSet::new();
        let key = |a: &Access| (a.unit.as_str().to_owned(), a.network, a.index);
        let add = |this: &Self, loc: String, a: &Access, what: &str, out: &mut Vec<Pending>| {
            let (op, src) = this.op_of_access(a);
            let mut f = this.finding(id, None, loc);
            f.evidence.insert("written".to_owned(), what.to_owned());
            f.message = format!(
                "{} is written by standard code ({}), outside the safety program",
                f.location, op.unit_name
            );
            f.op = Some(op);
            f.source = src;
            out.push(Pending {
                finding: f,
                path_from: None,
                ext_writable: None,
            });
        };
        for cf in &b.class_findings {
            let what = match cf.rule {
                ClassRule::StandardWritesSafetyTag => "safety-class tag (CL-01)",
                ClassRule::StandardWritesSafetyIo => "safety I/O module connection tag (CL-02)",
                _ => continue,
            };
            let (Some(tag), Some(a)) = (&cf.tag, &cf.at) else {
                continue;
            };
            covered.insert(key(a));
            add(self, self.display(tag), a, what, out);
        }
        for db in b.f_dbs.values() {
            for (a, loc) in &db.standard_writes {
                if covered.contains(&key(a)) {
                    continue;
                }
                let what = format!(
                    "F-DB member ({}{})",
                    db.reason,
                    if db.inferred { ", inferred" } else { "" }
                );
                add(self, self.display(loc), a, &what, out);
            }
        }
        for (sik, io) in &b.f_io {
            if !io.status.confirmed() {
                continue;
            }
            for a in &io.standard_writes {
                if covered.contains(&key(a)) {
                    continue;
                }
                let what = format!("F-I/O channel (status {})", io.status.as_str());
                add(
                    self,
                    self.display(&Location::decl(sik.clone(), &[])),
                    a,
                    &what,
                    out,
                );
            }
        }
        let mut not_checked: Vec<String> = b
            .standard_top_writers
            .iter()
            .map(|u| {
                format!(
                    "{}: may write any location (unresolved, opaque or protected accesses)",
                    self.unit_name(u.as_str())
                )
            })
            .collect();
        not_checked.sort();
        let (status, reason) = if b.f_units.is_empty() {
            (
                Status::NotChecked,
                "no safety program found (no F-unit in the new version)".to_owned(),
            )
        } else if not_checked.is_empty() {
            (Status::Checked, String::new())
        } else {
            (
                Status::Partial,
                "standard code with unknown writes may also write safety data".to_owned(),
            )
        };
        self.result(id, status, reason, not_checked)
    }

    // ---------------------------------------------------------------- RC-04

    fn rc04(&self, out: &mut Vec<Pending>) -> RuleResult {
        let id = "RC-04";
        let Some(changes) = self.input.timer_changes else {
            return self.result(
                id,
                Status::NotChecked,
                "needs two versions (a change set); run with an old and a new folder".to_owned(),
                Vec::new(),
            );
        };
        for c in changes {
            for (fi, s) in self.slices.iter().enumerate() {
                // The node on the best tier, then the smallest index (deterministic).
                let Some(&n) = c
                    .nodes
                    .iter()
                    .filter(|n| s.contains(**n))
                    .max_by_key(|n| (s.best[**n as usize], std::cmp::Reverse(**n)))
                else {
                    continue;
                };
                let mut f = self.finding(id, Some(&s.id), c.element.clone());
                f.change = Some(c.id.clone());
                if let Some((old, new)) = &c.values {
                    f.evidence.insert("old".to_owned(), old.clone());
                    f.evidence.insert("new".to_owned(), new.clone());
                }
                f.message = format!(
                    "a timer preset changed ({}) on a path to an output of {}; timing is outside \
                     the analysis model (ANALYSIS_SPEC a.9): check the response time",
                    c.element, s.id
                );
                if let Some((op, src)) = self.op_of_node(n) {
                    f.op = Some(op);
                    f.source = src;
                }
                out.push(Pending {
                    finding: f,
                    path_from: Some((fi, n)),
                    ext_writable: None,
                });
            }
        }
        let (status, reason) = self
            .path_status()
            .unwrap_or((Status::Checked, String::new()));
        self.result(id, status, reason, self.unresolved.clone())
    }

    /// Fills explanation paths: one shortest-path search per function, for its targets only.
    fn paths(&self, pending: &mut [Pending]) {
        let g = self.input.graph;
        let mut targets: BTreeMap<usize, BTreeSet<u32>> = BTreeMap::new();
        for p in pending.iter() {
            if let Some((fi, n)) = p.path_from {
                targets.entry(fi).or_default().insert(n);
            }
        }
        for (fi, t) in targets {
            let s = &self.slices[fi];
            let tree = WitnessTree::new_for(g, &s.seeds, Direction::Backward, &t);
            for p in pending.iter_mut() {
                let Some((pfi, n)) = p.path_from else {
                    continue;
                };
                if pfi != fi {
                    continue;
                }
                if let Some(hops) = tree.path(g, n) {
                    p.finding.path = lp_slice::render(g, n, &hops);
                    if let (Some(w), Some(first)) = (p.ext_writable, p.finding.path.first_mut())
                        && first.starts_with("Ext [")
                        && let Some(head) = first.strip_suffix(EXT_UNKNOWN_SUFFIX)
                    {
                        *first = format!("{head}{w}");
                    }
                    p.finding.path_widened = tree.cost(n).is_some_and(|c| c[0] > 0)
                        || s.best.get(n as usize) == Some(&Some(Tier::All));
                }
            }
        }
    }
}

/// Runs every rule of `set` on `input`.
pub fn check(set: &RuleSet, input: Input<'_>) -> RuleReport {
    let ctx = Ctx::new(set, input);
    let mut pending = Vec::new();
    let results = vec![
        ctx.rc01(&mut pending),
        ctx.rc02(&mut pending),
        ctx.rc03(&mut pending),
        ctx.rc04(&mut pending),
    ];
    ctx.paths(&mut pending);
    RuleReport::new(
        set,
        results,
        pending.into_iter().map(|p| p.finding).collect(),
    )
}

/// The confirmed functions of a register with their outputs resolved in `model` (sorted by
/// id), for callers without a change set (`lp-impact` passes its own, with renames mapped).
pub fn functions_from_register(
    register: &lp_safety::Register,
    model: &ProjectModel,
) -> Vec<FunctionInput> {
    let r = Resolver::new(model);
    let mut out: Vec<FunctionInput> = register
        .safety_functions
        .iter()
        .filter(|s| s.status == lp_safety::register::Status::Confirmed)
        .map(|sf| {
            let mut locs = BTreeSet::new();
            let mut errors = Vec::new();
            for s in &sf.outputs {
                match r.resolve_text(&s.reference) {
                    Ok(x) => {
                        locs.insert(x.location);
                    }
                    Err(e) => errors.push(format!("{} ({})", s.reference, e.message())),
                }
            }
            let outputs = if !errors.is_empty() {
                Err(errors.join("; "))
            } else if locs.is_empty() {
                Err("no outputs in the register".to_owned())
            } else {
                Ok(locs.into_iter().collect())
            };
            FunctionInput {
                id: sf.id.clone(),
                outputs,
            }
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// Runs `set` on one version without a change set (RC-04 is then not checked): builds the
/// context-insensitive graph with the function outputs interned and the safety boundary with
/// `hints`. `logicproof rules check` with one folder.
///
/// # Errors
/// The graph cannot be built (fails closed).
pub fn check_version(
    set: &RuleSet,
    model: &ProjectModel,
    catalog: &lp_catalog::Catalogue,
    register: &lp_safety::Register,
    hints: &lp_safety::Hints,
    graph: &lp_graph::GraphOptions,
) -> Result<RuleReport, lp_graph::GraphError> {
    let functions = functions_from_register(register, model);
    let extra: Vec<Location> = functions
        .iter()
        .filter_map(|f| f.outputs.as_ref().ok())
        .flatten()
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let opts = lp_graph::GraphOptions {
        mode: lp_graph::Mode::Ci,
        ..graph.clone()
    };
    let g = ScanDg::build(model, catalog, &opts, &extra)?;
    let boundary = Boundary::compute(model, hints);
    Ok(check(
        set,
        Input {
            model,
            graph: &g,
            boundary: &boundary,
            functions: &functions,
            external: hints.external_access.as_ref(),
            timer_changes: None,
        },
    ))
}
