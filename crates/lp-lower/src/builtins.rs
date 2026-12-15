//! Built-in names known to the ST/SCL lowering: elementary types, system function blocks and
//! side-effect-free standard functions.
//!
//! These small tables stand in for `lp-catalog`, which is still a skeleton. Every entry comes
//! from general knowledge of IEC 61131-3 (the standard text was not read) or from names
//! observed in research/08; vendor behaviour is UNVERIFIED (`INSTRUCTION_SEMANTICS.md` §1).
//! A name that is not in a table is never guessed: it lowers to an unresolved call or an opaque
//! type with explicit unknown effects.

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

/// System function-block types whose instances are lowered to `Stateful` ops
/// (`IR_SPEC.md` §6.6, `INSTRUCTION_SEMANTICS.md` §3.2–§3.5, §3.9). Upper case.
///
/// IEC standard FBs (`TON` …, `R_TRIG`, `CTU` …, `SR`/`RS`), the Siemens IEC-timer/counter
/// instance types (`TON_TIME` …, `IEC_TIMER` …; names from general knowledge of TIA Portal,
/// UNVERIFIED), and the F-system instructions observed in research/08 §1.2. `SFDOOR` and
/// `MUTING` are `known-name-unverified` (§3.9) and therefore not listed.
const SYSTEM_FBS: &[&str] = &[
    "TON",
    "TOF",
    "TP",
    "TONR",
    "TON_TIME",
    "TOF_TIME",
    "TP_TIME",
    "TONR_TIME",
    "TON_LTIME",
    "TOF_LTIME",
    "TP_LTIME",
    "TONR_LTIME",
    "IEC_TIMER",
    "IEC_LTIMER",
    "R_TRIG",
    "F_TRIG",
    "CTU",
    "CTD",
    "CTUD",
    "CTU_INT",
    "CTU_DINT",
    "CTU_UDINT",
    "CTU_LINT",
    "CTU_ULINT",
    "CTD_INT",
    "CTD_DINT",
    "CTD_UDINT",
    "CTD_LINT",
    "CTD_ULINT",
    "CTUD_INT",
    "CTUD_DINT",
    "CTUD_UDINT",
    "CTUD_LINT",
    "CTUD_ULINT",
    "IEC_COUNTER",
    "IEC_UCOUNTER",
    "IEC_DCOUNTER",
    "IEC_UDCOUNTER",
    "IEC_SCOUNTER",
    "IEC_USCOUNTER",
    "IEC_LCOUNTER",
    "IEC_ULCOUNTER",
    "SR",
    "RS",
    "ESTOP1",
    "FDBACK",
    "ACK_GL",
    "ACK_OP",
    "TWO_H_EN",
];

/// The catalogue id of a system FB type, if `name` is one (upper case).
pub fn system_fb(name: &str) -> Option<String> {
    let upper = name.to_ascii_uppercase();
    SYSTEM_FBS.contains(&upper.as_str()).then_some(upper)
}

/// Side-effect-free IEC 61131-3 standard functions (upper case). Conversions `*_TO_*` are
/// matched by pattern. Purity in TIA Portal is UNVERIFIED (`INSTRUCTION_SEMANTICS.md` §3.6);
/// a call with an output argument (`=>`) is never treated as pure.
const PURE_FUNCTIONS: &[&str] = &[
    "ABS", "SQR", "SQRT", "EXP", "EXPT", "LN", "LOG", "SIN", "COS", "TAN", "ASIN", "ACOS", "ATAN",
    "MIN", "MAX", "LIMIT", "SEL", "MUX", "MOVE", "TRUNC", "ROUND", "CEIL", "FLOOR", "FRAC", "SHL",
    "SHR", "ROL", "ROR", "LEN", "LEFT", "RIGHT", "MID", "CONCAT", "INSERT", "DELETE", "REPLACE",
    "FIND",
];

/// The catalogue id of a pure standard function, if `name` is one (upper case).
pub fn pure_function(name: &str) -> Option<String> {
    let upper = name.to_ascii_uppercase();
    let conversion = upper
        .split_once("_TO_")
        .is_some_and(|(a, b)| is_ident(a) && is_ident(b));
    (conversion || PURE_FUNCTIONS.contains(&upper.as_str())).then_some(upper)
}

fn is_ident(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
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
        assert_eq!(system_fb("ton_time").as_deref(), Some("TON_TIME"));
        assert_eq!(system_fb("SFDOOR"), None);
        assert_eq!(pure_function("int_to_real").as_deref(), Some("INT_TO_REAL"));
        assert_eq!(pure_function("Limit").as_deref(), Some("LIMIT"));
        assert_eq!(pure_function("_TO_"), None);
        assert_eq!(pure_function("MOVE_BLK"), None);
        assert_eq!(pointer_kind("Variant"), Some(PointerKind::Variant));
    }
}
