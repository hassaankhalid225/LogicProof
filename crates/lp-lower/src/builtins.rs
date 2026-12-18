//! Built-in names known to the ST/SCL lowering, and its view of the instruction catalogue.
//!
//! Elementary type names, pointer-like type names, `Ret_Val` and `ENO` are language facts kept
//! here (from general knowledge of IEC 61131-3 and research/08; vendor behaviour UNVERIFIED,
//! `INSTRUCTION_SEMANTICS.md` §1). System instance types and side-effect-free built-in
//! functions are **not** listed here: they are resolved through `lp-catalog`
//! ([`lp_catalog::InstructionSemantics`], the built-in catalogue), so an SCL call and a
//! LAD/FBD `Part` of the same instruction carry the same catalogue id (`TON_TIME` and the `TON`
//! part both give `siemens.ton`). A name the catalogue does not know resolves to `unknown`
//! (IR-36): the caller lowers it as an unresolved call with unknown effects, never as identity.
//! `INSTRUCTION_SEMANTICS.md` §4.1 lists the names the former interim tables knew and the
//! catalogue does not (yet).

use lp_catalog::{
    Catalogue, Dialect, EntryClass, InstructionSemantics, LowersTo, NameStatus, Query, Resolution,
    SemanticsStatus, Treatment,
};
use lp_ir::PointerKind;

/// Elementary type names (upper case). `STRING[n]`/`WSTRING[n]` are handled separately.
const ELEMENTARY: &[&str] = &[
    "BOOL",
    "BYTE",
    "WORD",
    "DWORD",
    "LWORD",
    "SINT",
    "INT",
    "DINT",
    "LINT",
    "USINT",
    "UINT",
    "UDINT",
    "ULINT",
    "REAL",
    "LREAL",
    "TIME",
    "LTIME",
    "S5TIME",
    "DATE",
    "LDATE",
    "TIME_OF_DAY",
    "TOD",
    "LTIME_OF_DAY",
    "LTOD",
    "DATE_AND_TIME",
    "DT",
    "LDATE_AND_TIME",
    "LDT",
    "DTL",
    "STRING",
    "WSTRING",
    "CHAR",
    "WCHAR",
    "VOID",
    "DB_ANY",
    "BLOCK_FB",
    "BLOCK_FC",
    "TIMER",
    "COUNTER",
];

/// `true` for an elementary type name (any case).
pub fn is_elementary(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    ELEMENTARY.contains(&upper.as_str())
}

/// Pointer-like type names.
pub fn pointer_kind(name: &str) -> Option<PointerKind> {
    Some(match name.to_ascii_uppercase().as_str() {
        "ANY" => PointerKind::Any,
        "VARIANT" => PointerKind::Variant,
        "POINTER" => PointerKind::Pointer,
        _ => return None,
    })
}

/// The built-in instruction catalogue, or `None` if it does not load (it is validated by
/// `lp-catalog`'s own tests; without it every system type and built-in function is unknown,
/// which is the conservative fallback).
pub fn catalogue() -> Option<&'static Catalogue> {
    Catalogue::builtin().ok()
}

/// Version and content hash of the catalogue used by the ST/SCL lowering, `version+hash`
/// (FR-015), or `none`. Same format and value as `graph::LpCatalog::builtin().version()`, so
/// callers record one stamp next to the IR of both paths.
pub fn catalogue_version() -> String {
    catalogue().map_or_else(
        || "none".to_owned(),
        |c| {
            let st = InstructionSemantics::stamp(c);
            format!("{}+{}", st.version, st.hash.to_hex())
        },
    )
}

/// The catalogue id of a system instance type (`TON_TIME`, `R_TRIG`, `ESTOP1` …; any case),
/// if the catalogue lists the name in dialect `system-type`. Entries of class
/// `known-name-unverified` (e.g. `SFDOOR`) are returned too; [`sys_call`] widens them.
/// `None` = unknown to the catalogue.
pub fn system_type(name: &str) -> Option<String> {
    let hit = catalogue()?.resolve(&Query::new(Dialect::SystemType, name));
    match hit.resolution {
        Resolution::Matched => Some(hit.entry.id.clone()),
        Resolution::VersionNotCovered => hit.matched.map(|m| m.id.clone()),
        Resolution::Unknown => None,
    }
}

