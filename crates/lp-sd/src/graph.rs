//! SD graphical network AST → LPIR L2 [`GraphL2`], operand set and a noise-free content
//! digest (`IR_SPEC.md` §4.11, §13.7, IR-38, IR-39; `DESIGN_NOTES.md` SD-04..SD-07).
//!
//! The graph uses SD-specific conventions that a folder must map through an SD pin table
//! before it may fold the network (IR-39 keeps it opaque until then):
//! - every element has a power-flow input pin `$in` and output pin `$out` (the vendor pin
//!   names behind them, e.g. `in`/`IN`/`in1`, are UNVERIFIED per instruction);
//! - positional arguments bind pins `$arg1`, `$arg2`, … (direction UNVERIFIED; the operand is
//!   wired *to* the pin, so wire topology does not give its direction);
//! - a `wire#name` junction is an `Instr` node `sd:wire` with template value `name`, inputs
//!   `$in1..$inN` (one per driver) and output `$out`; joining several drivers is read as OR
//!   (UNVERIFIED, research/08 Confidence: low-medium);
//! - `wire#powerrail` is the [`Endpoint::Powerrail`] driver;
//! - a leading `NOT` negates `$in`, a trailing `NOT` negates `$out`, `pin := NOT x` negates
//!   `pin` (`Node::Call` has no negated-pin field: kept in the digest only, spec gap).

use std::collections::{BTreeMap, BTreeSet};

use lp_canon::{Object, Value as CValue, to_canonical_string};
use lp_ir::{
    Access as IrAccess, AccessScope, AccessSeg, CallParam, Endpoint, Form, GraphL2, Literal,
    LiteralValue, Location, Node, NodeKey, Root, Sel, ToCanonical, Type, Wire,
};
use lp_lower::literal::{RealWidth, convert, negate};
use lp_model::scope::fold_key;
use lp_st::SyntaxKind;

use crate::pragma::{self, Pragma};
use crate::resolve::{GlobalRef, Resolver, RootName, RootTy};
use crate::rung::{
    Access, Arg, Element, Head, Lit, NetAst, NetItem, PathRoot, RungItem, Seg, Start, Value,
};

/// Vendor names of the junction pseudo-instruction.
pub(crate) const JUNCTION: &str = "sd:wire";

/// IEC system FB instruction names called through an instance (`#inst.TON(…)`).
const INSTANCE_INSTRUCTIONS: &[&str] = &[
    "TP", "TON", "TOF", "TONR", "CTU", "CTD", "CTUD", "R_TRIG", "F_TRIG",
];

/// Instructions whose operands are labels, not variables.
const LABEL_INSTRUCTIONS: &[&str] = &["Label", "JumpCoil", "I_JumpCoil", "JumpList", "Jump"];

/// F-system instructions observed in SimaticML F-blocks (research/08 §1.4). Their presence is
/// safety evidence for the unit (`DESIGN_NOTES.md` SD-09).
pub(crate) const F_INSTRUCTIONS: &[&str] = &["ESTOP1", "FDBACK", "ACK_GL", "ACK_OP", "TWO_H_EN"];

/// Instruction-pragma names only seen on F-system instructions (research/08 §2).
pub(crate) const F_TEMPLATES: &[&str] = &["f_user_card", "f_image_card"];

/// What a graphical network yields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Built {
    pub graph: GraphL2,
    /// Locations the network names (base variables), labels excluded.
    pub operands: BTreeSet<Location>,
    /// Declared labels (`Label( name )`).
    pub labels: BTreeSet<String>,
    /// Byte range of every node.
    pub spans: BTreeMap<NodeKey, (usize, usize)>,
    /// The network calls a user block (its effects are not visible here).
    pub calls_block: bool,
    /// The network uses an address-based instruction (`PEEK*`/`POKE*`).
    pub pointer_like: bool,
    /// Safety evidence found (instruction or pragma names).
    pub f_evidence: BTreeSet<String>,
    /// Problems worth a diagnostic (code, message, start, end).
    pub notes: Vec<(&'static str, String, usize, usize)>,
    /// `true` if no rung has a start, an element or a junction (an empty network).
    pub empty: bool,
}

struct B<'r, 'a> {
    r: &'r Resolver<'a>,
    nodes: Vec<Node>,
    wires: BTreeMap<Endpoint, Vec<Endpoint>>,
    junctions: BTreeMap<String, (NodeKey, u32)>,
    next: BTreeMap<u32, u32>,
    out: Built,
}

