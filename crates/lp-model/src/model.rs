//! The linked project model: everything slicing needs from the project structure
//! (`ANALYSIS_SPEC.md` §a, §b.6, §b.7; `DESIGN_NOTES.md` LM-13).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use lp_canon::{Int, Object, Value};
use lp_ir::{
    Body, Diagnostic, Fact, Form, Location, Project, PseudoKind, Root, SafetyClass, Sel, Severity,
    Sik, Task, ToCanonical, Unit, Vendor,
};

use crate::access::op_access;
use crate::alias::{Actual, AliasCx, AliasModel};
use crate::calls::{CallGraph, CallSite, Target, is_code};
use crate::instances::InstanceTree;
use crate::link::{LinkInfo, Linked, LinkedFile, definitions_value};
use crate::scope::GlobalScope;
use crate::tasks::{ModelHints, TaskModel};
use crate::types::TypeTable;

/// Name of the single device every Siemens frontend writes into (`cpu0`, `IR_SPEC.md` §4.3).
pub const DEFAULT_DEVICE: &str = "cpu0";

/// Global storage written or read by code units, keyed by its root (field-insensitive).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GlobalAccess {
    /// Units that may write it.
    pub writers: BTreeSet<Sik>,
    /// Units that read it.
    pub readers: BTreeSet<Sik>,
}

/// The model of one linked project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectModel {
    /// The LPIR project (units, tags, tasks, F-runtime groups); `project.sem` is its hash.
    pub project: Project,
    /// Device SIK.
    pub device: Sik,
    /// Named types.
    pub types: TypeTable,
    /// Call graph.
    pub calls: CallGraph,
    /// Instance tree.
    pub instances: InstanceTree,
    /// Tasks, F-runtime groups and per-POU contexts.
    pub tasks: TaskModel,
    /// Parameter bindings and instance storage (IR-19).
    pub aliases: AliasModel,
    /// Global storage roots with their writers and readers.
    pub globals: BTreeMap<String, GlobalAccess>,
    /// Model diagnostics.
    pub diagnostics: Vec<Diagnostic>,
}

/// The key of a global storage root, or `None` for frame-local storage. `Pseudo(Unresolved)`
/// is kept per name (`lp-ir` D-05: analysis treats it like `Top`).
pub fn root_key(loc: &Location) -> Option<String> {
    Some(match &loc.root {
        Root::Decl { sik } => format!("tag:{}", sik.as_str()),
        Root::Db { sik } => format!("db:{}", sik.as_str()),
        Root::InstT { fb } => format!("inst:{}", fb.as_str()),
        Root::Inst { path } => format!("inst-path:{}", path.join("/")),
        Root::Abs { device, area, .. } => format!("abs:{}:{area}", device.as_str()),
        Root::Pseudo {
            kind: PseudoKind::Top,
            ..
        } => "top".to_owned(),
        Root::Pseudo {
            kind: PseudoKind::Unresolved,
            key,
        } => format!("unresolved:{key}"),
        Root::Pseudo { .. } | Root::Local { .. } => return None,
    })
}

/// A short display form of a location (dumps only; never hashed).
pub fn fmt_location(loc: &Location) -> String {
    let mut s = match &loc.root {
        Root::Decl { sik } => format!("tag({})", sik.as_str()),
        Root::Db { sik } => format!("db({})", sik.as_str()),
        Root::InstT { fb } => format!("instT({})", fb.as_str()),
        Root::Inst { path } => format!("inst({})", path.join("/")),
        Root::Local { name } => format!("#{name}"),
        Root::Abs {
            area,
            bit_offset,
            bit_width,
            ..
        } => format!("%{area}@{bit_offset}:{bit_width}"),
        Root::Pseudo { kind, key } => format!("<{}:{key}>", kind.as_str()),
    };
    for sel in &loc.path {
        match sel {
            Sel::Field(f) => {
                s.push('.');
                s.push_str(f);
            }
            Sel::Elem(ix) => {
                let ix: Vec<String> = ix.iter().map(i64::to_string).collect();
                let _ = write!(s, "[{}]", ix.join(","));
            }
            Sel::AnyElem => s.push_str("[*]"),
            Sel::Bit(b) => {
                let _ = write!(s, ".%X{b}");
            }
            Sel::Whole => s.push_str(".*"),
        }
    }
    s
}

