//! Precise reading of the documented SD LAD/FBD subset (`DESIGN_NOTES.md` SD-19, IR-39 as
//! amended).
//!
//! Siemens documents the SD form of graphical networks with worked examples and figures
//! (STEP 7 V21 help, "Representation of LAD program code in SIMATIC SD format" and
//! "Representation of FBD program code in SIMATIC SD format"; V21.1 identical; accessed
//! 2026-12-16; URLs in `DESIGN_NOTES.md` SD-19). A network that uses **only** the constructs of
//! those pages is translated here into a graph in SimaticML `FlgNet` conventions (vendor names
//! and pins of the `simaticml-part` catalogue dialect), which `lp_lower::graph::fold_graph`
//! folds with the same semantics as a SimaticML LAD/FBD network. Anything else returns
//! [`Provisional`] with the first construct that is outside the subset, and the caller keeps the
//! network as the provisional opaque op of SD-05 (never narrower).
//!
//! The subset (each item is shown on the cited pages; `S` = start of a rung, `>` = the power
//! flow / first input of the next element):
//!
//! | SD text | Read as | Language |
//! |---|---|---|
//! | `RUNG wire#powerrail` | flow = TRUE (left power rail) | LAD |
//! | `RUNG wire#wN` | flow = value of branch `wN` | LAD |
//! | `RUNG <operand>` | flow = the operand (first input of the first box) | FBD |
//! | `wire#wN` inside a rung | the flow so far drives branch `wN`; the rung continues from `wN` | LAD |
//! | `END_RUNG wire#wN` | the rung's flow drives branch `wN` | LAD, FBD |
//! | several drivers of one `wN` | parallel branches: OR (LAD figure: `f` = `(w1∧e) ∨ (w1∧g)`) | LAD |
//! | `pin := wire#wN` | the input reads branch `wN` | FBD (`O`) |
//! | `Contact( x )`, `I_Contact( x )` | NO / NC contact on `x` | LAD |
//! | `Not()` | invert RLO | LAD |
//! | `Coil( x )` | assignment `x := flow`; ends the rung | LAD, FBD |
//! | `I_Coil( x )` | negate assignment `x := NOT flow`; ends the rung | LAD, FBD |
//! | `[NOT] A( in2 := [NOT] v )` | AND box, `in1` = flow (negated by the leading `NOT`) | FBD |
//! | `O( in2 := v )` | OR box, `in1` = flow | FBD |
//! | `{ S7_Templates := "…" } <instance>.TON( pt := v, et => [t] )` | on-delay timer on `<instance>`, `IN` = flow, `Q` continues | LAD, FBD |
//!
//! Operands are SCL accesses rooted at a resolved local (`#x`) or a resolved global tag or
//! data block (`"x"`), with member fields and indices (the SD text "is based on SCL program
//! code"). Not in the subset, so provisional: trailing `NOT`, negations other than those on
//! `A`, literals except a `pt` value, absolute addresses, slices, unresolved or ambiguous
//! names, block calls, every other instruction, network-level elements, dangling pragmas,
//! instruction pragmas other than `S7_Templates` on `TON`, mid-rung `wire#` and branch starts
//! in FBD, several drivers of one FBD branch, `pin => wire#`, a rung that ends in a contact or
//! box without coil or branch, a coil followed by anything (coil chaining), and networks whose language is not an exported `LAD`/`FBD`.

use std::collections::{BTreeMap, BTreeSet};

use lp_ir::{
    Access as IrAccess, AccessScope, AccessSeg, Endpoint, GraphL2, Location, Node, NodeKey, Scope,
    Sel, Type, Wire,
};

use crate::graph::{lit_access, member_path};
use crate::pragma;
use crate::resolve::{GlobalRef, Resolver};
use crate::rung::{
    Access, Arg, Element, Head, NetAst, NetItem, PathRoot, Rung, RungItem, Seg, Start, Value,
};

