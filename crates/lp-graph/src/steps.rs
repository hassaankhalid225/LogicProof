//! Per-op def/use extraction (`ANALYSIS_SPEC.md` §b.10; `IR_SPEC.md` §6.2, IR-19, IR-20,
//! IR-21; `DESIGN_NOTES.md` G-05..G-09).
//!
//! Every op of a frame becomes one or more *steps*. A step is one graph node with the
//! locations it uses (data or control) and defines (must or may), its fixed incoming edges
//! (op results, call control, parameter linkage) and the flags its outgoing data edges carry.
//! A call op becomes a sequence of steps: the call node `Op(c)` (EN and guard), one `Ai(c, p)`
//! per supplied parameter, the implicit-global linkage `Ai(c, g)`/`Ao(c, g)` (inserted after
//! `REF`/`MOD` are known) and one `Ao(c, p)` per output, in/out or used result pin.

use std::collections::{BTreeMap, BTreeSet};

use lp_ir::{
    Body, Callee, ContentStatus, Expr, ExprId, Location, Network, NetworkOps, Op, OpKind, OpOrder,
    OpaqueReason, PinIn, PinOut, PseudoKind, Root, Scope, Sel, Sik, Unit, UnitKind, Widening,
};

use crate::bitset::BitSet;
use crate::build::Builder;
use crate::graph::{EdgeKind, Flags, NodeKind, Rule, WReason};
use crate::loc::{ExtClass, IoClass, LocInfo, StoreKey, TagAddr};

/// A use of a location by a step.
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent facts of one use"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Use {
    pub loc: u32,
    /// Read by a guard, `EN` or address computation (edge kind `C`).
    pub ctrl: bool,
    /// Added by IR-19 aliasing (formal ↔ actual); edges get `M(shared-formal)` if `merged`.
    pub alias_merged: bool,
    /// A piece of a variable-index location (G-23, ADR-0058): edges get `W(variable-index)`.
    pub piece: bool,
    /// The "keep" use of a may-definition's old value (§b.4), not a read of the program.
    pub keep: bool,
}

/// A definition by a step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Def {
    pub loc: u32,
    pub must: bool,
    pub alias_merged: bool,
    /// A piece of a variable-index location (G-23, ADR-0058): edges get `W(variable-index)`.
    pub piece: bool,
}

/// A fixed incoming edge of a step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InEdge {
    pub src: u32,
    pub kind: EdgeKind,
    pub flags: u32,
    pub rule: Rule,
    pub loc: u32,
}

/// One step (one graph node).
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent facts of one step"
)]
#[derive(Debug, Clone, Default)]
pub(crate) struct Step {
    pub node: u32,
    pub uses: Vec<Use>,
    pub defs: Vec<Def>,
    pub top_read: bool,
    pub top_write: bool,
    /// Flag id on every outgoing data edge (`W` of opaque/unknown, `K` of coarse entries).
    pub flags_out: u32,
    pub in_edges: Vec<InEdge>,
    /// Implicit-global linkage (`Ai(c, g)`/`Ao(c, g)`): not an access of its own.
    pub link: bool,
    /// Immediate (peripheral) access (A-05).
    pub immediate: bool,
    /// Reads `Clock`.
    pub timed: bool,
}

/// A call of a resolved code unit.
#[derive(Debug, Clone)]
pub(crate) struct CallEntry {
    pub callee: u32,
    /// Index in `steps` where the linkage steps are inserted.
    pub link_at: usize,
    /// Flags of the call op (its widening set).
    pub flags: u32,
    /// The call happens whenever the op runs (guard and EN constant TRUE).
    pub sure: bool,
}

/// One op of a frame body.
#[derive(Debug, Clone)]
pub(crate) struct OpEntry {
    pub net: u32,
    pub op: u32,
    pub steps: Vec<Step>,
    pub call: Option<CallEntry>,
    /// The primary node (`Op` or `Br`), target of control dependence.
    pub primary: Option<u32>,
    /// A branch (`Br` node).
    pub branch: bool,
    pub zone_begin: bool,
    pub zone_end: bool,
}

/// A segment of the body CFG: a straight-line run of ops or a partially ordered network.
#[derive(Debug, Clone, Default)]
pub(crate) struct Seg {
    /// Indices into [`FrameBody::ops`].
    pub ops: Vec<u32>,
    /// `before[i]` = local indices `j` with op `i` ordered before op `j` (graph networks,
    /// IR-23), transitively closed. `None` = sequential.
    pub before: Option<Vec<BitSet>>,
    pub succs: Vec<u32>,
    /// Can leave the body.
    pub exit: bool,
}

/// A frame body ready for dataflow.
#[derive(Debug, Clone, Default)]
pub(crate) struct FrameBody {
    pub ops: Vec<OpEntry>,
    pub segs: Vec<Seg>,
}

/// A resolved location reference.
pub(crate) enum Res {
    /// A storage location, with the formal name when the location is an IR-19 formal (FC
    /// formal copy, FB in/out).
    Loc(u32, Option<String>),
    /// Overlaps everything (`Top`).
    Top(WReason),
}

/// Ops above this size in one partially ordered network are treated as fully unordered
/// (no kills inside the network; every pair gets a `DO` edge). A count, never a time (D-03).
const MAX_PARTIAL_OPS: usize = 512;

fn widening_flag(w: &Widening) -> Option<WReason> {
    Some(match w {
        Widening::ProvisionalVersion => WReason::ProvisionalVersion,
        Widening::DirectionUnknownPin => WReason::DirectionUnknownPin,
        Widening::UnresolvedAlias => WReason::UnresolvedAlias,
        Widening::UnknownAddress => WReason::UnknownAddress,
        // Handled through overlap (`AnyElem`) and the `Top` hubs, not on every outgoing edge.
        Widening::VariableIndex | Widening::PointerTarget | Widening::UnresolvedSymbol => {
            return None;
        }
        // Coarse: `K`, not `W` (CR-6).
        Widening::CatalogueDefault => return None,
        Widening::Other(s) => match s.as_str() {
            "unknown-instruction" => WReason::UnknownInstruction,
            "unverified-semantics" => WReason::UnverifiedSemantics,
            "partial-slice" => WReason::PartialSlice,
            "parse-failure" => WReason::ParseFailure,
            // Modelled at the op (A-05): not a widening of the dependence.
            "peripheral-access" => return None,
            _ => WReason::Unclassified,
        },
    })
}