fn num(n: usize) -> Value {
    Int::try_from(n).map_or_else(|_| Value::from(n.to_string()), Value::Int)
}

fn sik_list<'a>(it: impl IntoIterator<Item = &'a Sik>) -> Value {
    Value::Array(it.into_iter().map(|s| Value::from(s.as_str())).collect())
}

fn site_value(s: &CallSite) -> Value {
    let mut o = Object::new();
    o.insert("unit", s.unit.as_str());
    o.insert(
        "network",
        num(usize::try_from(s.network).unwrap_or(usize::MAX)),
    );
    o.insert("index", num(usize::try_from(s.index).unwrap_or(usize::MAX)));
    Value::Object(o)
}

fn fact_str<T>(f: &Fact<T>, show: impl Fn(&T) -> String) -> String {
    match f {
        Fact::Known { value, source, .. } => format!("{} ({})", show(value), source.as_str()),
        Fact::Unknown { reason } => format!("unknown ({reason})"),
    }
}

/// What [`ProjectModel::build_from`] reads of a link result.
struct Parts<'a> {
    units: &'a BTreeMap<Sik, Unit>,
    scope: &'a GlobalScope,
    tasks: &'a BTreeMap<Sik, Task>,
    files: &'a [LinkedFile],
}

impl ProjectModel {
    /// Builds the model of a linked device; the device gets a copy of the merged units and
    /// tags, so `linked` stays whole. [`ProjectModel::build_owned`] moves them instead.
    pub fn build(linked: &Linked, hints: &ModelHints) -> Self {
        let mut m = Self::build_from(
            &Parts {
                units: &linked.units,
                scope: &linked.scope,
                tasks: &linked.tasks,
                files: &linked.files,
            },
            hints,
        );
        if let Some(dev) = m.project.devices.get_mut(&m.device) {
            dev.units.clone_from(&linked.units);
            dev.tags.clone_from(&linked.tags);
        }
        m
    }

    /// Builds the model of a linked device and moves the merged units and tags into it (no
    /// second copy of the units, LM-23, ADR-0050). Returns the rest of the link result. The
    /// model equals [`ProjectModel::build`] of the same `linked`.
    pub fn build_owned(linked: Linked, hints: &ModelHints) -> (Self, LinkInfo) {
        let mut m = Self::build_from(
            &Parts {
                units: &linked.units,
                scope: &linked.scope,
                tasks: &linked.tasks,
                files: &linked.files,
            },
            hints,
        );
        let (units, tags, info) = linked.split();
        if let Some(dev) = m.project.devices.get_mut(&m.device) {
            dev.units = units;
            dev.tags = tags;
        }
        (m, info)
    }

    /// The model with an empty device unit and tag table (the callers fill them).
    fn build_from(linked: &Parts<'_>, hints: &ModelHints) -> Self {
        let device = Sik::device(DEFAULT_DEVICE);
        let units = linked.units;
        let types = TypeTable::new(units.values());
        let mut diagnostics = Vec::new();
        for udt in types.recursive_udts() {
            diagnostics.push(Diagnostic {
                code: "model.recursive-type".to_owned(),
                severity: Severity::Blocking,
                message: format!(
                    "UDT {} contains itself; its layout is unknown",
                    udt.as_str()
                ),
                source: None,
            });
        }
        let calls = CallGraph::build(units, linked.scope, &types);
        let mut instances = InstanceTree::build(units, linked.scope, &types);
        let tasks = TaskModel::build_with_declared(&device, units, linked.tasks, &calls, hints);
        instances.assign_contexts(&tasks.pou_contexts, &tasks.unknown_contexts);
        let aliases = AliasModel::build(units, linked.scope);
        let globals = global_access(
            units,
            AliasCx {
                model: &aliases,
                units,
                types: &types,
            },
        );
        diagnostics.extend(safety_storage_writers(units, &globals));

        let mut dev = lp_ir::Device::new(DEFAULT_DEVICE);
        dev.tasks.clone_from(&tasks.tasks);
        dev.runtime_groups.clone_from(&tasks.runtime_groups);
        // The vendor of the export formats (LM-19): L5X files make it a Rockwell project.
        let rockwell = linked
            .files
            .iter()
            .any(|f| f.source.format == lp_ir::ArtefactFormat::L5x);
        let mut project = Project::new(if rockwell {
            Vendor::Rockwell
        } else {
            Vendor::Siemens
        });
        let versions: BTreeSet<&str> = linked
            .files
            .iter()
            .filter_map(|f| f.lowered.engineering_version.as_deref())
            .collect();
        project.engineering_version = match versions.iter().next() {
            Some(v) if versions.len() == 1 => {
                Fact::known((*v).to_owned(), lp_ir::FactSource::Export)
            }
            Some(_) => Fact::unknown(format!(
                "mixed:{}",
                versions.iter().copied().collect::<Vec<_>>().join(",")
            )),
            None => Fact::unknown("not-in-export"),
        };
        project.devices.insert(device.clone(), dev);
        diagnostics.extend(instances.diagnostics.iter().cloned());
        diagnostics.extend(tasks.diagnostics.iter().cloned());
        Self {
            project,
            device,
            types,
            calls,
            instances,
            tasks,
            aliases,
            globals,
            diagnostics,
        }
    }

