//! Instance tree (`IR_SPEC.md` §4.9; `DESIGN_NOTES.md` LM-07).
//!
//! Siemens FB instances live in single-instance DBs (`Instance Scope="GlobalVariable"`), as
//! static members of another FB's instance (multi-instances, `Scope="LocalVariable"`), or are
//! passed as parameters (parameter instances; encoding UNVERIFIED). The tree is built from
//! storage, not from calls: every instance DB is a root, and every static member of an FB
//! type (or array of FB type, or system-instruction type such as `TON_TIME`) is a child,
//! transitively. Calls and stateful ops are then attached to the node of their instance.
//! Arrays of instances are one node with the segment suffix `[*]` (all elements merged).
//!
//! The tasks in which a node's body can execute ([`InstanceNode::contexts`]) are filled in by
//! [`crate::tasks`]: a child executes only while its parent executes.

use std::collections::{BTreeMap, BTreeSet};

use lp_ir::{
    Access, AccessScope, AccessSeg, Body, Callee, Diagnostic, Location, Node, OpKind, Root, Scope,
    Sel, Severity, Sik, Type, Unit, UnitKind, escape_segment,
};

use crate::calls::{CallSite, Target, graph_call, provisional_graph};
use crate::scope::{ATTR_DB_BASED_ON, GlobalKind, GlobalScope};
use crate::types::TypeTable;

/// Default and ceiling of the node budget (a count, never a time: `ANALYSIS_SPEC.md` D-03).
pub const MAX_NODES: usize = 200_000;
/// Maximum nesting of multi-instances below one root.
pub const MAX_DEPTH: usize = 32;

/// What an instance instantiates.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum InstanceType {
    /// A linked FB.
    Fb(Sik),
    /// A system instruction type (catalogue id, e.g. `siemens.ton`).
    System(String),
    /// A type that is not linked (name or SIK as written).
    Unresolved(String),
}

impl InstanceType {
    /// Display form.
    pub fn label(&self) -> String {
        match self {
            Self::Fb(s) => s.as_str().to_owned(),
            Self::System(id) => format!("system:{id}"),
            Self::Unresolved(n) => format!("unresolved:{n}"),
        }
    }
}

/// How an instance is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum InstanceKind {
    /// A single-instance DB.
    InstanceDb,
    /// An instance-typed member of a global DB.
    DbMember,
    /// A static member of an FB instance (multi-instance).
    Multi,
    /// An array of multi-instances (all elements merged).
    MultiArray,
    /// An FB-typed parameter (`InOut`/`Input`): an alias of the caller's actual (IR-19).
    Parameter,
}

impl InstanceKind {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InstanceDb => "instance-db",
            Self::DbMember => "db-member",
            Self::Multi => "multi",
            Self::MultiArray => "multi-array",
            Self::Parameter => "parameter",
        }
    }
}

/// One node of the instance tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceNode {
    /// Path from the root DB: `[db, member, ...]`; array members end in `[*]`.
    pub path: Vec<String>,
    /// The root DB.
    pub root: Sik,
    /// Type.
    pub ty: InstanceType,
    /// Storage kind.
    pub kind: InstanceKind,
    /// Calls and stateful ops on this instance.
    pub call_sites: BTreeSet<CallSite>,
    /// Tasks / runtime groups in which this instance's body may execute.
    pub contexts: BTreeSet<Sik>,
}

/// A call or stateful op whose instance has no node, with the reason.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Unmatched {
    /// The call site.
    pub site: CallSite,
    /// The callee type, if known.
    pub ty: Option<InstanceType>,
    /// Why (`parameter-instance`, `fb-not-instantiated`, `no-instance-node:...`).
    pub reason: String,
}

/// The instance tree.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InstanceTree {
    /// Nodes keyed by their path (segments escaped and joined with `/`); a parent's key sorts
    /// before its children.
    pub nodes: BTreeMap<String, InstanceNode>,
    /// Calls without a node.
    pub unmatched: BTreeSet<Unmatched>,
    /// `true` if the node budget stopped the expansion.
    pub truncated: bool,
    /// Diagnostics (cycles, depth, budget).
    pub diagnostics: Vec<Diagnostic>,
}