/// Language of a network read precisely.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lang {
    /// `S7_Language := "LAD"`.
    Lad,
    /// `S7_Language := "FBD"`.
    Fbd,
}

/// Why a network stays provisional (the first construct outside the subset).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Provisional(pub String);

fn out(msg: impl Into<String>) -> Provisional {
    Provisional(msg.into())
}

/// A graph in SimaticML conventions, ready for `fold_graph`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FoldGraph {
    pub graph: GraphL2,
    /// Byte range of every node (provenance).
    pub spans: BTreeMap<NodeKey, (usize, usize)>,
}

/// Catalogue id of the on-delay timer (system type of a `TON_TIME` instance).
const TON_ID: &str = "siemens.ton";

struct T<'r, 'a> {
    r: &'r Resolver<'a>,
    lang: Lang,
    nodes: Vec<Node>,
    wires: BTreeMap<Endpoint, Vec<Endpoint>>,
    /// Branch name → (node key, number of drivers so far).
    junctions: BTreeMap<String, (NodeKey, u32)>,
    next: BTreeMap<u32, u32>,
    spans: BTreeMap<NodeKey, (usize, usize)>,
}

/// Translates a parsed network into a foldable graph, or says why it stays provisional.
pub(crate) fn translate(
    ast: &NetAst,
    lang: Lang,
    r: &Resolver<'_>,
) -> Result<FoldGraph, Provisional> {
    let mut t = T {
        r,
        lang,
        nodes: Vec::new(),
        wires: BTreeMap::new(),
        junctions: BTreeMap::new(),
        next: BTreeMap::new(),
        spans: BTreeMap::new(),
    };
    let mut rung_no = 0_u32;
    for item in &ast.items {
        match item {
            NetItem::Rung(rung) => {
                rung_no += 1;
                t.rung(rung_no, rung)?;
            }
            NetItem::Element(_) => return Err(out("an element outside a RUNG")),
            NetItem::Pragma(_) => return Err(out("a pragma that no instruction follows")),
        }
    }
    if lang == Lang::Fbd
        && let Some((name, _)) = t.junctions.iter().find(|(_, (_, n))| *n > 1)
    {
        return Err(out(format!(
            "FBD branch wire#{name} has several drivers (documented for LAD only)"
        )));
    }
    let wires = t
        .wires
        .into_iter()
        .map(|(driver, sinks)| Wire {
            key: None,
            driver,
            sinks,
        })
        .collect();
    Ok(FoldGraph {
        graph: GraphL2 {
            nodes: t.nodes,
            wires,
        },
        spans: t.spans,
    })
}

fn pin(node: NodeKey, name: &str) -> Endpoint {
    Endpoint::NameCon {
        node,
        pin: name.to_owned(),
    }
}

fn instr(key: NodeKey, vendor: &str, negated: &[&str]) -> Node {
    Node::Instr {
        key,
        vendor_name: vendor.to_owned(),
        version: None,
        template_values: BTreeMap::new(),
        negated_pins: negated.iter().map(|p| (*p).to_owned()).collect(),
        instance: None,
        disabled_eno: false,
        automatic_typed: BTreeSet::new(),
    }
}

/// What an element leaves for the rest of the rung.
enum After {
    /// The flow continues from this endpoint (the rung may not end here).
    Flow(Endpoint),
    /// The element ends the rung (`Coil`, `I_Coil`).
    End,
}

impl T<'_, '_> {
    fn alloc(&mut self, rung: u32, span: (usize, usize)) -> NodeKey {
        let n = self.next.entry(rung).or_insert(0);
        let key = NodeKey::Element { rung, index: *n };
        *n = n.saturating_add(1);
        self.spans.insert(key, span);
        key
    }

    fn connect(&mut self, driver: Endpoint, sink: Endpoint) {
        self.wires.entry(driver).or_default().push(sink);
    }

