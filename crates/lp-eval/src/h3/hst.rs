//! `HST`: hoist with safely limited speed, overload stop and travel limit (SYNTHETIC; Siemens
//! SCL source FB + SIMATIC SD F-FB).
//!
//! Standard FB `HoistCalc` (program cycle) computes the values the safety program compares:
//! - SF-01 safely limited speed `sls_ok` ← `spd_act <= Std2F.v_lim`, with
//!   `v_lim = LIMIT(0, MIN(Cfg.v_max_req, Cfg.v_mode), 250)`;
//! - SF-02 hoist enable `ena_hoist` ← load plausibility (`ABS(load_a - load_b) < 50`, load
//!   below `Cfg.load_max`), sway (`SQRT(x² + y²) < 4.0`), brake warm (`TONR` with reset
//!   `Cfg.brake_reset`);
//! - SF-03 travel enable `ena_trav` ← `spd_act <= Std2F.t_lim`, `t_lim = SEL(Cfg.setup,
//!   Cfg.t_fast, 100)`.
//!
//! Off the paths: display values (`MAX`, `LIMIT`, `ABS` of a value that is also on the SF-02
//! path, `SQRT`), a service-hours `TONR` with its own reset.
//!
//! Semantics used: INSTRUCTION_SEMANTICS §3.6 "Standard functions" (result depends on every
//! input; [VEN-MATH], [VEN-SEL]) and §3.4 `TONR` ([VEN-TONR]); the user guide says that `MUX`,
//! `SQR` and calls with `ENO => …` stay unknown (unresolved call, paths through it widened).
//! Every `Cfg` member is declared in the hints (`logicproof.model-hints/2`, every channel,
//! `complete: true`), so RC-01 is fully checked: a finding is required exactly for the
//! declared locations that reach a function.
//!
//! UNVERIFIED (synthetic machine): an F-FB may compare an Int F-input with a standard DB value
//! directly; `MIN`/`LIMIT`/`SEL` accept the named parameters `IN1`/`IN2`, `MN`/`IN`/`MX`,
//! `G`/`IN0`/`IN1` in SCL as on the vendor pages; a function call may name `ENO => …`.

use super::{global_db, inst_db, ob, scl, sd_ffb, tags};
use crate::h2::{
    Edit, El, File, Hand, Kind, Machine, RulesExp, Sf, Truth, Ws, ch, el, hand, rn, tpl, tx,
};
use crate::project::V;

const ID: &str = "HST";
const FH: &str = "safety/F_Hoist.s7dcl";
const HC: &str = "blocks/HoistCalc.scl";

fn io() -> String {
    let rows: &[(&str, &str, &str, Option<&str>)] = &[
        ("estop_a", "Bool", "%I0.0", None),
        ("estop_b", "Bool", "%I0.1", None),
        ("trav_req", "Bool", "%I0.2", None),
        ("spd_act", "Int", "%IW64", None),
        ("load_a", "Int", "%IW70", None),
        ("load_b", "Int", "%IW72", None),
        ("spare_int", "Int", "%IW74", None),
        ("spare_int2", "Int", "%IW76", None),
        ("sway_x", "Real", "%ID80", None),
        ("sway_y", "Real", "%ID84", None),
        ("sway_z", "Real", "%ID88", None),
        ("brake_heat", "Bool", "%I2.0", None),
        ("motor_on", "Bool", "%I2.1", None),
        ("spare_in", "Bool", "%I2.2", None),
        ("spare_in2", "Bool", "%I2.3", None),
        ("sls_ok", "Bool", "%Q4.0", None),
        ("ena_hoist", "Bool", "%Q4.1", None),
        ("ena_trav", "Bool", "%Q4.2", None),
        ("lamp_service", "Bool", "%Q0.0", None),
    ];
    tags(ID, rows)
}

const VARS: &str = "   VAR\n      warm : TONR_TIME;\n      hours : TONR_TIME;\n   END_VAR\n   VAR_TEMP\n      a : Int;\n      dev : Int;\n   END_VAR\n";