    /// Pairs of contexts that share a global root: written in one, read in another
    /// (input of cross-task edges, `ANALYSIS_SPEC.md` §b.7; root-level, field-insensitive).
    pub fn cross_task(&self) -> BTreeMap<String, (BTreeSet<Sik>, BTreeSet<Sik>)> {
        let ctx = |units: &BTreeSet<Sik>| -> BTreeSet<Sik> {
            units
                .iter()
                .filter_map(|u| self.tasks.pou_contexts.get(u))
                .flatten()
                .cloned()
                .collect()
        };
        let mut out = BTreeMap::new();
        for (root, a) in &self.globals {
            let w = ctx(&a.writers);
            let r = ctx(&a.readers);
            if w.iter().any(|x| r.iter().any(|y| x != y)) {
                out.insert(root.clone(), (w, r));
            }
        }
        out
    }

    /// The model as canonical JSON (deterministic; the units themselves are emitted by the
    /// caller).
    pub fn to_value(&self, linked: &LinkInfo) -> Value {
        let mut o = Object::new();
        o.insert("device", self.device.as_str());
        o.insert("definitions", definitions_value(&linked.definitions));
        o.insert(
            "link",
            Value::Object(
                [
                    ("passes", num(linked.passes)),
                    ("converged", Value::Bool(linked.converged)),
                ]
                .into_iter()
                .collect(),
            ),
        );
        o.insert("call_graph", self.calls_value());
        o.insert("instances", self.instances_value());
        o.insert("tasks", self.tasks_value());
        o.insert("aliases", self.aliases_value());
        o.insert("globals", self.globals_value());
        Value::Object(o)
    }

    fn calls_value(&self) -> Value {
        let edges: Vec<Value> = self
            .calls
            .edges
            .iter()
            .map(|e| {
                let mut o = Object::new();
                o.insert("site", site_value(&e.site));
                o.insert("via", e.via.as_str());
                match &e.target {
                    Target::Unit(s) => o.insert("callee", s.as_str()),
                    Target::Unknown(r) => o.insert("unknown", r.as_str()),
                };
                Value::Object(o)
            })
            .collect();
        let rec: Vec<Value> = self.calls.recursive.iter().map(sik_list).collect();
        Value::Object(
            [
                ("edges", Value::Array(edges)),
                ("recursive", Value::Array(rec)),
            ]
            .into_iter()
            .collect(),
        )
    }