fn ep_pin(node: NodeKey, pin: &str) -> Endpoint {
    Endpoint::NameCon {
        node,
        pin: pin.to_owned(),
    }
}

/// Builds the graph of a parsed network.
pub(crate) fn build(ast: &NetAst, r: &Resolver<'_>) -> Built {
    let mut b = B {
        r,
        nodes: Vec::new(),
        wires: BTreeMap::new(),
        junctions: BTreeMap::new(),
        next: BTreeMap::new(),
        out: Built {
            graph: GraphL2::default(),
            operands: BTreeSet::new(),
            labels: BTreeSet::new(),
            spans: BTreeMap::new(),
            calls_block: false,
            pointer_like: false,
            f_evidence: BTreeSet::new(),
            notes: Vec::new(),
            empty: true,
        },
    };
    let mut rung_no = 0_u32;
    for item in &ast.items {
        match item {
            NetItem::Rung(rung) => {
                rung_no += 1;
                b.rung(rung_no, rung);
            }
            NetItem::Element(e) => {
                b.out.empty = false;
                b.element(0, e, None);
            }
            NetItem::Pragma(p) => b.dangling(p),
        }
    }
    let mut out = b.out;
    out.graph = GraphL2 {
        nodes: b.nodes,
        wires: b
            .wires
            .into_iter()
            .map(|(driver, sinks)| Wire {
                key: None,
                driver,
                sinks,
            })
            .collect(),
    };
    out
}

impl B<'_, '_> {
    fn alloc(&mut self, rung: u32, span: (usize, usize)) -> NodeKey {
        let n = self.next.entry(rung).or_insert(0);
        let key = NodeKey::Element { rung, index: *n };
        *n = n.saturating_add(1);
        self.out.spans.insert(key, span);
        key
    }

    fn connect(&mut self, driver: Endpoint, sink: Endpoint) {
        self.wires.entry(driver).or_default().push(sink);
    }

    fn dangling(&mut self, p: &Pragma) {
        self.out.notes.push((
            "sd.dangling-pragma",
            "pragma not followed by an instruction; kept in the network digest only".to_owned(),
            p.start,
            p.end,
        ));
    }

    /// The junction node for `name`, created on first use.
    fn junction(&mut self, name: &str, span: (usize, usize)) -> NodeKey {
        if let Some((k, _)) = self.junctions.get(name) {
            return *k;
        }
        let key = self.alloc(0, span);
        let mut tv = BTreeMap::new();
        tv.insert("name".to_owned(), name.to_owned());
        self.nodes.push(Node::Instr {
            key,
            vendor_name: JUNCTION.to_owned(),
            version: None,
            template_values: tv,
            negated_pins: BTreeSet::new(),
            instance: None,
            disabled_eno: false,
            automatic_typed: BTreeSet::new(),
        });
        self.junctions.insert(name.to_owned(), (key, 0));
        key
    }

    /// Wires `driver` into a fresh input pin of junction `name`.
    fn feed_junction(&mut self, name: &str, span: (usize, usize), driver: Endpoint) {
        let key = self.junction(name, span);
        let n = self.junctions.get_mut(name).map_or(1, |(_, n)| {
            *n = n.saturating_add(1);
            *n
        });
        self.connect(driver, ep_pin(key, &format!("$in{n}")));
    }

    fn rung(&mut self, rung: u32, r: &crate::rung::Rung) {
        let mut current: Option<(Endpoint, bool)> = match &r.start {
            Start::None => None,
            Start::Wire { name, start, end } => {
                // `RUNG wire#powerrail END_RUNG` is how SD writes an empty network.
                if name != "powerrail" {
                    self.out.empty = false;
                }
                if name == "powerrail" {
                    Some((Endpoint::Powerrail, false))
                } else {
                    let k = self.junction(name, (*start, *end));
                    Some((ep_pin(k, "$out"), false))
                }
            }
            Start::Value(v) => {
                self.out.empty = false;
                self.value_endpoint(rung, v, None)
            }
        };
        for item in &r.items {
            self.out.empty = false;
            match item {
                RungItem::Junction { name, start, end } => {
                    if let Some((ep, neg)) = current.take() {
                        if neg {
                            self.note_negated_junction(*start, *end);
                        }
                        self.feed_junction(name, (*start, *end), ep);
                    }
                    let k = self.junction(name, (*start, *end));
                    current = Some((ep_pin(k, "$out"), false));
                }
                RungItem::Element(e) => {
                    let key = self.element(rung, e, current.take());
                    current = key.map(|k| (ep_pin(k, "$out"), false));
                }
                RungItem::Pragma(p) => self.dangling(p),
            }
        }
        if let Some((name, s, e)) = &r.end_wire {
            self.out.empty = false;
            if let Some((ep, neg)) = current {
                if neg {
                    self.note_negated_junction(*s, *e);
                }
                self.feed_junction(name, (*s, *e), ep);
            } else {
                self.junction(name, (*s, *e));
            }
        }
    }