/// The key of a path.
pub fn path_key(path: &[String]) -> String {
    path.iter()
        .map(|s| escape_segment(s))
        .collect::<Vec<_>>()
        .join("/")
}

/// The node path of an instance location: `head` followed by the selector fields; an index
/// marks the previous segment as an array `[*]`. `None` for bit selectors.
fn segments(head: &str, path: &[Sel]) -> Option<Vec<String>> {
    let mut out: Vec<String> = vec![head.to_owned()];
    for s in path {
        match s {
            Sel::Field(n) => out.push(n.clone()),
            Sel::Elem(_) | Sel::AnyElem => {
                let last = out.last_mut()?;
                if !last.ends_with("[*]") {
                    last.push_str("[*]");
                }
            }
            Sel::Bit(_) | Sel::Whole => return None,
        }
    }
    Some(out)
}

fn instance_type(types: &TypeTable, ty: &Type) -> Option<(InstanceType, bool)> {
    let mut cur = ty;
    let mut array = false;
    for _ in 0..crate::types::MAX_TYPE_DEPTH {
        match cur {
            Type::FbInstance { fb } => {
                let t = if types.fb_interface(fb).is_some() {
                    InstanceType::Fb(fb.clone())
                } else {
                    InstanceType::Unresolved(fb.as_str().to_owned())
                };
                return Some((t, array));
            }
            Type::SysInstance { catalogue_id, .. } => {
                return Some((
                    InstanceType::System(lp_ir::sys_entry_id(catalogue_id).to_owned()),
                    array,
                ));
            }
            Type::Array { elem, .. } => {
                array = true;
                cur = elem;
            }
            _ => return None,
        }
    }
    None
}

struct Builder<'a> {
    types: &'a TypeTable,
    tree: InstanceTree,
    budget: usize,
}

impl Builder<'_> {
    fn add(&mut self, node: InstanceNode) -> bool {
        if self.tree.nodes.len() >= self.budget {
            if !self.tree.truncated {
                self.tree.truncated = true;
                self.tree.diagnostics.push(Diagnostic {
                    code: "model.instance-budget".to_owned(),
                    severity: Severity::Warning,
                    message: format!(
                        "instance tree stopped at {} nodes; calls on further instances are \
                         listed as unmatched",
                        self.budget
                    ),
                    source: None,
                });
            }
            return false;
        }
        self.tree.nodes.insert(path_key(&node.path), node);
        true
    }

    /// Adds `node` and, for FB types, its instance-typed members, iteratively.
    fn expand(&mut self, node: InstanceNode) {
        let mut work: Vec<(InstanceNode, Vec<Sik>)> = vec![(node, Vec::new())];
        while let Some((node, chain)) = work.pop() {
            let fb = match &node.ty {
                InstanceType::Fb(fb) => Some(fb.clone()),
                _ => None,
            };
            let path = node.path.clone();
            let root = node.root.clone();
            let is_param = node.kind == InstanceKind::Parameter;
            if !self.add(node) {
                return;
            }
            let Some(fb) = fb else { continue };
            if is_param {
                continue;
            }
            if chain.contains(&fb) || chain.len() >= MAX_DEPTH {
                self.tree.diagnostics.push(Diagnostic {
                    code: "model.instance-cycle".to_owned(),
                    severity: Severity::Warning,
                    message: format!(
                        "instance {} of {} is nested in itself or deeper than {MAX_DEPTH}; \
                         not expanded",
                        path_key(&path),
                        fb.as_str()
                    ),
                    source: None,
                });
                continue;
            }
            let Some(members) = self.types.fb_interface(&fb) else {
                continue;
            };
            let mut chain = chain;
            chain.push(fb.clone());
            for d in members.iter().rev() {
                let Some((ty, array)) = instance_type(self.types, &d.ty) else {
                    continue;
                };
                let kind = match d.scope {
                    Scope::Static if array => InstanceKind::MultiArray,
                    Scope::Static => InstanceKind::Multi,
                    Scope::InOut | Scope::Input => InstanceKind::Parameter,
                    _ => continue,
                };
                let mut p = path.clone();
                p.push(if array {
                    format!("{}[*]", d.name)
                } else {
                    d.name.clone()
                });
                work.push((
                    InstanceNode {
                        path: p,
                        root: root.clone(),
                        ty,
                        kind,
                        call_sites: BTreeSet::new(),
                        contexts: BTreeSet::new(),
                    },
                    chain.clone(),
                ));
            }
        }
    }
}