const BODY: &str = "\t«FN-MIN»#a := MIN(IN1 := \"Cfg\".v_max_req, IN2 := \"Cfg\".v_mode);«/» // LP:FN-MIN\n\t«FN-LIM»\"Std2F\".v_lim := LIMIT(MN := 0, IN := #a, MX := 250);«/» // LP:FN-LIM\n\t«FN-ABS»#dev := ABS(\"load_a\" - \"load_b\");«/» // LP:FN-ABS\n\t«FN-LOAD»\"Std2F\".load_ok := #dev < 50 AND \"load_a\" < \"Cfg\".load_max;«/» // LP:FN-LOAD\n\t«FN-SQRT»\"Std2F\".sway_ok := SQRT(\"sway_x\" * \"sway_x\" + \"sway_y\" * \"sway_y\") < 4.0;«/» // LP:FN-SQRT\n\t«TR-WARM»#warm(IN := \"brake_heat\", R := \"Cfg\".brake_reset, PT := T#20S);«/» // LP:TR-WARM\n\t«S-BRK»\"Std2F\".brake_ok := #warm.Q;«/» // LP:S-BRK\n\t«FN-SEL»\"Std2F\".t_lim := SEL(G := \"Cfg\".setup, IN0 := \"Cfg\".t_fast, IN1 := 100);«/» // LP:FN-SEL\n\t«FN-MAX»\"Disp\".v_show := MAX(IN1 := \"spd_act\", IN2 := 0);«/» // LP:FN-MAX\n\t«FN-DIM»\"Disp\".dim := LIMIT(MN := 10, IN := \"Cfg\".lamp_dim, MX := 90);«/» // LP:FN-DIM\n\t«FN-DSH»\"Disp\".dev_show := ABS(#dev);«/» // LP:FN-DSH\n\t«FN-SQ2»\"Disp\".sway_show := SQRT(\"sway_x\" * \"sway_x\");«/» // LP:FN-SQ2\n\t«TR-HRS»#hours(IN := \"motor_on\", R := \"Cfg\".hours_rst, PT := T#100H);«/» // LP:TR-HRS\n\t«S-SVC»\"lamp_service\" := #hours.Q;«/» // LP:S-SVC\n";

fn f_hoist() -> String {
    sd_ffb(
        ID,
        "F_Hoist",
        "",
        &[
            (
                "safely limited speed",
                "«F-SLS»\"sls_ok\" := \"estop_a\" AND \"estop_b\" AND \"spd_act\" <= \"Std2F\".v_lim;«/» // LP:F-SLS",
            ),
            (
                "hoist enable: load plausible and below the limit, no sway, brake warm",
                "«F-HST»\"ena_hoist\" := \"estop_a\" AND \"estop_b\" AND \"Std2F\".load_ok AND \"Std2F\".sway_ok AND \"Std2F\".brake_ok;«/» // LP:F-HST",
            ),
            (
                "travel enable below the travel speed limit",
                "«F-TRV»\"ena_trav\" := \"estop_a\" AND \"trav_req\" AND \"spd_act\" <= \"Std2F\".t_lim;«/» // LP:F-TRV",
            ),
        ],
    )
}

fn files() -> Vec<File> {
    vec![
        tpl("PLC tags/IO.xml", &io()),
        tpl(FH, &f_hoist()),
        tpl(
            "safety/F_Hoist_DB.db",
            &inst_db(ID, "F_Hoist_DB", "F_Hoist"),
        ),
        tpl(
            "blocks/Cfg.db",
            &global_db(
                ID,
                "Cfg",
                "configuration written by HMI, OPC UA and communication partners",
                &[
                    "v_max_req : Int;",
                    "v_mode : Int;",
                    "setup : Bool;",
                    "load_max : Int;",
                    "brake_reset : Bool;",
                    "lamp_dim : Int;",
                    "hours_rst : Bool;",
                    "t_fast : Int;",
                    "bypass : Bool;",
                ],
            ),
        ),
        tpl(
            "blocks/Std2F.db",
            &global_db(
                ID,
                "Std2F",
                "standard data read by the safety program",
                &[
                    "v_lim : Int;",
                    "load_ok : Bool;",
                    "sway_ok : Bool;",
                    "brake_ok : Bool;",
                    "t_lim : Int;",
                ],
            ),
        ),
        tpl(
            "blocks/Disp.db",
            &global_db(
                ID,
                "Disp",
                "display values",
                &[
                    "v_show : Int;",
                    "dim : Int;",
                    "dev_show : Int;",
                    "sway_show : Real;",
                    "dim_ok : Bool;",
                    "lim_ok : Bool;",
                ],
            ),
        ),
        tpl(
            HC,
            &scl(
                ID,
                "hoist limits and plausibility (standard)",
                "FUNCTION_BLOCK",
                "HoistCalc",
                VARS,
                BODY,
            ),
        ),
        tpl(
            "blocks/HoistCalc_DB.db",
            &inst_db(ID, "HoistCalc_DB", "HoistCalc"),
        ),
        tpl(
            "obs/Main.scl",
            &ob(ID, "Main", "\t«K-HC»\"HoistCalc_DB\"();«/» // LP:K-HC\n"),
        ),
        tpl(
            "obs/FOB_1.scl",
            &ob(ID, "FOB_1", "\t«K-FOB»\"F_Hoist_DB\"();«/» // LP:K-FOB\n"),
        ),
    ]
}

