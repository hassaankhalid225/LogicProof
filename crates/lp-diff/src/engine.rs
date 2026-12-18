//! The diff engine: Level 1 (units, declarations, tags, tasks), Level 2 (networks) and
//! Level 3 (ops) of `ANALYSIS_SPEC.md` §f.3, change records (§f.4, §f.5, §f.6) and seeds
//! (§f.7).

use std::collections::{BTreeMap, BTreeSet};

use lp_canon::{Object, Value, to_canonical_bytes};
use lp_catalog::Catalogue;
use lp_ir::{
    AttrClass, Attributes, Body, Callee, Declaration, Device, Fact, Form, Location, Network,
    NetworkContent, OpKind, OpOrder, Scope, Sik, SourceRef, ToCanonical, Type, Unit, UnitKind,
    VendorKey,
};

use crate::access::{conflict, op_access, touches};
use crate::change::{Category, ChangeRecord, Edit, ElementRef, LocRef, SeedRef, Tag};
use crate::control::{OpId, closure, control_parents};
use crate::matching::{Step, dice, gaps, greedy, lcs};
use crate::norm::{Normaliser, Renames};
use crate::walk::{op_edits, render};
use crate::{DiffError, DiffOptions, UnitMatch, UnitStatus};

/// Source reference text (same format as `lp-graph`).
pub fn src_text(r: &SourceRef) -> String {
    match (&r.span, &r.vendor_key) {
        (Some(s), _) => format!("{}:{}:{}", r.path, s.line, s.col),
        (None, VendorKey::Uid(u)) => {
            format!("{}#n{}/u{u}", r.path, r.network_ordinal.unwrap_or_default())
        }
        (None, _) => match r.xml_line {
            Some(l) => format!("{}:{l}", r.path),
            None => r.path.clone(),
        },
    }
}

fn srcs(list: &[SourceRef]) -> Vec<String> {
    list.iter().map(src_text).collect()
}

/// Display name of a unit (namespace-qualified).
pub fn unit_name(u: &Unit) -> String {
    match &u.namespace {
        Some(ns) if !ns.is_empty() => format!("{ns}.{}", u.name),
        _ => u.name.clone(),
    }
}

const fn is_data(kind: UnitKind) -> bool {
    matches!(
        kind,
        UnitKind::GlobalDb | UnitKind::InstanceDb | UnitKind::Udt | UnitKind::TagTable
    )
}

/// Facts compare by value and source; the source reference is presentation (IR-32).
fn fact_eq<T: PartialEq>(a: &Fact<T>, b: &Fact<T>) -> bool {
    match (a, b) {
        (
            Fact::Known {
                value: x,
                source: s,
                ..
            },
            Fact::Known {
                value: y,
                source: t,
                ..
            },
        ) => x == y && s == t,
        (Fact::Unknown { reason: x }, Fact::Unknown { reason: y }) => x == y,
        _ => false,
    }
}

fn opt_fact_eq<T: PartialEq>(a: Option<&Fact<T>>, b: Option<&Fact<T>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => fact_eq(x, y),
        _ => false,
    }
}

fn fact_text<T: std::fmt::Debug>(f: &Fact<T>) -> String {
    match f {
        Fact::Known { value, source, .. } => format!("{value:?} ({})", source.as_str()),
        Fact::Unknown { reason } => format!("unknown ({reason})"),
    }
}

fn roots_text(f: &Fact<BTreeSet<Sik>>) -> String {
    match f {
        Fact::Known { value, source, .. } => format!(
            "{} ({})",
            value
                .iter()
                .map(|u| crate::walk::sik_name(u.as_str()))
                .collect::<Vec<_>>()
                .join(", "),
            source.as_str()
        ),
        Fact::Unknown { reason } => format!("unknown ({reason})"),
    }
}

fn decl_value(d: &Declaration) -> Object {
    match d.to_canonical(Form::Semantic) {
        Value::Object(o) => o,
        _ => Object::new(),
    }
}

fn without_name(d: &Declaration) -> Vec<u8> {
    let mut o = Object::new();
    for (k, v) in decl_value(d).iter() {
        if k != "name" {
            o.insert(k, v.clone());
        }
    }
    to_canonical_bytes(&Value::Object(o))
}

/// `true` for vendor attributes that describe access from outside the PLC program (HMI,
/// OPC UA, web server): `ExternalAccessible`, `ExternalVisible`, `ExternalWritable`
/// (`DESIGN_NOTES.md` DF-09).
fn is_hmi_attribute(name: &str) -> bool {
    name.starts_with("External")
}

/// Declaration-level edits (`ANALYSIS_SPEC.md` §f.5): categories by field; vendor attributes
/// one by one.
fn decl_edits(a: &Declaration, b: &Declaration) -> Vec<Edit> {
    let (x, y) = (decl_value(a), decl_value(b));
    let keys: BTreeSet<&str> = x.iter().chain(y.iter()).map(|(k, _)| k).collect();
    let mut out = Vec::new();
    for k in keys {
        if k == "name" {
            continue;
        }
        let (p, q) = (x.get(k), y.get(k));
        if p == q {
            continue;
        }
        if k == "attributes" {
            let empty = Object::new();
            let obj = |v: Option<&Value>| match v {
                Some(Value::Object(o)) => o.clone(),
                _ => empty.clone(),
            };
            let (pa, qa) = (obj(p), obj(q));
            let names: BTreeSet<&str> = pa.iter().chain(qa.iter()).map(|(n, _)| n).collect();
            for n in names {
                let (u, v) = (pa.get(n), qa.get(n));
                if u == v {
                    continue;
                }
                out.push(Edit {
                    at: format!("attributes.{n}"),
                    category: if is_hmi_attribute(n) {
                        Category::HmiAccess
                    } else {
                        Category::Attribute
                    },
                    old: u.map(render),
                    new: v.map(render),
                });
            }
            continue;
        }
        let category = match k {
            "type" | "alias" | "scope" => Category::Interface,
            "hmi" => Category::HmiAccess,
            "address" | "io" => Category::IoAddress,
            _ => Category::Attribute,
        };
        out.push(Edit {
            at: k.to_owned(),
            category,
            old: p.map(render),
            new: q.map(render),
        });
    }
    out
}

/// Prefix of a data-block start-value attribute (lp-lower `ATTR_INIT_PREFIX`).
const INIT_PREFIX: &str = "init:";

/// Non-presentation `init:` attributes by key.
fn init_attrs(a: &Attributes) -> BTreeMap<&str, &lp_ir::Attr> {
    a.0.iter()
        .filter(|(k, v)| k.starts_with(INIT_PREFIX) && v.class != AttrClass::Presentation)
        .map(|(k, v)| (k.as_str(), v))
        .collect()
}

/// The attributes without the `init:` ones.
fn without_init(a: &Attributes) -> Attributes {
    Attributes(
        a.0.iter()
            .filter(|(k, _)| !k.starts_with(INIT_PREFIX))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    )
}

/// The key prefix lp-lower writes for a start value of member `name` (its canonical
/// location's root, L-14).
fn init_key_prefix(name: &str) -> String {
    format!(
        "{INIT_PREFIX}{{\"root\":{{\"k\":\"local\",\"name\":{}}}",
        lp_canon::to_canonical_string(&Value::from(name))
    )
}

fn is_restart_edit(e: &Edit) -> bool {
    matches!(e.at.as_str(), "start" | "retentive")
}

/// Seeds of a declaration change at location `l` (§f.7).
fn decl_seeds(edits: &[Edit], l: &LocRef) -> BTreeSet<SeedRef> {
    let mut s = BTreeSet::new();
    for e in edits {
        match e.at.as_str() {
            "start" | "retentive" => {
                s.insert(SeedRef::Init(l.clone()));
            }
            "hmi" => {
                s.insert(SeedRef::Ext(l.clone()));
            }
            at if at.starts_with("attributes.External") => {
                s.insert(SeedRef::Ext(l.clone()));
            }
            "address" | "io" => {
                s.insert(SeedRef::Io(l.clone()));
                s.insert(SeedRef::Access(l.clone()));
            }
            _ => {
                s.insert(SeedRef::Access(l.clone()));
            }
        }
    }
    s
}

/// One version of the project: its device and derived indexes.
struct Side<'a> {
    dev: &'a Device,
    dev_sik: &'a Sik,
    sem: BTreeMap<Sik, String>,
    /// Call sites per callee: (unit, network ordinal, op index).
    calls_to: BTreeMap<Sik, BTreeSet<(Sik, u32, u32)>>,
    /// Declarations typed with a user type / FB instance, by type key (type SIK or FB SIK).
    typed: BTreeMap<String, BTreeSet<LocRef>>,
}

fn type_refs(t: &Type, out: &mut BTreeSet<String>) {
    match t {
        Type::UserType { sik } => {
            out.insert(sik.as_str().to_owned());
        }
        Type::FbInstance { fb } => {
            out.insert(fb.as_str().to_owned());
        }
        Type::Array { elem, .. } => type_refs(elem, out),
        Type::Struct { fields } => {
            for f in fields {
                type_refs(&f.ty, out);
            }
        }
        _ => {}
    }
}

impl<'a> Side<'a> {
    fn new(dev: &'a Device, dev_sik: &'a Sik) -> Result<Self, DiffError> {
        let mut sem = BTreeMap::new();
        let mut calls_to: BTreeMap<Sik, BTreeSet<(Sik, u32, u32)>> = BTreeMap::new();
        let mut typed: BTreeMap<String, BTreeSet<LocRef>> = BTreeMap::new();
        for (sik, u) in &dev.units {
            let h = u.sem_hash().map_err(|e| DiffError::Ir {
                unit: sik.as_str().to_owned(),
                message: e.to_string(),
            })?;
            sem.insert(sik.clone(), h.to_hex());
            if let Some(Body::Networks(nets)) = &u.body {
                for net in nets {
                    for (i, op) in (0_u32..).zip(&net.ops.ops) {
                        if let OpKind::Call {
                            callee: Callee::Unit(c),
                            ..
                        } = &op.kind
                        {
                            calls_to.entry(c.clone()).or_default().insert((
                                sik.clone(),
                                net.ordinal,
                                i,
                            ));
                        }
                    }
                }
            }
            for d in &u.interface {
                let mut refs = BTreeSet::new();
                type_refs(&d.ty, &mut refs);
                for r in refs {
                    typed
                        .entry(r)
                        .or_default()
                        .insert(member_loc(u, sik, &d.name));
                }
            }
        }
        for (sik, d) in &dev.tags {
            let mut refs = BTreeSet::new();
            type_refs(&d.ty, &mut refs);
            for r in refs {
                typed
                    .entry(r)
                    .or_default()
                    .insert(LocRef::Global(Location::decl(sik.clone(), &[])));
            }
        }
        Ok(Self {
            dev,
            dev_sik,
            sem,
            calls_to,
            typed,
        })
    }

    /// The type key under which declarations reference unit `u` (UDT: type SIK; FB: unit SIK).
    fn type_key(&self, u: &Unit, sik: &Sik) -> String {
        if u.kind == UnitKind::Udt {
            match &u.namespace {
                Some(ns) if !ns.is_empty() => Sik::namespaced_type(self.dev_sik, ns, &u.name),
                _ => Sik::type_(self.dev_sik, &u.name),
            }
            .as_str()
            .to_owned()
        } else {
            sik.as_str().to_owned()
        }
    }
}

/// Location of member `name` of unit `u` (DB member: global; code unit: unit-local).
fn member_loc(u: &Unit, sik: &Sik, name: &str) -> LocRef {
    if matches!(u.kind, UnitKind::GlobalDb | UnitKind::InstanceDb) {
        LocRef::Global(Location::db(sik.clone(), &[name]))
    } else {
        LocRef::Local {
            unit: sik.clone(),
            loc: Location::local(name, &[]),
        }
    }
}

