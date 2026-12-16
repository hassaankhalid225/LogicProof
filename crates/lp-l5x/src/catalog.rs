//! The L5X instruction view of the graph folder (`DESIGN_NOTES.md` L5-07, L5-08).
//!
//! [`L5xCatalog`] implements [`InstructionCatalog`] over `lp-catalog` entries of dialect `l5x`
//! (`crates/lp-catalog/data/rockwell.json`): a rung mnemonic maps to a folding rule of
//! `lp_lower::graph` and to the pin names this crate wires ([`layout`]). The data (names,
//! status levels, sources) lives in `lp-catalog` only; this module holds the mapping from
//! catalogue ids to folding rules and from operand positions to pins.
//!
//! Operand positions follow the order of the entry's non-power pins in `rockwell.json`
//! (`TON(timer, preset, accum)`, `MOV(src, dest)`, research/08 §3). An operand without a
//! listed position is bound to a pin of unknown direction (read and may-written, CR-2).
//! Every pin carries evidence `Unverified` except the contact/coil pins, whose names are the
//! catalogue's own; evidence never changes the dataflow.

use lp_catalog::{Catalogue, Dialect, EntryClass, Query, Resolution, SemanticsStatus, Treatment};
use lp_ir::{CmpOp, EdgeKind};
use lp_lower::graph::{
    CatalogEntry, Evidence, InstructionCatalog, PinRole, PinSpec, SemStatus, Semantics,
    VariadicPins,
};

/// Vendor name of the junction node that ORs the legs of a parallel branch (not a vendor
/// instruction; `IR_SPEC.md` §13.8: legs are OR-ed).
pub(crate) const BRANCH_OR: &str = "lp:branch-or";
/// Catalogue id of [`BRANCH_OR`].
pub(crate) const BRANCH_OR_ID: &str = "l5x.branch.or";

/// The L5X catalogue adapter.
#[derive(Clone, Copy)]
pub struct L5xCatalog {
    cat: Option<&'static Catalogue>,
}

impl std::fmt::Debug for L5xCatalog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("L5xCatalog")
            .field("loaded", &self.cat.is_some())
            .finish()
    }
}

impl L5xCatalog {
    /// The adapter over [`Catalogue::builtin`], or [`L5xCatalog::empty`] if it does not load
    /// (validated by `lp-catalog`'s own tests).
    pub fn builtin() -> Self {
        Self {
            cat: Catalogue::builtin().ok(),
        }
    }

    /// No catalogue: every instruction is unknown (opaque, conservative).
    pub const fn empty() -> Self {
        Self { cat: None }
    }

    /// `true` if the catalogue entry of `mnemonic` declares enumerated configuration arguments
    /// (`DESIGN_NOTES.md` L5-14). These are the GuardLogix safety instructions (`safety_op`,
    /// for example `DCS(…, Equivalent - Active High, …)`, research/08 §3); their entries state
    /// that enumerated configuration arguments are constants (test
    /// `safety_ops_declare_enumerated_arguments`). No other instruction does.
    pub fn declares_enumerations(&self, mnemonic: &str) -> bool {
        let Some(cat) = self.cat else {
            return false;
        };
        let hit = cat.lookup(&Query::new(Dialect::L5x, mnemonic));
        match hit.resolution {
            Resolution::Unknown => false,
            _ => hit.matched.unwrap_or(hit.entry).safety_op,
        }
    }

    /// The `lp-catalog` entry id a mnemonic resolves to (exact name, dialect `l5x`).
    pub fn entry_id(&self, mnemonic: &str) -> Option<String> {
        let cat = self.cat?;
        let hit = cat.lookup(&Query::new(Dialect::L5x, mnemonic));
        match hit.resolution {
            Resolution::Unknown => None,
            _ => Some(hit.matched.unwrap_or(hit.entry).id.clone()),
        }
    }
}

/// Direction of an operand pin as this crate wires it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dir {
    /// Read.
    In,
    /// Written.
    Out,
    /// Read and may-written (direction unknown or in/out).
    InOut,
}

/// What an operand position binds to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Role {
    /// A named pin.
    Pin(&'static str, Dir),
    /// The instance (`Node::Instr::instance`): timer, counter, safety backing tag.
    Instance,
    /// A jump label.
    Label,
    /// An expression: the tags it reads go to pins `x1..xN`.
    Exprs,
    /// Every remaining operand: pins `arg<position>` with this direction.
    Rest(Dir),
}