    fn note_negated_junction(&mut self, s: usize, e: usize) {
        self.out.notes.push((
            "sd.negated-junction",
            "a negated operand flows straight into a wire# junction; the negation is kept in the \
             network digest only"
                .to_owned(),
            s,
            e,
        ));
    }

    /// Creates the node of an element and its argument wiring; returns its key (`None` only
    /// for elements that produce no node, which does not happen today).
    #[allow(clippy::too_many_lines)] // one arm per argument form; splitting hides the wiring
    fn element(
        &mut self,
        rung: u32,
        e: &Element,
        input: Option<(Endpoint, bool)>,
    ) -> Option<NodeKey> {
        let key = self.alloc(rung, (e.start, e.end));
        let mut negated: BTreeSet<String> = BTreeSet::new();
        if let Some((ep, neg)) = input {
            if neg != e.neg_in {
                negated.insert("$in".to_owned());
            }
            self.connect(ep, ep_pin(key, "$in"));
        } else if e.neg_in {
            negated.insert("$in".to_owned());
        }
        if e.neg_out {
            negated.insert("$out".to_owned());
        }
        let mut template_values = BTreeMap::new();
        for p in &e.pragmas {
            for entry in &p.entries {
                match entry
                    .name
                    .eq_ignore_ascii_case("S7_Templates")
                    .then(|| pragma::templates(&entry.value))
                    .flatten()
                {
                    Some(pairs) => template_values.extend(pairs),
                    None => {
                        template_values.insert(entry.name.clone(), entry.value.clone());
                    }
                }
            }
        }
        for name in template_values.keys() {
            if F_TEMPLATES.iter().any(|f| f.eq_ignore_ascii_case(name)) {
                self.out.f_evidence.insert(format!("pragma {name}"));
            }
        }
        let vendor: Option<String> = match &e.head {
            Head::Instr(n) => Some(n.clone()),
            Head::Path(p) => self.instance_instruction(p),
        };
        let label_args = vendor
            .as_deref()
            .is_some_and(|v| LABEL_INSTRUCTIONS.contains(&v));
        let mut params = Vec::new();
        let mut pos_index = 0_u32;
        for arg in &e.args {
            let (pin, dir, value) = match arg {
                Arg::In { pin, value } => (pin.clone(), ":=", value.as_ref()),
                Arg::Out { pin, value } => (pin.clone(), "=>", value.as_ref()),
                Arg::Pos(v) => {
                    pos_index += 1;
                    (format!("$arg{pos_index}"), "", Some(v))
                }
            };
            params.push(CallParam {
                name: pin.clone(),
                section: dir.to_owned(),
                ty: String::new(),
            });
            let target = ep_pin(key, &pin);
            match (dir, value) {
                ("=>", Some(Value::Wire { name, start, end })) => {
                    self.feed_junction(name, (*start, *end), target);
                }
                ("=>", Some(v)) => {
                    if let Some((ep, neg)) = self.value_endpoint(rung, v, None) {
                        if neg {
                            negated.insert(pin.clone());
                        }
                        self.connect(target, ep);
                    }
                }
                ("=>", None) => {
                    let k = self.alloc(rung, (e.start, e.end));
                    self.connect(target, Endpoint::OpenCon(k));
                }
                (_, Some(v)) => {
                    let scope = (label_args && dir.is_empty()).then_some(AccessScope::Label);
                    if let (Some(AccessScope::Label), Value::Access(a)) = (&scope, v)
                        && vendor.as_deref() == Some("Label")
                        && let PathRoot::Plain(n) = &a.root
                    {
                        self.out.labels.insert(n.clone());
                    }
                    if let Some((ep, neg)) = self.value_endpoint(rung, v, scope) {
                        if neg {
                            negated.insert(pin.clone());
                        }
                        self.connect(ep, target);
                    }
                }
                (_, None) => {
                    let k = self.alloc(rung, (e.start, e.end));
                    self.connect(Endpoint::OpenCon(k), target);
                }
            }
        }
        let node = match (&e.head, vendor) {
            (Head::Instr(_), Some(name)) => {
                self.instr_effects(&name);
                Node::Instr {
                    key,
                    vendor_name: name,
                    version: None,
                    template_values,
                    negated_pins: negated,
                    instance: None,
                    disabled_eno: false,
                    automatic_typed: BTreeSet::new(),
                }
            }
            (Head::Path(p), Some(name)) => {
                self.instr_effects(&name);
                let prefix = Access {
                    segs: p.segs[..p.segs.len().saturating_sub(1)].to_vec(),
                    ..p.clone()
                };
                self.operand(&prefix, None);
                Node::Instr {
                    key,
                    vendor_name: name,
                    version: None,
                    template_values,
                    negated_pins: negated,
                    instance: Some(self.ir_access(&prefix, None)),
                    disabled_eno: false,
                    automatic_typed: BTreeSet::new(),
                }
            }
            (Head::Path(p), None) => self.call(key, p, params),
            (Head::Instr(_), None) => return None,
        };
        self.nodes.push(node);
        Some(key)
    }