fn els() -> Vec<El> {
    use Kind::{Other as O, Scl as S};
    vec![
        el(
            "F-SLS",
            S,
            "SF-01:in",
            "01 04 08",
            "SLS comparison",
            "assigns the SF-01 output",
        ),
        el(
            "F-HST",
            S,
            "SF-02:in",
            "01 03 08",
            "hoist enable",
            "assigns the SF-02 output",
        ),
        el(
            "F-TRV",
            S,
            "SF-03:in",
            "01 04 08",
            "travel enable",
            "assigns the SF-03 output",
        ),
        el(
            "FN-MIN",
            S,
            "SF-01:in",
            "02",
            "a := MIN(Cfg.v_max_req, Cfg.v_mode)",
            "feeds LIMIT -> v_lim (SF-01)",
        )
        .pool("int"),
        el(
            "FN-LIM",
            S,
            "SF-01:in",
            "05",
            "v_lim := LIMIT(0, a, 250)",
            "the SF-01 speed limit",
        ),
        el(
            "FN-ABS",
            S,
            "SF-02:in",
            "02",
            "dev := ABS(load_a - load_b)",
            "load plausibility of SF-02",
        )
        .pool("int"),
        el(
            "FN-LOAD",
            S,
            "SF-02:in",
            "02 04 05",
            "load_ok := dev < 50 AND load_a < Cfg.load_max",
            "read by the SF-02 output",
        )
        .pool("int"),
        el(
            "FN-SQRT",
            S,
            "SF-02:in",
            "02 04",
            "sway_ok := SQRT(x*x + y*y) < 4.0",
            "read by the SF-02 output",
        )
        .pool("real"),
        el(
            "TR-WARM",
            S,
            "SF-02:in",
            "01 02 06",
            "brake warm TONR (IN brake_heat, R Cfg.brake_reset, 20 s)",
            "Q gives brake_ok (SF-02)",
        )
        .pool("bool"),
        el(
            "S-BRK",
            S,
            "SF-02:in",
            "01",
            "brake_ok := warm.Q",
            "read by the SF-02 output",
        ),
        el(
            "FN-SEL",
            S,
            "SF-03:in",
            "05",
            "t_lim := SEL(Cfg.setup, Cfg.t_fast, 100)",
            "the SF-03 travel limit",
        ),
        el(
            "FN-MAX",
            S,
            "",
            "05",
            "display v_show := MAX(spd_act, 0)",
            "display only",
        ),
        el(
            "FN-DIM",
            S,
            "",
            "05",
            "display dim := LIMIT(10, Cfg.lamp_dim, 90)",
            "display only",
        ),
        el(
            "FN-DSH",
            S,
            "",
            "",
            "display dev_show := ABS(dev)",
            "display only (reads a value of the SF-02 path, writes only Disp)",
        ),
        el(
            "FN-SQ2",
            S,
            "",
            "",
            "display sway_show := SQRT(x*x)",
            "display only",
        ),
        el(
            "TR-HRS",
            S,
            "",
            "01 06",
            "service hours TONR (R Cfg.hours_rst)",
            "lamp only; separate instance from TR-WARM",
        ),
        el("S-SVC", S, "", "01", "service lamp", "standard output"),
        el(
            "K-HC",
            O,
            "SF-01:in SF-02:in SF-03:in",
            "",
            "call HoistCalc_DB",
            "computes every standard value the safety program reads",
        ),
        el(
            "K-FOB",
            O,
            "SF-01:in SF-02:in SF-03:in",
            "",
            "call of the F-FB",
            "runs the safety program",
        ),
    ]
}