/// How a mnemonic is wired.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Layout {
    /// Rung-condition-in pin.
    pub power_in: &'static str,
    /// Rung-condition-out pin; `None` = the rung condition continues unchanged.
    pub power_out: Option<&'static str>,
    /// Roles by operand position (the last `Rest` repeats).
    pub roles: Vec<Role>,
    /// Pin negated on the node (`XIO`).
    pub negated: Option<&'static str>,
    /// The `operand` pin is this constant (`AFI`: FALSE).
    pub constant: Option<bool>,
    /// Jump target when the instruction has no label operand (`RET`, `TND`, `MCR`, `BRK`):
    /// a label that no rung declares, so control may leave to any rung or the end
    /// (`lp-graph` treats unknown targets conservatively; `DESIGN_NOTES.md` L5-09).
    pub synthetic_label: Option<&'static str>,
    /// Indexed operands widen to their whole root tag (range instructions: `COP`, unknown
    /// instructions; `DESIGN_NOTES.md` L5-10).
    pub whole_root_when_indexed: bool,
}

impl Layout {
    fn new(power_in: &'static str, power_out: Option<&'static str>, roles: Vec<Role>) -> Self {
        Self {
            power_in,
            power_out,
            roles,
            negated: None,
            constant: None,
            synthetic_label: None,
            whole_root_when_indexed: false,
        }
    }

    /// The role of operand `i` (0-based).
    pub fn role(&self, i: usize) -> Role {
        match self.roles.get(i) {
            Some(r) => r.clone(),
            None => match self.roles.last() {
                Some(Role::Rest(d)) => Role::Rest(*d),
                _ => Role::Rest(Dir::InOut),
            },
        }
    }
}

/// The layout of an instruction resolved to `entry` (or unknown when `None`).
pub(crate) fn layout(entry: Option<&CatalogEntry>) -> Layout {
    use Dir::{In, InOut, Out};
    let Some(e) = entry else {
        let mut l = Layout::new("en", Some("eno"), vec![Role::Rest(InOut)]);
        l.whole_root_when_indexed = true;
        return l;
    };
    let id = e.id.as_str();
    match id {
        "rockwell.xic" => Layout::new("in", Some("out"), vec![Role::Pin("operand", In)]),
        "rockwell.xio" => {
            let mut l = Layout::new("in", Some("out"), vec![Role::Pin("operand", In)]);
            l.negated = Some("operand");
            l
        }
        "rockwell.afi" => {
            let mut l = Layout::new("in", Some("out"), vec![Role::Rest(In)]);
            l.constant = Some(false);
            l
        }
        "rockwell.nop" => Layout::new("in1", Some("out"), vec![Role::Rest(In)]),
        "rockwell.ote" | "rockwell.otl" | "rockwell.otu" => {
            Layout::new("in", Some("out"), vec![Role::Pin("operand", Out)])
        }
        "rockwell.ons" => Layout::new("in", Some("out"), vec![Role::Pin("bit", InOut)]),
        "rockwell.osr" | "rockwell.osf" => Layout::new(
            "in",
            Some("out"),
            vec![Role::Pin("bit", InOut), Role::Pin("out", Out)],
        ),
        "rockwell.ton" | "rockwell.tof" | "rockwell.rto" | "rockwell.ctu" | "rockwell.ctd" => {
            Layout::new(
                "en",
                Some("eno"),
                vec![
                    Role::Instance,
                    Role::Pin("preset", In),
                    Role::Pin("accum", In),
                ],
            )
        }
        "rockwell.res" => Layout::new("en", Some("eno"), vec![Role::Instance]),
        "rockwell.mov" => Layout::new(
            "en",
            Some("eno"),
            vec![Role::Pin("in", In), Role::Pin("out1", Out)],
        ),
        "rockwell.add" | "rockwell.sub" | "rockwell.mul" | "rockwell.div" => Layout::new(
            "en",
            Some("eno"),
            vec![
                Role::Pin("in1", In),
                Role::Pin("in2", In),
                Role::Pin("dest", Out),
            ],
        ),
        "rockwell.cpt" => Layout::new("en", Some("eno"), vec![Role::Pin("dest", Out), Role::Exprs]),
        "rockwell.cop" => {
            let mut l = Layout::new(
                "en",
                Some("eno"),
                vec![
                    Role::Pin("src", In),
                    Role::Pin("dest", Out),
                    Role::Pin("length", In),
                ],
            );
            l.whole_root_when_indexed = true;
            l
        }
        "rockwell.cmp.cmp" => Layout::new("en", Some("eno"), vec![Role::Exprs]),
        "rockwell.cmp.lim" | "rockwell.cmp.limit" | "rockwell.cmp.meq" => {
            Layout::new("en", Some("eno"), vec![Role::Rest(In)])
        }
        _ if matches!(e.semantics, Semantics::Compare(_)) => Layout::new(
            "in",
            Some("out"),
            vec![Role::Pin("in1", In), Role::Pin("in2", In)],
        ),
        "rockwell.jmp" => Layout::new("in", None, vec![Role::Label]),
        "rockwell.ret" | "rockwell.tnd" | "rockwell.mcr" | "rockwell.brk" => {
            let mut l = Layout::new("in", None, vec![Role::Rest(In)]);
            l.synthetic_label = Some(match id {
                "rockwell.ret" => "lp:l5x-ret",
                "rockwell.tnd" => "lp:l5x-tnd",
                "rockwell.mcr" => "lp:l5x-mcr",
                _ => "lp:l5x-brk",
            });
            l
        }
        _ if id.starts_with("rockwell.safety.") => {
            Layout::new("en", Some("eno"), vec![Role::Instance, Role::Rest(InOut)])
        }
        _ => {
            let mut l = Layout::new("en", Some("eno"), vec![Role::Rest(InOut)]);
            l.whole_root_when_indexed = true;
            l
        }
    }
}