pub(crate) fn opaque_flag(r: &OpaqueReason) -> WReason {
    match r {
        OpaqueReason::UnknownInstruction => WReason::UnknownInstruction,
        OpaqueReason::KnowHowProtected => WReason::KnowHowProtected,
        OpaqueReason::SourceProtected => WReason::SourceProtected,
        OpaqueReason::Stl => WReason::Stl,
        OpaqueReason::Graph => WReason::Graph,
        OpaqueReason::Sfc => WReason::Sfc,
        OpaqueReason::L5xFbdUnsupported => WReason::L5xFbdUnsupported,
        OpaqueReason::ParseFailure => WReason::ParseFailure,
        OpaqueReason::UnsupportedStatement => WReason::UnsupportedStatement,
        OpaqueReason::SdGraphicalProvisional => WReason::SdGraphicalProvisional,
        OpaqueReason::ProvisionalVersion => WReason::ProvisionalVersion,
        OpaqueReason::PointerTarget => WReason::PointerTarget,
        OpaqueReason::Other(s) if s == "unverified-semantics" => WReason::UnverifiedSemantics,
        OpaqueReason::Other(_) => WReason::OpaqueOther,
    }
}

fn is_precise_path(path: &[Sel]) -> bool {
    !path.iter().any(|s| matches!(s, Sel::AnyElem | Sel::Whole))
}

fn top_like_area(area: &str) -> bool {
    !matches!(area, "I" | "E" | "Q" | "A" | "M")
}

fn io_of_area(area: &str) -> IoClass {
    match area {
        "I" | "E" => IoClass::Input,
        "Q" | "A" => IoClass::Output,
        _ => IoClass::None,
    }
}

fn src_text(r: &lp_ir::SourceRef) -> String {
    match (&r.span, &r.vendor_key) {
        (Some(s), _) => format!("{}:{}:{}", r.path, s.line, s.col),
        (None, lp_ir::VendorKey::Uid(u)) => {
            format!("{}#n{}/u{u}", r.path, r.network_ordinal.unwrap_or_default())
        }
        (None, _) => match r.xml_line {
            Some(l) => format!("{}:{l}", r.path),
            None => r.path.clone(),
        },
    }
}

/// `OpResult` references of a network: producer op → pins.
fn result_refs(ops: &NetworkOps) -> BTreeMap<u32, BTreeSet<String>> {
    let mut out: BTreeMap<u32, BTreeSet<String>> = BTreeMap::new();
    for (_, e) in ops.exprs.iter() {
        if let Expr::OpResult { op, pin } = e {
            out.entry(*op).or_default().insert(pin.clone());
        }
    }
    out
}

/// Transitive closure of a partial order over `n` ops.
fn closure(n: usize, before: &BTreeSet<(u32, u32)>) -> Vec<BitSet> {
    let mut succ: Vec<BitSet> = (0..n).map(|_| BitSet::new(n)).collect();
    for &(a, b) in before {
        if let Some(s) = succ.get_mut(a as usize) {
            s.insert(b as usize);
        }
    }
    // Iterate to a fixpoint (n is bounded by MAX_PARTIAL_OPS).
    loop {
        let mut changed = false;
        for i in 0..n {
            let direct: Vec<usize> = succ[i].iter().collect();
            for j in direct {
                if j != i {
                    let sj = succ[j].clone();
                    changed |= succ[i].union_with(&sj);
                }
            }
        }
        if !changed {
            break;
        }
    }
    succ
}