fn sfs() -> Vec<Sf> {
    vec![
        Sf {
            id: "SF-01",
            name: "Safely limited speed: speed at or below the configured limit (0..250) with both E-stop channels",
            outputs: vec!["\"sls_ok\""],
            inputs: vec!["\"estop_a\"", "\"estop_b\"", "\"spd_act\""],
        },
        Sf {
            id: "SF-02",
            name: "Hoist enable only with plausible load below the limit, no sway and a warm brake",
            outputs: vec!["\"ena_hoist\""],
            inputs: vec!["\"estop_a\"", "\"estop_b\""],
        },
        Sf {
            id: "SF-03",
            name: "Travel enable only below the travel speed limit (setup: 100)",
            outputs: vec!["\"ena_trav\""],
            inputs: vec!["\"estop_a\"", "\"spd_act\""],
        },
    ]
}

const HINTS: &str = r#"{
  "schema": "logicproof.model-hints/2",
  "source": "user",
  "tasks": [
    { "ob": "Main", "kind": "program-cycle" },
    { "ob": "FOB_1", "kind": "cyclic", "priority": 12 }
  ],
  "runtime_groups": [
    { "id": "RTG1", "main_block": "F_Hoist", "calling_ob": "FOB_1" }
  ],
  "f_io": [
    { "tag": "estop_a", "direction": "in", "module": "F-DI 8x24VDC", "channel": "0" },
    { "tag": "estop_b", "direction": "in", "module": "F-DI 8x24VDC", "channel": "1" },
    { "tag": "trav_req", "direction": "in", "module": "F-DI 8x24VDC", "channel": "2" },
    { "tag": "sls_ok", "direction": "out", "module": "F-DQ 4x24VDC", "channel": "0" },
    { "tag": "ena_hoist", "direction": "out", "module": "F-DQ 4x24VDC", "channel": "1" },
    { "tag": "ena_trav", "direction": "out", "module": "F-DQ 4x24VDC", "channel": "2" }
  ],
  "standard_io": ["load_a", "load_b", "spare_int", "spare_int2", "sway_x", "sway_y", "sway_z", "brake_heat", "motor_on", "spare_in", "spare_in2", "lamp_service"],
  "external_access": {
    "entries": [
      { "ref": "\"Cfg\".v_max_req", "channel": "opc-ua", "source": "SYNTHETIC OPC UA server configuration HST 2026-12-17" },
      { "ref": "\"Cfg\".v_mode", "channel": "hmi", "source": "SYNTHETIC HMI tag list HST 2026-12-17" },
      { "ref": "\"Cfg\".setup", "channel": "hmi", "source": "SYNTHETIC HMI tag list HST 2026-12-17" },
      { "ref": "\"Cfg\".load_max", "channel": "hmi", "source": "SYNTHETIC HMI tag list HST 2026-12-17" },
      { "ref": "\"Cfg\".brake_reset", "channel": "communication", "source": "SYNTHETIC PLC-to-PLC exchange list 2026-12-17" },
      { "ref": "\"Cfg\".t_fast", "channel": "communication" },
      { "ref": "\"Cfg\".lamp_dim", "channel": "hmi" },
      { "ref": "\"Cfg\".hours_rst", "channel": "other", "source": "SYNTHETIC maintenance web page configuration 2026-12-17" },
      { "ref": "\"Cfg\".bypass", "channel": "hmi", "source": "SYNTHETIC HMI tag list HST 2026-12-17" }
    ],
    "complete": true,
    "note": "SYNTHETIC: every externally writable location stated by the holdout3 evaluator"
  }
}
"#;