fn pin(name: &str, role: PinRole) -> PinSpec {
    PinSpec {
        name: name.to_owned(),
        role,
        evidence: Evidence::Unverified,
    }
}

fn observed(name: &str, role: PinRole) -> PinSpec {
    PinSpec {
        name: name.to_owned(),
        role,
        evidence: Evidence::Observed,
    }
}

fn x_pins() -> VariadicPins {
    VariadicPins {
        prefix: "x".to_owned(),
        role: PinRole::In,
        evidence: Evidence::Unverified,
    }
}

/// Positional operands the layout reads (`Role::Rest(Dir::In)`): `src<position>`.
pub(crate) const SRC_PREFIX: &str = "src";

fn src_pins() -> VariadicPins {
    VariadicPins {
        prefix: SRC_PREFIX.to_owned(),
        role: PinRole::In,
        evidence: Evidence::Unverified,
    }
}

fn cmp_of(id: &str) -> Option<CmpOp> {
    Some(match id.strip_prefix("rockwell.cmp.")? {
        "equ" | "eq" => CmpOp::Eq,
        "neq" | "ne" => CmpOp::Ne,
        "grt" | "gt" => CmpOp::Gt,
        "geq" | "ge" => CmpOp::Ge,
        "les" | "lt" => CmpOp::Lt,
        "leq" | "le" => CmpOp::Le,
        _ => return None,
    })
}