    fn instr_effects(&mut self, name: &str) {
        let upper = name.to_ascii_uppercase();
        if upper.starts_with("PEEK") || upper.starts_with("POKE") {
            self.out.pointer_like = true;
        }
        if F_INSTRUCTIONS.contains(&upper.as_str()) {
            self.out.f_evidence.insert(format!("instruction {name}"));
        }
    }

    /// `#inst.TON` style heads: the last segment is a system instruction called through an
    /// instance. Returns the instruction name, or `None` for a block call.
    fn instance_instruction(&self, p: &Access) -> Option<String> {
        let Some(Seg::Field {
            name,
            quoted: false,
        }) = p.segs.last()
        else {
            return None;
        };
        let upper = name.to_ascii_uppercase();
        let known = INSTANCE_INSTRUCTIONS.contains(&upper.as_str())
            || lp_lower::builtins::system_type(name).is_some();
        let sys_instance = p.segs.len() == 1
            && matches!(&p.root, PathRoot::Local(n) if self.r.is_system_instance(n));
        (known || sys_instance).then(|| name.clone())
    }

    fn call(&mut self, key: NodeKey, p: &Access, params: Vec<CallParam>) -> Node {
        self.out.calls_block = true;
        let (callee_name, block_type, instance) = match (&p.root, p.segs.is_empty()) {
            (PathRoot::Global(n), true) => match self.r.global(n) {
                GlobalRef::Block { kind } => (n.clone(), kind.as_str().to_owned(), None),
                GlobalRef::Db { .. } => {
                    self.operand(p, None);
                    (
                        String::new(),
                        "DB".to_owned(),
                        Some(self.ir_access(p, None)),
                    )
                }
                _ => (n.clone(), String::new(), None),
            },
            (PathRoot::Local(n), _) => {
                self.operand(p, None);
                let callee = if p.segs.iter().all(|s| matches!(s, Seg::Index(_))) {
                    self.r.instance_callee(n).unwrap_or_default()
                } else {
                    String::new()
                };
                let bt = if callee.is_empty() { "" } else { "FB" };
                (callee, bt.to_owned(), Some(self.ir_access(p, None)))
            }
            _ => {
                self.operand(p, None);
                (String::new(), String::new(), Some(self.ir_access(p, None)))
            }
        };
        Node::Call {
            key,
            callee_name,
            block_type,
            instance,
            params,
        }
    }