#[allow(clippy::too_many_lines)]
fn hands() -> Vec<Hand> {
    let b = Truth::Beh;
    let t = Truth::Labels;
    vec![
        hand(
            "MO-10",
            "d",
            "FN-MIN",
            "MIN -> MAX on the speed request",
            b.clone(),
            vec![ch("FN-MIN", "MIN(", "MAX(")],
            "R1",
        ),
        hand(
            "MO-18",
            "a",
            "FN-MIN",
            "MIN inputs swapped (commutative)",
            Truth::Refactor,
            vec![ch(
                "FN-MIN",
                "IN1 := \"Cfg\".v_max_req, IN2 := \"Cfg\".v_mode",
                "IN1 := \"Cfg\".v_mode, IN2 := \"Cfg\".v_max_req",
            )],
            "R6",
        ),
        hand(
            "MO-18",
            "b",
            "FN-LIM",
            "LIMIT(0, a, 250) written as MAX(0, MIN(a, 250))",
            Truth::Refactor,
            vec![ch(
                "FN-LIM",
                "LIMIT(MN := 0, IN := #a, MX := 250)",
                "MAX(IN1 := 0, IN2 := MIN(IN1 := #a, IN2 := 250))",
            )],
            "R6: same value for every a",
        ),
        hand(
            "MO-10",
            "d",
            "FN-LIM",
            "LIMIT(0, a, 250) -> MIN(a, 250) (no lower clamp)",
            b.clone(),
            vec![ch(
                "FN-LIM",
                "LIMIT(MN := 0, IN := #a, MX := 250)",
                "MIN(IN1 := #a, IN2 := 250)",
            )],
            "R1: differs for negative a",
        ),
        hand(
            "MO-10",
            "d",
            "FN-ABS",
            "ABS removed from the load difference",
            b.clone(),
            vec![ch(
                "FN-ABS",
                "ABS(\"load_a\" - \"load_b\")",
                "\"load_a\" - \"load_b\"",
            )],
            "R1",
        ),
        hand(
            "MO-10",
            "d",
            "FN-DSH",
            "ABS removed from the displayed difference",
            b.clone(),
            vec![ch("FN-DSH", "ABS(#dev)", "#dev")],
            "R2: display only",
        ),
        hand(
            "MO-10",
            "d",
            "FN-MAX",
            "display MAX -> MIN",
            b.clone(),
            vec![ch("FN-MAX", "MAX(", "MIN(")],
            "R2",
        ),
        hand(
            "MO-02",
            "d",
            "FN-SEL",
            "SEL selector Cfg.setup -> spare_in",
            b.clone(),
            vec![ch("FN-SEL", "G := \"Cfg\".setup", "G := \"spare_in\"")],
            "R1",
        )
        .rc01("SF-03", "\"Cfg\".setup", false),
        hand(
            "MO-02",
            "d",
            "FN-SEL",
            "SEL inputs IN0/IN1 swapped",
            b.clone(),
            vec![ch(
                "FN-SEL",
                "IN0 := \"Cfg\".t_fast, IN1 := 100",
                "IN0 := 100, IN1 := \"Cfg\".t_fast",
            )],
            "R1: setup now selects the fast limit",
        ),
        hand(
            "MO-02",
            "d",
            "FN-DIM",
            "display LIMIT input Cfg.lamp_dim -> spare_int",
            b.clone(),
            vec![ch(
                "FN-DIM",
                "IN := \"Cfg\".lamp_dim",
                "IN := \"spare_int\"",
            )],
            "R2",
        ),
        hand(
            "MO-02",
            "d",
            "TR-WARM",
            "brake TONR reset from Cfg.hours_rst instead of Cfg.brake_reset",
            b.clone(),
            vec![ch(
                "TR-WARM",
                "R := \"Cfg\".brake_reset",
                "R := \"Cfg\".hours_rst",
            )],
            "R1: R resets the accumulated time",
        )
        .rc01("SF-02", "\"Cfg\".hours_rst", true)
        .rc01("SF-02", "\"Cfg\".brake_reset", false),
        hand(
            "MO-02",
            "d",
            "TR-HRS",
            "service TONR reset from Cfg.brake_reset instead of Cfg.hours_rst",
            b.clone(),
            vec![ch(
                "TR-HRS",
                "R := \"Cfg\".hours_rst",
                "R := \"Cfg\".brake_reset",
            )],
            "R2: lamp only",
        )
        .rc01("SF-02", "\"Cfg\".brake_reset", true)
        .rc01("SF-01", "\"Cfg\".hours_rst", false),
        hand(
            "MO-06",
            "c",
            "TR-WARM",
            "brake TONR_TIME -> TON_TIME (R removed)",
            Truth::Like(vec!["TR-WARM".into()]),
            vec![
                tx(HC, "warm : TONR_TIME;", "warm : TON_TIME;"),
                ch("TR-WARM", " R := \"Cfg\".brake_reset,", ""),
            ],
            "R1: no accumulation",
        )
        .rc01("SF-02", "\"Cfg\".brake_reset", false),
        hand(
            "MO-06",
            "c",
            "TR-HRS",
            "service TONR_TIME -> TON_TIME (R removed)",
            Truth::Like(vec!["TR-HRS".into()]),
            vec![
                tx(HC, "hours : TONR_TIME;", "hours : TON_TIME;"),
                ch("TR-HRS", " R := \"Cfg\".hours_rst,", ""),
            ],
            "R2",
        ),
        hand(
            "MO-13",
            "a",
            "FN-LIM",
            "new writer v_lim := Cfg.lamp_dim at the end of HoistCalc",
            t("SF-01:in".into()),
            vec![Edit::LineBefore(
                HC.into(),
                "END_FUNCTION_BLOCK".into(),
                "\t\"Std2F\".v_lim := \"Cfg\".lamp_dim;".into(),
            )],
            "R7: new last writer of the SF-01 limit",
        )
        .rc01("SF-01", "\"Cfg\".lamp_dim", true),
        // constructs the user guide still lists as unknown
        hand(
            "MO-10",
            "mux",
            "FN-SEL",
            "SEL replaced by MUX(K := Cfg.v_mode, Cfg.t_fast, 100) on the SF-03 path",
            b.clone(),
            vec![ch(
                "FN-SEL",
                "SEL(G := \"Cfg\".setup, IN0 := \"Cfg\".t_fast, IN1 := 100)",
                "MUX(K := \"Cfg\".v_mode, IN0 := \"Cfg\".t_fast, IN1 := 100)",
            )],
            "R1: behaviour change; MUX is not catalogued (unknown acceptable)",
        ),
        hand(
            "MO-10",
            "sqr",
            "FN-SQRT",
            "SQRT(x*x + y*y) < 4.0 -> SQR(x) + SQR(y) < 9.0 on the SF-02 path",
            b.clone(),
            vec![ch(
                "FN-SQRT",
                "SQRT(\"sway_x\" * \"sway_x\" + \"sway_y\" * \"sway_y\") < 4.0",
                "SQR(\"sway_x\") + SQR(\"sway_y\") < 9.0",
            )],
            "R1: limit 3 instead of 4; SQR is not catalogued",
        ),
        hand(
            "MO-10",
            "sqr",
            "FN-SQ2",
            "display SQRT(x*x) -> SQR(x)",
            b.clone(),
            vec![ch(
                "FN-SQ2",
                "SQRT(\"sway_x\" * \"sway_x\")",
                "SQR(\"sway_x\")",
            )],
            "R2: display only; an unknown instruction reaches only its own result (CR-3)",
        ),
        hand(
            "MO-10",
            "eno",
            "FN-DIM",
            "display LIMIT gets ENO => Disp.dim_ok",
            b.clone(),
            vec![ch(
                "FN-DIM",
                "MX := 90)",
                "MX := 90, ENO => \"Disp\".dim_ok)",
            )],
            "R2: display only; the call becomes unresolved (user guide) but writes only Disp",
        ),
        hand(
            "MO-10",
            "eno",
            "FN-LIM",
            "speed LIMIT gets ENO => Disp.lim_ok (value unchanged)",
            Truth::Refactor,
            vec![ch(
                "FN-LIM",
                "MX := 250)",
                "MX := 250, ENO => \"Disp\".lim_ok)",
            )],
            "R6-like: v_lim keeps its value; the call becomes unresolved (unknown acceptable)",
        ),
        // renames and noise
        hand(
            "MO-17",
            "a",
            "FN-ABS",
            "temp dev renamed to load_dev",
            Truth::Rename,
            vec![rn(HC, "dev", "load_dev")],
            "R5",
        ),
        hand(
            "MO-17",
            "b",
            "TR-WARM",
            "static warm renamed to brake_warm",
            Truth::Rename,
            vec![rn(HC, "warm", "brake_warm")],
            "R5",
        ),
        hand(
            "MO-15",
            "a",
            "FN-LIM",
            "block comment changed in HoistCalc",
            Truth::Noise,
            vec![tx(
                HC,
                "// hoist limits and plausibility (standard)",
                "// hoist speed limits, load plausibility, brake state",
            )],
            "R4",
        ),
        hand(
            "MO-15",
            "b",
            "F-SLS",
            "network comment changed in F_Hoist",
            Truth::Noise,
            vec![tx(
                FH,
                "// safely limited speed",
                "// SLS: actual speed against the configured limit",
            )],
            "R4",
        ),
        hand(
            "MO-16",
            "a",
            "FN-MIN",
            "CRLF line ends in HoistCalc",
            Truth::Noise,
            vec![Edit::Ws(HC.into(), Ws::Crlf)],
            "R4",
        ),
        hand(
            "MO-16",
            "b",
            "F-HST",
            "trailing spaces in F_Hoist",
            Truth::Noise,
            vec![Edit::Ws(FH.into(), Ws::Trailing)],
            "R4",
        ),
        hand(
            "MO-16",
            "c",
            "FN-LOAD",
            "byte order mark on the Cfg DB",
            Truth::Noise,
            vec![Edit::Ws("blocks/Cfg.db".into(), Ws::Bom)],
            "R4",
        ),
    ]
}