/// The folding rule and pins of a catalogue entry.
#[allow(clippy::too_many_lines)] // one arm per entry family
fn convert(e: &lp_catalog::Entry) -> CatalogEntry {
    use PinRole::{In, InOut, Label, Out, PowerIn};
    let id = e.id.as_str();
    let mut pins: Vec<PinSpec> = Vec::new();
    let semantics = if e.class == EntryClass::KnownNameUnverified {
        Semantics::KnownNameUnverified
    } else if let Some(op) = cmp_of(id) {
        pins = vec![
            pin("in", PowerIn),
            pin("in1", In),
            pin("in2", In),
            pin("out", Out),
        ];
        Semantics::Compare(op)
    } else {
        match id {
            "rockwell.xic" | "rockwell.xio" | "rockwell.afi" => {
                pins = vec![
                    observed("in", PowerIn),
                    observed("operand", In),
                    observed("out", Out),
                ];
                Semantics::Contact
            }
            "rockwell.nop" => {
                pins = vec![pin("out", Out)];
                Semantics::And
            }
            "rockwell.ote" | "rockwell.otl" | "rockwell.otu" => {
                pins = vec![
                    observed("in", PowerIn),
                    observed("operand", Out),
                    observed("out", Out),
                ];
                match id {
                    "rockwell.ote" => Semantics::Coil,
                    "rockwell.otl" => Semantics::SetCoil,
                    _ => Semantics::ResetCoil,
                }
            }
            "rockwell.ons" | "rockwell.osr" | "rockwell.osf" => {
                pins = vec![pin("in", PowerIn), pin("bit", InOut), pin("out", Out)];
                Semantics::EdgeBox(if id == "rockwell.osf" {
                    EdgeKind::Falling
                } else {
                    EdgeKind::Rising
                })
            }
            "rockwell.ton" | "rockwell.tof" | "rockwell.rto" | "rockwell.ctu" | "rockwell.ctd" => {
                pins = vec![
                    pin("en", PowerIn),
                    pin("preset", In),
                    pin("accum", In),
                    pin("eno", Out),
                ];
                Semantics::Stateful { timed: e.timed }
            }
            "rockwell.res" => {
                pins = vec![pin("en", PowerIn), pin("eno", Out)];
                Semantics::Stateful { timed: e.timed }
            }
            _ if id.starts_with("rockwell.safety.") => Semantics::Stateful { timed: e.timed },
            "rockwell.mov" => {
                pins = vec![
                    pin("en", PowerIn),
                    pin("in", In),
                    pin("out1", Out),
                    pin("eno", Out),
                ];
                Semantics::Move
            }
            "rockwell.add" | "rockwell.sub" | "rockwell.mul" | "rockwell.div" => {
                pins = vec![
                    pin("en", PowerIn),
                    pin("in1", In),
                    pin("in2", In),
                    pin("dest", Out),
                    pin("eno", Out),
                ];
                Semantics::GenericBox
            }
            "rockwell.cpt" => {
                pins = vec![pin("en", PowerIn), pin("dest", Out), pin("eno", Out)];
                Semantics::GenericBox
            }
            "rockwell.cmp.cmp" | "rockwell.cmp.lim" | "rockwell.cmp.limit" | "rockwell.cmp.meq" => {
                pins = vec![pin("en", PowerIn), pin("eno", Out)];
                Semantics::GenericBox
            }
            "rockwell.cop" => {
                pins = vec![
                    pin("en", PowerIn),
                    pin("src", In),
                    pin("dest", Out),
                    pin("length", In),
                    pin("eno", Out),
                ];
                // A range write (`length` elements from `dest`): opaque with may-writes.
                Semantics::KnownNameUnverified
            }
            "rockwell.jmp" | "rockwell.ret" | "rockwell.tnd" | "rockwell.mcr" | "rockwell.brk" => {
                pins = vec![pin("in", PowerIn), pin("label", Label)];
                Semantics::Jump
            }
            _ => Semantics::KnownNameUnverified,
        }
    };
    let status = if e.semantics_status == Some(SemanticsStatus::SUnv)
        || e.treatment != Treatment::Precise
        || matches!(
            semantics,
            Semantics::GenericBox | Semantics::KnownNameUnverified
        ) {
        SemStatus::Unverified
    } else {
        SemStatus::Researched
    };
    let variadic = match semantics {
        Semantics::And => vec![VariadicPins {
            prefix: "in".to_owned(),
            role: In,
            evidence: Evidence::Unverified,
        }],
        _ => vec![x_pins(), src_pins()],
    };
    CatalogEntry {
        id: e.id.clone(),
        pin_list_observed: !pins.is_empty(),
        semantics,
        pins,
        variadic,
        case_insensitive_pins: false,
        status,
    }
}

fn branch_or() -> CatalogEntry {
    CatalogEntry {
        id: BRANCH_OR_ID.to_owned(),
        semantics: Semantics::Or,
        pins: vec![pin("out", PinRole::Out)],
        variadic: vec![VariadicPins {
            prefix: "in".to_owned(),
            role: PinRole::In,
            evidence: Evidence::Unverified,
        }],
        case_insensitive_pins: false,
        pin_list_observed: true,
        status: SemStatus::Researched,
    }
}

impl InstructionCatalog for L5xCatalog {
    fn version(&self) -> String {
        self.cat.map_or_else(
            || "none".to_owned(),
            |c| {
                let st = c.stamp();
                format!("{}+{}", st.version, st.hash.to_hex())
            },
        )
    }

