//! The instruction view of the graph folder, fed by `lp-catalog`.
//!
//! The folder sees only the small [`InstructionCatalog`] trait: a SimaticML `Part` name (and
//! `Version`) maps to a [`CatalogEntry`] (folding rule, pins with directions and evidence,
//! status) or to `None` (unknown, IR-36). [`LpCatalog`] implements it on top of
//! [`lp_catalog::InstructionSemantics`] (dialect `simaticml-part`), so the data lives in
//! `crates/lp-catalog/data` only. The mapping from catalogue entries to folding rules is by
//! `lowers_to`, the named semantics kind and the catalogue id; an entry the mapping does not
//! recognise folds as `known-name-unverified` (opaque, all outputs depend on all inputs).
//!
//! # Evidence
//! Every pin carries an [`Evidence`] level: `Observed` if the catalogue pin status is
//! observed (E-OBS), `Unverified` otherwise. A pin's evidence never changes the dataflow:
//! unlisted and unverified pins are handled by the conservative rules (CR-2, CR-3, CR-6), see
//! `crates/lp-lower/DESIGN_NOTES.md` G-04.

use lp_catalog::{
    Dialect, EntryClass, InstructionSemantics, LowersTo, NameStatus, PinDir, PinStatus, Query,
    Resolution, SemanticsKind, SemanticsStatus, Treatment,
};
use lp_ir::{CmpOp, EdgeKind};

/// How sure we are of a name or pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Evidence {
    /// Observed in research/08 or listed E-OBS in `INSTRUCTION_SEMANTICS.md`.
    Observed,
    /// Not documented in the research files: `UNVERIFIED`.
    Unverified,
}

/// The role of a pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PinRole {
    /// Power-flow / enable input (`in` of a contact, `en`, `pre`). Unwired means TRUE
    /// (IR-20 reading; `DESIGN_NOTES.md` G-05).
    PowerIn,
    /// Data input.
    In,
    /// Output (power-flow output or data output).
    Out,
    /// Read and written (edge memory `bit`, flip-flop operand, `Dec` operand).
    InOut,
    /// Jump target label.
    Label,
}

/// A pin of a catalogue entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinSpec {
    /// Pin name as written in `NameCon Name`.
    pub name: String,
    /// Role.
    pub role: PinRole,
    /// Evidence for the name and role.
    pub evidence: Evidence,
}

/// A family of numbered pins (`in1`..`inN`, `out1`..`outN`, `dest0`..`destN`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariadicPins {
    /// Name prefix.
    pub prefix: String,
    /// Role of every pin of the family.
    pub role: PinRole,
    /// Evidence.
    pub evidence: Evidence,
}

/// Arithmetic boxes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArithKind {
    /// `Add`.
    Add,
    /// `Mul`.
    Mul,
}

/// How an entry folds (`IR_SPEC.md` §7.1 step 4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Semantics {
    /// `out = in ∧ operand` (negation through `Negated`).
    Contact,
    /// `operand := in`; `out = in` (coil chaining).
    Coil,
    /// `if in: operand := TRUE`.
    SetCoil,
    /// `if in: operand := FALSE`.
    ResetCoil,
    /// `out = in1 ∧ … ∧ inN`.
    And,
    /// `out = in1 ∨ … ∨ inN`.
    Or,
    /// `out = ¬in`.
    Not,
    /// Edge box (`PBox`/`NBox`): pins `in`, `bit`, `out`.
    EdgeBox(EdgeKind),
    /// Edge contact (`PContact`/`NContact`): edge-tested signal `UNVERIFIED`.
    EdgeContact(EdgeKind),
    /// Edge function block placed as a `Part` (`R_TRIG`/`F_TRIG`, `IR_SPEC.md` §6.5): input
    /// and output pin, memory in the instance.
    EdgeFb {
        /// Rising or falling.
        edge: EdgeKind,
        /// Input pin (`CLK`).
        input: String,
        /// Output pin (`Q`).
        output: String,
    },
    /// Flip-flop with its set and reset pin names and the catalogue's dominance (`unknown`
    /// unless documented; VB-2 closed for `Sr`/`Rs` in catalogue `2026.12.4`, ADR-0054).
    FlipFlop {
        /// Set pin.
        set: String,
        /// Reset pin.
        reset: String,
        /// Dominance.
        dominance: lp_ir::Dominance,
    },
    /// `out = pre ∧ (in1 ⊙ in2)`.
    Compare(CmpOp),
    /// `outK := in` when `en`.
    Move,
    /// `out := in1 ⊕ … ⊕ inN` when `en` (not re-associated, IR-18).
    Arith(ArithKind),
    /// `out := f(in)` when `en`, `f` a pure catalogue function.
    PureBox(String),
    /// `operand := opaque(operand)` when `en` (`Dec`, meaning inferred from the name).
    Decrement,
    /// Every output depends on every input (known name, semantics `UNVERIFIED`).
    GenericBox,
    /// Timer, counter, edge FB, F-system instruction: one *Stateful* op on the instance.
    Stateful {
        /// Reads `Clock` (informational; analysis takes it from the catalogue id).
        timed: bool,
    },
    /// Jump to the label on the `label` pin when powered.
    Jump,
    /// Jump list: index pin and `destN` labels.
    JumpList,
    /// Known name whose existence or encoding is not observed (`known-name-unverified`, §3.12):
    /// folded like an unknown instruction, with widening `unverified-semantics`.
    KnownNameUnverified,
}