    /// Creates the node for an operand value and returns its endpoint and whether it is
    /// negated. Wires return the junction output.
    fn value_endpoint(
        &mut self,
        rung: u32,
        v: &Value,
        scope: Option<AccessScope>,
    ) -> Option<(Endpoint, bool)> {
        match v {
            Value::Not(inner) => self
                .value_endpoint(rung, inner, scope)
                .map(|(ep, neg)| (ep, !neg)),
            Value::Wire { name, start, end } => {
                if name == "powerrail" {
                    return Some((Endpoint::Powerrail, false));
                }
                let k = self.junction(name, (*start, *end));
                Some((ep_pin(k, "$out"), false))
            }
            Value::Access(a) => {
                let key = self.alloc(rung, (a.start, a.end));
                self.operand(a, scope.as_ref());
                let access = self.ir_access(a, scope);
                self.nodes.push(Node::Operand { key, access });
                Some((Endpoint::IdentCon(key), false))
            }
            Value::Lit(l) => {
                let key = self.alloc(rung, (l.start, l.end));
                let access = lit_access(l);
                self.nodes.push(Node::Operand { key, access });
                Some((Endpoint::IdentCon(key), false))
            }
        }
    }

    /// Adds the location of an access (and of its index operands) to the operand set:
    /// member-granular as far as the path resolves (SD-05a), else the base variable.
    fn operand(&mut self, a: &Access, scope: Option<&AccessScope>) {
        if scope == Some(&AccessScope::Label) {
            return;
        }
        let loc = match &a.root {
            PathRoot::Local(n) => Some(self.r.local_location(n)),
            PathRoot::Global(n) => self.r.global_location(n),
            PathRoot::Plain(n) => self.r.plain_location(n),
            PathRoot::Address(t) => Some(self.r.address_location(t)),
        };
        let loc = loc.map(|l| self.member_path(l, a));
        self.out.operands.extend(loc);
        for s in &a.segs {
            if let Seg::Index(vs) = s {
                for v in vs {
                    if let Value::Access(i) = v {
                        self.operand(i, None);
                    }
                }
            }
        }
    }

    /// SD-05a (finding F-3): extends a resolved base location by the access's member fields
    /// (declared spelling, exact then unique case-folded match, as `lp-lower` does for SCL)
    /// and constant integer indices, as far as the declared types are known. It stops at
    /// the first selector that does not resolve: a variable index, a slice (`.%X3`), an
    /// unknown or ambiguous member, or a type without a member list (system instances,
    /// opaque types). The prefix covers every sub-location by overlap, so stopping early only
    /// widens. Accesses through a path can only touch that path and what lies below it; the
    /// network's calls and pointer accesses are covered by `Top` (SD-05).
    fn member_path(&self, mut loc: Location, a: &Access) -> Location {
        if !matches!(
            loc.root,
            Root::Local { .. } | Root::Decl { .. } | Root::Db { .. }
        ) || !loc.path.is_empty()
        {
            return loc;
        }
        let name = match &a.root {
            PathRoot::Local(n) => RootName::Local(n),
            PathRoot::Global(n) => RootName::Global(n),
            PathRoot::Plain(n) => RootName::Plain(n),
            PathRoot::Address(_) => return loc,
        };
        let Some(mut cur) = self.r.root_type(&name) else {
            return loc;
        };
        for seg in &a.segs {
            match seg {
                Seg::Field { name, .. } => {
                    let members = match &cur {
                        RootTy::Members(m) => Some(m.clone()),
                        RootTy::Ty(t) => self.r.members(t),
                    };
                    let Some(members) = members else {
                        break;
                    };
                    let hit = members.iter().find(|(n, _)| n == name).or_else(|| {
                        let mut it = members
                            .iter()
                            .filter(|(n, _)| fold_key(n) == fold_key(name));
                        match (it.next(), it.next()) {
                            (Some(x), None) => Some(x),
                            _ => None,
                        }
                    });
                    let Some((n, t)) = hit else {
                        break;
                    };
                    loc.path.push(Sel::Field(n.clone()));
                    cur = RootTy::Ty(t.clone());
                }
                Seg::Index(vs) => {
                    let RootTy::Ty(Type::Array { elem, .. }) = &cur else {
                        break;
                    };
                    let ints: Vec<i64> = vs
                        .iter()
                        .filter_map(|v| match v {
                            Value::Lit(l) => match literal(l).value {
                                LiteralValue::Int(i) => i64::try_from(i).ok(),
                                _ => None,
                            },
                            _ => None,
                        })
                        .collect();
                    if vs.is_empty() || ints.len() != vs.len() {
                        break;
                    }
                    loc.path.push(Sel::Elem(ints));
                    cur = RootTy::Ty((**elem).clone());
                }
                Seg::Slice(_) => break,
            }
        }
        loc
    }