    fn lookup(&self, name: &str, _version: Option<&str>) -> Option<CatalogEntry> {
        if name == BRANCH_OR {
            return Some(branch_or());
        }
        let cat = self.cat?;
        let hit = cat.lookup(&Query::new(Dialect::L5x, name));
        match hit.resolution {
            Resolution::Unknown => None,
            Resolution::Matched => Some(convert(hit.entry)),
            Resolution::VersionNotCovered => {
                let m = hit.matched.unwrap_or(hit.entry);
                let mut c = convert(m);
                c.semantics = Semantics::KnownNameUnverified;
                c.status = SemStatus::Unverified;
                Some(c)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_mnemonics_map_to_folding_rules() {
        let c = L5xCatalog::builtin();
        assert!(c.version().starts_with("20"), "{}", c.version());
        let sem = |m: &str| c.lookup(m, None).map(|e| e.semantics);
        assert_eq!(sem("XIC"), Some(Semantics::Contact));
        assert_eq!(sem("XIO"), Some(Semantics::Contact));
        assert_eq!(sem("OTE"), Some(Semantics::Coil));
        assert_eq!(sem("OTL"), Some(Semantics::SetCoil));
        assert_eq!(sem("OTU"), Some(Semantics::ResetCoil));
        assert_eq!(sem("ONS"), Some(Semantics::EdgeBox(EdgeKind::Rising)));
        assert_eq!(sem("OSF"), Some(Semantics::EdgeBox(EdgeKind::Falling)));
        assert_eq!(sem("TON"), Some(Semantics::Stateful { timed: true }));
        assert_eq!(sem("MOV"), Some(Semantics::Move));
        assert_eq!(sem("EQU"), Some(Semantics::Compare(CmpOp::Eq)));
        assert_eq!(sem("NEQ"), Some(Semantics::Compare(CmpOp::Ne)));
        assert_eq!(sem("LES"), Some(Semantics::Compare(CmpOp::Lt)));
        assert_eq!(sem("ADD"), Some(Semantics::GenericBox));
        assert_eq!(sem("JMP"), Some(Semantics::Jump));
        assert_eq!(sem("ESTOP"), Some(Semantics::Stateful { timed: true }));
        assert_eq!(sem("COP"), Some(Semantics::KnownNameUnverified));
        assert_eq!(sem(BRANCH_OR), Some(Semantics::Or));
        assert_eq!(sem("xic"), None, "exact match");
        assert_eq!(sem("NOT_AN_INSTRUCTION"), None);
        assert!(L5xCatalog::empty().lookup("XIC", None).is_none());
        // S-UNV entries are coarse.
        assert_eq!(
            c.lookup("TON", None).map(|e| e.status),
            Some(SemStatus::Unverified)
        );
        assert_eq!(
            c.lookup("XIC", None).map(|e| e.status),
            Some(SemStatus::Researched)
        );
    }

    /// L5-14: bare words are enumeration constants only for instructions whose catalogue
    /// entry says so; `declares_enumerations` uses `safety_op` for that, so every such entry
    /// must state it (and only those).
    #[test]
    fn safety_ops_declare_enumerated_arguments() {
        let cat = Catalogue::builtin().unwrap();
        let c = L5xCatalog::builtin();
        let mut n = 0;
        for e in cat.entries() {
            let Some(name) = e
                .names
                .iter()
                .filter(|x| x.dialect == Dialect::L5x)
                .find_map(|x| x.name.clone())
            else {
                continue;
            };
            let text = serde_json::to_string(&e.semantics).unwrap();
            let states = text.contains("Enumerated configuration arguments");
            assert_eq!(e.safety_op, states, "{}", e.id);
            assert_eq!(c.declares_enumerations(&name), e.safety_op, "{}", e.id);
            n += usize::from(e.safety_op);
        }
        assert!(n >= 3, "ESTOP, RIN, DCS ...");
        assert!(c.declares_enumerations("DCS"));
        assert!(!c.declares_enumerations("GSV"));
        assert!(!c.declares_enumerations("MOV"));
        assert!(!L5xCatalog::empty().declares_enumerations("DCS"));
    }

    #[test]
    fn layouts_bind_operands_by_position() {
        let c = L5xCatalog::builtin();
        let l = layout(c.lookup("TON", None).as_ref());
        assert_eq!(l.role(0), Role::Instance);
        assert_eq!(l.role(1), Role::Pin("preset", Dir::In));
        assert_eq!(l.role(5), Role::Rest(Dir::InOut));
        let l = layout(c.lookup("XIO", None).as_ref());
        assert_eq!(l.negated, Some("operand"));
        let l = layout(None);
        assert!(l.whole_root_when_indexed);
        assert_eq!(l.role(3), Role::Rest(Dir::InOut));
        let l = layout(c.lookup("RET", None).as_ref());
        assert!(l.synthetic_label.is_some());
    }
}