/// The `catalogue_id` value of a declared system instance type (`lp_ir::Type::SysInstance`):
/// `<entry id>:<TYPE NAME>` with the name upper-cased (`CTU_SINT` -> `siemens.ctu:CTU_SINT`),
/// if the catalogue knows the name (see [`system_type`]). The declared name is kept because one
/// catalogue entry covers a family of sized types (`CTU_SINT` .. `CTU_ULINT`,
/// `TOF_TIME`/`TOF_LTIME`, `IEC_COUNTER`/`IEC_SCOUNTER` …): a change of the declared type
/// must stay a change (ADR-0057, holdout3 C-1). Consumers that need the entry use
/// `lp_ir::sys_entry_id`.
pub fn system_type_key(name: &str) -> Option<String> {
    system_type(name).map(|id| format!("{id}:{}", name.to_ascii_uppercase()))
}

/// The id of a side-effect-free built-in function called from SCL (`INT_TO_REAL` …), if the
/// catalogue lists the name in dialect `scl-instruction` with `lowers_to: pure-call`:
/// `<catalogue id>:<NAME>` (e.g. `siemens.convert:INT_TO_REAL`). The upper-cased name is kept
/// because one catalogue entry covers several functions (a pattern), and a change from
/// `INT_TO_REAL` to `DINT_TO_REAL` must stay a change. `None` = unknown to the catalogue.
pub fn pure_function(name: &str) -> Option<String> {
    let e = InstructionSemantics::pure_function(catalogue()?, name)?;
    Some(format!("{}:{}", e.id, name.to_ascii_uppercase()))
}

/// `true` if the pure function `id` (`<entry id>:<NAME>`, as [`pure_function`] gives it)
/// documents an `ENO` output pin (catalogue `2026.12.5`, ADR-0058: from the vendor LAD page of
/// the same instruction). Only then is an SCL output argument `ENO => x` on the function
/// lowered as a write of `x` (L-09); any other output argument keeps the call unresolved.
pub fn pure_function_has_eno(id: &str) -> bool {
    let Some(c) = catalogue() else { return false };
    let entry_id = id.split(':').next().unwrap_or(id);
    c.entry(entry_id).is_some_and(|e| {
        e.lowers_to == LowersTo::PureCall
            && e.pins.iter().any(|p| {
                p.name == ENO && p.dir.is_output() && p.status == lp_catalog::PinStatus::Documented
            })
    })
}

/// Pure functions whose vendor page says that a **negative selector** changes a tag given at
/// the input parameters (catalogue `2026.12.5`, ADR-0058: `MUX`, "If a tag with a valid data
/// type is specified at the input parameters and the K parameter has a negative integer, the
/// value of the tag is changed"; which tag and which value are not stated). The lowering
/// treats a call as pure only when the selector cannot be negative; the range analysis (L-19)
/// never treats such a call's arguments as unwritten. Entry id, selector parameter.
pub const NEGATIVE_SELECTOR_CHANGES_INPUTS: &[(&str, &str)] = &[("siemens.mux", "K")];

/// The selector parameter of `id` if negative values of it are documented to change inputs.
pub fn negative_selector(id: &str) -> Option<&'static str> {
    let entry_id = id.split(':').next().unwrap_or(id);
    NEGATIVE_SELECTOR_CHANGES_INPUTS
        .iter()
        .find(|(e, _)| *e == entry_id)
        .map(|(_, k)| *k)
}

/// The catalogue entry of instruction `method` called on a data block of IEC instance type
/// `family` (`"Db".CTU(...)`), if the vendor help documents that call form for the type
/// (catalogue `2026.12.4`, ADR-0054; sources in the `siemens.iec-counter` / `siemens.iec-timer`
/// entries: the CTU, CTD, CTUD, TON, TOF, TP and TONR pages give `<IEC_Counter_DB>.CTU();`,
/// `<IEC_Timer_DB>.TON();` and so on). Any other method is not resolved here.
pub fn iec_instance_method(family: &str, method: &str) -> Option<&'static str> {
    let m = method.to_ascii_uppercase();
    Some(match (family, m.as_str()) {
        ("siemens.iec-counter", "CTU") => "siemens.ctu",
        ("siemens.iec-counter", "CTD") => "siemens.ctd",
        ("siemens.iec-counter", "CTUD") => "siemens.ctud",
        ("siemens.iec-timer", "TON") => "siemens.ton",
        ("siemens.iec-timer", "TOF") => "siemens.tof",
        ("siemens.iec-timer", "TP") => "siemens.tp",
        ("siemens.iec-timer", "TONR") => "siemens.tonr",
        _ => return None,
    })
}