    fn ir_access(&self, a: &Access, scope: Option<AccessScope>) -> IrAccess {
        let (scope, root) = match &a.root {
            PathRoot::Local(n) => (
                if self.r.is_local_constant(n) {
                    AccessScope::LocalConstant
                } else {
                    AccessScope::LocalVariable
                },
                n.clone(),
            ),
            PathRoot::Global(n) => (
                match self.r.global(n) {
                    GlobalRef::Tag { constant: true, .. } => AccessScope::GlobalConstant,
                    _ => AccessScope::GlobalVariable,
                },
                n.clone(),
            ),
            PathRoot::Plain(n) => (
                scope.unwrap_or_else(|| {
                    if self.r.local_symbol(n).is_some() {
                        AccessScope::LocalVariable
                    } else {
                        AccessScope::Other("Unqualified".to_owned())
                    }
                }),
                n.clone(),
            ),
            PathRoot::Address(t) => (AccessScope::Other("Address".to_owned()), t.clone()),
        };
        let mut path = vec![AccessSeg::Field(root)];
        for s in &a.segs {
            path.push(match s {
                Seg::Field { name, .. } => AccessSeg::Field(name.clone()),
                Seg::Slice(t) => AccessSeg::Field(t.clone()),
                Seg::Index(vs) => AccessSeg::Index(
                    vs.iter()
                        .filter_map(|v| match v {
                            Value::Access(i) => Some(self.ir_access(i, None)),
                            Value::Lit(l) => Some(lit_access(l)),
                            _ => None,
                        })
                        .collect(),
                ),
            });
        }
        IrAccess {
            scope,
            path,
            constant: None,
        }
    }
}

/// The IR literal of a literal token.
pub(crate) fn literal(l: &Lit) -> Literal {
    let c = convert(l.kind, &l.text, RealWidth::Double);
    if l.negative {
        negate(&c.literal).unwrap_or_else(|| Literal::raw(format!("-{}", l.text), None))
    } else {
        c.literal
    }
}

fn lit_access(l: &Lit) -> IrAccess {
    let typed = matches!(
        l.kind,
        SyntaxKind::TYPED_LIT
            | SyntaxKind::TIME_LIT
            | SyntaxKind::DATE_LIT
            | SyntaxKind::TOD_LIT
            | SyntaxKind::DT_LIT
    );
    IrAccess {
        scope: if typed {
            AccessScope::TypedConstant
        } else {
            AccessScope::LiteralConstant
        },
        path: Vec::new(),
        constant: Some(literal(l)),
    }
}

// ---------------------------------------------------------------------------------------
// Canonical content form (digest input). Whitespace, comments, rung order, named-pin order,
// literal spelling and node keys do not matter; everything else does (`DESIGN_NOTES.md` SD-06).

fn obj(pairs: Vec<(&str, CValue)>) -> CValue {
    let mut o = Object::new();
    for (k, v) in pairs {
        o.insert(k, v);
    }
    CValue::Object(o)
}

fn c_access(a: &Access) -> CValue {
    let (k, n) = match &a.root {
        PathRoot::Local(n) => ("local", n),
        PathRoot::Global(n) => ("global", n),
        PathRoot::Plain(n) => ("plain", n),
        PathRoot::Address(t) => ("addr", t),
    };
    let segs = a
        .segs
        .iter()
        .map(|s| match s {
            Seg::Field { name, quoted } => {
                obj(vec![("f", name.as_str().into()), ("q", (*quoted).into())])
            }
            Seg::Slice(t) => obj(vec![("x", t.to_ascii_uppercase().into())]),
            Seg::Index(vs) => obj(vec![("i", CValue::Array(vs.iter().map(c_value).collect()))]),
        })
        .collect();
    obj(vec![
        ("k", k.into()),
        ("n", n.as_str().into()),
        ("p", CValue::Array(segs)),
    ])
}

fn c_value(v: &Value) -> CValue {
    match v {
        Value::Not(i) => obj(vec![("k", "not".into()), ("v", c_value(i))]),
        Value::Wire { name, .. } => obj(vec![("k", "wire".into()), ("n", name.as_str().into())]),
        Value::Access(a) => c_access(a),
        Value::Lit(l) => obj(vec![
            ("k", "lit".into()),
            ("v", literal(l).to_canonical(Form::Semantic)),
        ]),
    }
}