    fn instances_value(&self) -> Value {
        let mut nodes = Object::new();
        for (k, n) in &self.instances.nodes {
            let mut o = Object::new();
            o.insert("root", n.root.as_str());
            o.insert("type", n.ty.label());
            o.insert("kind", n.kind.as_str());
            o.insert(
                "call_sites",
                Value::Array(n.call_sites.iter().map(site_value).collect()),
            );
            o.insert("contexts", sik_list(&n.contexts));
            nodes.insert(k.as_str(), Value::Object(o));
        }
        let unmatched: Vec<Value> = self
            .instances
            .unmatched
            .iter()
            .map(|u| {
                let mut o = Object::new();
                o.insert("site", site_value(&u.site));
                o.insert("reason", u.reason.as_str());
                if let Some(t) = &u.ty {
                    o.insert("type", t.label());
                }
                Value::Object(o)
            })
            .collect();
        Value::Object(
            [
                ("nodes", Value::Object(nodes)),
                ("unmatched", Value::Array(unmatched)),
                ("truncated", Value::Bool(self.instances.truncated)),
            ]
            .into_iter()
            .collect(),
        )
    }

    fn tasks_value(&self) -> Value {
        let mut contexts = Object::new();
        for (s, c) in &self.tasks.contexts {
            let mut o = Object::new();
            o.insert("kind", c.kind.as_str());
            o.insert("roots", sik_list(&c.roots));
            o.insert("may_call_unknown", c.may_call_unknown);
            o.insert("reach", sik_list(&c.reach));
            contexts.insert(s.as_str(), Value::Object(o));
        }
        let mut pou = Object::new();
        for (u, cs) in &self.tasks.pou_contexts {
            pou.insert(u.as_str(), sik_list(cs));
        }
        let dev = self.project.devices.get(&self.device);
        let tasks = dev.map_or(Value::Null, |d| {
            Value::Object(
                d.tasks
                    .iter()
                    .map(|(k, t)| (k.as_str().to_owned(), t.to_canonical(Form::Semantic)))
                    .collect(),
            )
        });
        let groups = dev.map_or(Value::Null, |d| {
            Value::Object(
                d.runtime_groups
                    .iter()
                    .map(|(k, g)| (k.as_str().to_owned(), g.to_canonical(Form::Semantic)))
                    .collect(),
            )
        });
        let mut o: Object = [
            ("tasks", tasks),
            ("runtime_groups", groups),
            ("contexts", Value::Object(contexts)),
            ("pou_contexts", Value::Object(pou)),
        ]
        .into_iter()
        .collect();
        // Only when present, so models without uncalled code keep their form (LM-18).
        if !self.tasks.not_called.is_empty() {
            o.insert("not_called", sik_list(&self.tasks.not_called));
        }
        if !self.tasks.not_scheduled.is_empty() {
            o.insert("not_scheduled", sik_list(&self.tasks.not_scheduled));
        }
        Value::Object(o)
    }

    fn aliases_value(&self) -> Value {
        let list: Vec<Value> = self
            .aliases
            .bindings
            .iter()
            .map(|((callee, formal), bs)| {
                let binds: Vec<Value> = bs
                    .iter()
                    .map(|b| {
                        let mut o = Object::new();
                        o.insert("site", site_value(&b.site));
                        o.insert("dir", b.dir.as_str());
                        match &b.actual {
                            Actual::Loc(l) => o.insert("actual", l.to_canonical(Form::Semantic)),
                            Actual::Value => o.insert("actual", "value"),
                            Actual::NotSupplied => o.insert("actual", "not-supplied"),
                        };
                        Value::Object(o)
                    })
                    .collect();
                let mut o = Object::new();
                o.insert("callee", callee.as_str());
                o.insert("formal", formal.as_str());
                o.insert("bindings", Value::Array(binds));
                Value::Object(o)
            })
            .collect();
        let dbs: Object = self
            .aliases
            .instance_dbs
            .iter()
            .map(|(db, fb)| (db.as_str().to_owned(), Value::from(fb.as_str())))
            .collect();
        Value::Object(
            [
                ("formals", Value::Array(list)),
                ("instance_dbs", Value::Object(dbs)),
            ]
            .into_iter()
            .collect(),
        )
    }

