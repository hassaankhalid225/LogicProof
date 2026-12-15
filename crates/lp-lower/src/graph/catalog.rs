//! A minimal instruction table for folding graph networks, behind the
//! [`InstructionCatalog`] trait.
//!
//! `lp-catalog` (the versioned catalogue of `INSTRUCTION_SEMANTICS.md`) is built in parallel.
//! Until it lands, [`BuiltinCatalog`] holds the entries spike S-01 needs. `lp-catalog` can
//! implement [`InstructionCatalog`] (or the trait can move there and be re-exported here); the
//! folder only sees the trait.
//!
//! # Evidence
//! Every pin carries an [`Evidence`] level. `Observed` means the name is listed in
//! `docs/research/08-format-samples.md` §1.2 or `INSTRUCTION_SEMANTICS.md` with status E-OBS.
//! `Unverified` means it is not: it was seen only in a local census of public sample files
//! made for this spike (not committed, not documented in research/08), or it is inferred. A
//! pin's evidence never changes the dataflow: unlisted pins and unverified pins are handled by
//! the conservative rules (CR-2, CR-3, CR-6), see `crates/lp-lower/DESIGN_NOTES.md` G-04.

use lp_ir::{CmpOp, EdgeKind};

/// Version of the built-in table. Recorded in tool versions until `lp-catalog` supplies one.
pub const BUILTIN_CATALOG_VERSION: &str = "lp-lower-builtin/2026.12.0-draft";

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
    /// Flip-flop with its set and reset pin names; dominance `UNVERIFIED` (VB-2).
    FlipFlop {
        /// Set pin.
        set: String,
        /// Reset pin.
        reset: String,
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
    /// Catalogue id (e.g. `TON`, `ESTOP1`).
    pub id: String,
    /// Folding rule.
    pub semantics: Semantics,
    /// Named pins.
    pub pins: Vec<PinSpec>,
    /// Numbered pins.
    pub variadic: Vec<VariadicPins>,
    /// `true` if pin names are matched ASCII-case-insensitively (TON `PT`/`pt`, edge case 11).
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
    /// Catalogue version (FR-015); recorded by callers next to the IR.
    fn version(&self) -> &str;
    /// The entry for a SimaticML `Part Name` and optional `Version`, or `None` (→ `unknown`,
    /// IR-36).
    fn lookup(&self, part_name: &str, version: Option<&str>) -> Option<CatalogEntry>;
}

/// The built-in table (see the module documentation).
#[derive(Debug, Clone, Copy, Default)]
pub struct BuiltinCatalog;

use Evidence::{Observed as Obs, Unverified as Unv};
use PinRole::{In, InOut, Label as Lbl, Out, PowerIn};

fn pin(name: &str, role: PinRole, evidence: Evidence) -> PinSpec {
    PinSpec {
        name: name.to_owned(),
        role,
        evidence,
    }
}

fn var(prefix: &str, role: PinRole, evidence: Evidence) -> VariadicPins {
    VariadicPins {
        prefix: prefix.to_owned(),
        role,
        evidence,
    }
}

fn entry(id: &str, semantics: Semantics, pins: Vec<PinSpec>, status: SemStatus) -> CatalogEntry {
    CatalogEntry {
        id: id.to_owned(),
        semantics,
        pins,
        variadic: Vec::new(),
        case_insensitive_pins: false,
        pin_list_observed: true,
        status,
    }
}

/// Power input pins of LAD/FBD bit logic: `in` is observed; `pre` (compare boxes, edge
/// contacts) was seen only in the local census: `UNVERIFIED`.
fn power_pins() -> Vec<PinSpec> {
    vec![pin("in", PowerIn, Obs), pin("pre", PowerIn, Unv)]
}

fn box_pins(extra: Vec<PinSpec>) -> Vec<PinSpec> {
    let mut v = vec![pin("en", PowerIn, Obs), pin("eno", Out, Obs)];
    v.extend(extra);
    v
}