fn c_pragmas(ps: &[Pragma]) -> CValue {
    let mut o = Object::new();
    for p in ps {
        for e in &p.entries {
            o.insert(e.name.as_str(), e.value.as_str());
        }
    }
    CValue::Object(o)
}

fn c_element(e: &Element) -> CValue {
    let head = match &e.head {
        Head::Instr(n) => obj(vec![("i", n.as_str().into())]),
        Head::Path(p) => obj(vec![("p", c_access(p))]),
    };
    let mut named = Object::new();
    let mut pos = Vec::new();
    for a in &e.args {
        match a {
            Arg::In { pin, value } | Arg::Out { pin, value } => {
                let d = if matches!(a, Arg::In { .. }) {
                    ":="
                } else {
                    "=>"
                };
                let mut pairs = vec![("d", d.into())];
                if let Some(v) = value {
                    pairs.push(("v", c_value(v)));
                }
                named.insert(pin.as_str(), obj(pairs));
            }
            Arg::Pos(v) => pos.push(c_value(v)),
        }
    }
    obj(vec![
        ("k", "el".into()),
        ("h", head),
        ("ni", e.neg_in.into()),
        ("no", e.neg_out.into()),
        ("t", c_pragmas(&e.pragmas)),
        ("named", CValue::Object(named)),
        ("pos", CValue::Array(pos)),
    ])
}

fn c_rung(r: &crate::rung::Rung) -> CValue {
    let start = match &r.start {
        Start::None => obj(vec![("k", "none".into())]),
        Start::Wire { name, .. } => obj(vec![("k", "wire".into()), ("n", name.as_str().into())]),
        Start::Value(v) => c_value(v),
    };
    let items = r
        .items
        .iter()
        .map(|i| match i {
            RungItem::Junction { name, .. } => {
                obj(vec![("k", "j".into()), ("n", name.as_str().into())])
            }
            RungItem::Element(e) => c_element(e),
            RungItem::Pragma(p) => obj(vec![
                ("k", "pragma".into()),
                ("e", c_pragmas(std::slice::from_ref(p))),
            ]),
        })
        .collect();
    let mut pairs = vec![("s", start), ("e", CValue::Array(items))];
    if let Some((w, _, _)) = &r.end_wire {
        pairs.push(("w", w.as_str().into()));
    }
    obj(pairs)
}

/// Canonical content of a network: rungs as a sorted multiset (IR-23: rung order is not
/// semantic), network-level items in order, the language and the semantic network pragmas.
pub(crate) fn canonical(
    ast: &NetAst,
    language: &str,
    pragmas: &BTreeMap<String, String>,
) -> CValue {
    let mut rungs: Vec<(String, CValue)> = Vec::new();
    let mut items = Vec::new();
    for i in &ast.items {
        match i {
            NetItem::Rung(r) => {
                let v = c_rung(r);
                rungs.push((to_canonical_string(&v), v));
            }
            NetItem::Element(e) => items.push(c_element(e)),
            NetItem::Pragma(p) => items.push(obj(vec![
                ("k", "pragma".into()),
                ("e", c_pragmas(std::slice::from_ref(p))),
            ])),
        }
    }
    rungs.sort_by(|a, b| a.0.cmp(&b.0));
    let mut po = Object::new();
    for (k, v) in pragmas {
        po.insert(k.as_str(), v.as_str());
    }
    obj(vec![
        ("v", "lp-sd/graphical/1".into()),
        ("lang", language.into()),
        ("pragma", CValue::Object(po)),
        (
            "rungs",
            CValue::Array(rungs.into_iter().map(|(_, v)| v).collect()),
        ),
        ("items", CValue::Array(items)),
    ])
}