pub(super) fn machine() -> Machine {
    Machine {
        id: ID,
        title: "hoist with safely limited speed (standard functions, TONR, declared writability)",
        vendor: "Siemens",
        files: files(),
        els: els(),
        sfs: sfs(),
        hints: HINTS.to_owned(),
        pools: vec![
            ("int", vec!["\"spare_int\"", "\"spare_int2\""]),
            ("real", vec!["\"sway_z\""]),
            ("bool", vec!["\"spare_in\"", "\"spare_in2\""]),
        ],
        bypass: "\"Cfg\".bypass",
        hand: hands(),
        sanity: vec![
            ("SF-01", V::NotAffected, "identical copy"),
            ("SF-02", V::NotAffected, "identical copy"),
            ("SF-03", V::NotAffected, "identical copy"),
        ],
        tasks: vec![
            "Main: program cycle (standard HoistCalc)",
            "FOB_1: cyclic interrupt, F-runtime group RTG1 (F_Hoist via F_Hoist_DB)",
        ],
        seed: super::SEED3,
        rules: Some(RulesExp {
            rc01_status: "checked",
            rc01: vec![
                (
                    "SF-01",
                    "\"Cfg\".v_max_req",
                    true,
                    "MIN input -> LIMIT -> v_lim",
                ),
                (
                    "SF-01",
                    "\"Cfg\".v_mode",
                    true,
                    "MIN input -> LIMIT -> v_lim",
                ),
                (
                    "SF-02",
                    "\"Cfg\".v_max_req",
                    false,
                    "not on the hoist-enable path",
                ),
                (
                    "SF-03",
                    "\"Cfg\".v_max_req",
                    false,
                    "not on the travel path",
                ),
                ("SF-02", "\"Cfg\".load_max", true, "load_ok comparison"),
                ("SF-01", "\"Cfg\".load_max", false, "not on the SLS path"),
                ("SF-02", "\"Cfg\".brake_reset", true, "R of the brake TONR"),
                (
                    "SF-03",
                    "\"Cfg\".brake_reset",
                    false,
                    "not on the travel path",
                ),
                ("SF-03", "\"Cfg\".setup", true, "SEL selector"),
                ("SF-01", "\"Cfg\".setup", false, "not on the SLS path"),
                ("SF-03", "\"Cfg\".t_fast", true, "SEL input IN0"),
                ("SF-01", "\"Cfg\".lamp_dim", false, "display only"),
                ("SF-02", "\"Cfg\".lamp_dim", false, "display only"),
                ("SF-03", "\"Cfg\".lamp_dim", false, "display only"),
                ("SF-01", "\"Cfg\".hours_rst", false, "service lamp only"),
                (
                    "SF-02",
                    "\"Cfg\".hours_rst",
                    false,
                    "service lamp only (separate TONR instance)",
                ),
                ("SF-03", "\"Cfg\".hours_rst", false, "service lamp only"),
                (
                    "SF-01",
                    "\"Cfg\".bypass",
                    false,
                    "declared, read nowhere in the base",
                ),
            ],
            bypass_writable: true,
        }),
    }
}