/// Old op key → new op key for paired ops of one network pair, for result references
/// (DF-21). A key shared by several old ops whose partners have different keys is ambiguous
/// and left out (the reference then compares unequal: reported, never hidden).
fn result_map(a: &NetData, b: &NetData, pairs: &[(usize, usize)]) -> BTreeMap<String, String> {
    let mut m: BTreeMap<String, Option<String>> = BTreeMap::new();
    for (x, y) in pairs {
        let (ka, kb) = (&a.keys[*x], &b.keys[*y]);
        match m.get(ka) {
            None => {
                m.insert(ka.clone(), Some(kb.clone()));
            }
            Some(Some(prev)) if prev != kb => {
                m.insert(ka.clone(), None);
            }
            Some(_) => {}
        }
    }
    m.into_iter()
        .filter_map(|(k, v)| v.map(|v| (k, v)))
        .collect()
}

/// `v` with every result reference `{"k":"result","op":K,..}` renamed through `map`.
fn map_results(v: &Value, map: &BTreeMap<String, String>) -> Value {
    match v {
        Value::Array(xs) => Value::Array(xs.iter().map(|x| map_results(x, map)).collect()),
        Value::Object(o) => {
            let is_result = matches!(o.get("k"), Some(Value::String(k)) if k == "result");
            let mut out = Object::new();
            for (k, x) in o.iter() {
                let y = match (is_result, k, x) {
                    (true, "op", Value::String(key)) => {
                        Value::from(map.get(key).map_or(key.as_str(), String::as_str))
                    }
                    _ => map_results(x, map),
                };
                out.insert(k, y);
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

/// Per-network data of one version: normalised op keys and values.
struct NetData {
    keys: Vec<String>,
    values: Vec<Value>,
    netkey: String,
}

fn net_data(net: &Network, renames: Option<&Renames>, home: &Sik) -> NetData {
    let mut n = Normaliser::new(&net.ops, renames, Some(home));
    let keys: Vec<String> = (0..net.ops.ops.len()).map(|i| n.key(i)).collect();
    let values: Vec<Value> = net.ops.ops.iter().map(|op| n.op(op)).collect();
    let mut o = Object::new();
    let order = match &net.ops.order {
        OpOrder::Partial { before } => {
            let mut ops: Vec<Value> = keys.iter().map(|k| Value::from(k.as_str())).collect();
            ops.sort_by_cached_key(to_canonical_bytes);
            o.insert("ops", Value::Array(ops));
            let mut pairs: Vec<Value> = closure(keys.len(), before)
                .into_iter()
                .map(|(a, b)| {
                    Value::Array(vec![
                        Value::from(keys[a].as_str()),
                        Value::from(keys[b].as_str()),
                    ])
                })
                .collect();
            pairs.sort_by_cached_key(to_canonical_bytes);
            Value::Array(pairs)
        }
        OpOrder::Sequential => {
            o.insert(
                "ops",
                Value::Array(keys.iter().map(|k| Value::from(k.as_str())).collect()),
            );
            Value::from("seq")
        }
        OpOrder::Cfg { entry, blocks } => {
            o.insert(
                "ops",
                Value::Array(keys.iter().map(|k| Value::from(k.as_str())).collect()),
            );
            let b: Vec<Value> = blocks
                .iter()
                .map(|b| {
                    let succ: BTreeSet<u32> = b.succs.iter().copied().collect();
                    Value::Array(vec![
                        Value::Array(b.ops.iter().map(|x| Value::from(*x)).collect()),
                        Value::Array(succ.into_iter().map(Value::from).collect()),
                    ])
                })
                .collect();
            Value::Array(vec![Value::from(*entry), Value::Array(b)])
        }
    };
    o.insert("order", order);
    o.insert(
        "labels",
        Value::Array(net.labels.iter().map(|l| Value::from(l.as_str())).collect()),
    );
    o.insert("language", lang_text(net));
    o.insert("content", content_kind(&net.content));
    NetData {
        keys,
        values,
        netkey: lp_canon::sha256(&to_canonical_bytes(&Value::Object(o))).to_hex(),
    }
}

fn lang_text(net: &Network) -> String {
    match &net.language {
        Fact::Known { value, source, .. } => format!("{}/{}", value.as_str(), source.as_str()),
        Fact::Unknown { reason } => format!("unknown/{reason}"),
    }
}

fn content_kind(c: &NetworkContent) -> String {
    match c {
        NetworkContent::Empty => "empty".to_owned(),
        NetworkContent::Graph(_) => "graph".to_owned(),
        NetworkContent::Text(_) => "text".to_owned(),
        NetworkContent::Opaque { reason } => format!("opaque:{}", reason.as_str()),
    }
}

/// The primary "target" of a normalised op value, for Level 3 pairing.
fn target_key(v: &Value) -> Vec<u8> {
    if let Value::Object(o) = v {
        let mut k = Object::new();
        for f in [
            "k", "target", "mem", "instance", "callee", "label", "name", "id",
        ] {
            if let Some(x) = o.get(f) {
                k.insert(f, x.clone());
            }
        }
        return to_canonical_bytes(&Value::Object(k));
    }
    Vec::new()
}

fn kind_of(v: &Value) -> String {
    match v {
        Value::Object(o) => match o.get("k") {
            Some(Value::String(s)) => s.clone(),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

fn uid_of(op: &lp_ir::Op) -> Option<u64> {
    op.provenance.iter().find_map(|r| match r.vendor_key {
        VendorKey::Uid(u) => Some(u),
        _ => None,
    })
}

/// The diff engine state.
pub struct Engine<'a> {
    old: Side<'a>,
    new: Side<'a>,
    catalog: &'a Catalogue,
    opts: &'a DiffOptions,
    pub(crate) renames: Renames,
    pub(crate) records: Vec<ChangeRecord>,
    pub(crate) notes: BTreeSet<String>,
    pub(crate) units: Vec<UnitMatch>,
}

impl<'a> Engine<'a> {
    /// Prepares both versions.
    pub fn new(
        old: (&'a Device, &'a Sik),
        new: (&'a Device, &'a Sik),
        catalog: &'a Catalogue,
        opts: &'a DiffOptions,
    ) -> Result<Self, DiffError> {
        Ok(Self {
            old: Side::new(old.0, old.1)?,
            new: Side::new(new.0, new.1)?,
            catalog,
            opts,
            renames: Renames::default(),
            records: Vec::new(),
            notes: BTreeSet::new(),
            units: Vec::new(),
        })
    }

    fn push(&mut self, r: ChangeRecord) {
        self.records.push(r.seal());
    }

    /// Runs every level.
    pub fn run(&mut self) {
        let pairs = self.match_units();
        self.match_tags();
        for (o, n) in &pairs {
            self.match_members(o, n);
        }
        self.device_facts();
        self.tasks();
        self.tags();
        for (o, n) in pairs {
            self.unit_pair(&o, &n);
        }
        self.unmatched_units();
        self.records.sort_by_key(ChangeRecord::sort_key);
    }

    // ---- Level 1: units -------------------------------------------------------------

    #[allow(
        clippy::too_many_lines,
        reason = "the three matching steps of Level 1 in order"
    )]
    fn match_units(&mut self) -> Vec<(Sik, Sik)> {
        let (od, nd) = (self.old.dev, self.new.dev);
        let mut pairs: Vec<(Sik, Sik)> = od
            .units
            .keys()
            .filter(|s| nd.units.contains_key(*s))
            .map(|s| (s.clone(), s.clone()))
            .collect();
        let mut un_o: BTreeSet<Sik> = od
            .units
            .keys()
            .filter(|s| !nd.units.contains_key(*s))
            .cloned()
            .collect();
        let mut un_n: BTreeSet<Sik> = nd
            .units
            .keys()
            .filter(|s| !od.units.contains_key(*s))
            .cloned()
            .collect();
        // Step 2: equal unit.sem and kind → renamed (pairs in SIK order within a group).
        let mut groups: BTreeMap<(UnitKind, String), (Vec<Sik>, Vec<Sik>)> = BTreeMap::new();
        for s in &un_o {
            groups
                .entry((od.units[s].kind, self.old.sem[s].clone()))
                .or_default()
                .0
                .push(s.clone());
        }
        for s in &un_n {
            groups
                .entry((nd.units[s].kind, self.new.sem[s].clone()))
                .or_default()
                .1
                .push(s.clone());
        }
        for (a, b) in groups.values() {
            for (x, y) in a.iter().zip(b) {
                un_o.remove(x);
                un_n.remove(y);
                self.renames.units.insert(x.clone(), y.clone());
                pairs.push((x.clone(), y.clone()));
            }
        }
        // Step 3: similarity ≥ θ_unit among the same kind → renamed and modified.
        let sig = |u: &Unit| -> Vec<String> {
            match &u.body {
                Some(Body::Networks(nets)) => nets
                    .iter()
                    .flat_map(|n| {
                        n.ops
                            .op_hashes()
                            .unwrap_or_default()
                            .into_iter()
                            .map(|h| h.to_hex())
                    })
                    .collect(),
                _ => u
                    .interface
                    .iter()
                    .map(|d| {
                        lp_canon::sha256(&to_canonical_bytes(&d.to_canonical(Form::Semantic)))
                            .to_hex()
                    })
                    .collect(),
            }
        };
        let mut cands = Vec::new();
        for x in &un_o {
            let (ux, sx) = (&od.units[x], sig(&od.units[x]));
            for y in &un_n {
                let uy = &nd.units[y];
                if ux.kind != uy.kind {
                    continue;
                }
                let sy = sig(uy);
                if sx.is_empty() && sy.is_empty() {
                    continue;
                }
                cands.push((dice(&sx, &sy), x.clone(), y.clone()));
            }
        }
        for (x, y) in greedy(cands, self.opts.theta_unit) {
            un_o.remove(&x);
            un_n.remove(&y);
            self.renames.units.insert(x.clone(), y.clone());
            pairs.push((x, y));
        }
        pairs.sort();
        for s in un_o {
            self.units.push(UnitMatch {
                old: Some(s),
                new: None,
                status: UnitStatus::Removed,
            });
        }
        for s in un_n {
            self.units.push(UnitMatch {
                old: None,
                new: Some(s),
                status: UnitStatus::Added,
            });
        }
        pairs
    }

    fn match_tags(&mut self) {
        let (od, nd) = (self.old.dev, self.new.dev);
        let un_o: Vec<&Sik> = od
            .tags
            .keys()
            .filter(|s| !nd.tags.contains_key(*s))
            .collect();
        let un_n: Vec<&Sik> = nd
            .tags
            .keys()
            .filter(|s| !od.tags.contains_key(*s))
            .collect();
        let mut by: BTreeMap<Vec<u8>, (Vec<&Sik>, Vec<&Sik>)> = BTreeMap::new();
        for s in un_o {
            by.entry(without_name(&od.tags[s])).or_default().0.push(s);
        }
        for s in un_n {
            by.entry(without_name(&nd.tags[s])).or_default().1.push(s);
        }
        // Unique pairs only: an ambiguous group stays removed + added (DF-04).
        for (a, b) in by.values() {
            if let ([x], [y]) = (a.as_slice(), b.as_slice()) {
                self.renames.tags.insert((*x).clone(), (*y).clone());
            }
        }
    }

    fn match_members(&mut self, o: &Sik, n: &Sik) {
        let (uo, un) = (&self.old.dev.units[o], &self.new.dev.units[n]);
        let names_n: BTreeSet<&str> = un.interface.iter().map(|d| d.name.as_str()).collect();
        let names_o: BTreeSet<&str> = uo.interface.iter().map(|d| d.name.as_str()).collect();
        let mut by: BTreeMap<Vec<u8>, (Vec<&str>, Vec<&str>)> = BTreeMap::new();
        for d in uo
            .interface
            .iter()
            .filter(|d| !names_n.contains(d.name.as_str()))
        {
            by.entry(without_name(d)).or_default().0.push(&d.name);
        }
        for d in un
            .interface
            .iter()
            .filter(|d| !names_o.contains(d.name.as_str()))
        {
            by.entry(without_name(d)).or_default().1.push(&d.name);
        }
        for (a, b) in by.values() {
            if let ([x], [y]) = (a.as_slice(), b.as_slice()) {
                self.renames
                    .members
                    .entry(o.clone())
                    .or_default()
                    .insert((*x).to_owned(), (*y).to_owned());
            }
        }
    }

    // ---- Device, tasks, runtime groups ---------------------------------------------------

    fn device_facts(&mut self) {
        let (a, b) = (self.old.dev, self.new.dev);
        let mut edits = Vec::new();
        let mut cmp = |at: &str, x: String, y: String| {
            if x != y {
                edits.push(Edit {
                    at: at.to_owned(),
                    category: Category::Attribute,
                    old: Some(x),
                    new: Some(y),
                });
            }
        };
        if !fact_eq(&a.processor_type, &b.processor_type) {
            cmp(
                "processor_type",
                fact_text(&a.processor_type),
                fact_text(&b.processor_type),
            );
        }
        if !fact_eq(&a.safety_level, &b.safety_level) {
            cmp(
                "safety_level",
                fact_text(&a.safety_level),
                fact_text(&b.safety_level),
            );
        }
        if a.safety_info != b.safety_info {
            cmp(
                "safety_info",
                format!("{:?}", a.safety_info),
                format!("{:?}", b.safety_info),
            );
        }
        if !fact_eq(&a.process_image_model, &b.process_image_model) {
            cmp(
                "process_image_model",
                fact_text(&a.process_image_model),
                fact_text(&b.process_image_model),
            );
        }
        if !edits.is_empty() {
            let mut r = ChangeRecord::new(Some(ElementRef::Device), Some(ElementRef::Device));
            r.categories.insert(Category::Attribute);
            r.edits = edits;
            r.seeds_old.insert(SeedRef::Device);
            r.seeds_new.insert(SeedRef::Device);
            r.note = Some("device-level change; not localised to code".to_owned());
            self.push(r);
        }
        let sigs = |d: &Device| -> Vec<String> { d.signatures.iter().map(fact_text).collect() };
        if sigs(a) != sigs(b) {
            let mut r = ChangeRecord::new(Some(ElementRef::Device), Some(ElementRef::Device));
            r.categories.insert(Category::Attribute);
            r.semantic = false;
            r.edits.push(Edit {
                at: "signatures".to_owned(),
                category: Category::Attribute,
                old: Some(sigs(a).join(", ")),
                new: Some(sigs(b).join(", ")),
            });
            r.note = Some(
                "signatures are evidence of a change, not code; the code changes are listed \
                 separately"
                    .to_owned(),
            );
            self.push(r);
        }
    }

    /// Task roots compare after mapping the old roots through the unit renames.
    fn roots_eq(&self, x: &Fact<BTreeSet<Sik>>, y: &Fact<BTreeSet<Sik>>) -> bool {
        match (x, y) {
            (
                Fact::Known {
                    value: p,
                    source: s,
                    ..
                },
                Fact::Known {
                    value: q,
                    source: t,
                    ..
                },
            ) => {
                let p: BTreeSet<Sik> = p.iter().map(|u| self.renames.unit(u)).collect();
                s == t && &p == q
            }
            _ => fact_eq(x, y),
        }
    }

    /// For two known root sets of one task: the seeds of the roots only in the old version,
    /// of the roots only in the new version, and the roots in both (new SIKs). `None` when a
    /// root set is not known.
    fn moved_roots(
        &self,
        x: &Fact<BTreeSet<Sik>>,
        y: &Fact<BTreeSet<Sik>>,
    ) -> Option<(BTreeSet<SeedRef>, BTreeSet<SeedRef>, BTreeSet<Sik>)> {
        let (Fact::Known { value: p, .. }, Fact::Known { value: q, .. }) = (x, y) else {
            return None;
        };
        let mapped: BTreeMap<Sik, &Sik> = p.iter().map(|u| (self.renames.unit(u), u)).collect();
        let old_only = mapped
            .iter()
            .filter(|(m, _)| !q.contains(*m))
            .map(|(_, u)| SeedRef::Unit { unit: (*u).clone() })
            .collect();
        let new_only = q
            .iter()
            .filter(|u| !mapped.contains_key(*u))
            .map(|u| SeedRef::Unit { unit: u.clone() })
            .collect();
        let kept = q
            .iter()
            .filter(|u| mapped.contains_key(*u))
            .cloned()
            .collect();
        Some((old_only, new_only, kept))
    }

    #[allow(
        clippy::too_many_lines,
        reason = "tasks and F-runtime groups, field by field"
    )]
    fn tasks(&mut self) {
        let (a, b) = (self.old.dev, self.new.dev);
        let keys: BTreeSet<&Sik> = a.tasks.keys().chain(b.tasks.keys()).collect();
        let roots = |t: &lp_ir::Task| -> BTreeSet<SeedRef> {
            match &t.roots {
                Fact::Known { value, .. } => value
                    .iter()
                    .map(|u| SeedRef::Unit { unit: u.clone() })
                    .collect(),
                Fact::Unknown { .. } => BTreeSet::from([SeedRef::Device]),
            }
        };
        // A renamed OB renames its task: the unit records carry the change.
        let mut renamed_tasks: BTreeSet<Sik> = BTreeSet::new();
        for (o, n) in &self.renames.units {
            if let (Some(uo), Some(un)) = (a.units.get(o), b.units.get(n)) {
                renamed_tasks.insert(Sik::task(self.old.dev_sik, &uo.name));
                renamed_tasks.insert(Sik::task(self.new.dev_sik, &un.name));
            }
        }
        let unscheduled = (
            Sik::task(self.old.dev_sik, lp_model::tasks::UNSCHEDULED),
            Sik::task(self.new.dev_sik, lp_model::tasks::UNSCHEDULED),
        );
        for k in keys {
            // The pseudo-task of uncalled units is derived from the call graph (DF-11).
            if *k == unscheduled.0 || *k == unscheduled.1 {
                continue;
            }
            let (x, y) = (a.tasks.get(k), b.tasks.get(k));
            let mut edits = Vec::new();
            if let (Some(x), Some(y)) = (x, y) {
                {
                    let mut f = |at: &str, eq: bool, p: String, q: String| {
                        if !eq {
                            edits.push(Edit {
                                at: at.to_owned(),
                                category: Category::Attribute,
                                old: Some(p),
                                new: Some(q),
                            });
                        }
                    };
                    f(
                        "kind",
                        fact_eq(&x.kind, &y.kind),
                        fact_text(&x.kind),
                        fact_text(&y.kind),
                    );
                    f(
                        "priority",
                        fact_eq(&x.priority, &y.priority),
                        fact_text(&x.priority),
                        fact_text(&y.priority),
                    );
                    f(
                        "period_ns",
                        fact_eq(&x.period_ns, &y.period_ns),
                        fact_text(&x.period_ns),
                        fact_text(&y.period_ns),
                    );
                    f(
                        "roots",
                        self.roots_eq(&x.roots, &y.roots),
                        roots_text(&x.roots),
                        roots_text(&y.roots),
                    );
                    f(
                        "class",
                        fact_eq(&x.class, &y.class),
                        fact_text(&x.class),
                        fact_text(&y.class),
                    );
                    f(
                        "restart_only",
                        x.restart_only == y.restart_only,
                        x.restart_only.to_string(),
                        y.restart_only.to_string(),
                    );
                }
            }
            let added = x.is_none();
            let removed = y.is_none();
            if edits.is_empty() && !added && !removed {
                continue;
            }
            // A renamed OB renames its task: the unit records carry the change.
            if (added || removed) && renamed_tasks.contains(k) {
                continue;
            }
            let el = ElementRef::Task { sik: k.clone() };
            let mut r = ChangeRecord::new(x.map(|_| el.clone()), y.map(|_| el.clone()));
            r.categories.insert(if added {
                Category::Added
            } else if removed {
                Category::Removed
            } else {
                Category::Attribute
            });
            // The task class is derived from what the task reaches (IR §4.5), i.e. from the
            // call graph; the calls themselves are change records, and units that move between
            // contexts get their own record (DF-19). A class-only change is informational.
            let derived_only = !added && !removed && edits.iter().all(|e| e.at == "class");
            // DF-22 (holdout2 F-5): only the program list of a declared task changed (a program
            // moved into or out of it). The moved programs are seeded; the programs the task
            // ran before and still runs keep their code and their task, so they are not seeded.
            // That their timing may change (more work in the task) is outside the model
            // (§a.9); it is stated in an informational `timing` record below.
            let moved = match (x, y) {
                (Some(tx), Some(ty))
                    if !edits.is_empty() && edits.iter().all(|e| e.at == "roots") =>
                {
                    self.moved_roots(&tx.roots, &ty.roots)
                }
                _ => None,
            };
            r.edits = edits;
            if let Some(t) = x {
                if !derived_only {
                    r.seeds_old = match &moved {
                        Some((o, _, _)) => o.clone(),
                        None => roots(t),
                    };
                }
                r.source_old = srcs(&t.provenance);
            }
            if let Some(t) = y {
                if !derived_only {
                    r.seeds_new = match &moved {
                        Some((_, n, _)) => n.clone(),
                        None => roots(t),
                    };
                }
                r.source_new = srcs(&t.provenance);
            }
            if let Some((_, _, kept)) = &moved
                && !kept.is_empty()
            {
                let mut t = ChangeRecord::new(Some(el.clone()), Some(el.clone()));
                t.categories.insert(Category::Attribute);
                t.tags.insert(Tag::Timing);
                t.semantic = false;
                t.edits.push(Edit {
                    at: "roots.timing".to_owned(),
                    category: Category::Attribute,
                    old: None,
                    new: Some(
                        kept.iter()
                            .map(|u| crate::sik_name(u.as_str()))
                            .collect::<Vec<_>>()
                            .join(", "),
                    ),
                });
                t.note = Some(
                    "programs this task runs in both versions: their code and task are \
                     unchanged, but the task's work changed, so their timing may change \
                     (timing is not modelled, ANALYSIS_SPEC §a.9); informational"
                        .to_owned(),
                );
                t.source_old.clone_from(&r.source_old);
                t.source_new.clone_from(&r.source_new);
                self.push(t);
            }
            if derived_only {
                r.semantic = false;
                r.note = Some("derived from the call graph (DF-19); informational".to_owned());
            }
            self.push(r);
        }
        let keys: BTreeSet<&Sik> = a
            .runtime_groups
            .keys()
            .chain(b.runtime_groups.keys())
            .collect();
        for k in keys {
            let (x, y) = (a.runtime_groups.get(k), b.runtime_groups.get(k));
            let mut edits = Vec::new();
            if let (Some(x), Some(y)) = (x, y) {
                let mut f = |at: &str, eq: bool, p: String, q: String| {
                    if !eq {
                        edits.push(Edit {
                            at: at.to_owned(),
                            category: Category::Attribute,
                            old: Some(p),
                            new: Some(q),
                        });
                    }
                };
                f(
                    "calling_task",
                    fact_eq(&x.calling_task, &y.calling_task),
                    fact_text(&x.calling_task),
                    fact_text(&y.calling_task),
                );
                f(
                    "main_block",
                    fact_eq(&x.main_block, &y.main_block),
                    fact_text(&x.main_block),
                    fact_text(&y.main_block),
                );
                f(
                    "cycle_time_ns",
                    fact_eq(&x.cycle_time_ns, &y.cycle_time_ns),
                    fact_text(&x.cycle_time_ns),
                    fact_text(&y.cycle_time_ns),
                );
                f(
                    "f_monitoring_time_ns",
                    fact_eq(&x.f_monitoring_time_ns, &y.f_monitoring_time_ns),
                    fact_text(&x.f_monitoring_time_ns),
                    fact_text(&y.f_monitoring_time_ns),
                );
                f(
                    "members",
                    x.members == y.members,
                    format!("{:?}", x.members),
                    format!("{:?}", y.members),
                );
                f(
                    "group_signature",
                    fact_eq(&x.group_signature, &y.group_signature),
                    fact_text(&x.group_signature),
                    fact_text(&y.group_signature),
                );
            }
            if edits.is_empty() && x.is_some() && y.is_some() {
                continue;
            }
            // Only the signature changed: evidence of a change, not code (informational).
            // Members are derived from the call graph (IR §4.4): a call change that adds or
            // removes members is its own record, and every unit whose contexts changed gets
            // an execution record (DF-19). Seeding the main block for a members-only change
            // flagged every function of the group (finding F-1), so it is informational.
            let only_sig = !edits.is_empty()
                && edits
                    .iter()
                    .all(|e| e.at == "group_signature" || e.at == "members");
            let timing = !edits.is_empty()
                && edits
                    .iter()
                    .all(|e| e.at == "cycle_time_ns" || e.at == "f_monitoring_time_ns");
            let el = ElementRef::RuntimeGroup { sik: k.clone() };
            let mut r = ChangeRecord::new(x.map(|_| el.clone()), y.map(|_| el.clone()));
            r.categories.insert(match (x, y) {
                (None, _) => Category::Added,
                (_, None) => Category::Removed,
                _ => Category::Attribute,
            });
            if timing {
                r.tags.insert(Tag::Timing);
            }
            r.semantic = !only_sig;
            r.edits = edits;
            let main = |g: &lp_ir::RuntimeGroup| -> BTreeSet<SeedRef> {
                match &g.main_block {
                    Fact::Known { value, .. } => BTreeSet::from([SeedRef::Unit {
                        unit: value.clone(),
                    }]),
                    Fact::Unknown { .. } => g
                        .members
                        .iter()
                        .map(|u| SeedRef::Unit { unit: u.clone() })
                        .collect(),
                }
            };
            if let Some(g) = x {
                r.seeds_old = main(g);
            }
            if let Some(g) = y {
                r.seeds_new = main(g);
            }
            self.push(r);
        }
    }

    // ---- Tags -----------------------------------------------------------------------------

    fn tags(&mut self) {
        let (a, b) = (self.old.dev, self.new.dev);
        let inv: BTreeSet<Sik> = self.renames.tags.values().cloned().collect();
        for (k, x) in &a.tags {
            let nk = self.renames.tags.get(k).unwrap_or(k);
            let Some(y) = b.tags.get(nk) else {
                let lo = LocRef::Global(Location::decl(k.clone(), &[]));
                let el = ElementRef::Tag {
                    sik: k.clone(),
                    name: x.name.clone(),
                };
                let mut r = ChangeRecord::new(Some(el), None);
                r.categories.insert(Category::Removed);
                r.value_old = Some(render(&x.to_canonical(Form::Semantic)));
                r.source_old = srcs(&x.provenance);
                r.seeds_old.insert(SeedRef::Access(lo));
                self.push(r);
                continue;
            };
            let edits = decl_edits(x, y);
            let renamed = nk != k;
            if edits.is_empty() && !renamed {
                continue;
            }
            let (lo, ln) = (
                LocRef::Global(Location::decl(k.clone(), &[])),
                LocRef::Global(Location::decl(nk.clone(), &[])),
            );
            let mut r = ChangeRecord::new(
                Some(ElementRef::Tag {
                    sik: k.clone(),
                    name: x.name.clone(),
                }),
                Some(ElementRef::Tag {
                    sik: nk.clone(),
                    name: y.name.clone(),
                }),
            );
            if renamed {
                r.categories.insert(Category::Renamed);
                r.note = Some(
                    "renamed; accesses by name from outside the PLC program (HMI, \
                     communication) are not modelled: review them"
                        .to_owned(),
                );
            }
            r.categories.extend(edits.iter().map(|e| e.category));
            if !edits.is_empty() && edits.iter().all(is_restart_edit) {
                r.tags.insert(Tag::RestartOnly);
            }
            r.semantic = !edits.is_empty();
            r.seeds_old = decl_seeds(&edits, &lo);
            r.seeds_new = decl_seeds(&edits, &ln);
            r.edits = edits;
            r.source_old = srcs(&x.provenance);
            r.source_new = srcs(&y.provenance);
            self.push(r);
        }
        for (k, y) in &b.tags {
            if a.tags.contains_key(k) || inv.contains(k) {
                continue;
            }
            let el = ElementRef::Tag {
                sik: k.clone(),
                name: y.name.clone(),
            };
            let mut r = ChangeRecord::new(None, Some(el));
            r.categories.insert(Category::Added);
            r.value_new = Some(render(&y.to_canonical(Form::Semantic)));
            r.source_new = srcs(&y.provenance);
            r.seeds_new
                .insert(SeedRef::Access(LocRef::Global(Location::decl(
                    k.clone(),
                    &[],
                ))));
            self.push(r);
        }
    }

    // ---- Units ----------------------------------------------------------------------------

    fn unmatched_units(&mut self) {
        let list: Vec<UnitMatch> = self
            .units
            .iter()
            .filter(|m| matches!(m.status, UnitStatus::Added | UnitStatus::Removed))
            .cloned()
            .collect();
        for m in list {
            let (side, sik) = match (&m.old, &m.new) {
                (Some(o), None) => (&self.old, o),
                (None, Some(n)) => (&self.new, n),
                _ => continue,
            };
            let u = &side.dev.units[sik];
            let el = ElementRef::Unit {
                unit: sik.clone(),
                name: unit_name(u),
            };
            let mut seeds = Self::unit_seeds(side, sik);
            // Users of a removed/added type or FB type: their accesses change meaning.
            for l in side.typed.get(&side.type_key(u, sik)).into_iter().flatten() {
                seeds.insert(SeedRef::Access(l.clone()));
            }
            if is_data(u.kind) {
                seeds.insert(SeedRef::Access(LocRef::Global(Location::db(
                    sik.clone(),
                    &[],
                ))));
            }
            let src = srcs(&u.provenance);
            let mut r = if m.status == UnitStatus::Removed {
                let mut r = ChangeRecord::new(Some(el), None);
                r.categories.insert(Category::Removed);
                r.seeds_old = seeds;
                r.source_old = src;
                r
            } else {
                let mut r = ChangeRecord::new(None, Some(el));
                r.categories.insert(Category::Added);
                r.seeds_new = seeds;
                r.source_new = src;
                r
            };
            r.note = Some(format!("{} {}", u.kind.as_str(), unit_name(u)));
            self.push(r);
        }
    }

    #[allow(
        clippy::too_many_lines,
        reason = "unit attributes, interface and body in specification order"
    )]
    fn unit_pair(&mut self, o: &Sik, n: &Sik) {
        let (uo, un) = (&self.old.dev.units[o], &self.new.dev.units[n]);
        let renamed = o != n;
        let same = self.old.sem[o] == self.new.sem[n];
        let el_o = ElementRef::Unit {
            unit: o.clone(),
            name: unit_name(uo),
        };
        let el_n = ElementRef::Unit {
            unit: n.clone(),
            name: unit_name(un),
        };
        let before = self.records.len();
        if renamed {
            let mut r = ChangeRecord::new(Some(el_o.clone()), Some(el_n.clone()));
            r.categories.insert(Category::Renamed);
            r.semantic = false;
            r.note = Some(if same {
                "renamed, content unchanged (equal unit.sem)".to_owned()
            } else {
                "renamed and modified (similarity at or above the threshold)".to_owned()
            });
            r.source_old = srcs(&uo.provenance);
            r.source_new = srcs(&un.provenance);
            self.push(r);
        }
        if same {
            // Equal `unit.sem` hides document order (presentation, FR-032); an order-sensitive
            // pair of graph ops may still have swapped (O-06a, DF-08).
            if let (Some(Body::Networks(a)), Some(Body::Networks(b))) = (&uo.body, &un.body)
                && doc_order_differs(a, b)
            {
                let before = self.records.len();
                self.networks(o, n, a, b);
                if self.records[before..].iter().any(|r| r.semantic) {
                    self.units.push(UnitMatch {
                        old: Some(o.clone()),
                        new: Some(n.clone()),
                        status: if renamed {
                            UnitStatus::RenamedModified
                        } else {
                            UnitStatus::Modified
                        },
                    });
                    return;
                }
            }
            self.units.push(UnitMatch {
                old: Some(o.clone()),
                new: Some(n.clone()),
                status: if renamed {
                    UnitStatus::Renamed
                } else {
                    UnitStatus::Unchanged
                },
            });
            return;
        }
        // Unit attributes.
        let mut edits = Vec::new();
        let mut att = |at: &str, cat: Category, eq: bool, p: String, q: String| {
            if !eq {
                edits.push(Edit {
                    at: at.to_owned(),
                    category: cat,
                    old: Some(p),
                    new: Some(q),
                });
            }
        };
        att(
            "kind",
            Category::Logic,
            uo.kind == un.kind,
            uo.kind.as_str().to_owned(),
            un.kind.as_str().to_owned(),
        );
        att(
            "language",
            Category::Attribute,
            fact_eq(&uo.language, &un.language),
            fact_text(&uo.language),
            fact_text(&un.language),
        );
        att(
            "safety",
            Category::Attribute,
            uo.safety == un.safety,
            format!("{} ({})", uo.safety.class.as_str(), uo.safety.reason),
            format!("{} ({})", un.safety.class.as_str(), un.safety.reason),
        );
        att(
            "protection",
            Category::Attribute,
            fact_eq(&uo.protection, &un.protection),
            fact_text(&uo.protection),
            fact_text(&un.protection),
        );
        att(
            "number",
            Category::Attribute,
            opt_fact_eq(uo.number.as_ref(), un.number.as_ref()),
            uo.number
                .as_ref()
                .map_or_else(|| "absent".to_owned(), fact_text),
            un.number
                .as_ref()
                .map_or_else(|| "absent".to_owned(), fact_text),
        );
        // Data-block start values of a `BEGIN` section are unit attributes `init:<location>`
        // (lp-lower L-14): compared apart from the other attributes, as start values of the
        // members they name (DF-25, holdout2 F-3).
        let (ao, an) = (
            without_init(&uo.attributes).to_canonical(Form::Semantic),
            without_init(&un.attributes).to_canonical(Form::Semantic),
        );
        att(
            "attributes",
            Category::Attribute,
            ao == an,
            render(&ao),
            render(&an),
        );
        if !edits.is_empty() {
            let mut r = ChangeRecord::new(Some(el_o.clone()), Some(el_n.clone()));
            r.categories.extend(edits.iter().map(|e| e.category));
            r.edits = edits;
            r.seeds_old = Self::unit_seeds(&self.old, o);
            r.seeds_new = Self::unit_seeds(&self.new, n);
            r.source_old = srcs(&uo.provenance);
            r.source_new = srcs(&un.provenance);
            self.push(r);
        }
        self.init_attributes(o, n, &el_o, &el_n);
        self.interface(o, n);
        // Body.
        match (&uo.body, &un.body) {
            (Some(Body::Networks(a)), Some(Body::Networks(b))) => self.networks(o, n, a, b),
            (None, None) => {}
            (Some(Body::Opaque(a)), Some(Body::Opaque(b))) if a == b => {}
            (bo, bn) => {
                let mut r = ChangeRecord::new(Some(el_o.clone()), Some(el_n.clone()));
                r.categories.insert(Category::Logic);
                let show = |b: Option<&Body>| match b {
                    None => "no body".to_owned(),
                    Some(Body::Networks(n)) => format!("{} networks", n.len()),
                    Some(Body::Opaque(x)) => format!(
                        "opaque ({}, content {}{})",
                        x.reason.as_str(),
                        x.content_status.as_str(),
                        x.content_digest
                            .map(|d| format!(", digest {}", &d.to_hex()[..16]))
                            .unwrap_or_default()
                    ),
                };
                r.edits.push(Edit {
                    at: "body".to_owned(),
                    category: Category::Logic,
                    old: Some(show(bo.as_ref())),
                    new: Some(show(bn.as_ref())),
                });
                r.seeds_old = Self::unit_seeds(&self.old, o);
                r.seeds_new = Self::unit_seeds(&self.new, n);
                r.source_old = srcs(&uo.provenance);
                r.source_new = srcs(&un.provenance);
                self.push(r);
            }
        }
        let changed = self.records[before..].iter().any(|r| r.semantic);
        self.units.push(UnitMatch {
            old: Some(o.clone()),
            new: Some(n.clone()),
            status: match (renamed, changed) {
                (false, false) => UnitStatus::Unchanged,
                (true, false) => UnitStatus::Renamed,
                (false, true) => UnitStatus::Modified,
                (true, true) => UnitStatus::RenamedModified,
            },
        });
    }

    /// Seeds of a unit-level change (unit attributes, kind, protection, body) of unit `sik`
    /// (ADR-0057, holdout3 C-2). A code unit: the unit (its code and entry nodes). A data
    /// block has no code, so a unit seed maps to no graph node and the change was lost
    /// (`unmapped_seeds`, e.g. `lp.db.based_on` `IEC_COUNTER` -> `IEC_SCOUNTER`): its
    /// storage is what the change can alter, so every access of the whole block is seeded
    /// (§f.7 "type change -> every op that reads or writes l"). A UDT: every declaration
    /// typed with it. A tag table: nothing (it has no storage or code of its own; its tags
    /// are compared one by one as tags). Any other unit keeps the unit seed; lp-impact
    /// answers at least unknown for a unit seed it cannot place (IM-27).
    fn unit_seeds(side: &Side<'_>, sik: &Sik) -> BTreeSet<SeedRef> {
        let Some(u) = side.dev.units.get(sik) else {
            return BTreeSet::from([SeedRef::Unit { unit: sik.clone() }]);
        };
        match u.kind {
            UnitKind::GlobalDb | UnitKind::InstanceDb => BTreeSet::from([SeedRef::Access(
                LocRef::Global(Location::db(sik.clone(), &[])),
            )]),
            UnitKind::Udt => side
                .typed
                .get(&side.type_key(u, sik))
                .into_iter()
                .flatten()
                .map(|l| SeedRef::Access(l.clone()))
                .collect(),
            UnitKind::TagTable => BTreeSet::new(),
            _ => BTreeSet::from([SeedRef::Unit { unit: sik.clone() }]),
        }
    }

    /// Ops of unit `u` (in one version) that access local `name`.
    fn local_users(side: &Side<'_>, u: &Sik, name: &str) -> BTreeSet<SeedRef> {
        let mut out = BTreeSet::new();
        let l = Location::local(name, &[]);
        if let Some(Body::Networks(nets)) = side.dev.units.get(u).and_then(|x| x.body.as_ref()) {
            for net in nets {
                for (i, op) in (0_u32..).zip(&net.ops.ops) {
                    if touches(&net.ops, op, &l) {
                        out.insert(SeedRef::Op {
                            unit: u.clone(),
                            net: net.ordinal,
                            op: i,
                        });
                    }
                }
            }
        }
        out
    }

    /// Seeds of a changed member: location seeds, local users, callers (interface),
    /// declarations typed with the unit (UDT / FB instances).
    /// Changed data-block start values kept as unit attributes `init:<location>` (DF-25): one
    /// `restart-only` record whose seeds are the initial values of the members the changed
    /// keys name (a key that names no member seeds every member of the unit).
    fn init_attributes(&mut self, o: &Sik, n: &Sik, el_o: &ElementRef, el_n: &ElementRef) {
        let (uo, un) = (&self.old.dev.units[o], &self.new.dev.units[n]);
        let (io, inn) = (init_attrs(&uo.attributes), init_attrs(&un.attributes));
        let keys: BTreeSet<&str> = io
            .keys()
            .chain(inn.keys())
            .copied()
            .filter(|k| io.get(k) != inn.get(k))
            .collect();
        if keys.is_empty() {
            return;
        }
        let start = [Edit {
            at: "start".to_owned(),
            category: Category::Attribute,
            old: None,
            new: None,
        }];
        let seeds = |side: &Side<'_>, u: &Sik, unit: &Unit| -> BTreeSet<SeedRef> {
            let mut out = BTreeSet::new();
            for k in &keys {
                let named: Vec<&Declaration> = unit
                    .interface
                    .iter()
                    .filter(|d| k.starts_with(&init_key_prefix(&d.name)))
                    .collect();
                let decls: Vec<&Declaration> = if named.is_empty() {
                    unit.interface.iter().collect()
                } else {
                    named
                };
                for d in decls {
                    out.extend(Self::member_seeds(side, u, d, &start));
                }
            }
            out
        };
        let mut r = ChangeRecord::new(Some(el_o.clone()), Some(el_n.clone()));
        r.categories.insert(Category::Attribute);
        r.tags.insert(Tag::RestartOnly);
        r.seeds_old = seeds(&self.old, o, uo);
        r.seeds_new = seeds(&self.new, n, un);
        r.edits = keys
            .iter()
            .map(|k| Edit {
                at: format!("attributes.{k}"),
                category: Category::Attribute,
                old: io.get(k).map(|a| a.value.clone()),
                new: inn.get(k).map(|a| a.value.clone()),
            })
            .collect();
        r.note = Some("data-block start value (BEGIN section) changed".to_owned());
        r.source_old = srcs(&uo.provenance);
        r.source_new = srcs(&un.provenance);
        self.push(r);
    }

    fn member_seeds(
        side: &Side<'_>,
        u: &Sik,
        d: &Declaration,
        edits: &[Edit],
    ) -> BTreeSet<SeedRef> {
        let unit = &side.dev.units[u];
        let mut seeds = BTreeSet::new();
        let loc = member_loc(unit, u, &d.name);
        if unit.kind == UnitKind::Udt {
            for l in side
                .typed
                .get(&side.type_key(unit, u))
                .into_iter()
                .flatten()
            {
                seeds.insert(SeedRef::Access(l.clone()));
            }
            return seeds;
        }
        seeds.extend(decl_seeds(edits, &loc));
        if matches!(loc, LocRef::Local { .. }) {
            seeds.extend(Self::local_users(side, u, &d.name));
        }
        let interface = edits.iter().any(|e| e.category == Category::Interface);
        let param = matches!(
            d.scope,
            Scope::Input | Scope::Output | Scope::InOut | Scope::Return
        );
        // A static, temp or constant member is not passed at a call: its users inside the
        // unit (`local_users`) and, for statics, the instance storage of every declaration
        // typed with the unit (below) carry the change. Seeding every call op of the unit and
        // its entry nodes as well seeded every implicit global of the call (`Link` nodes),
        // i.e. every output the unit writes (finding F-1: a retyped multi-instance flagged
        // every function of the F-program). DF-20.
        let local_only = matches!(d.scope, Scope::Static | Scope::Temp | Scope::Constant);
        if param || (interface && !local_only) {
            seeds.insert(SeedRef::Entry { unit: u.clone() });
            for (cu, net, op) in side.calls_to.get(u).into_iter().flatten() {
                seeds.insert(SeedRef::Op {
                    unit: cu.clone(),
                    net: *net,
                    op: *op,
                });
            }
        }
        if interface || param {
            for l in side
                .typed
                .get(&side.type_key(unit, u))
                .into_iter()
                .flatten()
            {
                seeds.insert(SeedRef::Access(match l {
                    LocRef::Global(g) => {
                        LocRef::Global(g.clone().with(lp_ir::Sel::Field(d.name.clone())))
                    }
                    LocRef::Local { unit, loc } => LocRef::Local {
                        unit: unit.clone(),
                        loc: loc.clone().with(lp_ir::Sel::Field(d.name.clone())),
                    },
                }));
            }
        }
        seeds
    }

    #[allow(
        clippy::too_many_lines,
        reason = "removed, changed, added members and member order"
    )]
    fn interface(&mut self, o: &Sik, n: &Sik) {
        let (uo, un) = (&self.old.dev.units[o], &self.new.dev.units[n]);
        let ren = self.renames.members.get(o).cloned().unwrap_or_default();
        let inv: BTreeMap<&String, &String> = ren.iter().map(|(a, b)| (b, a)).collect();
        let by_n: BTreeMap<&str, &Declaration> =
            un.interface.iter().map(|d| (d.name.as_str(), d)).collect();
        let by_o: BTreeMap<&str, &Declaration> =
            uo.interface.iter().map(|d| (d.name.as_str(), d)).collect();
        let member = |u: &Unit, s: &Sik, m: &str| ElementRef::Member {
            unit: s.clone(),
            name: unit_name(u),
            member: m.to_owned(),
        };
        let mut recs = Vec::new();
        for d in &uo.interface {
            let nn = ren.get(&d.name).map_or(d.name.as_str(), String::as_str);
            match by_n.get(nn) {
                None => {
                    let edits = vec![Edit {
                        at: "member".to_owned(),
                        category: Category::Interface,
                        old: Some(d.name.clone()),
                        new: None,
                    }];
                    let mut r = ChangeRecord::new(Some(member(uo, o, &d.name)), None);
                    r.categories
                        .extend([Category::Interface, Category::Removed]);
                    r.seeds_old = Self::member_seeds(&self.old, o, d, &edits);
                    r.value_old = Some(render(&d.to_canonical(Form::Semantic)));
                    r.edits = edits;
                    r.source_old = srcs(&d.provenance);
                    recs.push(r);
                }
                Some(e) => {
                    let edits = decl_edits(d, e);
                    if edits.is_empty() && nn == d.name {
                        continue;
                    }
                    let mut r =
                        ChangeRecord::new(Some(member(uo, o, &d.name)), Some(member(un, n, nn)));
                    if nn != d.name {
                        r.categories.insert(Category::Renamed);
                        r.note = Some("member renamed (same type and attributes)".to_owned());
                    }
                    r.categories.extend(edits.iter().map(|x| x.category));
                    if !edits.is_empty() && edits.iter().all(is_restart_edit) {
                        r.tags.insert(Tag::RestartOnly);
                    }
                    r.semantic = !edits.is_empty();
                    r.seeds_old = Self::member_seeds(&self.old, o, d, &edits);
                    r.seeds_new = Self::member_seeds(&self.new, n, e, &edits);
                    r.edits = edits;
                    r.source_old = srcs(&d.provenance);
                    r.source_new = srcs(&e.provenance);
                    recs.push(r);
                }
            }
        }
        for e in &un.interface {
            if by_o.contains_key(e.name.as_str()) || inv.contains_key(&e.name) {
                continue;
            }
            let edits = vec![Edit {
                at: "member".to_owned(),
                category: Category::Interface,
                old: None,
                new: Some(e.name.clone()),
            }];
            let mut r = ChangeRecord::new(None, Some(member(un, n, &e.name)));
            r.categories.extend([Category::Interface, Category::Added]);
            r.seeds_new = Self::member_seeds(&self.new, n, e, &edits);
            r.value_new = Some(render(&e.to_canonical(Form::Semantic)));
            r.edits = edits;
            r.source_new = srcs(&e.provenance);
            recs.push(r);
        }
        // Member order (layout, absolute offsets).
        let common_o: Vec<String> = uo
            .interface
            .iter()
            .map(|d| ren.get(&d.name).cloned().unwrap_or_else(|| d.name.clone()))
            .filter(|x| by_n.contains_key(x.as_str()))
            .collect();
        let common_n: Vec<String> = un
            .interface
            .iter()
            .map(|d| d.name.clone())
            .filter(|x| by_o.contains_key(x.as_str()) || inv.contains_key(x))
            .collect();
        if common_o != common_n {
            let mut r = ChangeRecord::new(
                Some(ElementRef::Unit {
                    unit: o.clone(),
                    name: unit_name(uo),
                }),
                Some(ElementRef::Unit {
                    unit: n.clone(),
                    name: unit_name(un),
                }),
            );
            r.categories.insert(Category::Interface);
            r.edits.push(Edit {
                at: "member-order".to_owned(),
                category: Category::Interface,
                old: Some(common_o.join(", ")),
                new: Some(common_n.join(", ")),
            });
            let all = |side: &Side<'_>, u: &Sik, unit: &Unit| -> BTreeSet<SeedRef> {
                unit.interface
                    .iter()
                    .flat_map(|d| {
                        Self::member_seeds(
                            side,
                            u,
                            d,
                            &[Edit {
                                at: "type".to_owned(),
                                category: Category::Interface,
                                old: None,
                                new: None,
                            }],
                        )
                    })
                    .collect()
            };
            r.seeds_old = all(&self.old, o, uo);
            r.seeds_new = all(&self.new, n, un);
            recs.push(r);
        }
        for r in recs {
            self.push(r);
        }
    }

    // ---- Level 2 and 3: networks and ops ------------------------------------------------

    #[allow(
        clippy::too_many_lines,
        reason = "Level 2 alignment, moves, gaps, Level 3 and control flow in order"
    )]
    fn networks(&mut self, o: &Sik, n: &Sik, a: &[Network], b: &[Network]) {
        let (uo, un) = (&self.old.dev.units[o], &self.new.dev.units[n]);
        let (name_o, name_n) = (unit_name(uo), unit_name(un));
        let renames = self.renames.clone();
        let da: Vec<NetData> = a.iter().map(|x| net_data(x, Some(&renames), o)).collect();
        let db: Vec<NetData> = b.iter().map(|x| net_data(x, None, n)).collect();
        let ka: Vec<&str> = da.iter().map(|d| d.netkey.as_str()).collect();
        let kb: Vec<&str> = db.iter().map(|d| d.netkey.as_str()).collect();
        let (steps, limited) = lcs(&ka, &kb, self.opts.lcs_cell_limit);
        if limited {
            self.notes.insert(format!(
                "{name_n}: network alignment over the count limit; unaligned networks are \
                 compared by similarity only"
            ));
        }
        let mut net_pairs: Vec<(usize, usize, bool)> = Vec::new(); // (old, new, equal)
        for s in &steps {
            if let Step::Equal(i, j) = s {
                net_pairs.push((*i, *j, true));
            }
        }
        // Moved networks: equal keys among unaligned networks.
        let un_a: Vec<usize> = steps
            .iter()
            .filter_map(|s| if let Step::Old(i) = s { Some(*i) } else { None })
            .collect();
        let mut un_b: Vec<usize> = steps
            .iter()
            .filter_map(|s| if let Step::New(j) = s { Some(*j) } else { None })
            .collect();
        let mut moved: Vec<(usize, usize)> = Vec::new();
        for i in &un_a {
            if let Some(pos) = un_b.iter().position(|j| kb[*j] == ka[*i]) {
                moved.push((*i, un_b.remove(pos)));
            }
        }
        let moved_a: BTreeSet<usize> = moved.iter().map(|m| m.0).collect();
        let moved_b: BTreeSet<usize> = moved.iter().map(|m| m.1).collect();
        // Gaps: modified pairs by similarity, the rest added/removed.
        let mut added: Vec<usize> = Vec::new();
        let mut removed: Vec<usize> = Vec::new();
        let mut modified: Vec<(usize, usize)> = Vec::new();
        for (ga, gb) in gaps(&steps) {
            let ga: Vec<usize> = ga.into_iter().filter(|i| !moved_a.contains(i)).collect();
            let gb: Vec<usize> = gb.into_iter().filter(|j| !moved_b.contains(j)).collect();
            let mut cands = Vec::new();
            for &i in &ga {
                for &j in &gb {
                    cands.push((dice(&da[i].keys, &db[j].keys), i, j));
                }
            }
            let mut pairs = greedy(cands, self.opts.theta_net);
            let pa: BTreeSet<usize> = pairs.iter().map(|p| p.0).collect();
            let pb: BTreeSet<usize> = pairs.iter().map(|p| p.1).collect();
            let ra: Vec<usize> = ga.iter().copied().filter(|i| !pa.contains(i)).collect();
            let rb: Vec<usize> = gb.iter().copied().filter(|j| !pb.contains(j)).collect();
            if ra.len() == rb.len() {
                // Equally many left on both sides of one gap: replaced in place (DF-06).
                pairs.extend(ra.into_iter().zip(rb));
            } else {
                removed.extend(ra);
                added.extend(rb);
            }
            modified.extend(pairs);
        }
        modified.sort_unstable();
        // Op pairing over the whole unit: (old net, op) → (new net, op).
        let mut op_pairs: BTreeMap<OpId, OpId> = BTreeMap::new();
        let mut changed_a: BTreeSet<OpId> = BTreeSet::new();
        let mut changed_b: BTreeSet<OpId> = BTreeSet::new();
        for &(i, j, _) in &net_pairs {
            for (x, y) in pair_equal(&da[i].keys, &db[j].keys, &a[i], &b[j]) {
                op_pairs.insert((i, x), (j, y));
            }
        }
        for &(i, j) in &moved {
            for (x, y) in pair_equal(&da[i].keys, &db[j].keys, &a[i], &b[j]) {
                op_pairs.insert((i, x), (j, y));
            }
        }
        let op_el = |name: &str, u: &Sik, net: &Network, k: usize| ElementRef::Op {
            unit: u.clone(),
            name: name.to_owned(),
            net: net.ordinal,
            op: u32::try_from(k).unwrap_or(u32::MAX),
            kind: net.ops.ops[k].kind.name(),
        };
        let op_seed = |u: &Sik, net: &Network, k: usize| SeedRef::Op {
            unit: u.clone(),
            net: net.ordinal,
            op: u32::try_from(k).unwrap_or(u32::MAX),
        };
        let net_el = |name: &str, u: &Sik, net: &Network| ElementRef::Network {
            unit: u.clone(),
            name: name.to_owned(),
            net: net.ordinal,
        };
        let all_ops = |u: &Sik, net: &Network| -> BTreeSet<SeedRef> {
            (0..net.ops.ops.len()).map(|k| op_seed(u, net, k)).collect()
        };
        let mut recs: Vec<ChangeRecord> = Vec::new();
        // Moves.
        for &(i, j) in &moved {
            let semantic = Self::move_is_semantic(a, &net_pairs, &moved, &modified, i, j);
            let mut r = ChangeRecord::new(
                Some(net_el(&name_o, o, &a[i])),
                Some(net_el(&name_n, n, &b[j])),
            );
            r.categories.insert(Category::Moved);
            if semantic {
                r.categories.insert(Category::Order);
                r.note = Some(
                    "moved; its order relative to a network with overlapping accesses changed"
                        .to_owned(),
                );
            } else {
                r.note = Some(
                    "moved; no network with overlapping accesses changed its relative order"
                        .to_owned(),
                );
            }
            r.semantic = semantic;
            r.seeds_old = all_ops(o, &a[i]);
            r.seeds_new = all_ops(n, &b[j]);
            r.source_old = srcs(&a[i].provenance);
            r.source_new = srcs(&b[j].provenance);
            recs.push(r);
        }
        // Added / removed networks.
        for &j in &added {
            let mut r = ChangeRecord::new(None, Some(net_el(&name_n, n, &b[j])));
            r.categories.insert(Category::Added);
            r.seeds_new = all_ops(n, &b[j]);
            r.semantic = !b[j].ops.ops.is_empty();
            r.value_new = Some(net_text(&db[j]));
            r.source_new = srcs(&b[j].provenance);
            if !r.semantic {
                r.note = Some("network without ops (labels only)".to_owned());
            }
            changed_b.extend((0..b[j].ops.ops.len()).map(|k| (j, k)));
            recs.push(r);
        }
        for &i in &removed {
            let mut r = ChangeRecord::new(Some(net_el(&name_o, o, &a[i])), None);
            r.categories.insert(Category::Removed);
            r.seeds_old = all_ops(o, &a[i]);
            r.semantic = !a[i].ops.ops.is_empty();
            r.value_old = Some(net_text(&da[i]));
            r.source_old = srcs(&a[i].provenance);
            if !r.semantic {
                r.note = Some("network without ops (labels only)".to_owned());
            }
            changed_a.extend((0..a[i].ops.ops.len()).map(|k| (i, k)));
            recs.push(r);
        }
        // Level 3 on modified pairs.
        for &(i, j) in &modified {
            let (na, nb) = (&a[i], &b[j]);
            if lang_text(na) != lang_text(nb)
                || content_kind(&na.content) != content_kind(&nb.content)
            {
                let mut r =
                    ChangeRecord::new(Some(net_el(&name_o, o, na)), Some(net_el(&name_n, n, nb)));
                r.categories.insert(Category::Attribute);
                r.edits.push(Edit {
                    at: "language".to_owned(),
                    category: Category::Attribute,
                    old: Some(format!("{} {}", lang_text(na), content_kind(&na.content))),
                    new: Some(format!("{} {}", lang_text(nb), content_kind(&nb.content))),
                });
                r.seeds_old = all_ops(o, na);
                r.seeds_new = all_ops(n, nb);
                recs.push(r);
            }
            let partial = matches!(na.ops.order, OpOrder::Partial { .. })
                || matches!(nb.ops.order, OpOrder::Partial { .. });
            let (pairs, rem, add) =
                pair_ops(&da[i], &db[j], na, nb, partial, self.opts.lcs_cell_limit);
            let before = recs.len();
            let results = result_map(&da[i], &db[j], &pairs);
            for (x, y) in &pairs {
                op_pairs.insert((i, *x), (j, *y));
                if da[i].keys[*x] == db[j].keys[*y] {
                    continue;
                }
                // DF-21 (finding F-5): a reference to the result of a paired op compares by
                // the pairing, not by the producer's content. A consumer that differs only
                // there is unchanged; the producer has its own record, and the graph carries
                // the producer's change to the consumer.
                let va = map_results(&da[i].values[*x], &results);
                if va == db[j].values[*y] {
                    continue;
                }
                let (opa, opb) = (&na.ops.ops[*x], &nb.ops.ops[*y]);
                let presets = self
                    .presets(opb)
                    .union(&self.presets(opa))
                    .cloned()
                    .collect();
                let mut edits = op_edits(&va, &db[j].values[*y], &presets);
                if edits.is_empty() {
                    edits.push(Edit {
                        at: String::new(),
                        category: Category::Logic,
                        old: Some(render(&da[i].values[*x])),
                        new: Some(render(&db[j].values[*y])),
                    });
                }
                let mut r = ChangeRecord::new(
                    Some(op_el(&name_o, o, na, *x)),
                    Some(op_el(&name_n, n, nb, *y)),
                );
                r.categories.extend(edits.iter().map(|e| e.category));
                if r.categories == BTreeSet::from([Category::TimerPreset]) {
                    r.tags.insert(Tag::Timing);
                }
                r.edits = edits;
                r.value_old = Some(render(&da[i].values[*x]));
                r.value_new = Some(render(&db[j].values[*y]));
                r.source_old = srcs(&opa.provenance);
                r.source_new = srcs(&opb.provenance);
                r.seeds_old.insert(op_seed(o, na, *x));
                r.seeds_new.insert(op_seed(n, nb, *y));
                changed_a.insert((i, *x));
                changed_b.insert((j, *y));
                recs.push(r);
            }
            // DF-24 (holdout2 F-8): a statement moved inside a straight-line text body.
            let (moved_ops, rem, add) =
                moved_statements(&da[i], &db[j], na, nb, &pairs, &rem, &add, &results);
            for (x, y, seeds_a, seeds_b, why) in moved_ops {
                let mut r = ChangeRecord::new(
                    Some(op_el(&name_o, o, na, x)),
                    Some(op_el(&name_n, n, nb, y)),
                );
                r.categories.insert(Category::Moved);
                r.value_old = Some(render(&da[i].values[x]));
                r.value_new = Some(render(&db[j].values[y]));
                r.source_old = srcs(&na.ops.ops[x].provenance);
                r.source_new = srcs(&nb.ops.ops[y].provenance);
                if seeds_a.is_empty() && seeds_b.is_empty() {
                    r.semantic = false;
                    r.note = Some(
                        "statement moved; no statement with overlapping accesses changed its \
                         order relative to it"
                            .to_owned(),
                    );
                } else {
                    r.categories.insert(Category::Order);
                    r.edits = why;
                    r.note = Some(
                        "statement moved; its own computation is unchanged. The statements \
                         whose inputs it changes (they now read a value of the same or of the \
                         previous scan) are seeded"
                            .to_owned(),
                    );
                    r.seeds_old = seeds_a.iter().map(|k| op_seed(o, na, *k)).collect();
                    r.seeds_new = seeds_b.iter().map(|k| op_seed(n, nb, *k)).collect();
                }
                changed_a.insert((i, x));
                changed_b.insert((j, y));
                recs.push(r);
            }
            for x in rem {
                let mut r = ChangeRecord::new(Some(op_el(&name_o, o, na, x)), None);
                r.categories.insert(Category::Removed);
                r.value_old = Some(render(&da[i].values[x]));
                r.source_old = srcs(&na.ops.ops[x].provenance);
                r.seeds_old.insert(op_seed(o, na, x));
                changed_a.insert((i, x));
                recs.push(r);
            }
            for y in add {
                let mut r = ChangeRecord::new(None, Some(op_el(&name_n, n, nb, y)));
                r.categories.insert(Category::Added);
                r.value_new = Some(render(&db[j].values[y]));
                r.source_new = srcs(&nb.ops.ops[y].provenance);
                r.seeds_new.insert(op_seed(n, nb, y));
                changed_b.insert((j, y));
                recs.push(r);
            }
            // Partial order relation changed with no op change: conservative order record.
            if recs.len() == before && partial {
                let rel = |d: &NetData, net: &Network| -> BTreeSet<(String, String)> {
                    match &net.ops.order {
                        OpOrder::Partial { before } => closure(d.keys.len(), before)
                            .into_iter()
                            .map(|(p, q)| (d.keys[p].clone(), d.keys[q].clone()))
                            .collect(),
                        _ => BTreeSet::new(),
                    }
                };
                if rel(&da[i], na) != rel(&db[j], nb) {
                    let mut r = ChangeRecord::new(
                        Some(net_el(&name_o, o, na)),
                        Some(net_el(&name_n, n, nb)),
                    );
                    r.categories.insert(Category::Order);
                    r.note = Some("evaluation order relation of the network changed".to_owned());
                    r.seeds_old = all_ops(o, na);
                    r.seeds_new = all_ops(n, nb);
                    recs.push(r);
                }
            }
        }
        // Order of order-sensitive pairs in graph networks (IR-23; `Parts` document order).
        for &(i, j, _) in net_pairs.iter().chain(
            modified
                .iter()
                .map(|(i, j)| (*i, *j, false))
                .collect::<Vec<_>>()
                .iter(),
        ) {
            recs.extend(Self::doc_order(
                o, n, &name_o, &name_n, &a[i], &b[j], i, j, &op_pairs, &changed_a, &changed_b,
            ));
        }
        // Control flow (§f.5 `control-flow`).
        let ca = control_parents(a);
        let cb = control_parents(b);
        let empty = BTreeSet::new();
        for (x, y) in &op_pairs {
            if changed_a.contains(x) || changed_b.contains(y) {
                continue;
            }
            let pa = ca.get(x).unwrap_or(&empty);
            let pb = cb.get(y).unwrap_or(&empty);
            let mapped: BTreeSet<Option<OpId>> = pa
                .iter()
                .filter(|c| !changed_a.contains(*c))
                .map(|c| op_pairs.get(c).copied())
                .collect();
            let want: BTreeSet<Option<OpId>> = pb
                .iter()
                .filter(|c| !changed_b.contains(*c))
                .map(|c| Some(*c))
                .collect();
            if mapped == want {
                continue;
            }
            let (na, nb) = (&a[x.0], &b[y.0]);
            let mut r = ChangeRecord::new(
                Some(op_el(&name_o, o, na, x.1)),
                Some(op_el(&name_n, n, nb, y.1)),
            );
            r.categories.insert(Category::ControlFlow);
            let show = |set: &BTreeSet<OpId>, nets: &[Network]| -> String {
                set.iter()
                    .map(|(p, q)| format!("n{}/op{q}", nets[*p].ordinal))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            r.edits.push(Edit {
                at: "control-parents".to_owned(),
                category: Category::ControlFlow,
                old: Some(show(pa, a)),
                new: Some(show(pb, b)),
            });
            r.value_old = Some(render(&da[x.0].values[x.1]));
            r.value_new = Some(render(&db[y.0].values[y.1]));
            r.source_old = srcs(&na.ops.ops[x.1].provenance);
            r.source_new = srcs(&nb.ops.ops[y.1].provenance);
            r.seeds_old.insert(op_seed(o, na, x.1));
            r.seeds_new.insert(op_seed(n, nb, y.1));
            recs.push(r);
        }
        for r in recs {
            self.push(r);
        }
    }

    /// Timer preset pins of a stateful op (`PT`, `PRE`, `PRESET`) of a timed catalogue entry.
    fn presets(&self, op: &lp_ir::Op) -> BTreeSet<String> {
        let OpKind::Stateful {
            catalogue_id,
            in_bind,
            ..
        } = &op.kind
        else {
            return BTreeSet::new();
        };
        if !self.catalog.entry(catalogue_id).is_some_and(|e| e.timed) {
            return BTreeSet::new();
        }
        in_bind
            .keys()
            .filter(|k| matches!(k.to_ascii_uppercase().as_str(), "PT" | "PRE" | "PRESET"))
            .cloned()
            .collect()
    }

    /// A move is semantic if a network with an overlapping access changed its relative order
    /// (`ANALYSIS_SPEC.md` §f.3 Level 2 step 2).
    #[allow(
        clippy::too_many_arguments,
        reason = "the alignment results of one unit"
    )]
    fn move_is_semantic(
        a: &[Network],
        equal: &[(usize, usize, bool)],
        moved: &[(usize, usize)],
        modified: &[(usize, usize)],
        i: usize,
        j: usize,
    ) -> bool {
        let acc = |net: &Network| -> lp_ir_access::Acc {
            let mut r = crate::access::OpAccess::default();
            for op in &net.ops.ops {
                let x = op_access(&net.ops, op);
                r.reads.extend(x.reads);
                r.writes.extend(x.writes);
            }
            r
        };
        let me = acc(&a[i]);
        let others = equal
            .iter()
            .map(|(p, q, _)| (*p, *q))
            .chain(moved.iter().copied())
            .chain(modified.iter().copied())
            .filter(|(p, _)| *p != i);
        for (p, q) in others {
            if !conflict(&me, &acc(&a[p])) {
                continue;
            }
            if (p < i) != (q < j) {
                return true;
            }
        }
        false
    }

    /// `order` changes: two unordered, conflicting, unchanged ops whose document order
    /// swapped (`ANALYSIS_SPEC.md` §f.5, O-06).
    #[allow(
        clippy::too_many_arguments,
        reason = "one network pair with its op mapping"
    )]
    fn doc_order(
        o: &Sik,
        n: &Sik,
        name_o: &str,
        name_n: &str,
        na: &Network,
        nb: &Network,
        i: usize,
        j: usize,
        op_pairs: &BTreeMap<OpId, OpId>,
        changed_a: &BTreeSet<OpId>,
        changed_b: &BTreeSet<OpId>,
    ) -> Vec<ChangeRecord> {
        let (OpOrder::Partial { before: ba }, OpOrder::Partial { before: bb }) =
            (&na.ops.order, &nb.ops.order)
        else {
            return Vec::new();
        };
        let (cla, clb) = (closure(na.ops.ops.len(), ba), closure(nb.ops.ops.len(), bb));
        let acc: Vec<crate::access::OpAccess> =
            na.ops.ops.iter().map(|op| op_access(&na.ops, op)).collect();
        let mut out = Vec::new();
        let k = na.ops.ops.len();
        for x in 0..k {
            for y in (x + 1)..k {
                if cla.contains(&(x, y)) || cla.contains(&(y, x)) {
                    continue;
                }
                if changed_a.contains(&(i, x)) || changed_a.contains(&(i, y)) {
                    continue;
                }
                let (Some(&(jx, x2)), Some(&(jy, y2))) =
                    (op_pairs.get(&(i, x)), op_pairs.get(&(i, y)))
                else {
                    continue;
                };
                if jx != j
                    || jy != j
                    || changed_b.contains(&(j, x2))
                    || changed_b.contains(&(j, y2))
                {
                    continue;
                }
                if clb.contains(&(x2, y2)) || clb.contains(&(y2, x2)) {
                    continue;
                }
                if !conflict(&acc[x], &acc[y]) {
                    continue;
                }
                let (Some(dx), Some(dy), Some(ex), Some(ey)) = (
                    na.ops.ops[x].doc_order,
                    na.ops.ops[y].doc_order,
                    nb.ops.ops[x2].doc_order,
                    nb.ops.ops[y2].doc_order,
                ) else {
                    continue;
                };
                if (dx < dy) == (ex < ey) {
                    continue;
                }
                let mut r = ChangeRecord::new(
                    Some(ElementRef::Network {
                        unit: o.clone(),
                        name: name_o.to_owned(),
                        net: na.ordinal,
                    }),
                    Some(ElementRef::Network {
                        unit: n.clone(),
                        name: name_n.to_owned(),
                        net: nb.ordinal,
                    }),
                );
                r.categories.insert(Category::Order);
                r.edits.push(Edit {
                    at: format!("op{x}/op{y}"),
                    category: Category::Order,
                    old: Some(format!("op{x} before op{y} (document order)")),
                    new: Some(format!("op{y2} before op{x2} (document order)")),
                });
                r.note = Some(
                    "document order of two unordered ops with overlapping accesses swapped; \
                     the evaluation order of such ops is UNVERIFIED (IR-23)"
                        .to_owned(),
                );
                for (u, net, p) in [(o, na, x), (o, na, y)] {
                    r.seeds_old.insert(SeedRef::Op {
                        unit: u.clone(),
                        net: net.ordinal,
                        op: u32::try_from(p).unwrap_or(u32::MAX),
                    });
                }
                for (u, net, p) in [(n, nb, x2), (n, nb, y2)] {
                    r.seeds_new.insert(SeedRef::Op {
                        unit: u.clone(),
                        net: net.ordinal,
                        op: u32::try_from(p).unwrap_or(u32::MAX),
                    });
                }
                r.source_old = srcs(&na.ops.ops[x].provenance);
                r.source_new = srcs(&nb.ops.ops[x2].provenance);
                out.push(r);
            }
        }
        out
    }
}