/// Encoding / semantics status (`INSTRUCTION_SEMANTICS.md` §1.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemStatus {
    /// Research-supported semantics (S-RES).
    Researched,
    /// Semantics `UNVERIFIED` (S-UNV): only dependence is modelled, conservatively.
    Unverified,
}

/// One catalogue entry as the folder sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogEntry {
    /// Catalogue id (e.g. `siemens.ton`, `siemens.fsys.estop1`).
    pub id: String,
    /// Folding rule.
    pub semantics: Semantics,
    /// Named pins.
    pub pins: Vec<PinSpec>,
    /// Numbered pins.
    pub variadic: Vec<VariadicPins>,
    /// `true` if pin names are matched ASCII-case-insensitively (catalogue aliases are
    /// listed as pins instead; kept for other sources).
    pub case_insensitive_pins: bool,
    /// `true` if the pin list is complete enough to give directions (CR-2 step a). When
    /// `false`, directions of unlisted pins come from wiring topology.
    pub pin_list_observed: bool,
    /// Semantics status. `Unverified` entries get widening `catalogue-default` (*coarse*,
    /// CR-6).
    pub status: SemStatus,
}

impl CatalogEntry {
    /// The role and evidence of pin `name`, if the entry lists it.
    pub fn pin(&self, name: &str) -> Option<(PinRole, Evidence)> {
        let eq = |a: &str, b: &str| {
            if self.case_insensitive_pins {
                a.eq_ignore_ascii_case(b)
            } else {
                a == b
            }
        };
        if let Some(p) = self.pins.iter().find(|p| eq(&p.name, name)) {
            return Some((p.role, p.evidence));
        }
        self.variadic.iter().find_map(|v| {
            let prefix_len = v.prefix.len();
            let head = name.get(..prefix_len)?;
            let tail = name.get(prefix_len..)?;
            (eq(head, &v.prefix) && !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()))
                .then_some((v.role, v.evidence))
        })
    }
}

/// Source of instruction entries for the folder.
pub trait InstructionCatalog {
    /// Catalogue version and content hash (FR-015); recorded by callers next to the IR.
    fn version(&self) -> String;
    /// The entry for a SimaticML `Part Name` and optional `Version`, or `None` (→ `unknown`,
    /// IR-36).
    fn lookup(&self, part_name: &str, version: Option<&str>) -> Option<CatalogEntry>;
}

/// [`InstructionCatalog`] over an `lp-catalog` semantics provider.
#[derive(Clone, Copy)]
pub struct LpCatalog<'a> {
    sem: Option<&'a dyn InstructionSemantics>,
}

impl std::fmt::Debug for LpCatalog<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LpCatalog")
            .field("loaded", &self.sem.is_some())
            .finish()
    }
}

impl<'a> LpCatalog<'a> {
    /// An adapter over `sem`.
    pub fn new(sem: &'a dyn InstructionSemantics) -> Self {
        Self { sem: Some(sem) }
    }

    /// No catalogue: every instruction is unknown (the conservative fallback when the
    /// built-in catalogue fails to load).
    pub const fn empty() -> Self {
        Self { sem: None }
    }
}

impl LpCatalog<'static> {
    /// The adapter over [`lp_catalog::Catalogue::builtin`], or [`LpCatalog::empty`] if the
    /// built-in catalogue does not load (it is validated by `lp-catalog`'s own tests).
    pub fn builtin() -> Self {
        match lp_catalog::Catalogue::builtin() {
            Ok(c) => Self::new(c),
            Err(_) => Self::empty(),
        }
    }
}

fn role(dir: PinDir) -> PinRole {
    match dir {
        PinDir::PowerIn => PinRole::PowerIn,
        PinDir::In => PinRole::In,
        PinDir::Out | PinDir::PowerOut => PinRole::Out,
        PinDir::Inout | PinDir::Unknown => PinRole::InOut,
    }
}