    /// The OR node standing for branch `name`, created on first use.
    fn junction(&mut self, name: &str, span: (usize, usize)) -> NodeKey {
        if let Some((k, _)) = self.junctions.get(name) {
            return *k;
        }
        let key = self.alloc(0, span);
        self.nodes.push(instr(key, "O", &[]));
        self.junctions.insert(name.to_owned(), (key, 0));
        key
    }

    fn feed(&mut self, name: &str, span: (usize, usize), driver: Endpoint) {
        let key = self.junction(name, span);
        let n = self.junctions.get_mut(name).map_or(1, |(_, n)| {
            *n = n.saturating_add(1);
            *n
        });
        self.connect(driver, pin(key, &format!("in{n}")));
    }

    fn rung(&mut self, rung: u32, r: &Rung) -> Result<(), Provisional> {
        let mut flow: Option<Endpoint> = match (&r.start, self.lang) {
            (Start::Wire { name, .. }, Lang::Lad) if name == "powerrail" => {
                Some(Endpoint::Powerrail)
            }
            (Start::Wire { name, start, end }, Lang::Lad) => {
                let k = self.junction(name, (*start, *end));
                Some(pin(k, "out"))
            }
            (Start::Value(Value::Access(a)), Lang::Fbd) => {
                let k = self.operand(rung, a)?;
                Some(Endpoint::IdentCon(k))
            }
            (Start::None, _) => return Err(out("a RUNG without a start")),
            (Start::Wire { .. }, Lang::Fbd) => {
                return Err(out(
                    "an FBD rung that starts at a wire (documented for LAD only)",
                ));
            }
            (Start::Value(_), Lang::Lad) => {
                return Err(out(
                    "a LAD rung that starts at an operand (documented for FBD only)",
                ));
            }
            (Start::Value(_), Lang::Fbd) => {
                return Err(out("an FBD rung that starts at a negation or a literal"));
            }
        };
        let mut ended = false;
        for item in &r.items {
            if ended {
                return Err(out(
                    "an element after a coil (coils end the rung in the documented examples)",
                ));
            }
            match item {
                RungItem::Junction { name, start, end } => {
                    if self.lang == Lang::Fbd {
                        return Err(out("a branch inside an FBD rung (documented for LAD only)"));
                    }
                    let Some(ep) = flow.take() else {
                        return Err(out("a branch without incoming flow"));
                    };
                    self.feed(name, (*start, *end), ep);
                    let k = self.junction(name, (*start, *end));
                    flow = Some(pin(k, "out"));
                }
                RungItem::Element(e) => {
                    let Some(ep) = flow.take() else {
                        return Err(out("an element without incoming flow"));
                    };
                    match self.element(rung, e, ep)? {
                        After::Flow(ep) => flow = Some(ep),
                        After::End => ended = true,
                    }
                }
                RungItem::Pragma(_) => return Err(out("a pragma that no instruction follows")),
            }
        }
        match (&r.end_wire, flow) {
            (Some(_), None) => Err(out("END_RUNG wire# after a coil")),
            (Some((name, s, e)), Some(ep)) => {
                self.feed(name, (*s, *e), ep);
                Ok(())
            }
            (None, _) if ended => Ok(()),
            (None, _) => Err(out("a rung that ends without a coil or a branch")),
        }
    }

    fn element(&mut self, rung: u32, e: &Element, flow: Endpoint) -> Result<After, Provisional> {
        if e.neg_out {
            return Err(out("a trailing NOT (negated output)"));
        }
        match &e.head {
            Head::Instr(name) => self.instruction(rung, e, name, flow),
            Head::Path(path) => self.ton(rung, e, path, flow),
        }
    }

    fn no_pragmas(e: &Element, name: &str) -> Result<(), Provisional> {
        if e.pragmas.is_empty() {
            Ok(())
        } else {
            Err(out(format!("an instruction pragma on `{name}`")))
        }
    }