mod lp_ir_access {
    pub type Acc = crate::access::OpAccess;
}

/// `true` if some graph network's ops differ in document order or position (only checked
/// for units with equal `unit.sem`).
fn doc_order_differs(a: &[Network], b: &[Network]) -> bool {
    a.iter().zip(b).any(|(x, y)| {
        matches!(x.ops.order, OpOrder::Partial { .. })
            && (x.ops.ops.len() != y.ops.ops.len()
                || x.ops.op_hashes().ok() != y.ops.op_hashes().ok()
                || x.ops
                    .ops
                    .iter()
                    .map(|o| o.doc_order)
                    .ne(y.ops.ops.iter().map(|o| o.doc_order)))
    })
}

fn net_text(d: &NetData) -> String {
    d.values.iter().map(render).collect::<Vec<_>>().join("; ")
}

/// Pairs ops of two networks with equal keys: in list order for ordered networks, as a
/// multiset (first unused, by document order) for graph networks.
fn pair_equal(ka: &[String], kb: &[String], a: &Network, b: &Network) -> Vec<(usize, usize)> {
    let ordered = !matches!(a.ops.order, OpOrder::Partial { .. })
        && !matches!(b.ops.order, OpOrder::Partial { .. });
    if ordered && ka.len() == kb.len() {
        return (0..ka.len()).map(|i| (i, i)).collect();
    }
    multiset_pairs(ka, kb, a, b)
}