fn cmp_of(id: &str) -> Option<CmpOp> {
    Some(match id.rsplit('.').next()? {
        "eq" => CmpOp::Eq,
        "ne" => CmpOp::Ne,
        "gt" => CmpOp::Gt,
        "ge" => CmpOp::Ge,
        "lt" => CmpOp::Lt,
        "le" => CmpOp::Le,
        _ => return None,
    })
}

fn edge_of(e: Option<lp_catalog::EdgeKind>) -> Option<EdgeKind> {
    Some(match e? {
        lp_catalog::EdgeKind::Rising => EdgeKind::Rising,
        lp_catalog::EdgeKind::Falling => EdgeKind::Falling,
    })
}

/// The folding rule of a catalogue entry (`DESIGN_NOTES.md` G-01). `None` = not recognised.
fn rule(e: &lp_catalog::Entry) -> Option<Semantics> {
    let kind = match &e.semantics {
        lp_catalog::Semantics::Named(n) => Some(n.kind),
        lp_catalog::Semantics::Formulas(_) => None,
    };
    let first = |dir: PinDir| e.pins.iter().find(|p| p.dir == dir).map(|p| p.name.clone());
    Some(match (e.lowers_to, e.id.as_str()) {
        (LowersTo::Expression, "siemens.contact" | "siemens.contact.negated") => Semantics::Contact,
        (LowersTo::Expression, "siemens.and") => Semantics::And,
        (LowersTo::Expression, "siemens.or") => Semantics::Or,
        (LowersTo::Expression, "siemens.not") => Semantics::Not,
        (LowersTo::Expression, id) if id.starts_with("siemens.cmp.") => {
            Semantics::Compare(cmp_of(id)?)
        }
        (LowersTo::Assign, "siemens.coil") => Semantics::Coil,
        (LowersTo::Assign, "siemens.coil.set") => Semantics::SetCoil,
        (LowersTo::Assign, "siemens.coil.reset") => Semantics::ResetCoil,
        (LowersTo::Edge, _) => {
            let edge = edge_of(e.edge)?;
            if kind == Some(SemanticsKind::EdgeContact) {
                Semantics::EdgeContact(edge)
            } else if e.pins.iter().any(|p| p.name == "bit") {
                Semantics::EdgeBox(edge)
            } else {
                Semantics::EdgeFb {
                    edge,
                    input: first(PinDir::In)?,
                    output: first(PinDir::Out)?,
                }
            }
        }
        (LowersTo::SetReset, _) => {
            let ins: Vec<&str> = e
                .pins
                .iter()
                .filter(|p| p.dir == PinDir::In)
                .map(|p| p.name.as_str())
                .collect();
            let set = ins.iter().find(|n| n.starts_with('s'))?;
            let reset = ins.iter().find(|n| n.starts_with('r'))?;
            Semantics::FlipFlop {
                set: (*set).to_owned(),
                reset: (*reset).to_owned(),
                dominance: match e.dominance {
                    Some(lp_catalog::Dominance::Set) => lp_ir::Dominance::Set,
                    Some(lp_catalog::Dominance::Reset) => lp_ir::Dominance::Reset,
                    Some(lp_catalog::Dominance::Unknown) | None => lp_ir::Dominance::Unknown,
                },
            }
        }
        (LowersTo::Stateful, _) => Semantics::Stateful { timed: e.timed },
        (LowersTo::Box, "siemens.move") => Semantics::Move,
        (LowersTo::Box, "siemens.add") => Semantics::Arith(ArithKind::Add),
        (LowersTo::Box, "siemens.mul") => Semantics::Arith(ArithKind::Mul),
        (LowersTo::Box, "siemens.sin") => Semantics::PureBox("SIN".to_owned()),
        (LowersTo::Box, "siemens.dec") => Semantics::Decrement,
        (LowersTo::Box, _) => Semantics::GenericBox,
        (LowersTo::Jump, _) if kind == Some(SemanticsKind::Jump) => Semantics::Jump,
        (LowersTo::JumpList, _) => Semantics::JumpList,
        _ => return None,
    })
}