    fn globals_value(&self) -> Value {
        let mut g = Object::new();
        for (k, a) in &self.globals {
            g.insert(
                k.as_str(),
                Value::Object(
                    [
                        ("writers", sik_list(&a.writers)),
                        ("readers", sik_list(&a.readers)),
                    ]
                    .into_iter()
                    .collect(),
                ),
            );
        }
        let mut x = Object::new();
        for (k, (w, r)) in self.cross_task() {
            x.insert(
                k,
                Value::Object(
                    [
                        ("writer_contexts", sik_list(&w)),
                        ("reader_contexts", sik_list(&r)),
                    ]
                    .into_iter()
                    .collect(),
                ),
            );
        }
        Value::Object(
            [
                ("roots", Value::Object(g)),
                ("cross_task", Value::Object(x)),
            ]
            .into_iter()
            .collect(),
        )
    }

    /// A human-readable listing of the model (deterministic).
    pub fn dump(&self, linked: &LinkInfo) -> String {
        let mut s = String::new();
        let _ = writeln!(
            s,
            "link passes={} converged={}",
            linked.passes, linked.converged
        );
        for (sik, d) in &linked.definitions {
            if d.status() != "single" {
                let _ = writeln!(
                    s,
                    "definition {} {} {}",
                    d.status(),
                    sik.as_str(),
                    d.paths().join(" ")
                );
            }
        }
        s.push_str("# call graph\n");
        for e in &self.calls.edges {
            let t = match &e.target {
                Target::Unit(u) => u.as_str().to_owned(),
                Target::Unknown(r) => format!("<unknown:{r}>"),
            };
            let _ = writeln!(
                s,
                "call {} n{} #{} -> {t} ({})",
                e.site.unit.as_str(),
                e.site.network,
                e.site.index,
                e.via.as_str()
            );
        }
        for c in &self.calls.recursive {
            let _ = writeln!(
                s,
                "recursive {}",
                c.iter().map(Sik::as_str).collect::<Vec<_>>().join(" ")
            );
        }
        s.push_str("# tasks\n");
        if let Some(d) = self.project.devices.get(&self.device) {
            for (k, t) in &d.tasks {
                let roots = fact_str(&t.roots, |r| {
                    r.iter().map(Sik::as_str).collect::<Vec<_>>().join(" ")
                });
                let _ = writeln!(
                    s,
                    "task {} kind={} priority={} class={} restart_only={} roots={roots}",
                    k.as_str(),
                    fact_str(&t.kind, |k| k.as_str().to_owned()),
                    fact_str(&t.priority, i64::to_string),
                    fact_str(&t.class, |c| c.as_str().to_owned()),
                    t.restart_only
                );
            }
            for (k, g) in &d.runtime_groups {
                let _ = writeln!(
                    s,
                    "rtg {} main={} calling_task={} members={}",
                    k.as_str(),
                    fact_str(&g.main_block, |m| m.as_str().to_owned()),
                    fact_str(&g.calling_task, |m| m.as_str().to_owned()),
                    g.members
                        .iter()
                        .map(Sik::as_str)
                        .collect::<Vec<_>>()
                        .join(" ")
                );
            }
        }
        for (k, c) in &self.tasks.contexts {
            if c.may_call_unknown {
                let _ = writeln!(s, "context {} may call unknown code", k.as_str());
            }
        }
        s.push_str("# pou contexts (FR-018)\n");
        for (u, cs) in &self.tasks.pou_contexts {
            let _ = writeln!(
                s,
                "pou {} : {}",
                u.as_str(),
                cs.iter().map(Sik::as_str).collect::<Vec<_>>().join(" ")
            );
        }
        for u in &self.tasks.not_called {
            let _ = writeln!(s, "pou {} : not called", u.as_str());
        }
        for u in &self.tasks.not_scheduled {
            let _ = writeln!(s, "pou {} : not scheduled (widened)", u.as_str());
        }
        self.dump_rest(&mut s);
        s
    }