impl Builder<'_> {
    /// Facts about a new storage location.
    #[allow(clippy::too_many_lines, reason = "one arm per root kind")]
    pub(crate) fn classify(&self, key: &StoreKey) -> LocInfo {
        let mut info = LocInfo {
            persistent: true,
            io: IoClass::None,
            ext: ExtClass::No,
            safety: lp_ir::SafetyClass::Unknown,
            is_tag: false,
            tag_addr: TagAddr::None,
            formal: None,
            display: self.display_key(key),
        };
        let field0 = key.loc.path.first().and_then(|s| match s {
            Sel::Field(f) => Some(f.as_str()),
            _ => None,
        });
        let ext_of = |d: Option<&lp_ir::Declaration>| match d.map(|d| &d.hmi.writable) {
            Some(lp_ir::Fact::Known { value: false, .. }) => ExtClass::No,
            Some(lp_ir::Fact::Known { value: true, .. }) => ExtClass::Writable,
            _ => ExtClass::Unknown,
        };
        match (&key.frame, &key.loc.root) {
            (Some(f), Root::Local { name }) => {
                let unit = self.frame_unit(*f);
                let decl = unit.and_then(|u| u.interface.iter().find(|d| &d.name == name));
                let is_fb = unit.is_some_and(|u| matches!(u.kind, UnitKind::Fb | UnitKind::Aoi));
                if let Some(d) = decl {
                    match d.scope {
                        Scope::Temp => info.persistent = false,
                        Scope::Input | Scope::Output | Scope::InOut | Scope::Return if !is_fb => {
                            info.persistent = false;
                            info.formal = Some(name.clone());
                        }
                        _ => {}
                    }
                }
                info.safety = if unit.is_some_and(|u| self.f_units.contains(&u.sik)) {
                    lp_ir::SafetyClass::Safety
                } else {
                    lp_ir::SafetyClass::Standard
                };
            }
            (_, Root::Decl { sik }) => {
                let tag = self.tags.get(sik);
                info.is_tag = true;
                info.ext = ext_of(tag);
                info.safety = tag.map_or(lp_ir::SafetyClass::Unknown, |t| t.safety.class);
                if let Some(t) = tag {
                    match &t.address {
                        Some(lp_ir::Fact::Known { value, .. }) => {
                            info.io = io_of_area(&value.area);
                            info.tag_addr = TagAddr::Known {
                                area: value.area.clone(),
                                off: value.bit_offset,
                                width: value.bit_width,
                            };
                        }
                        Some(lp_ir::Fact::Unknown { .. }) => info.tag_addr = TagAddr::Unknown,
                        None => {}
                    }
                    if let Some(b) = t.io_binding.as_ref().and_then(|b| b.value()) {
                        info.io = match b.direction {
                            lp_ir::IoDirection::In => IoClass::Input,
                            lp_ir::IoDirection::Out => IoClass::Output,
                        };
                    }
                    if t.constant {
                        info.ext = ExtClass::No;
                    }
                }
            }
            (_, Root::Db { sik }) => {
                let unit = self.units.get(sik);
                let decl = unit
                    .and_then(|u| field0.and_then(|f| u.interface.iter().find(|d| d.name == f)));
                info.ext = ext_of(decl);
                info.safety = match unit.map(|u| u.safety.class) {
                    Some(lp_ir::SafetyClass::Safety) => lp_ir::SafetyClass::Safety,
                    _ => decl.map_or(lp_ir::SafetyClass::Unknown, |d| d.safety.class),
                };
                // An instance DB of an F-FB holds safety data.
                if let Some(fb) = self.model.aliases.instance_dbs.get(sik)
                    && self.f_units.contains(fb)
                {
                    info.safety = lp_ir::SafetyClass::Safety;
                }
            }
            (_, Root::InstT { fb }) => {
                let decl = self
                    .units
                    .get(fb)
                    .and_then(|u| field0.and_then(|f| u.interface.iter().find(|d| d.name == f)));
                info.ext = ext_of(decl);
                info.safety = if self.f_units.contains(fb) {
                    lp_ir::SafetyClass::Safety
                } else {
                    lp_ir::SafetyClass::Standard
                };
            }
            (_, Root::Abs { area, .. }) => {
                info.io = io_of_area(area);
                info.ext = ExtClass::Unknown;
            }
            _ => {}
        }
        info
    }

    fn name_of(&self, sik: &Sik) -> String {
        if let Some(u) = self.units.get(sik) {
            return match &u.namespace {
                Some(n) => format!("{n}.{}", u.name),
                None => u.name.clone(),
            };
        }
        if let Some(t) = self.tags.get(sik) {
            return t.name.clone();
        }
        sik.as_str().to_owned()
    }

    /// Display form of a storage key.
    pub(crate) fn display_key(&self, key: &StoreKey) -> String {
        let mut s = match &key.loc.root {
            Root::Local { name } => {
                let f = key.frame.and_then(|f| self.frames.frames.get(f as usize));
                let unit = f.map_or_else(|| "?".to_owned(), |f| self.name_of(&f.unit));
                let tag = match f {
                    Some(fr) if !fr.shared && !fr.path.is_empty() => {
                        format!("@f{}", key.frame.unwrap_or_default())
                    }
                    _ => String::new(),
                };
                format!("{unit}{tag}#{name}")
            }
            Root::Decl { sik } | Root::Db { sik } => format!("\"{}\"", self.name_of(sik)),
            Root::InstT { fb } => format!("InstT({})", self.name_of(fb)),
            Root::Inst { path } => format!("Inst({})", path.join("/")),
            other => lp_model::model::fmt_location(&Location {
                root: other.clone(),
                path: Vec::new(),
            }),
        };
        for sel in &key.loc.path {
            match sel {
                Sel::Field(f) => {
                    s.push('.');
                    s.push_str(f);
                }
                Sel::Elem(ix) => {
                    let ix: Vec<String> = ix.iter().map(i64::to_string).collect();
                    s.push('[');
                    s.push_str(&ix.join(","));
                    s.push(']');
                }
                Sel::AnyElem => s.push_str("[*]"),
                Sel::Bit(b) => {
                    s.push_str(".%X");
                    s.push_str(&b.to_string());
                }
                Sel::Whole => s.push_str(".*"),
            }
        }
        s
    }

    pub(crate) fn frame_unit(&self, f: u32) -> Option<&Unit> {
        self.frames
            .frames
            .get(f as usize)
            .and_then(|fr| self.units.get(&fr.unit))
    }

    /// The instance storage of FB frame `f` (`InstT(unit)` when unknown).
    pub(crate) fn inst_base(&self, f: u32) -> Location {
        let fr = &self.frames.frames[f as usize];
        fr.inst_root.clone().unwrap_or_else(|| Location {
            root: Root::InstT {
                fb: fr.unit.clone(),
            },
            path: Vec::new(),
        })
    }

    fn intern(&mut self, key: StoreKey) -> u32 {
        if let Some(i) = self.locs.get(&key) {
            return i;
        }
        let info = self.classify(&key);
        self.locs.intern(key, |_| info)
    }

    /// `ci`: storage of an instance of an FB type with merged instances is the type's merged
    /// storage `InstT(F)` (`ANALYSIS_SPEC.md` §d.3; `DESIGN_NOTES.md` G-10). Applied
    /// repeatedly for nested multi-instances. Identity in `is` or when nothing matches.
    pub(crate) fn canonical(&self, loc: Location) -> Location {
        let mut cur = loc;
        for _ in 0..32 {
            let Some(cands) = self.canon_roots.get(&cur.root) else {
                break;
            };
            let hit = cands.iter().find(|(p, _)| {
                p.len() <= cur.path.len()
                    && p.iter().zip(&cur.path).all(|(a, b)| {
                        a == b
                            || (matches!(a, Sel::AnyElem)
                                && matches!(b, Sel::Elem(_) | Sel::AnyElem))
                    })
            });
            let Some((p, fb)) = hit else { break };
            cur = Location {
                root: Root::InstT { fb: fb.clone() },
                path: cur.path[p.len()..].to_vec(),
            };
        }
        cur
    }

    /// Resolves `loc` as written in frame `f` (`IR_SPEC.md` §5, IR-17, IR-19; lp-ir D-05).
    pub(crate) fn resolve(&mut self, f: u32, loc: &Location) -> Res {
        match &loc.root {
            Root::Pseudo {
                kind: PseudoKind::Top,
                ..
            } => Res::Top(WReason::PointerTarget),
            Root::Pseudo {
                kind: PseudoKind::Unresolved,
                ..
            } => Res::Top(WReason::UnresolvedSymbol),
            Root::Abs { area, .. } if top_like_area(area) => Res::Top(WReason::UnknownAddress),
            Root::Local { name } => {
                let Some(unit) = self.frame_unit(f) else {
                    return Res::Top(WReason::UnresolvedSymbol);
                };
                let Some(decl) = unit.interface.iter().find(|d| &d.name == name) else {
                    return Res::Top(WReason::UnresolvedSymbol);
                };
                let is_fb = matches!(unit.kind, UnitKind::Fb | UnitKind::Aoi);
                let scope = decl.scope;
                if is_fb && lp_model::types::is_instance_member(scope) {
                    let base = self.inst_base(f);
                    let mut path = base.path;
                    path.push(Sel::Field(name.clone()));
                    path.extend(loc.path.iter().cloned());
                    let formal = (scope == Scope::InOut).then(|| name.clone());
                    let loc = self.canonical(Location {
                        root: base.root,
                        path,
                    });
                    let id = self.intern(StoreKey { frame: None, loc });
                    Res::Loc(id, formal)
                } else {
                    let formal = (!is_fb
                        && matches!(scope, Scope::Input | Scope::Output | Scope::InOut))
                    .then(|| name.clone());
                    let id = self.intern(StoreKey {
                        frame: Some(f),
                        loc: loc.clone(),
                    });
                    Res::Loc(id, formal)
                }
            }
            _ => {
                let loc = self.canonical(loc.clone());
                Res::Loc(self.intern(StoreKey { frame: None, loc }), None)
            }
        }
    }

    /// The node an `OpResult { op, pin }` reference reads.
    fn result_node(&mut self, f: u32, net: &Network, op: u32, pin: &str) -> u32 {
        let fr = &self.frames.frames[f as usize];
        let resolved = net
            .ops
            .ops
            .get(op as usize)
            .is_some_and(|o| matches!(o.kind, OpKind::Call { .. }))
            && fr.targets.contains_key(&(net.ordinal, op));
        if resolved {
            self.nodes.node(NodeKind::Param {
                frame: f,
                net: net.ordinal,
                op,
                pin: pin.to_owned(),
                input: false,
            })
        } else {
            self.nodes.node(NodeKind::Op {
                frame: f,
                net: net.ordinal,
                op,
            })
        }
    }

    /// Adds the reads of expression `e` to `step`.
    fn reads(&mut self, f: u32, net: &Network, e: ExprId, ctrl: bool, step: &mut Step) {
        let mut stack = vec![e];
        let mut seen: BTreeSet<ExprId> = BTreeSet::new();
        while let Some(id) = stack.pop() {
            if !seen.insert(id) {
                continue;
            }
            match net.ops.exprs.get(id) {
                Some(Expr::Read(loc)) => {
                    let loc = loc.clone();
                    self.use_loc(f, &loc, ctrl, step);
                }
                Some(Expr::OpResult { op, pin }) => {
                    let src = self.result_node(f, net, *op, pin);
                    step.in_edges.push(InEdge {
                        src,
                        kind: if ctrl { EdgeKind::C } else { EdgeKind::D },
                        flags: 0,
                        rule: Rule::OpResult,
                        loc: u32::MAX,
                    });
                }
                Some(other) => stack.extend(other.children()),
                None => {}
            }
        }
    }

    pub(crate) fn use_loc(&mut self, f: u32, loc: &Location, ctrl: bool, step: &mut Step) {
        match self.resolve(f, loc) {
            Res::Loc(l, formal) => {
                step.uses.push(Use {
                    loc: l,
                    ctrl,
                    alias_merged: false,
                    piece: false,
                    keep: false,
                });
                if let Some(p) = formal {
                    for (a, merged) in self.alias_targets(f, &p, &loc.path) {
                        step.uses.push(Use {
                            loc: a,
                            ctrl,
                            alias_merged: merged,
                            piece: false,
                            keep: false,
                        });
                    }
                }
            }
            Res::Top(r) => {
                step.top_read = true;
                let fl = self.flags.intern(&Flags::w(r));
                step.flags_out = self.flags.union(step.flags_out, fl);
            }
        }
    }

    /// Adds a definition (and, for a may-definition, the "keep" use of the old value, §b.4).
    pub(crate) fn def_loc(&mut self, f: u32, loc: &Location, sure: bool, step: &mut Step) {
        match self.resolve(f, loc) {
            Res::Loc(l, formal) => {
                if let Some(p) = formal {
                    if let Some(w) = self.alias_written.get_mut(f as usize) {
                        w.insert(p.clone());
                    }
                    for (a, merged) in self.alias_targets(f, &p, &loc.path) {
                        step.defs.push(Def {
                            loc: a,
                            must: false,
                            alias_merged: merged,
                            piece: false,
                        });
                        step.uses.push(Use {
                            loc: a,
                            ctrl: false,
                            alias_merged: merged,
                            piece: false,
                            keep: true,
                        });
                    }
                }
                let must = sure && is_precise_path(&loc.path);
                step.defs.push(Def {
                    loc: l,
                    must,
                    alias_merged: false,
                    piece: false,
                });
                if !must {
                    step.uses.push(Use {
                        loc: l,
                        ctrl: false,
                        alias_merged: false,
                        piece: false,
                        keep: true,
                    });
                }
            }
            Res::Top(r) => {
                step.top_write = true;
                let fl = self.flags.intern(&Flags::w(r));
                step.flags_out = self.flags.union(step.flags_out, fl);
            }
        }
    }

    fn node_info(&mut self, node: u32, op: &Op, net: &Network, unit: &Unit) {
        let mut src: Vec<String> = op.provenance.iter().map(src_text).collect();
        if src.is_empty() {
            src = net.provenance.iter().map(src_text).collect();
        }
        if src.is_empty() {
            src = unit.provenance.iter().map(src_text).collect();
        }
        src.sort();
        src.dedup();
        if let Some(info) = self.nodes.info.get_mut(node as usize)
            && info.source().is_empty()
        {
            info.set_source(src);
        }
    }

    fn mark_widened(&mut self, node: u32, reason: &str) {
        if let Some(info) = self.nodes.info.get_mut(node as usize) {
            info.widened = true;
            info.add_widen_reason(reason);
        }
    }

    /// Flags every outgoing edge of an op carries, from its widening set.
    fn op_flags(&mut self, op: &Op, k_entry: Option<&str>) -> u32 {
        let mut fl = Flags::NONE;
        for w in &op.widening {
            if let Some(r) = widening_flag(w) {
                fl = fl.union(&Flags::w(r));
            }
            if matches!(w, Widening::CatalogueDefault) {
                fl = fl.union(&Flags::k(k_entry.unwrap_or("catalogue-default")));
            }
        }
        self.flags.intern(&fl)
    }

    #[allow(clippy::too_many_lines, reason = "one arm per op kind (b.10)")]
    fn op_entry(
        &mut self,
        f: u32,
        unit: &Unit,
        net: &Network,
        oi: u32,
        op: &Op,
        results: &BTreeSet<String>,
    ) -> OpEntry {
        let mut entry = OpEntry {
            net: net.ordinal,
            op: oi,
            steps: Vec::new(),
            call: None,
            primary: None,
            branch: false,
            zone_begin: false,
            zone_end: false,
        };
        let immediate = op
            .widening
            .iter()
            .any(|w| matches!(w, Widening::Other(s) if s == "peripheral-access"));
        let guard_true = net.ops.exprs.is_true(op.guard);
        let op_node = |b: &mut Self, br: bool| {
            let kind = if br {
                NodeKind::Br {
                    frame: f,
                    net: net.ordinal,
                    op: oi,
                }
            } else {
                NodeKind::Op {
                    frame: f,
                    net: net.ordinal,
                    op: oi,
                }
            };
            let n = b.nodes.node(kind);
            b.node_info(n, op, net, unit);
            n
        };
        match &op.kind {
            OpKind::Label { .. } => {}
            OpKind::Jump { cond, .. }
            | OpKind::Return { cond }
            | OpKind::JumpList { index: cond, .. }
            | OpKind::ZoneBegin { cond, .. }
            | OpKind::ZoneEnd { cond, .. } => {
                let node = op_node(self, true);
                let mut s = Step {
                    node,
                    ..Step::default()
                };
                self.reads(f, net, *cond, false, &mut s);
                self.reads(f, net, op.guard, true, &mut s);
                let of = self.op_flags(op, None);
                s.flags_out = self.flags.union(s.flags_out, of);
                entry.branch = true;
                entry.zone_begin = matches!(op.kind, OpKind::ZoneBegin { .. });
                entry.zone_end = matches!(op.kind, OpKind::ZoneEnd { .. });
                entry.primary = Some(node);
                entry.steps.push(s);
            }
            OpKind::Assign { target, value } => {
                let node = op_node(self, false);
                let mut s = Step {
                    node,
                    immediate,
                    ..Step::default()
                };
                self.reads(f, net, op.guard, true, &mut s);
                self.reads(f, net, *value, false, &mut s);
                let sure = guard_true
                    && !op
                        .widening
                        .iter()
                        .any(|w| matches!(w, Widening::Other(x) if x == "partial-slice"));
                self.def_loc(f, target, sure, &mut s);
                let of = self.op_flags(op, None);
                s.flags_out = self.flags.union(s.flags_out, of);
                entry.primary = Some(node);
                entry.steps.push(s);
            }
            OpKind::SetReset {
                target, set, reset, ..
            } => {
                let node = op_node(self, false);
                let mut s = Step {
                    node,
                    immediate,
                    ..Step::default()
                };
                self.reads(f, net, op.guard, true, &mut s);
                self.reads(f, net, *set, false, &mut s);
                self.reads(f, net, *reset, false, &mut s);
                self.def_loc(f, target, false, &mut s);
                let of = self.op_flags(op, None);
                s.flags_out = self.flags.union(s.flags_out, of);
                entry.primary = Some(node);
                entry.steps.push(s);
            }
            OpKind::Edge {
                input, mem, out, ..
            } => {
                let node = op_node(self, false);
                let mut s = Step {
                    node,
                    immediate,
                    ..Step::default()
                };
                self.reads(f, net, op.guard, true, &mut s);
                self.reads(f, net, *input, false, &mut s);
                self.use_loc(f, mem, false, &mut s);
                self.def_loc(f, mem, guard_true, &mut s);
                if let Some(o) = out {
                    self.def_loc(f, o, guard_true, &mut s);
                }
                let of = self.op_flags(op, None);
                s.flags_out = self.flags.union(s.flags_out, of);
                entry.primary = Some(node);
                entry.steps.push(s);
            }
            OpKind::Stateful {
                catalogue_id,
                instance,
                in_bind,
                out_bind,
                ..
            } => {
                let node = op_node(self, false);
                let mut s = Step {
                    node,
                    immediate,
                    ..Step::default()
                };
                self.reads(f, net, op.guard, true, &mut s);
                for p in in_bind.values() {
                    if let PinIn::Expr(e) = p {
                        self.reads(f, net, *e, false, &mut s);
                    }
                }
                self.use_loc(f, instance, false, &mut s);
                self.def_loc(f, instance, false, &mut s);
                for p in out_bind.values() {
                    if let PinOut::Loc(l) = p {
                        self.def_loc(f, l, false, &mut s);
                    }
                }
                let entry_cat = self.catalog.entry(catalogue_id);
                let cat_flags = match entry_cat.map(lp_catalog::Entry::edge_flag) {
                    Some(lp_catalog::EdgeFlag::None) => Flags::NONE,
                    Some(lp_catalog::EdgeFlag::Coarse(id)) => Flags::k(id),
                    Some(lp_catalog::EdgeFlag::Widened(r)) => Flags::w(match r {
                        lp_catalog::WideningReason::UnknownInstruction => {
                            WReason::UnknownInstruction
                        }
                        lp_catalog::WideningReason::UnverifiedSemantics => {
                            WReason::UnverifiedSemantics
                        }
                    }),
                    None => Flags::w(WReason::UnknownInstruction),
                };
                s.timed = entry_cat.is_none_or(|e| e.timed);
                let cf = self.flags.intern(&cat_flags);
                let of = self.op_flags(op, Some(catalogue_id));
                s.flags_out = self.flags.union(s.flags_out, cf);
                s.flags_out = self.flags.union(s.flags_out, of);
                if cat_flags.w != 0 {
                    self.mark_widened(node, "catalogue-widened");
                }
                entry.primary = Some(node);
                entry.steps.push(s);
            }
            OpKind::Opaque {
                reason,
                reads,
                writes,
                state,
                content_status,
            } => {
                let node = op_node(self, false);
                let mut s = Step {
                    node,
                    immediate,
                    ..Step::default()
                };
                self.reads(f, net, op.guard, true, &mut s);
                for r in reads {
                    self.use_loc(f, r, false, &mut s);
                }
                self.use_loc(f, state, false, &mut s);
                for w in writes {
                    self.def_loc(f, w, false, &mut s);
                }
                self.def_loc(f, state, false, &mut s);
                if *content_status == ContentStatus::Invisible {
                    s.top_read = true;
                    s.top_write = true;
                }
                let fl = self.flags.intern(&Flags::w(opaque_flag(reason)));
                s.flags_out = self.flags.union(s.flags_out, fl);
                let of = self.op_flags(op, None);
                s.flags_out = self.flags.union(s.flags_out, of);
                self.mark_widened(node, &format!("opaque:{}", reason.as_str()));
                entry.primary = Some(node);
                entry.steps.push(s);
            }
            OpKind::Call {
                callee,
                instance,
                in_bind,
                inout_bind,
                out_bind,
                en,
            } => {
                let target = self.frames.frames[f as usize]
                    .targets
                    .get(&(net.ordinal, oi))
                    .copied();
                let node = op_node(self, false);
                let mut s = Step {
                    node,
                    immediate,
                    ..Step::default()
                };
                self.reads(f, net, op.guard, true, &mut s);
                self.reads(f, net, *en, true, &mut s);
                let opf = self.op_flags(op, None);
                s.flags_out = self.flags.union(s.flags_out, opf);
                let Some(callee_f) = target else {
                    // Unresolved callee, or not a code unit: unknown effects (Top, Q-L2).
                    for p in in_bind.values() {
                        if let PinIn::Expr(e) = p {
                            self.reads(f, net, *e, false, &mut s);
                        }
                    }
                    for p in inout_bind.values().chain(out_bind.values()) {
                        if let PinOut::Loc(l) = p {
                            self.use_loc(f, l, false, &mut s);
                            self.def_loc(f, l, false, &mut s);
                        }
                    }
                    if let Some(i) = instance {
                        self.use_loc(f, i, false, &mut s);
                        self.def_loc(f, i, false, &mut s);
                    }
                    s.top_read = true;
                    s.top_write = true;
                    let fl = self.flags.intern(&Flags::w(WReason::UnresolvedSymbol));
                    s.flags_out = self.flags.union(s.flags_out, fl);
                    let why = match callee {
                        Callee::Unresolved(n) => format!("unresolved-callee:{n}"),
                        Callee::Unit(u) => format!("not-code:{}", u.as_str()),
                    };
                    self.mark_widened(node, &why);
                    entry.primary = Some(node);
                    entry.steps.push(s);
                    return entry;
                };
                let sure = guard_true && net.ops.exprs.is_true(*en);
                entry.primary = Some(node);
                entry.steps.push(s);
                let callee_unit = self.frame_unit(callee_f).cloned();
                let is_fb = callee_unit
                    .as_ref()
                    .is_some_and(|u| matches!(u.kind, UnitKind::Fb | UnitKind::Aoi));
                let base = if is_fb {
                    Some(self.inst_base(callee_f))
                } else {
                    None
                };
                let member = |base: &Location, p: &str| {
                    let mut path = base.path.clone();
                    path.push(Sel::Field(p.to_owned()));
                    Location {
                        root: base.root.clone(),
                        path,
                    }
                };
                let ctl = |b: &mut Self, st: &mut Step| {
                    st.in_edges.push(InEdge {
                        src: node,
                        kind: EdgeKind::C,
                        flags: 0,
                        rule: Rule::CallControl,
                        loc: u32::MAX,
                    });
                    st.flags_out = b.flags.union(st.flags_out, opf);
                };
                let param = |b: &mut Self, pin: &str, input: bool| {
                    b.nodes.node(NodeKind::Param {
                        frame: f,
                        net: net.ordinal,
                        op: oi,
                        pin: pin.to_owned(),
                        input,
                    })
                };
                // Copy-in (Ai(c, p)).
                let ins: Vec<(&String, Option<ExprId>, Option<&Location>)> = in_bind
                    .iter()
                    .filter_map(|(p, b)| match b {
                        PinIn::Expr(e) => Some((p, Some(*e), None)),
                        PinIn::NotSupplied => None,
                    })
                    .chain(inout_bind.iter().filter_map(|(p, b)| match b {
                        PinOut::Loc(l) => Some((p, None, Some(l))),
                        PinOut::NotSupplied => None,
                    }))
                    .collect();
                for (p, e, l) in ins {
                    let pn = param(self, p, true);
                    let mut st = Step {
                        node: pn,
                        ..Step::default()
                    };
                    if let Some(e) = e {
                        self.reads(f, net, e, false, &mut st);
                    }
                    if let Some(l) = l {
                        self.use_loc(f, l, false, &mut st);
                    }
                    ctl(self, &mut st);
                    if let Some(b) = &base {
                        let m = member(b, p);
                        self.def_loc(f, &m, sure, &mut st);
                    }
                    entry.steps.push(st);
                }
                entry.call = Some(CallEntry {
                    callee: callee_f,
                    link_at: entry.steps.len(),
                    flags: opf,
                    sure,
                });
                // Copy-out (Ao(c, p)): outputs, in/outs, result pins, and FC inputs bound to a
                // location that the FC writes (IR-19 by-reference reading).
                let mut outs: BTreeMap<String, (Option<Location>, bool)> = BTreeMap::new();
                for (p, b) in out_bind {
                    if let PinOut::Loc(l) = b {
                        outs.insert(p.clone(), (Some(l.clone()), sure));
                    }
                }
                for (p, b) in inout_bind {
                    if let PinOut::Loc(l) = b {
                        outs.insert(p.clone(), (Some(l.clone()), false));
                    }
                }
                if !is_fb {
                    let writes = callee_unit
                        .as_ref()
                        .and_then(|u| self.formal_writes.get(&u.sik));
                    for (p, b) in in_bind {
                        if let PinIn::Expr(e) = b
                            && let Some(Expr::Read(l)) = net.ops.exprs.get(*e)
                            && writes.is_some_and(|w| w.contains(p))
                        {
                            outs.entry(p.clone()).or_insert((Some(l.clone()), false));
                        }
                    }
                }
                for p in results {
                    outs.entry(p.clone()).or_insert((None, false));
                }
                for (p, (target_loc, sure_out)) in outs {
                    let pn = param(self, &p, false);
                    let mut st = Step {
                        node: pn,
                        ..Step::default()
                    };
                    ctl(self, &mut st);
                    if let Some(b) = &base {
                        let m = member(b, &p);
                        self.use_loc(f, &m, false, &mut st);
                    }
                    if let Some(l) = target_loc {
                        self.def_loc(f, &l, sure_out, &mut st);
                    }
                    entry.steps.push(st);
                }
            }
        }
        entry
    }

    /// Extracts the body of frame `f`: op steps and the segment CFG.
    pub(crate) fn extract(&mut self, f: u32) -> FrameBody {
        let mut body = FrameBody::default();
        let Some(unit) = self.frame_unit(f).cloned() else {
            return body;
        };
        match &unit.body {
            Some(Body::Opaque(ob)) => {
                self.opaque_body(f, &unit, ob, &mut body);
            }
            Some(Body::Networks(nets)) => self.networks(f, &unit, nets, &mut body),
            None => {}
        }
        body
    }

    fn opaque_body(&mut self, f: u32, unit: &Unit, ob: &lp_ir::OpaqueBody, body: &mut FrameBody) {
        let node = self.nodes.node(NodeKind::Op {
            frame: f,
            net: 0,
            op: 0,
        });
        let mut src: Vec<String> = unit.provenance.iter().map(src_text).collect();
        src.sort();
        src.dedup();
        if let Some(i) = self.nodes.info.get_mut(node as usize) {
            i.set_source(src);
        }
        let mut s = Step {
            node,
            ..Step::default()
        };
        let mut locs: Vec<Location> = Vec::new();
        if let lp_ir::Fact::Known { value, .. } = &ob.operand_set {
            locs.extend(value.iter().cloned());
        }
        let is_fb = matches!(unit.kind, UnitKind::Fb | UnitKind::Aoi);
        for d in &unit.interface {
            let member = if is_fb {
                lp_model::types::is_instance_member(d.scope)
            } else {
                matches!(
                    d.scope,
                    Scope::Input | Scope::Output | Scope::InOut | Scope::Return
                )
            };
            if member {
                locs.push(Location::local(d.name.clone(), &[]));
            }
        }
        for l in &locs {
            self.use_loc(f, l, false, &mut s);
            self.def_loc(f, l, false, &mut s);
        }
        let state = Location::pseudo(PseudoKind::State, format!("body:{}", unit.sik.as_str()));
        self.use_loc(f, &state, false, &mut s);
        self.def_loc(f, &state, false, &mut s);
        if ob.content_status == ContentStatus::Invisible || !ob.operand_set.is_known() {
            s.top_read = true;
            s.top_write = true;
        }
        let fl = self.flags.intern(&Flags::w(opaque_flag(&ob.reason)));
        s.flags_out = self.flags.union(s.flags_out, fl);
        self.mark_widened(
            node,
            &format!(
                "opaque-body:{}:{}",
                ob.reason.as_str(),
                ob.content_status.as_str()
            ),
        );
        body.ops.push(OpEntry {
            net: 0,
            op: 0,
            steps: vec![s],
            call: None,
            primary: Some(node),
            branch: false,
            zone_begin: false,
            zone_end: false,
        });
        body.segs.push(Seg {
            ops: vec![0],
            before: None,
            succs: Vec::new(),
            exit: true,
        });
    }

    #[allow(
        clippy::too_many_lines,
        reason = "segment construction for three order kinds"
    )]
    fn networks(&mut self, f: u32, unit: &Unit, nets: &[Network], body: &mut FrameBody) {
        // Segments per network; the CFG between networks is wired afterwards.
        struct NetSegs {
            first: u32,
            /// Segments whose control leaves the network: (segment, falls through, explicit
            /// jump targets, returns).
            outs: Vec<(u32, bool, Vec<String>, bool)>,
        }
        let mut per_net: Vec<NetSegs> = Vec::new();
        let u32of = |x: usize| u32::try_from(x).unwrap_or(u32::MAX);
        for net in nets {
            let results = result_refs(&net.ops);
            let base = u32of(body.ops.len());
            let empty = BTreeSet::new();
            for (oi, op) in (0_u32..).zip(&net.ops.ops) {
                let res = results.get(&oi).unwrap_or(&empty);
                let e = self.op_entry(f, unit, net, oi, op, res);
                body.ops.push(e);
            }
            let n_ops = net.ops.ops.len();
            let first = u32of(body.segs.len());
            let jump_info = |op: &Op| -> (Vec<String>, bool, bool) {
                // (targets, unconditional, is_return)
                match &op.kind {
                    OpKind::Jump {
                        cond,
                        target,
                        negate,
                    } => {
                        let always = net.ops.exprs.is_true(*cond)
                            && !negate
                            && net.ops.exprs.is_true(op.guard);
                        (vec![target.clone()], always, false)
                    }
                    OpKind::JumpList { targets, .. } => (targets.clone(), false, false),
                    OpKind::Return { cond } => (
                        Vec::new(),
                        net.ops.exprs.is_true(*cond) && net.ops.exprs.is_true(op.guard),
                        true,
                    ),
                    _ => (Vec::new(), false, false),
                }
            };
            match &net.ops.order {
                OpOrder::Cfg { entry, blocks } => {
                    // Entry block first.
                    let mut order: Vec<usize> = vec![*entry as usize];
                    order.extend((0..blocks.len()).filter(|b| *b != *entry as usize));
                    let seg_of: BTreeMap<usize, u32> = order
                        .iter()
                        .enumerate()
                        .map(|(i, b)| (*b, first + u32of(i)))
                        .collect();
                    let mut outs = Vec::new();
                    for b in &order {
                        let blk = &blocks[*b];
                        let ops: Vec<u32> = blk
                            .ops
                            .iter()
                            .filter(|o| (**o as usize) < n_ops)
                            .map(|o| base + *o)
                            .collect();
                        let succs: Vec<u32> = blk
                            .succs
                            .iter()
                            .filter_map(|s| seg_of.get(&(*s as usize)).copied())
                            .collect();
                        let ret = blk.ops.iter().any(|o| {
                            net.ops
                                .ops
                                .get(*o as usize)
                                .is_some_and(|op| matches!(op.kind, OpKind::Return { .. }))
                        });
                        let sid = u32of(body.segs.len());
                        if blk.succs.is_empty() || ret {
                            outs.push((sid, blk.succs.is_empty() && !ret, Vec::new(), ret));
                        }
                        body.segs.push(Seg {
                            ops,
                            before: None,
                            succs,
                            exit: false,
                        });
                    }
                    if blocks.is_empty() {
                        let sid = u32of(body.segs.len());
                        body.segs.push(Seg::default());
                        outs.push((sid, true, Vec::new(), false));
                    }
                    per_net.push(NetSegs { first, outs });
                }
                order => {
                    let ops: Vec<u32> = (0..n_ops).map(|o| base + u32of(o)).collect();
                    let before = match order {
                        OpOrder::Partial { before } if n_ops <= MAX_PARTIAL_OPS => {
                            Some(closure(n_ops, before))
                        }
                        OpOrder::Partial { .. } => {
                            Some((0..n_ops).map(|_| BitSet::new(n_ops)).collect())
                        }
                        _ => None,
                    };
                    let mut targets = Vec::new();
                    let mut falls = true;
                    let mut ret = false;
                    for op in &net.ops.ops {
                        let (t, always, is_ret) = jump_info(op);
                        if is_ret {
                            ret = true;
                        }
                        if always {
                            falls = false;
                        }
                        targets.extend(t);
                    }
                    let sid = u32of(body.segs.len());
                    body.segs.push(Seg {
                        ops,
                        before,
                        succs: Vec::new(),
                        exit: false,
                    });
                    per_net.push(NetSegs {
                        first,
                        outs: vec![(sid, falls, targets, ret)],
                    });
                }
            }
        }
        // Wire networks: fall-through, jumps to labels (unknown label: every network), return.
        let label_net: BTreeMap<&str, usize> = nets
            .iter()
            .enumerate()
            .flat_map(|(i, n)| n.labels.iter().map(move |l| (l.as_str(), i)))
            .collect();
        let n_nets = per_net.len();
        let firsts: Vec<u32> = per_net.iter().map(|p| p.first).collect();
        for (i, ns) in per_net.iter().enumerate() {
            for (sid, falls, targets, ret) in &ns.outs {
                let seg = &mut body.segs[*sid as usize];
                if *falls {
                    match firsts.get(i + 1) {
                        Some(next) => seg.succs.push(*next),
                        None => seg.exit = true,
                    }
                }
                if *ret {
                    seg.exit = true;
                }
                for t in targets {
                    if let Some(j) = label_net.get(t.as_str()) {
                        seg.succs.push(firsts[*j]);
                    } else {
                        seg.succs.extend(firsts.iter().copied());
                        seg.exit = true;
                    }
                }
                seg.succs.sort_unstable();
                seg.succs.dedup();
                if seg.succs.is_empty() && !seg.exit && i + 1 >= n_nets {
                    seg.exit = true;
                }
            }
        }
        if body.segs.is_empty() {
            body.segs.push(Seg {
                exit: true,
                ..Seg::default()
            });
        }
    }
}