/// How a call of a system instance is lowered (`DESIGN_NOTES.md` L-09).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SysCall {
    /// One *Stateful* op (timers, counters, F-system instructions). `coarse` adds widening
    /// `catalogue-default` (CR-6), as the graph fold does for the same entry.
    Stateful {
        /// The entry's semantics or treatment is not precise, or its name is unverified.
        coarse: bool,
    },
    /// An *Edge* op with the instance as memory (`R_TRIG`/`F_TRIG`, `IR_SPEC.md` §6.5).
    Edge {
        /// Rising or falling.
        edge: lp_ir::EdgeKind,
        /// Input pin (upper case, e.g. `CLK`).
        input: String,
        /// Output pin (upper case, e.g. `Q`).
        output: String,
        /// As for [`SysCall::Stateful`].
        coarse: bool,
    },
    /// `known-name-unverified`, a version the entry does not cover, or an entry the lowering
    /// does not recognise: a *Stateful* op on the entry id with widening
    /// `unverified-semantics` (all outputs depend on all inputs plus the instance, CR-3).
    Unverified,
}

/// The lowering of a call of a system instance whose type has catalogue id `id`, for the
/// instance version `version` (if recorded).
pub fn sys_call(id: &str, version: Option<&str>) -> SysCall {
    let Some(e) = catalogue().and_then(|c| c.entry_by_id(id)) else {
        return SysCall::Unverified;
    };
    if e.class != EntryClass::Instruction {
        return SysCall::Unverified;
    }
    if let Some(list) = &e.versions.applies
        && !version.is_some_and(|v| list.iter().any(|x| x == v))
    {
        return SysCall::Unverified;
    }
    let coarse = e.semantics_status == Some(SemanticsStatus::SUnv)
        || e.treatment != Treatment::Precise
        || e.names
            .iter()
            .any(|n| n.dialect == Dialect::SystemType && n.status == NameStatus::Unverified);
    match e.lowers_to {
        LowersTo::Stateful => SysCall::Stateful { coarse },
        LowersTo::Edge => {
            let pin = |dir: lp_catalog::PinDir| {
                e.pins
                    .iter()
                    .find(|p| p.dir == dir)
                    .map(|p| p.name.to_ascii_uppercase())
            };
            let edge = match e.edge {
                Some(lp_catalog::EdgeKind::Rising) => lp_ir::EdgeKind::Rising,
                Some(lp_catalog::EdgeKind::Falling) => lp_ir::EdgeKind::Falling,
                None => return SysCall::Unverified,
            };
            match (pin(lp_catalog::PinDir::In), pin(lp_catalog::PinDir::Out)) {
                (Some(input), Some(output)) => SysCall::Edge {
                    edge,
                    input,
                    output,
                    coarse,
                },
                _ => SysCall::Unverified,
            }
        }
        _ => SysCall::Unverified,
    }
}

/// Name of the return-value declaration of a function (`Return` section). TIA Portal exports
/// call it `Ret_Val` (from general knowledge; UNVERIFIED). A fixed name keeps `unit.sem`
/// independent of the function's own name (`lp-ir` D-10).
pub const RET_VAL: &str = "Ret_Val";