    fn dump_rest(&self, s: &mut String) {
        s.push_str("# instances\n");
        for (k, n) in &self.instances.nodes {
            let _ = writeln!(
                s,
                "inst {k} {} {} sites={} contexts={}",
                n.kind.as_str(),
                n.ty.label(),
                n.call_sites.len(),
                n.contexts
                    .iter()
                    .map(Sik::as_str)
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
        for u in &self.instances.unmatched {
            let _ = writeln!(
                s,
                "inst-unmatched {} n{} #{} {}",
                u.site.unit.as_str(),
                u.site.network,
                u.site.index,
                u.reason
            );
        }
        s.push_str("# formals (IR-19)\n");
        for ((callee, formal), bs) in &self.aliases.bindings {
            let acts: Vec<String> = bs
                .iter()
                .map(|b| {
                    let a = match &b.actual {
                        Actual::Loc(l) => fmt_location(l),
                        Actual::Value => "value".to_owned(),
                        Actual::NotSupplied => "not-supplied".to_owned(),
                    };
                    format!("{}:{a}@{}", b.dir.as_str(), b.site.unit.as_str())
                })
                .collect();
            let _ = writeln!(
                s,
                "formal {}.{formal} <- {}",
                callee.as_str(),
                acts.join(" | ")
            );
        }
        s.push_str("# cross-task globals\n");
        for (k, (w, r)) in self.cross_task() {
            let _ = writeln!(
                s,
                "shared {k} written-in={} read-in={}",
                w.iter().map(Sik::as_str).collect::<Vec<_>>().join(" "),
                r.iter().map(Sik::as_str).collect::<Vec<_>>().join(" ")
            );
        }
    }
}

/// Global roots written and read by each code unit (through the alias model, CI).
/// Flags code that is not F-code but may write a DB flagged as safety (an F-DB): such writes
/// cross from the standard into the safety domain (warning; the alias model is
/// context-insensitive, so a write can be over-approximated).
fn safety_storage_writers(
    units: &BTreeMap<Sik, Unit>,
    globals: &BTreeMap<String, GlobalAccess>,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for (db, db_unit) in units {
        if db_unit.safety.class != SafetyClass::Safety || is_code(db_unit.kind) {
            continue;
        }
        let db = db.as_str();
        let Some(access) = globals.get(&format!("db:{db}")) else {
            continue;
        };
        let writers: Vec<String> = access
            .writers
            .iter()
            .filter_map(|w| units.get(w).map(|u| (w, u)))
            .filter(|(_, u)| u.safety.class != SafetyClass::Safety)
            .map(|(w, u)| format!("{} ({})", w.as_str(), u.safety.class.as_str()))
            .collect();
        if !writers.is_empty() {
            out.push(Diagnostic {
                code: "model.standard-writes-safety-data".to_owned(),
                severity: Severity::Warning,
                message: format!(
                    "{db} is flagged as safety data and may be written by code that is not \
                     flagged as safety code: {}",
                    writers.join(", ")
                ),
                source: None,
            });
        }
    }
    out
}

fn global_access(
    units: &BTreeMap<Sik, Unit>,
    aliases: AliasCx<'_>,
) -> BTreeMap<String, GlobalAccess> {
    let mut out: BTreeMap<String, GlobalAccess> = BTreeMap::new();
    for (sik, u) in units.iter().filter(|(_, u)| is_code(u.kind)) {
        let mut reads: BTreeSet<Location> = BTreeSet::new();
        let mut writes: BTreeSet<Location> = BTreeSet::new();
        match &u.body {
            Some(Body::Networks(nets)) => {
                for net in nets {
                    for op in &net.ops.ops {
                        let a = op_access(&net.ops, op);
                        reads.extend(a.reads);
                        writes.extend(a.writes);
                    }
                }
            }
            Some(Body::Opaque(b)) => {
                if let Some(ops) = b.operand_set.value() {
                    reads.extend(ops.iter().cloned());
                    writes.extend(ops.iter().cloned());
                }
                if b.content_status == lp_ir::ContentStatus::Invisible
                    || b.operand_set.value().is_none()
                {
                    reads.insert(Location::top());
                    writes.insert(Location::top());
                }
            }
            None => {
                reads.insert(Location::top());
                writes.insert(Location::top());
            }
        }
        for (locs, write) in [(&reads, false), (&writes, true)] {
            for l in locs {
                for st in aliases.resolve(sik, l).storage {
                    if st.frame.is_some() {
                        continue;
                    }
                    if let Some(k) = root_key(&st.loc) {
                        let e = out.entry(k).or_default();
                        if write {
                            e.writers.insert(sik.clone());
                        } else {
                            e.readers.insert(sik.clone());
                        }
                    }
                }
            }
        }
    }
    out
}