#[allow(clippy::too_many_lines)] // one arm per catalogue entry; the table is the point
fn builtin(part: &str) -> Option<CatalogEntry> {
    use SemStatus::{Researched as Res, Unverified as SUnv};
    let e = match part {
        "Contact" => entry(
            "Contact",
            Semantics::Contact,
            vec![
                pin("in", PowerIn, Obs),
                pin("operand", In, Obs),
                pin("out", Out, Obs),
            ],
            Res,
        ),
        "Coil" => entry(
            "Coil",
            Semantics::Coil,
            vec![
                pin("in", PowerIn, Obs),
                pin("operand", Out, Obs),
                pin("out", Out, Obs),
            ],
            Res,
        ),
        // `out` on S/R coils: UNVERIFIED in INSTRUCTION_SEMANTICS §3.1.
        "SCoil" | "RCoil" => entry(
            part,
            if part == "SCoil" {
                Semantics::SetCoil
            } else {
                Semantics::ResetCoil
            },
            vec![
                pin("in", PowerIn, Obs),
                pin("operand", Out, Obs),
                pin("out", Out, Unv),
            ],
            Res,
        ),
        "A" | "O" => {
            let mut e = entry(
                part,
                if part == "A" {
                    Semantics::And
                } else {
                    Semantics::Or
                },
                vec![pin("out", Out, Obs)],
                Res,
            );
            e.variadic = vec![var("in", In, Obs)];
            e
        }
        // `Not` pin names: UNVERIFIED (INSTRUCTION_SEMANTICS §3.1).
        "Not" => entry(
            "Not",
            Semantics::Not,
            vec![pin("in", In, Unv), pin("out", Out, Unv)],
            Res,
        ),
        "PBox" | "NBox" => entry(
            part,
            Semantics::EdgeBox(if part == "PBox" {
                EdgeKind::Rising
            } else {
                EdgeKind::Falling
            }),
            vec![
                pin("in", In, Obs),
                pin("bit", InOut, Obs),
                pin("out", Out, Obs),
            ],
            Res,
        ),
        "PContact" | "NContact" => {
            let mut pins = power_pins();
            pins.extend([
                pin("operand", In, Obs),
                pin("bit", InOut, Obs),
                pin("out", Out, Obs),
            ]);
            entry(
                part,
                Semantics::EdgeContact(if part == "PContact" {
                    EdgeKind::Rising
                } else {
                    EdgeKind::Falling
                }),
                pins,
                SUnv,
            )
        }
        // Flip-flops: pins observed [08 §1.2]; the memory pin `operand` is UNVERIFIED.
        "Sr" => entry(
            "Sr",
            Semantics::FlipFlop {
                set: "s".to_owned(),
                reset: "r1".to_owned(),
            },
            vec![
                pin("s", In, Obs),
                pin("r1", In, Obs),
                pin("operand", InOut, Unv),
                pin("q", Out, Obs),
            ],
            SUnv,
        ),
        "Rs" => entry(
            "Rs",
            Semantics::FlipFlop {
                set: "s1".to_owned(),
                reset: "r".to_owned(),
            },
            vec![
                pin("r", In, Obs),
                pin("s1", In, Obs),
                pin("operand", InOut, Unv),
                pin("q", Out, Obs),
            ],
            SUnv,
        ),
        // Timers: both spellings observed (edge case 11); matched case-insensitively.
        "TON" | "TOF" | "TP" => {
            let mut e = entry(
                part,
                Semantics::Stateful { timed: true },
                box_pins(vec![
                    pin("IN", In, Obs),
                    pin("PT", In, Obs),
                    pin("Q", Out, Obs),
                    pin("ET", Out, Obs),
                ]),
                Res,
            );
            e.case_insensitive_pins = true;
            e
        }
        // CTU pin names: IEC names, UNVERIFIED for Siemens.
        "CTU" => {
            let mut e = entry(
                "CTU",
                Semantics::Stateful { timed: false },
                box_pins(vec![
                    pin("CU", In, Unv),
                    pin("R", In, Unv),
                    pin("PV", In, Unv),
                    pin("Q", Out, Unv),
                    pin("CV", Out, Unv),
                ]),
                Res,
            );
            e.case_insensitive_pins = true;
            e
        }
        "R_TRIG" => entry(
            "R_TRIG",
            Semantics::Stateful { timed: false },
            box_pins(vec![pin("CLK", In, Obs), pin("Q", Out, Obs)]),
            Res,
        ),
        "Move" => {
            let mut e = entry(
                "Move",
                Semantics::Move,
                box_pins(vec![pin("in", In, Unv)]),
                Res,
            );
            e.variadic = vec![var("out", Out, Obs)];
            e
        }
        "S_Move" => {
            let mut e = entry("S_Move", Semantics::GenericBox, box_pins(Vec::new()), SUnv);
            e.pin_list_observed = false;
            e
        }
        "Eq" | "Ne" | "Gt" | "Ge" | "Lt" | "Le" => {
            let op = match part {
                "Eq" => CmpOp::Eq,
                "Ne" => CmpOp::Ne,
                "Gt" => CmpOp::Gt,
                "Ge" => CmpOp::Ge,
                "Lt" => CmpOp::Lt,
                _ => CmpOp::Le,
            };
            let mut pins = power_pins();
            pins.extend([
                pin("in1", In, Unv),
                pin("in2", In, Unv),
                pin("out", Out, Obs),
            ]);
            entry(part, Semantics::Compare(op), pins, Res)
        }
        "Add" | "Mul" => {
            let mut e = entry(
                part,
                Semantics::Arith(if part == "Add" {
                    ArithKind::Add
                } else {
                    ArithKind::Mul
                }),
                box_pins(vec![pin("out", Out, Obs)]),
                Res,
            );
            e.variadic = vec![var("in", In, Obs)];
            e
        }
        "Sin" => entry(
            "Sin",
            Semantics::PureBox("SIN".to_owned()),
            box_pins(vec![pin("in", In, Unv), pin("out", Out, Obs)]),
            Res,
        ),
        "Dec" => entry(
            "Dec",
            Semantics::Decrement,
            box_pins(vec![pin("operand", InOut, Unv)]),
            SUnv,
        ),
        "Jump" => entry(
            "Jump",
            Semantics::Jump,
            vec![pin("in", PowerIn, Obs), pin("label", Lbl, Unv)],
            Res,
        ),
        // Index pin name `k`: UNVERIFIED (VB-5).
        "JmpList" => {
            let mut e = entry(
                "JmpList",
                Semantics::JumpList,
                box_pins(vec![pin("k", In, Unv)]),
                Res,
            );
            e.variadic = vec![var("dest", Lbl, Obs)];
            e
        }
        // F-system instructions (§3.9): names and `Version` observed; pins not listed in
        // research, so directions come from wiring (CR-2 step d). Timing UNVERIFIED: `timed`.
        "ESTOP1" | "FDBACK" | "ACK_GL" | "ACK_OP" | "TWO_H_EN" => {
            let mut e = entry(
                part,
                Semantics::Stateful { timed: true },
                box_pins(Vec::new()),
                SUnv,
            );
            e.pin_list_observed = false;
            e
        }
        // §3.12: names not observed in exports.
        "SFDOOR" | "MUTING" => {
            let mut e = entry(part, Semantics::KnownNameUnverified, Vec::new(), SUnv);
            e.pin_list_observed = false;
            e
        }
        _ => return None,
    };
    Some(e)
}

impl InstructionCatalog for BuiltinCatalog {
    fn version(&self) -> &str {
        BUILTIN_CATALOG_VERSION
    }

    fn lookup(&self, part_name: &str, _version: Option<&str>) -> Option<CatalogEntry> {
        builtin(part_name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookups() {
        let c = BuiltinCatalog;
        assert!(c.lookup("XOR_unknown", None).is_none());
        let ton = c.lookup("TON", Some("1.0")).unwrap();
        assert_eq!(ton.pin("pt"), Some((In, Obs)));
        assert_eq!(ton.pin("ET"), Some((Out, Obs)));
        let a = c.lookup("A", None).unwrap();
        assert_eq!(a.pin("in3"), Some((In, Obs)));
        assert_eq!(a.pin("in"), None);
        assert_eq!(a.pin("inx"), None);
        let mv = c.lookup("Move", None).unwrap();
        assert_eq!(mv.pin("out2"), Some((Out, Obs)));
        assert_eq!(
            c.lookup("Eq", None).unwrap().pin("pre"),
            Some((PowerIn, Unv))
        );
        assert!(!c.lookup("ESTOP1", None).unwrap().pin_list_observed);
        assert_eq!(c.version(), BUILTIN_CATALOG_VERSION);
    }
}