    /// The single positional operand of a contact or coil.
    fn single_operand<'e>(e: &'e Element, name: &str) -> Result<&'e Access, Provisional> {
        match e.args.as_slice() {
            [Arg::Pos(Value::Access(a))] => Ok(a),
            _ => Err(out(format!(
                "`{name}` without exactly one plain operand argument"
            ))),
        }
    }

    fn instruction(
        &mut self,
        rung: u32,
        e: &Element,
        name: &str,
        flow: Endpoint,
    ) -> Result<After, Provisional> {
        let lad = self.lang == Lang::Lad;
        let documented = match name {
            "Contact" | "I_Contact" | "Not" => lad,
            "A" | "O" => !lad,
            "Coil" | "I_Coil" => true,
            _ => false,
        };
        if !documented {
            return Err(out(format!(
                "instruction `{name}` (not in the documented {} subset)",
                if lad { "LAD" } else { "FBD" }
            )));
        }
        Self::no_pragmas(e, name)?;
        if e.neg_in && name != "A" {
            return Err(out(format!("a leading NOT on `{name}`")));
        }
        let key = self.alloc(rung, (e.start, e.end));
        match name {
            "Contact" | "I_Contact" => {
                let a = Self::single_operand(e, name)?;
                let o = self.operand(rung, a)?;
                let neg: &[&str] = if name == "I_Contact" {
                    &["operand"]
                } else {
                    &[]
                };
                self.nodes.push(instr(key, "Contact", neg));
                self.connect(flow, pin(key, "in"));
                self.connect(Endpoint::IdentCon(o), pin(key, "operand"));
                Ok(After::Flow(pin(key, "out")))
            }
            "Not" => {
                if !e.args.is_empty() {
                    return Err(out("`Not` with arguments"));
                }
                self.nodes.push(instr(key, "Not", &[]));
                self.connect(flow, pin(key, "in"));
                Ok(After::Flow(pin(key, "out")))
            }
            "Coil" | "I_Coil" => {
                let a = Self::single_operand(e, name)?;
                let o = self.operand(rung, a)?;
                let negated = name == "I_Coil";
                let neg: &[&str] = if negated { &["operand"] } else { &[] };
                self.nodes.push(instr(key, "Coil", neg));
                self.connect(flow, pin(key, "in"));
                self.connect(Endpoint::IdentCon(o), pin(key, "operand"));
                // Every documented example ends the rung with its coil; a coil followed by more
                // elements or by a branch (coil chaining) is not shown, so it stays provisional.
                Ok(After::End)
            }
            _ => {
                // `A` / `O`: one named input `in2`; the flow is `in1`.
                let [
                    Arg::In {
                        pin: p,
                        value: Some(v),
                    },
                ] = e.args.as_slice()
                else {
                    return Err(out(format!("`{name}` with other inputs than `in2 := …`")));
                };
                if !p.eq_ignore_ascii_case("in2") {
                    return Err(out(format!("`{name}` input `{p}`")));
                }
                let mut neg: Vec<&str> = Vec::new();
                if e.neg_in {
                    neg.push("in1");
                }
                let src = match (name, v) {
                    (_, Value::Access(a)) => Endpoint::IdentCon(self.operand(rung, a)?),
                    (
                        _,
                        Value::Wire {
                            name: w,
                            start,
                            end,
                        },
                    ) if w != "powerrail" => pin(self.junction(w, (*start, *end)), "out"),
                    ("A", Value::Not(inner)) => match inner.as_ref() {
                        Value::Access(a) => {
                            neg.push("in2");
                            Endpoint::IdentCon(self.operand(rung, a)?)
                        }
                        _ => return Err(out("`A( in2 := NOT …)` on a wire or a literal")),
                    },
                    _ => return Err(out(format!("`{name}( in2 := …)` value form"))),
                };
                self.nodes.push(instr(key, name, &neg));
                self.connect(flow, pin(key, "in1"));
                self.connect(src, pin(key, "in2"));
                Ok(After::Flow(pin(key, "out")))
            }
        }
    }

    /// `<instance>.TON( pt := v, et => [t] )` with an optional `S7_Templates` pragma.
    /// The instance of a `TON` box: a `#local` of type `TON_TIME` or a resolved data block.
    fn ton_instance(&self, root: &PathRoot) -> Result<IrAccess, Provisional> {
        match root {
            PathRoot::Global(n) => match self.r.global(n) {
                GlobalRef::Db { .. } => self.ir_access(root, &[]),
                _ => Err(out(format!("TON instance \"{n}\" is not a data block"))),
            },
            PathRoot::Local(n) => {
                let ton = self.r.local_symbol(n).is_some_and(|s| {
                    s.scope != Scope::GlobalTag
                        && matches!(&s.ty, Type::SysInstance { catalogue_id, .. } if lp_ir::sys_entry_id(catalogue_id) == TON_ID)
                });
                if !ton {
                    return Err(out(format!("TON instance #{n} is not a TON_TIME instance")));
                }
                self.ir_access(root, &[])
            }
            _ => Err(out("a TON instance that is not `#x` or `\"Db\"`")),
        }
    }

    fn ton(
        &mut self,
        rung: u32,
        el: &Element,
        path: &Access,
        flow: Endpoint,
    ) -> Result<After, Provisional> {
        let Some((
            Seg::Field {
                name,
                quoted: false,
            },
            prefix,
        )) = path.segs.split_last()
        else {
            return Err(out("a block call (not in the documented subset)"));
        };
        if !name.eq_ignore_ascii_case("TON") {
            return Err(out(format!(
                "instruction or call `.{name}` (not in the documented subset)"
            )));
        }
        if el.neg_in {
            return Err(out("a leading NOT on `TON`"));
        }
        if !prefix.is_empty() {
            return Err(out("a TON instance below a member path"));
        }
        let instance = self.ton_instance(&path.root)?;
        let mut template_values = BTreeMap::new();
        for pr in &el.pragmas {
            for entry in &pr.entries {
                let pairs = entry
                    .name
                    .eq_ignore_ascii_case("S7_Templates")
                    .then(|| pragma::templates(&entry.value))
                    .flatten()
                    .ok_or_else(|| out(format!("instruction pragma `{}` on TON", entry.name)))?;
                template_values.extend(pairs);
            }
        }
        let key = self.alloc(rung, (el.start, el.end));
        let mut pt = None;
        let mut et: Option<Option<&Access>> = None;
        for arg in &el.args {
            match arg {
                Arg::In {
                    pin: n,
                    value: Some(v),
                } if n.eq_ignore_ascii_case("pt") => {
                    let src = match v {
                        Value::Access(acc) => Endpoint::IdentCon(self.operand(rung, acc)?),
                        Value::Lit(lit) => {
                            let lk = self.alloc(rung, (lit.start, lit.end));
                            self.nodes.push(Node::Operand {
                                key: lk,
                                access: lit_access(lit),
                            });
                            Endpoint::IdentCon(lk)
                        }
                        _ => return Err(out("TON `pt` value form")),
                    };
                    pt = Some(src);
                }
                Arg::Out { pin: n, value } if n.eq_ignore_ascii_case("et") => match value {
                    None => et = Some(None),
                    Some(Value::Access(acc)) => et = Some(Some(acc)),
                    Some(_) => return Err(out("TON `et` target form")),
                },
                Arg::In { pin: n, .. } | Arg::Out { pin: n, .. } => {
                    return Err(out(format!("TON parameter `{n}`")));
                }
                Arg::Pos(_) => return Err(out("a positional TON argument")),
            }
        }
        let Some(pt) = pt else {
            return Err(out("TON without `pt`"));
        };
        self.nodes.push(Node::Instr {
            key,
            vendor_name: "TON".to_owned(),
            version: None,
            template_values,
            negated_pins: BTreeSet::new(),
            instance: Some(instance),
            disabled_eno: false,
            automatic_typed: BTreeSet::new(),
        });
        self.connect(flow, pin(key, "IN"));
        self.connect(pt, pin(key, "PT"));
        if let Some(Some(target)) = et {
            let o = self.operand(rung, target)?;
            self.connect(pin(key, "ET"), Endpoint::IdentCon(o));
        }
        Ok(After::Flow(pin(key, "Q")))
    }

    /// An operand node for `a` (resolved, see [`Self::ir_access`]).
    fn operand(&mut self, rung: u32, a: &Access) -> Result<NodeKey, Provisional> {
        let access = self.ir_access(&a.root, &a.segs)?;
        // Member fields in their declared spelling (as SCL lowering writes them).
        let access = self.spelled(a, access);
        let key = self.alloc(rung, (a.start, a.end));
        self.nodes.push(Node::Operand { key, access });
        Ok(key)
    }

    /// The fold's view of an access: the root as the global scope knows it (declared local
    /// spelling, registered global name), then the selectors. Roots that do not resolve to
    /// exactly one local, tag or data block, addresses, and slices are outside the subset.
    fn ir_access(&self, root: &PathRoot, segs: &[Seg]) -> Result<IrAccess, Provisional> {
        let local = |n: &str| -> Result<(AccessScope, String), Provisional> {
            match self.r.local_symbol(n) {
                Some(s) if s.scope != Scope::GlobalTag => Ok((
                    if s.scope == Scope::Constant {
                        AccessScope::LocalConstant
                    } else {
                        AccessScope::LocalVariable
                    },
                    s.name.clone(),
                )),
                _ => Err(out(format!("unresolved local #{n}"))),
            }
        };
        let (scope, name) = match root {
            PathRoot::Local(n) => local(n)?,
            PathRoot::Plain(n) if self.r.local_symbol(n).is_some() => local(n)?,
            PathRoot::Plain(n) => return Err(out(format!("unqualified name `{n}`"))),
            PathRoot::Global(n) => {
                let reg = self
                    .r
                    .registered_global(n)
                    .ok_or_else(|| out(format!("unresolved global \"{n}\"")))?;
                let scope = match self.r.global(n) {
                    GlobalRef::Tag { constant: true, .. } => AccessScope::GlobalConstant,
                    GlobalRef::Tag { .. } | GlobalRef::Db { .. } => AccessScope::GlobalVariable,
                    _ => return Err(out(format!("unresolved global \"{n}\""))),
                };
                (scope, reg)
            }
            PathRoot::Address(t) => return Err(out(format!("absolute address {t}"))),
        };
        let mut path = vec![AccessSeg::Field(name)];
        for s in segs {
            path.push(match s {
                Seg::Field { name, .. } => AccessSeg::Field(name.clone()),
                Seg::Slice(t) => return Err(out(format!("bit slice .{t}"))),
                Seg::Index(vs) => {
                    let mut ix = Vec::new();
                    for v in vs {
                        ix.push(match v {
                            Value::Access(i) => {
                                let ia = self.ir_access(&i.root, &i.segs)?;
                                self.spelled(i, ia)
                            }
                            Value::Lit(l) => lit_access(l),
                            _ => return Err(out("an index that is not an operand or literal")),
                        });
                    }
                    AccessSeg::Index(ix)
                }
            });
        }
        Ok(IrAccess {
            scope,
            path,
            constant: None,
        })
    }

    /// Replaces member fields by their declared spelling where the types resolve (SD-05a).
    fn spelled(&self, a: &Access, mut access: IrAccess) -> IrAccess {
        let base = match &a.root {
            PathRoot::Local(n) => Some(self.r.local_location(n)),
            PathRoot::Global(n) => self.r.global_location(n),
            PathRoot::Plain(n) => self.r.plain_location(n),
            PathRoot::Address(_) => None,
        };
        let Some(base) = base else {
            return access;
        };
        let loc: Location = member_path(self.r, base, a);
        for (i, sel) in loc.path.iter().enumerate() {
            if let (Sel::Field(declared), Some(AccessSeg::Field(f))) =
                (sel, access.path.get_mut(i + 1))
            {
                declared.clone_into(f);
            }
        }
        access
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lp_model::scope::GlobalScope;

    fn decl(name: &str) -> lp_ir::Declaration {
        lp_ir::Declaration::new(
            name,
            Scope::Static,
            Type::Elementary {
                name: "Bool".to_owned(),
                kind: lp_ir::ElementaryKind::Bool,
                bits: lp_ir::Fact::unknown("test"),
            },
        )
    }

    fn translate_text(body: &str, lang: Lang) -> Result<FoldGraph, Provisional> {
        let limits = lp_st::Limits::default();
        let t = crate::tokens::Toks::lex(body, &limits);
        let ast =
            crate::rung::parse_network(&t, 0, t.len(), crate::SdLimits::default()).expect("parses");
        let iface: Vec<_> = ["a", "b", "c", "d", "e", "f", "g", "i", "j"]
            .into_iter()
            .map(decl)
            .collect();
        let globals = GlobalScope::new();
        let r = Resolver::new(&iface, &globals, "", lp_ir::Sik::device("cpu0"));
        translate(&ast, lang, &r)
    }

    #[test]
    fn documented_lad_example_translates() {
        // STEP 7 V21 help, "Representation of LAD program code in SIMATIC SD format".
        let g = translate_text(
            "RUNG wire#powerrail Contact( #a ) wire#w1 Contact( #b ) Contact( #c ) Coil( #d ) \
             END_RUNG RUNG wire#w1 Contact( #e ) wire#w2 Coil( #f ) END_RUNG \
             RUNG wire#w1 Contact( #g ) END_RUNG wire#w2 \
             RUNG wire#w1 Not() I_Contact( #i ) Coil( #j ) END_RUNG",
            Lang::Lad,
        )
        .expect("in the subset");
        let ors = g
            .graph
            .nodes
            .iter()
            .filter(|n| matches!(n, Node::Instr { vendor_name, .. } if vendor_name == "O"))
            .count();
        assert_eq!(ors, 2, "two branches");
    }

    #[test]
    fn outside_the_subset_is_provisional() {
        for (text, lang) in [
            (
                "RUNG wire#powerrail Contact( #a ) S_Coil( #b ) END_RUNG",
                Lang::Lad,
            ),
            ("RUNG wire#powerrail Contact( #a ) END_RUNG", Lang::Lad),
            ("RUNG #a A( in2 := #b ) Coil( #c ) END_RUNG", Lang::Lad),
            ("RUNG #a Contact( #b ) Coil( #c ) END_RUNG", Lang::Fbd),
            ("RUNG #a O( in2 := NOT #b ) Coil( #c ) END_RUNG", Lang::Fbd),
            ("RUNG #a A( in3 := #b ) Coil( #c ) END_RUNG", Lang::Fbd),
            ("RUNG #a I_Coil( #b ) Coil( #c ) END_RUNG", Lang::Fbd),
            (
                "RUNG wire#powerrail Contact( #zz ) Coil( #c ) END_RUNG",
                Lang::Lad,
            ),
            (
                "RUNG wire#powerrail Contact( %I0.0 ) Coil( #c ) END_RUNG",
                Lang::Lad,
            ),
            (
                "RUNG wire#powerrail Contact( #a ) Coil( #c ) NOT END_RUNG",
                Lang::Lad,
            ),
            (
                "RUNG #a END_RUNG wire#w1 RUNG #b END_RUNG wire#w1 RUNG #c O( in2 := wire#w1 ) Coil( #d ) END_RUNG",
                Lang::Fbd,
            ),
            (
                "RUNG wire#powerrail Contact( #a ) \"Fc\"( x := #b ) END_RUNG",
                Lang::Lad,
            ),
            ("Contact( #a )", Lang::Lad),
        ] {
            assert!(translate_text(text, lang).is_err(), "{text}");
        }
    }
}