/// Implicit enable-output of a block (`IR_SPEC.md` IR-20). Not declared in the interface.
pub const ENO: &str = "ENO";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables() {
        assert!(is_elementary("Int"));
        assert!(is_elementary("date_and_time"));
        assert!(!is_elementary("TON"));
        assert_eq!(pointer_kind("Variant"), Some(PointerKind::Variant));
    }

    #[test]
    fn system_types_and_functions_come_from_the_catalogue() {
        // Same id as the graph fold gives the `TON` part (`graph::LpCatalog`).
        assert_eq!(system_type("ton_time").as_deref(), Some("siemens.ton"));
        assert_eq!(system_type("TON").as_deref(), Some("siemens.ton"));
        assert_eq!(system_type("R_TRIG").as_deref(), Some("siemens.r_trig"));
        assert_eq!(
            system_type("ESTOP1").as_deref(),
            Some("siemens.fsys.estop1")
        );
        assert_eq!(
            system_type("SFDOOR").as_deref(),
            Some("siemens.fsys.sfdoor"),
            "known-name-unverified is a known name"
        );
        // Names the former interim table knew but the catalogue does not: unknown (§4.1).
        for n in ["CTUD", "SR", "Motor", "TONR"] {
            assert_eq!(system_type(n), None, "{n}");
        }
        // Catalogue 2026.12.4 (ADR-0054): documented instance types resolve to precise entries.
        for (n, id) in [
            ("CTU_INT", "siemens.ctu"),
            ("CTD_UDINT", "siemens.ctd"),
            ("CTUD_INT", "siemens.ctud"),
            ("IEC_COUNTER", "siemens.iec-counter"),
            ("IEC_TIMER", "siemens.iec-timer"),
            ("TONR_TIME", "siemens.tonr"),
        ] {
            assert_eq!(system_type(n).as_deref(), Some(id), "{n}");
            assert_eq!(
                sys_call(id, None),
                SysCall::Stateful { coarse: false },
                "{n}"
            );
        }
        assert_eq!(
            iec_instance_method("siemens.iec-counter", "ctud"),
            Some("siemens.ctud")
        );
        assert_eq!(
            iec_instance_method("siemens.iec-timer", "TOF"),
            Some("siemens.tof")
        );
        assert_eq!(iec_instance_method("siemens.iec-timer", "CTU"), None);
        assert_eq!(iec_instance_method("siemens.ton", "TON"), None);
        // Catalogue 2026.12.3 (holdout2 F-6) added the IEC timer instance family; since
        // 2026.12.4 its names are documented (E-VEN) and the entries precise.
        assert_eq!(
            system_type("TOF_TIME").as_deref(),
            Some("siemens.tof.iec-instance")
        );
        assert_eq!(
            system_type("TP_TIME").as_deref(),
            Some("siemens.tp.iec-instance")
        );
        assert_eq!(
            sys_call("siemens.tof.iec-instance", None),
            SysCall::Stateful { coarse: false },
            "documented names: precise entry"
        );
        assert_eq!(
            pure_function("int_to_real").as_deref(),
            Some("siemens.convert:INT_TO_REAL")
        );
        assert_eq!(
            pure_function("DINT_TO_LREAL").as_deref(),
            Some("siemens.convert:DINT_TO_LREAL")
        );
        for n in ["DEMUX", "MOVE_BLK", "TON", "_TO_"] {
            assert_eq!(pure_function(n), None, "{n}");
        }
        assert_eq!(pure_function("abs").as_deref(), Some("siemens.abs:ABS"));
        assert_eq!(
            pure_function("LIMIT").as_deref(),
            Some("siemens.limit:LIMIT")
        );
        let graph = crate::graph::LpCatalog::builtin();
        assert_eq!(
            catalogue_version(),
            crate::graph::InstructionCatalog::version(&graph)
        );
    }

    #[test]
    fn sys_calls() {
        assert_eq!(
            sys_call("siemens.ton", Some("1.0")),
            SysCall::Stateful { coarse: false }
        );
        assert_eq!(
            sys_call("siemens.fsys.estop1", None),
            SysCall::Stateful { coarse: true }
        );
        assert_eq!(
            sys_call("siemens.r_trig", None),
            SysCall::Edge {
                edge: lp_ir::EdgeKind::Rising,
                input: "CLK".to_owned(),
                output: "Q".to_owned(),
                coarse: false
            }
        );
        // E-OBS since catalogue 2026.12.1: precise, like R_TRIG.
        assert_eq!(
            sys_call("siemens.f_trig", None),
            SysCall::Edge {
                edge: lp_ir::EdgeKind::Falling,
                input: "CLK".to_owned(),
                output: "Q".to_owned(),
                coarse: false
            }
        );
        assert_eq!(sys_call("siemens.fsys.sfdoor", None), SysCall::Unverified);
        assert_eq!(sys_call("no.such.id", None), SysCall::Unverified);
    }
}