fn convert(e: &lp_catalog::Entry) -> CatalogEntry {
    let semantics = if e.class == EntryClass::KnownNameUnverified {
        Semantics::KnownNameUnverified
    } else {
        rule(e).unwrap_or(Semantics::KnownNameUnverified)
    };
    let jumplist = semantics == Semantics::JumpList;
    let mut pins = Vec::new();
    let mut variadic = Vec::new();
    for p in &e.pins {
        let evidence = if p.status == PinStatus::Observed {
            Evidence::Observed
        } else {
            Evidence::Unverified
        };
        let r = if jumplist && p.name.starts_with("dest") {
            PinRole::Label
        } else {
            role(p.dir)
        };
        if p.variadic {
            variadic.push(VariadicPins {
                prefix: p.name.clone(),
                role: r,
                evidence,
            });
        }
        for name in std::iter::once(&p.name).chain(p.aliases.iter()) {
            pins.push(PinSpec {
                name: name.clone(),
                role: r,
                evidence,
            });
        }
    }
    let status =
        if e.semantics_status == Some(SemanticsStatus::SUnv) || e.treatment != Treatment::Precise {
            SemStatus::Unverified
        } else {
            SemStatus::Researched
        };
    CatalogEntry {
        id: e.id.clone(),
        semantics,
        pin_list_observed: !e.pins.is_empty(),
        pins,
        variadic,
        case_insensitive_pins: false,
        status,
    }
}

impl InstructionCatalog for LpCatalog<'_> {
    fn version(&self) -> String {
        self.sem.map_or_else(
            || "none".to_owned(),
            |s| {
                let st = s.stamp();
                format!("{}+{}", st.version, st.hash.to_hex())
            },
        )
    }

    fn lookup(&self, part_name: &str, version: Option<&str>) -> Option<CatalogEntry> {
        let sem = self.sem?;
        let hit = sem.resolve(&Query::new(Dialect::SimaticmlPart, part_name).version(version));
        match hit.resolution {
            Resolution::Unknown => None,
            Resolution::Matched => {
                let mut c = convert(hit.entry);
                // A name the catalogue lists only as unverified keeps its rule but is coarse.
                if hit.entry.names.iter().any(|n| {
                    n.dialect == Dialect::SimaticmlPart && n.status == NameStatus::Unverified
                }) {
                    c.status = SemStatus::Unverified;
                }
                Some(c)
            }
            Resolution::VersionNotCovered => {
                let id = hit.matched.map_or(hit.entry.id.as_str(), |m| m.id.as_str());
                let mut c = convert(hit.entry);
                id.clone_into(&mut c.id);
                c.semantics = Semantics::KnownNameUnverified;
                Some(c)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookups_through_lp_catalog() {
        let c = LpCatalog::builtin();
        assert!(c.version().starts_with("20"), "{}", c.version());
        assert!(c.lookup("XOR_unknown", None).is_none());
        let ton = c.lookup("TON", None).unwrap();
        assert_eq!(ton.id, "siemens.ton");
        assert_eq!(ton.semantics, Semantics::Stateful { timed: true });
        assert_eq!(ton.pin("pt"), Some((PinRole::In, Evidence::Observed)));
        assert_eq!(ton.pin("ET"), Some((PinRole::Out, Evidence::Observed)));
        let a = c.lookup("A", None).unwrap();
        assert_eq!(a.semantics, Semantics::And);
        assert_eq!(a.pin("in3").map(|p| p.0), Some(PinRole::In));
        assert_eq!(a.pin("inx"), None);
        assert_eq!(
            c.lookup("Contact", None).unwrap().semantics,
            Semantics::Contact
        );
        assert_eq!(
            c.lookup("SCoil", None).unwrap().semantics,
            Semantics::SetCoil
        );
        assert_eq!(
            c.lookup("Gt", None).unwrap().semantics,
            Semantics::Compare(CmpOp::Gt)
        );
        assert_eq!(
            c.lookup("Sr", None).unwrap().semantics,
            Semantics::FlipFlop {
                set: "s".to_owned(),
                reset: "r1".to_owned(),
                dominance: lp_ir::Dominance::Reset,
            }
        );
        assert_eq!(
            c.lookup("PBox", None).unwrap().semantics,
            Semantics::EdgeBox(EdgeKind::Rising)
        );
        assert_eq!(
            c.lookup("NContact", None).unwrap().semantics,
            Semantics::EdgeContact(EdgeKind::Falling)
        );
        assert!(matches!(
            c.lookup("R_TRIG", None).unwrap().semantics,
            Semantics::EdgeFb { .. }
        ));
        let estop = c.lookup("ESTOP1", Some("1.6")).unwrap();
        assert!(!estop.pin_list_observed);
        assert_eq!(
            estop.semantics,
            Semantics::Stateful { timed: true },
            "{estop:?}"
        );
        assert_eq!(estop.status, SemStatus::Unverified);
        assert_eq!(
            c.lookup("SFDOOR", None).unwrap().semantics,
            Semantics::KnownNameUnverified
        );
        assert_eq!(
            c.lookup("JmpList", None).unwrap().pin("dest2").map(|p| p.0),
            Some(PinRole::Label)
        );
        assert!(LpCatalog::empty().lookup("Contact", None).is_none());
    }
}