/// Checks the junction structure (IR-38): every referenced junction is driven somewhere,
/// `powerrail` is only a start, and junctions form no cycle. Returns problems as
/// `(code, message, start, end)`.
pub(crate) fn check_wires(ast: &NetAst) -> Vec<(&'static str, String, usize, usize)> {
    let mut problems = Vec::new();
    let mut driven: BTreeSet<&str> = BTreeSet::new();
    let mut used: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    let mut edges: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut rail_misuse = Vec::new();
    for item in &ast.items {
        let NetItem::Rung(r) = item else {
            if let NetItem::Element(e) = item {
                let mut none = Vec::new();
                collect_value_wires(e, &mut used, &mut none);
                out_wires(e, &none, &mut driven, &mut edges);
            }
            continue;
        };
        let mut sources: Vec<&str> = Vec::new();
        if let Start::Wire { name, start, end } = &r.start
            && name != "powerrail"
        {
            used.entry(name).or_insert((*start, *end));
            sources.push(name);
        }
        if let Start::Value(v) = &r.start {
            value_wires(v, &mut used, &mut sources);
        }
        for it in &r.items {
            match it {
                RungItem::Junction { name, start, end } => {
                    if name == "powerrail" {
                        rail_misuse.push((*start, *end));
                        continue;
                    }
                    driven.insert(name);
                    for s in &sources {
                        edges.entry(s).or_default().insert(name);
                    }
                    sources.push(name);
                }
                RungItem::Element(e) => {
                    collect_value_wires(e, &mut used, &mut sources);
                    out_wires(e, &sources, &mut driven, &mut edges);
                }
                RungItem::Pragma(_) => {}
            }
        }
        if let Some((name, s, e)) = &r.end_wire {
            if name == "powerrail" {
                rail_misuse.push((*s, *e));
            } else {
                driven.insert(name);
                for src in &sources {
                    edges.entry(src).or_default().insert(name);
                }
            }
        }
    }
    for (s, e) in rail_misuse {
        problems.push((
            "sd.wire-powerrail",
            "wire#powerrail can only start a rung".to_owned(),
            s,
            e,
        ));
    }
    for (name, (s, e)) in &used {
        if !driven.contains(name) {
            problems.push((
                "sd.wire-undefined",
                format!("wire#{name} is used but no rung drives it"),
                *s,
                *e,
            ));
        }
    }
    if let Some(name) = find_cycle(&edges) {
        let (s, e) = used.get(name).copied().unwrap_or((0, 0));
        problems.push((
            "sd.wire-cycle",
            format!("wire#{name} feeds back into itself (junction cycle)"),
            s,
            e,
        ));
    }
    problems
}

/// `pin => wire#x` drives junction `x` from everything that feeds the element.
fn out_wires<'a>(
    e: &'a Element,
    sources: &[&'a str],
    driven: &mut BTreeSet<&'a str>,
    edges: &mut BTreeMap<&'a str, BTreeSet<&'a str>>,
) {
    for a in &e.args {
        if let Arg::Out {
            value: Some(Value::Wire { name, .. }),
            ..
        } = a
        {
            driven.insert(name);
            for s in sources {
                edges.entry(s).or_default().insert(name);
            }
        }
    }
}

fn collect_value_wires<'a>(
    e: &'a Element,
    used: &mut BTreeMap<&'a str, (usize, usize)>,
    sources: &mut Vec<&'a str>,
) {
    for a in &e.args {
        match a {
            Arg::In { value: Some(v), .. } | Arg::Pos(v) => value_wires(v, used, sources),
            _ => {}
        }
    }
}

fn value_wires<'a>(
    v: &'a Value,
    used: &mut BTreeMap<&'a str, (usize, usize)>,
    sources: &mut Vec<&'a str>,
) {
    match v {
        Value::Not(i) => value_wires(i, used, sources),
        Value::Wire { name, start, end } if name != "powerrail" => {
            used.entry(name).or_insert((*start, *end));
            sources.push(name);
        }
        _ => {}
    }
}

/// Iterative DFS for a cycle; returns a junction on it.
fn find_cycle<'a>(edges: &BTreeMap<&'a str, BTreeSet<&'a str>>) -> Option<&'a str> {
    let mut state: BTreeMap<&str, u8> = BTreeMap::new(); // 1 = on stack, 2 = done
    for &root in edges.keys() {
        if state.contains_key(root) {
            continue;
        }
        let mut stack: Vec<(&str, Vec<&str>)> = vec![(
            root,
            edges
                .get(root)
                .map(|s| s.iter().copied().collect())
                .unwrap_or_default(),
        )];
        state.insert(root, 1);
        while let Some((node, rest)) = stack.last_mut() {
            if let Some(next) = rest.pop() {
                match state.get(next) {
                    Some(1) => return Some(next),
                    Some(_) => {}
                    None => {
                        state.insert(next, 1);
                        let succ = edges
                            .get(next)
                            .map(|s| s.iter().copied().collect())
                            .unwrap_or_default();
                        stack.push((next, succ));
                    }
                }
            } else {
                state.insert(node, 2);
                stack.pop();
            }
        }
    }
    None
}