fn db_fb(scope: &GlobalScope, types: &TypeTable, db: &Unit) -> InstanceType {
    let Some(based) = db.attributes.get(ATTR_DB_BASED_ON) else {
        return InstanceType::Unresolved(String::new());
    };
    match scope.block_in(db.namespace.as_deref(), &based.value) {
        Some(sym)
            if matches!(sym.kind, GlobalKind::Block { .. })
                && types.fb_interface(&sym.sik).is_some() =>
        {
            InstanceType::Fb(sym.sik.clone())
        }
        _ => InstanceType::Unresolved(based.value.clone()),
    }
}

impl InstanceTree {
    /// Builds the tree over the linked units and attaches call sites.
    pub fn build(units: &BTreeMap<Sik, Unit>, scope: &GlobalScope, types: &TypeTable) -> Self {
        let mut b = Builder {
            types,
            tree: Self::default(),
            budget: MAX_NODES,
        };
        for (sik, u) in units {
            match u.kind {
                UnitKind::InstanceDb => b.expand(InstanceNode {
                    path: vec![u.name.clone()],
                    root: sik.clone(),
                    ty: db_fb(scope, types, u),
                    kind: InstanceKind::InstanceDb,
                    call_sites: BTreeSet::new(),
                    contexts: BTreeSet::new(),
                }),
                UnitKind::GlobalDb => {
                    for d in &u.interface {
                        if let Some((ty, array)) = instance_type(types, &d.ty) {
                            let name = if array {
                                format!("{}[*]", d.name)
                            } else {
                                d.name.clone()
                            };
                            b.expand(InstanceNode {
                                path: vec![u.name.clone(), name],
                                root: sik.clone(),
                                ty,
                                kind: InstanceKind::DbMember,
                                call_sites: BTreeSet::new(),
                                contexts: BTreeSet::new(),
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        let mut tree = b.tree;
        tree.attach(units);
        tree.attach_graph(units, scope, types);
        tree
    }

    fn by_type(&self) -> BTreeMap<Sik, Vec<String>> {
        let mut by_type: BTreeMap<Sik, Vec<String>> = BTreeMap::new();
        for (k, n) in &self.nodes {
            if let InstanceType::Fb(fb) = &n.ty {
                by_type.entry(fb.clone()).or_default().push(k.clone());
            }
        }
        by_type
    }

    /// Attaches the instance accesses of L2 `Call` nodes in provisional graph networks (SD
    /// LAD/FBD, IR-39; parse failures), whose L3 is one opaque op.
    fn attach_graph(
        &mut self,
        units: &BTreeMap<Sik, Unit>,
        scope: &GlobalScope,
        types: &TypeTable,
    ) {
        let by_type = self.by_type();
        for (sik, unit) in units {
            let Some(Body::Networks(nets)) = &unit.body else {
                continue;
            };
            for net in nets {
                let Some(g) = provisional_graph(net) else {
                    continue;
                };
                for (i, node) in (0_u32..).zip(g.nodes.iter()) {
                    let Node::Call {
                        callee_name,
                        instance: Some(acc),
                        ..
                    } = node
                    else {
                        continue;
                    };
                    let site = CallSite {
                        unit: sik.clone(),
                        network: net.ordinal,
                        index: i,
                    };
                    let ty = match graph_call(unit, node, scope, types) {
                        Target::Unit(fb) => InstanceType::Fb(fb),
                        Target::Unknown(_) => InstanceType::Unresolved(callee_name.clone()),
                    };
                    match access_location(acc, scope, unit.namespace.as_deref()) {
                        Some(loc) => {
                            self.attach_one(units, &by_type, unit, &site, &loc, Some(&ty));
                        }
                        None => {
                            self.unmatched.insert(Unmatched {
                                site,
                                ty: Some(ty),
                                reason: "graph-instance-not-resolved".to_owned(),
                            });
                        }
                    }
                }
            }
        }
    }

    fn attach(&mut self, units: &BTreeMap<Sik, Unit>) {
        let by_type = self.by_type();
        for (sik, unit) in units {
            let Some(Body::Networks(nets)) = &unit.body else {
                continue;
            };
            for net in nets {
                for (i, op) in (0_u32..).zip(net.ops.ops.iter()) {
                    let (instance, ty) = match &op.kind {
                        OpKind::Call {
                            callee,
                            instance: Some(inst),
                            ..
                        } => (
                            inst,
                            match callee {
                                Callee::Unit(s) => Some(InstanceType::Fb(s.clone())),
                                Callee::Unresolved(n) => Some(InstanceType::Unresolved(n.clone())),
                            },
                        ),
                        OpKind::Stateful {
                            catalogue_id,
                            instance,
                            ..
                        } => (instance, Some(InstanceType::System(catalogue_id.clone()))),
                        _ => continue,
                    };
                    let site = CallSite {
                        unit: sik.clone(),
                        network: net.ordinal,
                        index: i,
                    };
                    self.attach_one(units, &by_type, unit, &site, instance, ty.as_ref());
                }
            }
        }
    }

    fn attach_one(
        &mut self,
        units: &BTreeMap<Sik, Unit>,
        by_type: &BTreeMap<Sik, Vec<String>>,
        unit: &Unit,
        site: &CallSite,
        instance: &Location,
        ty: Option<&InstanceType>,
    ) {
        let unmatched = |reason: String| Unmatched {
            site: site.clone(),
            ty: ty.cloned(),
            reason,
        };
        let keys: Vec<String> = match &instance.root {
            Root::Db { sik } => {
                let Some(db) = units.get(sik) else {
                    self.unmatched
                        .insert(unmatched(format!("db-not-linked:{}", sik.as_str())));
                    return;
                };
                let Some(p) = segments(&db.name, &instance.path) else {
                    self.unmatched
                        .insert(unmatched("instance-bit-selector".to_owned()));
                    return;
                };
                vec![path_key(&p)]
            }
            Root::Local { name } => {
                let decl = unit.interface.iter().find(|d| &d.name == name);
                let is_fb = matches!(unit.kind, UnitKind::Fb | UnitKind::Aoi);
                match decl {
                    Some(d) if is_fb && d.scope == Scope::Static => {
                        let Some(local) = segments(name, &instance.path) else {
                            self.unmatched
                                .insert(unmatched("instance-bit-selector".to_owned()));
                            return;
                        };
                        let parents = by_type.get(&unit.sik).cloned().unwrap_or_default();
                        if parents.is_empty() {
                            self.unmatched
                                .insert(unmatched("fb-not-instantiated".to_owned()));
                            return;
                        }
                        parents
                            .iter()
                            .filter_map(|pk| self.nodes.get(pk))
                            .map(|n| {
                                let mut p = n.path.clone();
                                p.extend(local.iter().cloned());
                                path_key(&p)
                            })
                            .collect()
                    }
                    Some(d) if matches!(d.scope, Scope::InOut | Scope::Input) => {
                        self.unmatched
                            .insert(unmatched("parameter-instance".to_owned()));
                        return;
                    }
                    Some(d) => {
                        self.unmatched
                            .insert(unmatched(format!("instance-in-{}", d.scope.as_str())));
                        return;
                    }
                    None => {
                        self.unmatched
                            .insert(unmatched(format!("undeclared-instance:{name}")));
                        return;
                    }
                }
            }
            other => {
                self.unmatched
                    .insert(unmatched(format!("instance-root:{}", root_kind(other))));
                return;
            }
        };
        for k in keys {
            if let Some(n) = self.nodes.get_mut(&k) {
                n.call_sites.insert(site.clone());
            } else {
                self.unmatched
                    .insert(unmatched(format!("no-instance-node:{k}")));
            }
        }
    }

    /// Fills [`InstanceNode::contexts`]: a root executes in the contexts of the units that call
    /// it; a child in its parent's contexts intersected with those of its callers (all of its
    /// parent's contexts when it has no matched call site); a node of a
    /// type that is also called through a parameter instance, or any node when a context may
    /// call unknown code, additionally in those contexts.
    pub fn assign_contexts(
        &mut self,
        pou_contexts: &BTreeMap<Sik, BTreeSet<Sik>>,
        unknown_contexts: &BTreeSet<Sik>,
    ) {
        let ctx_of = |s: &Sik| pou_contexts.get(s).cloned().unwrap_or_default();
        let mut param_ctx: BTreeMap<InstanceType, BTreeSet<Sik>> = BTreeMap::new();
        for u in &self.unmatched {
            if let (Some(t), "parameter-instance") = (&u.ty, u.reason.as_str()) {
                param_ctx
                    .entry(t.clone())
                    .or_default()
                    .extend(ctx_of(&u.site.unit));
            }
        }
        let keys: Vec<String> = self.nodes.keys().cloned().collect();
        let mut done: BTreeMap<Vec<String>, BTreeSet<Sik>> = BTreeMap::new();
        for k in keys {
            let Some(node) = self.nodes.get(&k) else {
                continue;
            };
            let mut callers: BTreeSet<Sik> = BTreeSet::new();
            for s in &node.call_sites {
                callers.extend(ctx_of(&s.unit));
            }
            let parent = node.path.split_last().map(|(_, p)| p.to_vec());
            // A nested instance runs where its container runs and is called. One with no
            // matched call site (only data access, or a call inside an opaque or provisional
            // network) conservatively gets every context of its container.
            let mut ctx = match parent.as_ref().and_then(|p| done.get(p)) {
                Some(pc) if node.call_sites.is_empty() => pc.clone(),
                Some(pc) => pc.intersection(&callers).cloned().collect(),
                None => callers,
            };
            if let Some(extra) = param_ctx.get(&node.ty) {
                ctx.extend(extra.iter().cloned());
            }
            ctx.extend(unknown_contexts.iter().cloned());
            done.insert(node.path.clone(), ctx.clone());
            if let Some(n) = self.nodes.get_mut(&k) {
                n.contexts = ctx;
            }
        }
    }
}

/// The location of an L2 instance access: a global DB (first component) or a local member,
/// with field components only.
fn access_location(acc: &Access, scope: &GlobalScope, ns: Option<&str>) -> Option<Location> {
    let mut fields = acc.path.iter().map(|s| match s {
        AccessSeg::Field(f) => Some(f.clone()),
        AccessSeg::Index(_) => None,
    });
    let head = fields.next()??;
    let path: Vec<Sel> = fields.map(|f| f.map(Sel::Field)).collect::<Option<_>>()?;
    let root = match acc.scope {
        AccessScope::GlobalVariable => {
            let sym = scope.block_in(ns, &head)?;
            Root::Db {
                sik: sym.sik.clone(),
            }
        }
        AccessScope::LocalVariable => Root::Local { name: head },
        _ => return None,
    };
    Some(Location { root, path })
}

fn root_kind(r: &Root) -> &'static str {
    match r {
        Root::Decl { .. } => "tag",
        Root::Db { .. } => "db",
        Root::Inst { .. } => "inst",
        Root::InstT { .. } => "inst-t",
        Root::Local { .. } => "local",
        Root::Abs { .. } => "abs",
        Root::Pseudo { .. } => "pseudo",
    }
}