fn by_doc(net: &Network) -> Vec<usize> {
    let mut v: Vec<usize> = (0..net.ops.ops.len()).collect();
    v.sort_by_key(|i| (net.ops.ops[*i].doc_order, *i));
    v
}

fn multiset_pairs(ka: &[String], kb: &[String], a: &Network, b: &Network) -> Vec<(usize, usize)> {
    let mut free: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for j in by_doc(b) {
        free.entry(kb[j].as_str()).or_default().push(j);
    }
    let mut out = Vec::new();
    for i in by_doc(a) {
        if let Some(v) = free.get_mut(ka[i].as_str())
            && !v.is_empty()
        {
            out.push((i, v.remove(0)));
        }
    }
    out.sort_unstable();
    out
}

/// Level 3 pairing of two modified networks: equal ops, then (kind, target), then the vendor
/// `UId` hint, then same-kind ops in order when a gap has equally many of a kind.
/// One moved statement: old op, new op, seeds (old ops, new ops), and the reasons as edits.
type MovedOp = (usize, usize, BTreeSet<usize>, BTreeSet<usize>, Vec<Edit>);

/// DF-24 (holdout2 F-8): statements of a straight-line text network (`OpOrder::Sequential`,
/// or a CFG of one block, in both versions) that were removed and added with equal content are a move, not a change of
/// the statement. For each other statement whose order relative to the moved one flipped and
/// whose accesses overlap (`access::conflict`), the statement that now reads a different value
/// is seeded: the reader of the other's write (it now reads the same-scan value instead of the
/// previous scan's, or the reverse), and both when both write. The moved statement itself is
/// seeded only when it is such a reader. Applied only when every statement of both networks is
/// an assignment, set/reset, edge or stateful instruction (calls may access globals that
/// `op_access` does not list, and jumps change what runs); otherwise the move stays a removal
/// and an addition (conservative). Pairs must be unique by content.
#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one network pair with its op mapping; eligibility, pairing and seeds in order"
)]
fn moved_statements(
    da: &NetData,
    db: &NetData,
    na: &Network,
    nb: &Network,
    pairs: &[(usize, usize)],
    rem: &[usize],
    add: &[usize],
    results: &BTreeMap<String, String>,
) -> (Vec<MovedOp>, Vec<usize>, Vec<usize>) {
    let keep = || (Vec::new(), rem.to_vec(), add.to_vec());
    // Straight line: sequential, or a CFG of one block that holds every op in list order.
    let straight = |net: &Network| match &net.ops.order {
        OpOrder::Sequential => true,
        OpOrder::Cfg { blocks, .. } => {
            blocks.len() == 1
                && blocks[0].succs.is_empty()
                && blocks[0]
                    .ops
                    .iter()
                    .map(|k| *k as usize)
                    .eq(0..net.ops.ops.len())
        }
        OpOrder::Partial { .. } => false,
    };
    if rem.is_empty() || add.is_empty() || !straight(na) || !straight(nb) {
        return keep();
    }
    let simple = |net: &Network| {
        net.ops.ops.iter().all(|op| {
            matches!(
                op.kind,
                OpKind::Assign { .. }
                    | OpKind::SetReset { .. }
                    | OpKind::Edge { .. }
                    | OpKind::Stateful { .. }
            )
        })
    };
    if !simple(na) || !simple(nb) {
        return keep();
    }
    // Unique content matches between removed and added statements.
    let mut moved: Vec<(usize, usize)> = Vec::new();
    for &x in rem {
        let va = map_results(&da.values[x], results);
        let same_a = rem.iter().filter(|&&x2| da.keys[x2] == da.keys[x]).count();
        let cands: Vec<usize> = add
            .iter()
            .copied()
            .filter(|&y| db.keys[y] == da.keys[x] && db.values[y] == va)
            .collect();
        let same_b = add.iter().filter(|&&y| db.keys[y] == da.keys[x]).count();
        if cands.len() == 1 && same_a == 1 && same_b == 1 {
            moved.push((x, cands[0]));
        }
    }
    if moved.is_empty() {
        return keep();
    }
    let acc_a: Vec<crate::access::OpAccess> =
        na.ops.ops.iter().map(|op| op_access(&na.ops, op)).collect();
    let acc_b: Vec<crate::access::OpAccess> =
        nb.ops.ops.iter().map(|op| op_access(&nb.ops, op)).collect();
    let all: Vec<(usize, usize)> = pairs.iter().copied().chain(moved.iter().copied()).collect();
    let reads_from = |r: &crate::access::OpAccess, w: &crate::access::OpAccess| {
        r.reads
            .iter()
            .any(|p| w.writes.iter().any(|q| crate::access::overlaps(p, q)))
    };
    let mut out = Vec::new();
    for &(x, y) in &moved {
        let (mut sa, mut sb) = (BTreeSet::new(), BTreeSet::new());
        let mut why = Vec::new();
        for &(px, py) in &all {
            if px == x || (px < x) == (py < y) {
                continue;
            }
            // Either version's accesses (equal content, but be safe).
            let c = conflict(&acc_a[x], &acc_a[px]) || conflict(&acc_b[y], &acc_b[py]);
            if !c {
                continue;
            }
            let mut seed = |me: bool| {
                if me {
                    sa.insert(x);
                    sb.insert(y);
                } else {
                    sa.insert(px);
                    sb.insert(py);
                }
            };
            let me_reads = reads_from(&acc_a[x], &acc_a[px]) || reads_from(&acc_b[y], &acc_b[py]);
            let it_reads = reads_from(&acc_a[px], &acc_a[x]) || reads_from(&acc_b[py], &acc_b[y]);
            let both_write = acc_a[x].writes.iter().any(|p| {
                acc_a[px]
                    .writes
                    .iter()
                    .any(|q| crate::access::overlaps(p, q))
            });
            if me_reads || both_write {
                seed(true);
            }
            if it_reads || both_write {
                seed(false);
            }
            // F-9: say which statement now reads a value of the previous scan.
            let text = |me: usize, it: usize| -> String {
                let (w, r) = if it_reads { (me, it) } else { (it, me) };
                let flow = if it_reads || me_reads {
                    format!(
                        ": op{r} reads what op{w} writes {}",
                        if w < r {
                            "in the same scan"
                        } else {
                            "in the previous scan (next-scan dependence)"
                        }
                    )
                } else {
                    String::from(": both write an overlapping location")
                };
                format!(
                    "op{me} {} op{it}{flow}",
                    if me < it { "before" } else { "after" }
                )
            };
            why.push(Edit {
                at: format!("order/op{px}"),
                category: Category::Order,
                old: Some(text(x, px)),
                new: Some(text(y, py)),
            });
        }
        out.push((x, y, sa, sb, why));
    }
    let mx: BTreeSet<usize> = moved.iter().map(|m| m.0).collect();
    let my: BTreeSet<usize> = moved.iter().map(|m| m.1).collect();
    (
        out,
        rem.iter().copied().filter(|x| !mx.contains(x)).collect(),
        add.iter().copied().filter(|y| !my.contains(y)).collect(),
    )
}

/// Returns (pairs, removed old ops, added new ops).
fn pair_ops(
    da: &NetData,
    db: &NetData,
    a: &Network,
    b: &Network,
    partial: bool,
    cell_limit: u64,
) -> (Vec<(usize, usize)>, Vec<usize>, Vec<usize>) {
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    let mut groups: Vec<(Vec<usize>, Vec<usize>)> = Vec::new();
    if partial {
        pairs = multiset_pairs(&da.keys, &db.keys, a, b);
        let pa: BTreeSet<usize> = pairs.iter().map(|p| p.0).collect();
        let pb: BTreeSet<usize> = pairs.iter().map(|p| p.1).collect();
        groups.push((
            (0..da.keys.len()).filter(|i| !pa.contains(i)).collect(),
            (0..db.keys.len()).filter(|j| !pb.contains(j)).collect(),
        ));
    } else {
        let (steps, _) = lcs(&da.keys, &db.keys, cell_limit);
        for s in &steps {
            if let Step::Equal(i, j) = s {
                pairs.push((*i, *j));
            }
        }
        groups = gaps(&steps);
    }
    let mut rem = Vec::new();
    let mut add = Vec::new();
    for (mut ga, mut gb) in groups {
        // (kind, target).
        let mut next_a = Vec::new();
        for i in ga {
            let t = target_key(&da.values[i]);
            if let Some(pos) = gb.iter().position(|j| target_key(&db.values[*j]) == t) {
                pairs.push((i, gb.remove(pos)));
            } else {
                next_a.push(i);
            }
        }
        ga = next_a;
        // UId hint, if kinds agree.
        let mut next_a = Vec::new();
        for i in ga {
            let ui = uid_of(&a.ops.ops[i]);
            let pos = ui.and_then(|u| {
                gb.iter().position(|j| {
                    uid_of(&b.ops.ops[*j]) == Some(u)
                        && kind_of(&db.values[*j]) == kind_of(&da.values[i])
                })
            });
            if let Some(pos) = pos {
                pairs.push((i, gb.remove(pos)));
            } else {
                next_a.push(i);
            }
        }
        ga = next_a;
        // Same kind, equal counts: in order.
        let mut ka: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for i in &ga {
            ka.entry(kind_of(&da.values[*i])).or_default().push(*i);
        }
        let mut kb: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for j in &gb {
            kb.entry(kind_of(&db.values[*j])).or_default().push(*j);
        }
        for (k, xs) in &ka {
            match kb.get(k) {
                Some(ys) if ys.len() == xs.len() => {
                    pairs.extend(xs.iter().copied().zip(ys.iter().copied()));
                    gb.retain(|j| !ys.contains(j));
                }
                _ => rem.extend(xs.iter().copied()),
            }
        }
        add.extend(gb);
    }
    pairs.sort_unstable();
    rem.sort_unstable();
    add.sort_unstable();
    (pairs, rem, add)
}
