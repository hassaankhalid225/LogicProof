//! `CNT`: pallet stacker with turntable and robot zone (SYNTHETIC; Siemens SIMATIC SD F-FB,
//! SCL sources, SimaticML FBD with `Sr` / `Rs`).
//!
//! Safety program (F-runtime group `RTG1`, SD F-FB `F_Cnt` in `FOB_1`):
//! - SF-01 lift drive enable `ena_lift`: E-stop channels, over-height counter `#ovr : CTU_INT`
//!   (layers counted since the last stack reset, `Q = CV >= PV`, PV 12; reset from standard
//!   code: an unload done and the cycle accumulator `TONR` not elapsed), stack space from a
//!   standard `CTD` counter;
//! - SF-02 turntable enable `ena_turn`: E-stop channel A, door closed for 1 s (`TON_TIME`), a
//!   standard run permit from an `IEC_TIMER` data block (`"TurnDb".TON`) and a standard turn
//!   block latched by an `Rs` box (set wins: door fault);
//! - SF-03 gate unlock `unlock`: unlock request pulse (`TP_TIME`), standstill 3 s after the
//!   off-delayed motion signal (`TOF_TIME` → `TON_TIME`), and not held: the **memory operand**
//!   of an `Rs` box set by turntable motion (the box output drives only a lamp);
//! - SF-04 robot enable `ena_robot`: E-stop channels and nobody in the robot zone (`CTUD_INT`
//!   counting entries and exits, `QU = CV >= 1`), zone counter reset from an `Sr` box
//!   (reset wins).
//!
//! Off the paths: a parts counter (`CTU_INT`, same count input as SF-01's counter), an
//! `IEC_COUNTER` work-in-progress counter, a blink pulse (`TP_TIME`), a service-hours `TONR`, a
//! jam lamp latched by `Sr`, diagnostic F-DB members.
//!
//! Semantics used (INSTRUCTION_SEMANTICS §3.3–§3.5 and the vendor pages cited there):
//! counter and timer outputs depend on every input of their own instance and on that
//! instance's state only; `Sr`: reset input `R1` wins, `Q` follows the memory operand; `Rs`:
//! set input `S1` wins. Instances are separate locations: a change to one instance's inputs
//! does not reach a reader of another instance.
//!
//! UNVERIFIED Siemens assumptions (synthetic machine): F-FBs in SIMATIC SD accept `CTU_INT`,
//! `CTUD_INT`, `TP_TIME`, `TOF_TIME` instances; F-blocks may read standard DB members
//! directly; an SCL source DB of system type `IEC_TIMER`/`IEC_COUNTER` is written as
//! `DATA_BLOCK "x" … IEC_TIMER BEGIN END_DATA_BLOCK`; the SimaticML `Rs` pin names `r`, `s1`
//! (catalogue: E-OBS for `Sr` `s`/`r1` only).

use super::{f_db, global_db, inst_db, ob, scl, sd_ffb, sys_db, tags};
use crate::h2::{
    Edit, El, File, Hand, Kind, Machine, RulesExp, Sf, Truth, Ws, ch, el, hand, tpl, tx,
};
use crate::project::V;

const ID: &str = "CNT";
const FC: &str = "safety/F_Cnt.s7dcl";
const ST: &str = "blocks/Stacker.scl";
const LT: &str = "blocks/Latches.xml";

fn io() -> String {
    let rows: &[(&str, &str, &str, Option<&str>)] = &[
        ("estop_a", "Bool", "%I0.0", None),
        ("estop_b", "Bool", "%I0.1", None),
        ("door_a", "Bool", "%I0.2", None),
        ("door_b", "Bool", "%I0.3", None),
        ("layer_pe", "Bool", "%I0.4", None),
        ("pe_enter", "Bool", "%I0.5", None),
        ("pe_leave", "Bool", "%I0.6", None),
        ("unlock_req", "Bool", "%I0.7", None),
        ("turn_moving", "Bool", "%I1.0", None),
        ("door_c", "Bool", "%I1.1", None),
        ("pe_spare", "Bool", "%I1.2", None),
        ("part_in", "Bool", "%I2.0", None),
        ("lift_up", "Bool", "%I2.1", None),
        ("unload_done", "Bool", "%I2.2", None),
        ("hmi_ack", "Bool", "%I2.3", None),
        ("turn_pos", "Bool", "%I2.4", None),
        ("auto_sel", "Bool", "%I2.5", None),
        ("zone_btn", "Bool", "%I2.6", None),
        ("door_fault", "Bool", "%I2.7", None),
        ("jam_any", "Bool", "%I3.0", None),
        ("motor_on", "Bool", "%I3.1", None),
        ("blink_en", "Bool", "%I3.2", None),
        ("spare_in", "Bool", "%I3.3", None),
        ("spare_in2", "Bool", "%I3.4", None),
        ("ena_lift", "Bool", "%Q4.0", None),
        ("ena_turn", "Bool", "%Q4.1", None),
        ("unlock", "Bool", "%Q4.2", None),
        ("ena_robot", "Bool", "%Q4.3", None),
        ("lamp_wip", "Bool", "%Q0.1", None),
        ("lamp_jam", "Bool", "%Q0.2", None),
        ("lamp_hold", "Bool", "%Q0.3", None),
        ("lamp_blink", "Bool", "%Q0.4", None),
        ("lamp_service", "Bool", "%Q0.5", None),
    ];
    tags(ID, rows)
}

const F_VARS: &str = "    VAR\n        ovr : CTU_INT;\n        parts : CTU_INT;\n        door_t : TON_TIME;\n        run_dly : TOF_TIME;\n        stand : TON_TIME;\n        pulse : TP_TIME;\n        zone : CTUD_INT;\n    END_VAR\n";

fn f_cnt() -> String {
    sd_ffb(
        ID,
        "F_Cnt",
        F_VARS,
        &[
            (
                "lift: stop when the stack is too high (layers since reset) or no stack space",
                "«CT-OVR»#ovr(CU := \"layer_pe\", R := \"Std2F\".stack_reset, PV := 12);«/» // LP:CT-OVR\n«F-LIFT»\"ena_lift\" := \"estop_a\" AND \"estop_b\" AND NOT #ovr.Q AND \"Std2F\".space_ok;«/» // LP:F-LIFT\n«CT-PARTS»#parts(CU := \"layer_pe\", R := \"Std2F\".stack_reset, PV := 100);«/» // LP:CT-PARTS\n«F-FULL»\"F_Diag\".full := #parts.Q;«/» // LP:F-FULL",
            ),
            (
                "turntable: door closed for 1 s, run permit, not blocked",
                "«TM-DOOR»#door_t(IN := \"door_a\" AND \"door_b\", PT := T#1S);«/» // LP:TM-DOOR\n«F-TURN»\"ena_turn\" := \"estop_a\" AND #door_t.Q AND \"Std2F\".turn_run AND NOT \"Std2F\".turn_block;«/» // LP:F-TURN",
            ),
            (
                "gate unlock: request pulse, standstill confirmed, not held",
                "«TM-RUN»#run_dly(IN := \"turn_moving\", PT := T#2S);«/» // LP:TM-RUN\n«TM-STAND»#stand(IN := NOT #run_dly.Q, PT := T#3S);«/» // LP:TM-STAND\n«TM-PULSE»#pulse(IN := \"unlock_req\", PT := T#5S);«/» // LP:TM-PULSE\n«F-UNL»\"unlock\" := #pulse.Q AND #stand.Q AND NOT \"LatchMem\".hold;«/» // LP:F-UNL",
            ),
            (
                "robot: nobody in the zone (entries minus exits)",
                "«CT-ZONE»#zone(CU := \"pe_enter\", CD := \"pe_leave\", R := \"Std2F\".zone_rst, LD := FALSE, PV := 1);«/» // LP:CT-ZONE\n«F-ROB»\"ena_robot\" := \"estop_a\" AND \"estop_b\" AND NOT #zone.QU;«/» // LP:F-ROB\n«F-ZCV»\"F_Diag\".zone_cv := #zone.CV;«/» // LP:F-ZCV",
            ),
        ],
    )
}

const ST_VARS: &str = "   VAR\n      cyc : TONR_TIME;\n      space : CTD_INT;\n      blink : TP_TIME;\n      hours : TONR_TIME;\n   END_VAR\n";

const ST_BODY: &str = "\t«TR-CYC»#cyc(IN := \"lift_up\", R := \"hmi_ack\", PT := T#10S);«/» // LP:TR-CYC\n\t«S-RST»\"Std2F\".stack_reset := \"unload_done\" AND NOT #cyc.Q;«/» // LP:S-RST\n\t«CT-SPACE»#space(CD := \"part_in\", LD := \"unload_done\", PV := 20);«/» // LP:CT-SPACE\n\t«S-SPACE»\"Std2F\".space_ok := NOT #space.Q;«/» // LP:S-SPACE\n\t«TM-TURN»\"TurnDb\".TON(IN := \"turn_pos\", PT := T#200MS);«/» // LP:TM-TURN\n\t«S-RUN»\"Std2F\".turn_run := \"TurnDb\".Q AND \"auto_sel\";«/» // LP:S-RUN\n\t«CT-WIP»\"WipDb\".CTU(CU := \"part_in\", R := \"hmi_ack\", PV := 50);«/» // LP:CT-WIP\n\t«S-WIP»\"lamp_wip\" := \"WipDb\".Q;«/» // LP:S-WIP\n\t«TM-BLINK»#blink(IN := \"blink_en\" AND NOT #blink.Q, PT := T#500MS);«/» // LP:TM-BLINK\n\t«S-BLINK»\"lamp_blink\" := #blink.Q;«/» // LP:S-BLINK\n\t«TR-HRS»#hours(IN := \"motor_on\", R := \"hmi_ack\", PT := T#100H);«/» // LP:TR-HRS\n\t«S-SVC»\"lamp_service\" := #hours.Q;«/» // LP:S-SVC\n";

/// Global access in SimaticML (`"Db".member` → two components).
fn acc(uid: u32, opd: &str) -> String {
    let comps = opd.split('.').fold(String::new(), |mut a, c| {
        a.push_str("<Component Name=\"");
        a.push_str(c.trim_matches('"'));
        a.push_str("\" />");
        a
    });
    format!("<Access Scope=\"GlobalVariable\" UId=\"{uid}\"><Symbol>{comps}</Symbol></Access>")
}

/// One FBD network with a flip-flop box: `kind` `Sr` (pins `s`, `r1`) or `Rs` (pins `r`,
/// `s1`); `set`, `reset`, `mem` and `coil` are operands; `neg_set` negates the set input.
#[allow(clippy::too_many_arguments)]
fn ff(
    cu: u32,
    el: &str,
    title: &str,
    kind: &str,
    set: &str,
    reset: &str,
    mem: &str,
    coil: &str,
    neg_set: bool,
) -> String {
    let (ps, pr) = if kind == "Sr" {
        ("s", "r1")
    } else {
        ("s1", "r")
    };
    let neg = if neg_set {
        format!("<Negated Name=\"{ps}\" />")
    } else {
        String::new()
    };
    // Rs lists the reset pin first (as its name says), Sr the set pin.
    let (a, b) = if kind == "Sr" {
        ((ps, set), (pr, reset))
    } else {
        ((pr, reset), (ps, set))
    };
    let flg = format!(
        "<FlgNet xmlns=\"http://www.siemens.com/automation/Openness/SW/NetworkSource/FlgNet/v5\"><Parts>{}{}{}{}<Part Name=\"{kind}\" UId=\"25\">{neg}</Part><Part Name=\"Coil\" UId=\"26\" /></Parts><Wires><Wire UId=\"27\"><IdentCon UId=\"21\" /><NameCon UId=\"25\" Name=\"{}\" /></Wire><Wire UId=\"28\"><IdentCon UId=\"22\" /><NameCon UId=\"25\" Name=\"{}\" /></Wire><Wire UId=\"29\"><IdentCon UId=\"23\" /><NameCon UId=\"25\" Name=\"operand\" /></Wire><Wire UId=\"30\"><NameCon UId=\"25\" Name=\"q\" /><NameCon UId=\"26\" Name=\"in\" /></Wire><Wire UId=\"31\"><IdentCon UId=\"24\" /><NameCon UId=\"26\" Name=\"operand\" /></Wire></Wires></FlgNet>",
        acc(21, a.1),
        acc(22, b.1),
        acc(23, mem),
        acc(24, coil),
        a.0,
        b.0
    );
    format!(
        "      <SW.Blocks.CompileUnit ID=\"{cu:X}\" CompositionName=\"CompileUnits\">\n        <AttributeList>\n          <NetworkSource>{flg}</NetworkSource>\n          <ProgrammingLanguage>FBD</ProgrammingLanguage>\n        </AttributeList>\n        <ObjectList>\n          <MultilingualText ID=\"{:X}\" CompositionName=\"Title\"><ObjectList><MultilingualTextItem ID=\"{:X}\" CompositionName=\"Items\"><AttributeList><Culture>en-US</Culture><Text>LP:{el} {title}</Text></AttributeList></MultilingualTextItem></ObjectList></MultilingualText>\n        </ObjectList>\n      </SW.Blocks.CompileUnit>\n",
        cu + 1,
        cu + 2
    )
}

/// The four flip-flop networks of `Latches`: (element, cu, title, kind, set, reset, mem, coil).
const NETS: &[(&str, u32, &str, &str, &str, &str, &str, &str)] = &[
    (
        "FF-ZR",
        0x10,
        "zone counter reset (reset wins)",
        "Sr",
        "\"zone_btn\"",
        "\"pe_enter\"",
        "\"LatchMem\".zr",
        "\"Std2F\".zone_rst",
    ),
    (
        "FF-TB",
        0x20,
        "turn block on door fault (set wins)",
        "Rs",
        "\"door_fault\"",
        "\"hmi_ack\"",
        "\"LatchMem\".tb",
        "\"Std2F\".turn_block",
    ),
    (
        "FF-JAM",
        0x30,
        "jam lamp (reset wins)",
        "Sr",
        "\"jam_any\"",
        "\"hmi_ack\"",
        "\"LatchMem\".jm",
        "\"lamp_jam\"",
    ),
    (
        "FF-HOLD",
        0x40,
        "hold while the table moves (set wins); memory read by the safety program",
        "Rs",
        "\"turn_moving\"",
        "\"hmi_ack\"",
        "\"LatchMem\".hold",
        "\"lamp_hold\"",
    ),
];

fn net_text(
    el: &str,
    kind: Option<&str>,
    set: Option<&str>,
    reset: Option<&str>,
    mem: Option<&str>,
    neg: bool,
) -> String {
    let n = NETS.iter().find(|n| n.0 == el).expect("net");
    ff(
        n.1,
        n.0,
        n.2,
        kind.unwrap_or(n.3),
        set.unwrap_or(n.4),
        reset.unwrap_or(n.5),
        mem.unwrap_or(n.6),
        n.7,
        neg,
    )
}

fn latches() -> String {
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- SYNTHETIC LogicProof evaluation corpus (lp-eval holdout3, machine CNT). Hand-written to the structure of the self-authored lp-simaticml fixtures; not a TIA Portal export; no vendor content; names invented. -->\n<Document>\n  <Engineering version=\"V19\" />\n  <DocumentInfo>\n    <Created>2026-12-17T09:00:00.0000000Z</Created>\n    <ExportSetting>WithDefaults</ExportSetting>\n  </DocumentInfo>\n  <SW.Blocks.FC ID=\"0\">\n    <AttributeList>\n      <AutoNumber>false</AutoNumber>\n      <HeaderVersion>0.1</HeaderVersion>\n      <Interface>\n        <Sections xmlns=\"http://www.siemens.com/automation/Openness/SW/Interface/v5\">\n          <Section Name=\"Input\" />\n          <Section Name=\"Output\" />\n          <Section Name=\"InOut\" />\n          <Section Name=\"Temp\" />\n          <Section Name=\"Constant\" />\n          <Section Name=\"Return\">\n            <Member Name=\"Ret_Val\" Datatype=\"Void\" />\n          </Section>\n        </Sections>\n      </Interface>\n      <IsKnowHowProtected>false</IsKnowHowProtected>\n      <MemoryLayout>Optimized</MemoryLayout>\n      <Name>Latches</Name>\n      <Number>31</Number>\n      <ProgrammingLanguage>FBD</ProgrammingLanguage>\n    </AttributeList>\n    <ObjectList>\n",
    );
    for n in NETS {
        s.push_str(&format!(
            "«{}»{}«/»",
            n.0,
            net_text(n.0, None, None, None, None, false)
        ));
    }
    s.push_str("      <MultilingualText ID=\"7\" CompositionName=\"Title\"><ObjectList><MultilingualTextItem ID=\"8\" CompositionName=\"Items\"><AttributeList><Culture>en-US</Culture><Text>Latches</Text></AttributeList></MultilingualTextItem></ObjectList></MultilingualText>\n    </ObjectList>\n  </SW.Blocks.FC>\n</Document>\n");
    s
}

fn files() -> Vec<File> {
    vec![
        tpl("PLC tags/IO.xml", &io()),
        tpl(FC, &f_cnt()),
        tpl("safety/F_Cnt_DB.db", &inst_db(ID, "F_Cnt_DB", "F_Cnt")),
        tpl(
            "safety/F_Diag.xml",
            &f_db(
                "F_Diag",
                410,
                "diagnostic values of the safety program (not read by safety logic)",
                &[("full", "Bool"), ("zone_cv", "Int")],
            ),
        ),
        tpl(
            "blocks/Std2F.db",
            &global_db(
                ID,
                "Std2F",
                "standard data read by the safety program",
                &[
                    "stack_reset : Bool;",
                    "space_ok : Bool;",
                    "turn_run : Bool;",
                    "turn_block : Bool;",
                    "zone_rst : Bool;",
                    "hmi_bypass : Bool;",
                ],
            ),
        ),
        tpl(
            "blocks/LatchMem.db",
            &global_db(
                ID,
                "LatchMem",
                "flip-flop memory bits",
                &["zr : Bool;", "tb : Bool;", "jm : Bool;", "hold : Bool;"],
            ),
        ),
        tpl("blocks/TurnDb.db", &sys_db(ID, "TurnDb", "IEC_TIMER")),
        tpl("blocks/WipDb.db", &sys_db(ID, "WipDb", "IEC_COUNTER")),
        tpl(
            ST,
            &scl(
                ID,
                "stacker sequence data (standard)",
                "FUNCTION_BLOCK",
                "Stacker",
                ST_VARS,
                ST_BODY,
            ),
        ),
        tpl(
            "blocks/Stacker_DB.db",
            &inst_db(ID, "Stacker_DB", "Stacker"),
        ),
        tpl(LT, &latches()),
        tpl(
            "obs/Main.scl",
            &ob(
                ID,
                "Main",
                "\t«K-ST»\"Stacker_DB\"();«/» // LP:K-ST\n\t«K-LT»\"Latches\"();«/» // LP:K-LT\n",
            ),
        ),
        tpl(
            "obs/FOB_1.scl",
            &ob(ID, "FOB_1", "\t«K-FOB»\"F_Cnt_DB\"();«/» // LP:K-FOB\n"),
        ),
    ]
}

fn els() -> Vec<El> {
    use Kind::{Other as O, Scl as S};
    vec![
        el(
            "CT-OVR",
            S,
            "SF-01:in",
            "01 02 03 05",
            "over-height counter CTU (CU layer_pe, PV 12)",
            "Q = CV >= PV feeds the SF-01 output",
        )
        .pool("f"),
        el(
            "F-LIFT",
            S,
            "SF-01:in",
            "01 02 03 08",
            "lift enable",
            "assigns the SF-01 output",
        )
        .pool("f"),
        el(
            "CT-PARTS",
            S,
            "",
            "01 02 05",
            "parts counter CTU (same CU as CT-OVR, PV 100)",
            "separate instance; its Q only goes to F_Diag.full",
        )
        .pool("f"),
        el(
            "F-FULL",
            S,
            "",
            "01",
            "F_Diag.full := parts.Q",
            "diagnostic member read by nothing",
        ),
        el(
            "TM-DOOR",
            S,
            "SF-02:in",
            "01 02 03 06",
            "door closed 1 s (TON_TIME)",
            "Q feeds the SF-02 output",
        )
        .pool("f"),
        el(
            "F-TURN",
            S,
            "SF-02:in",
            "01 02 03 08",
            "turntable enable",
            "assigns the SF-02 output",
        )
        .pool("f"),
        el(
            "TM-RUN",
            S,
            "SF-03:in",
            "01 02 06",
            "motion off-delay 2 s (TOF_TIME)",
            "feeds the standstill timer of SF-03",
        )
        .pool("f"),
        el(
            "TM-STAND",
            S,
            "SF-03:in",
            "01 06",
            "standstill 3 s (TON_TIME)",
            "Q feeds the SF-03 output",
        ),
        el(
            "TM-PULSE",
            S,
            "SF-03:in",
            "01 02 06",
            "unlock pulse 5 s (TP_TIME)",
            "Q feeds the SF-03 output",
        )
        .pool("f"),
        el(
            "F-UNL",
            S,
            "SF-03:in",
            "01 02 03 08",
            "gate unlock",
            "assigns the SF-03 output",
        )
        .pool("f"),
        el(
            "CT-ZONE",
            S,
            "SF-04:in",
            "01 02 03 05",
            "zone counter CTUD (CU enter, CD leave, PV 1)",
            "QU feeds the SF-04 output",
        )
        .pool("f"),
        el(
            "F-ROB",
            S,
            "SF-04:in",
            "01 02 03 08",
            "robot enable",
            "assigns the SF-04 output",
        )
        .pool("f"),
        el(
            "F-ZCV",
            S,
            "",
            "",
            "F_Diag.zone_cv := zone.CV",
            "diagnostic member read by nothing",
        ),
        el(
            "TR-CYC",
            S,
            "SF-01:in",
            "01 02 06",
            "cycle accumulator TONR (IN lift_up, R hmi_ack, PT 10 s)",
            "Q gates the stack reset of the SF-01 counter",
        )
        .pool("s"),
        el(
            "S-RST",
            S,
            "SF-01:in",
            "01 02 03",
            "stack_reset := unload_done AND NOT cyc.Q",
            "R input of the SF-01 counter",
        )
        .pool("s"),
        el(
            "CT-SPACE",
            S,
            "SF-01:in",
            "01 02 05",
            "stack space CTD (CD part_in, LD unload_done, PV 20)",
            "Q gives space_ok for SF-01",
        )
        .pool("s"),
        el(
            "S-SPACE",
            S,
            "SF-01:in",
            "01",
            "space_ok := NOT space.Q",
            "read by the SF-01 output",
        ),
        el(
            "TM-TURN",
            S,
            "SF-02:in",
            "01 02 06",
            "IEC_TIMER DB TurnDb.TON (IN turn_pos, 200 ms)",
            "TurnDb.Q gives the run permit of SF-02",
        )
        .pool("s"),
        el(
            "S-RUN",
            S,
            "SF-02:in",
            "01 02 03",
            "turn_run := TurnDb.Q AND auto_sel",
            "read by the SF-02 output",
        )
        .pool("s"),
        el(
            "CT-WIP",
            S,
            "",
            "01 02 05",
            "IEC_COUNTER DB WipDb.CTU (CU part_in, PV 50)",
            "only a lamp reads WipDb.Q",
        )
        .pool("s"),
        el("S-WIP", S, "", "01", "wip lamp", "standard output"),
        el(
            "TM-BLINK",
            S,
            "",
            "01 02 06",
            "blink pulse TP_TIME",
            "lamp only",
        )
        .pool("s"),
        el("S-BLINK", S, "", "01", "blink lamp", "standard output"),
        el(
            "TR-HRS",
            S,
            "",
            "01 02 06",
            "service hours TONR (R hmi_ack, shared with TR-CYC)",
            "lamp only; separate instance from TR-CYC",
        )
        .pool("s"),
        el("S-SVC", S, "", "01", "service lamp", "standard output"),
        el(
            "FF-ZR",
            O,
            "SF-04:in",
            "",
            "Sr: zone reset (s zone_btn, r1 pe_enter) -> Std2F.zone_rst",
            "Q resets the SF-04 zone counter",
        ),
        el(
            "FF-TB",
            O,
            "SF-02:in",
            "",
            "Rs: turn block (s1 door_fault, r hmi_ack) -> Std2F.turn_block",
            "read by the SF-02 output",
        ),
        el("FF-JAM", O, "", "", "Sr: jam lamp", "lamp only"),
        el(
            "FF-HOLD",
            O,
            "SF-03:in",
            "",
            "Rs: hold (s1 turn_moving, r hmi_ack), memory LatchMem.hold, Q -> lamp",
            "the memory operand is read by the SF-03 output (Q follows the operand)",
        ),
        el(
            "K-ST",
            O,
            "SF-01:in SF-02:in",
            "",
            "call Stacker_DB",
            "writes stack_reset, space_ok, turn_run",
        ),
        el(
            "K-LT",
            O,
            "SF-02:in SF-03:in SF-04:in",
            "",
            "call Latches",
            "writes zone_rst, turn_block, hold",
        ),
        el(
            "K-FOB",
            O,
            "SF-01:in SF-02:in SF-03:in SF-04:in",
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
            name: "Lift: drive enable only with both E-stop channels, stack below the layer limit and stack space",
            outputs: vec!["\"ena_lift\""],
            inputs: vec!["\"estop_a\"", "\"estop_b\"", "\"layer_pe\""],
        },
        Sf {
            id: "SF-02",
            name: "Turntable: enable only with E-stop channel A, door closed for 1 s, run permit and no turn block",
            outputs: vec!["\"ena_turn\""],
            inputs: vec!["\"estop_a\"", "\"door_a\"", "\"door_b\""],
        },
        Sf {
            id: "SF-03",
            name: "Gate unlock only on request after 3 s standstill and while not held",
            outputs: vec!["\"unlock\""],
            inputs: vec!["\"unlock_req\"", "\"turn_moving\""],
        },
        Sf {
            id: "SF-04",
            name: "Robot: enable only with both E-stop channels and nobody in the robot zone",
            outputs: vec!["\"ena_robot\""],
            inputs: vec!["\"estop_a\"", "\"estop_b\"", "\"pe_enter\"", "\"pe_leave\""],
        },
    ]
}

const HINTS: &str = r#"{
  "schema": "logicproof.model-hints/1",
  "source": "user",
  "tasks": [
    { "ob": "Main", "kind": "program-cycle" },
    { "ob": "FOB_1", "kind": "cyclic", "priority": 12 }
  ],
  "runtime_groups": [
    { "id": "RTG1", "main_block": "F_Cnt", "calling_ob": "FOB_1" }
  ],
  "f_io": [
    { "tag": "estop_a", "direction": "in", "module": "F-DI 16x24VDC", "channel": "0" },
    { "tag": "estop_b", "direction": "in", "module": "F-DI 16x24VDC", "channel": "1" },
    { "tag": "door_a", "direction": "in", "module": "F-DI 16x24VDC", "channel": "2" },
    { "tag": "door_b", "direction": "in", "module": "F-DI 16x24VDC", "channel": "3" },
    { "tag": "layer_pe", "direction": "in", "module": "F-DI 16x24VDC", "channel": "4" },
    { "tag": "pe_enter", "direction": "in", "module": "F-DI 16x24VDC", "channel": "5" },
    { "tag": "pe_leave", "direction": "in", "module": "F-DI 16x24VDC", "channel": "6" },
    { "tag": "unlock_req", "direction": "in", "module": "F-DI 16x24VDC", "channel": "7" },
    { "tag": "turn_moving", "direction": "in", "module": "F-DI 16x24VDC", "channel": "8" },
    { "tag": "door_c", "direction": "in", "module": "F-DI 16x24VDC", "channel": "9" },
    { "tag": "pe_spare", "direction": "in", "module": "F-DI 16x24VDC", "channel": "10" },
    { "tag": "ena_lift", "direction": "out", "module": "F-DQ 4x24VDC", "channel": "0" },
    { "tag": "ena_turn", "direction": "out", "module": "F-DQ 4x24VDC", "channel": "1" },
    { "tag": "unlock", "direction": "out", "module": "F-DQ 4x24VDC", "channel": "2" },
    { "tag": "ena_robot", "direction": "out", "module": "F-DQ 4x24VDC", "channel": "3" }
  ],
  "standard_io": ["part_in", "lift_up", "unload_done", "hmi_ack", "turn_pos", "auto_sel", "zone_btn", "door_fault", "jam_any", "motor_on", "blink_en", "spare_in", "spare_in2", "lamp_wip", "lamp_jam", "lamp_hold", "lamp_blink", "lamp_service"]
}
"#;

#[allow(clippy::too_many_lines)]
fn hands() -> Vec<Hand> {
    let set = |el: &str, text: String| Edit::ChunkSet(el.into(), text);
    let b = Truth::Beh;
    vec![
        // timers: kind swaps
        hand(
            "MO-06",
            "b",
            "TM-DOOR",
            "door timer TON_TIME -> TOF_TIME",
            Truth::Like(vec!["TM-DOOR".into()]),
            vec![tx(FC, "door_t : TON_TIME;", "door_t : TOF_TIME;")],
            "R1: on-delay becomes off-delay",
        ),
        hand(
            "MO-06",
            "b",
            "TM-PULSE",
            "unlock pulse TP_TIME -> TON_TIME",
            Truth::Like(vec!["TM-PULSE".into()]),
            vec![tx(FC, "pulse : TP_TIME;", "pulse : TON_TIME;")],
            "R1",
        ),
        hand(
            "MO-06",
            "b",
            "TM-RUN",
            "motion off-delay TOF_TIME -> TON_TIME",
            Truth::Like(vec!["TM-RUN".into()]),
            vec![tx(FC, "run_dly : TOF_TIME;", "run_dly : TON_TIME;")],
            "R1",
        ),
        hand(
            "MO-06",
            "b",
            "TM-BLINK",
            "blink pulse TP_TIME -> TON_TIME",
            Truth::Like(vec!["TM-BLINK".into()]),
            vec![tx(ST, "blink : TP_TIME;", "blink : TON_TIME;")],
            "R2: lamp only",
        ),
        hand(
            "MO-06",
            "c",
            "TM-TURN",
            "TurnDb.TON -> TurnDb.TOF (IEC_TIMER DB)",
            b.clone(),
            vec![ch("TM-TURN", ".TON(", ".TOF(")],
            "R1 on the SF-02 permit",
        ),
        hand(
            "MO-10",
            "a",
            "S-RUN",
            "run permit reads WipDb.Q instead of TurnDb.Q",
            b.clone(),
            vec![ch("S-RUN", "\"TurnDb\".Q", "\"WipDb\".Q")],
            "R1: other instance",
        ),
        hand(
            "MO-10",
            "b",
            "S-WIP",
            "wip lamp reads TurnDb.Q instead of WipDb.Q",
            b.clone(),
            vec![ch("S-WIP", "\"WipDb\".Q", "\"TurnDb\".Q")],
            "R2: lamp only (reads, does not write, the SF-02 timer)",
        ),
        // counters
        hand(
            "MO-10",
            "c",
            "CT-OVR",
            "over-height counter CTU -> CTD (CD, LD)",
            Truth::Like(vec!["CT-OVR".into()]),
            vec![
                tx(FC, "ovr : CTU_INT;", "ovr : CTD_INT;"),
                ch(
                    "CT-OVR",
                    "(CU := \"layer_pe\", R := \"Std2F\".stack_reset,",
                    "(CD := \"layer_pe\", LD := \"Std2F\".stack_reset,",
                ),
            ],
            "R1: counts down; Q = CV <= 0",
        ),
        hand(
            "MO-18",
            "a",
            "CT-OVR",
            "over-height counter CTU_INT -> CTU_DINT (same counts up to 12)",
            Truth::Refactor,
            vec![tx(FC, "ovr : CTU_INT;", "ovr : CTU_DINT;")],
            "R6: same behaviour for the counts that occur",
        ),
        hand(
            "MO-18",
            "b",
            "F-LIFT",
            "NOT ovr.Q written as ovr.CV < 12 (Q = CV >= PV, PV 12)",
            Truth::Refactor,
            vec![ch("F-LIFT", "NOT #ovr.Q", "#ovr.CV < 12")],
            "R6 per the vendor page: Q = CV >= PV",
        ),
        hand(
            "MO-10",
            "c",
            "F-LIFT",
            "lift reads parts.Q instead of ovr.Q",
            b.clone(),
            vec![ch("F-LIFT", "#ovr.Q", "#parts.Q")],
            "R1: the other instance (PV 100)",
        ),
        hand(
            "MO-02",
            "c",
            "CT-OVR",
            "over-height counter reset from spare_in instead of Std2F.stack_reset",
            b.clone(),
            vec![ch(
                "CT-OVR",
                "R := \"Std2F\".stack_reset",
                "R := \"spare_in\"",
            )],
            "R1: R input of the SF-01 instance",
        ),
        hand(
            "MO-02",
            "c",
            "CT-PARTS",
            "parts counter reset from spare_in",
            b.clone(),
            vec![ch(
                "CT-PARTS",
                "R := \"Std2F\".stack_reset",
                "R := \"spare_in\"",
            )],
            "R2: other instance",
        ),
        hand(
            "MO-02",
            "c",
            "CT-ZONE",
            "zone counter: CU and CD inputs swapped",
            b.clone(),
            vec![ch(
                "CT-ZONE",
                "CU := \"pe_enter\", CD := \"pe_leave\"",
                "CU := \"pe_leave\", CD := \"pe_enter\"",
            )],
            "R1",
        ),
        hand(
            "MO-02",
            "d",
            "CT-ZONE",
            "zone counter LD FALSE -> pe_spare",
            b.clone(),
            vec![ch("CT-ZONE", "LD := FALSE", "LD := \"pe_spare\"")],
            "R1: LD loads PV into CV",
        ),
        hand(
            "MO-02",
            "c",
            "F-ROB",
            "robot enable reads zone.QD instead of zone.QU",
            b.clone(),
            vec![ch("F-ROB", "#zone.QU", "#zone.QD")],
            "R1",
        ),
        hand(
            "MO-02",
            "c",
            "CT-SPACE",
            "stack-space CTD load input unload_done -> spare_in",
            b.clone(),
            vec![ch(
                "CT-SPACE",
                "LD := \"unload_done\"",
                "LD := \"spare_in\"",
            )],
            "R1",
        ),
        hand(
            "MO-10",
            "c",
            "CT-WIP",
            "WipDb.CTU -> WipDb.CTD (IEC_COUNTER DB)",
            b.clone(),
            vec![ch(
                "CT-WIP",
                ".CTU(CU := \"part_in\", R := \"hmi_ack\"",
                ".CTD(CD := \"part_in\", LD := \"hmi_ack\"",
            )],
            "R2: lamp only",
        ),
        hand(
            "MO-02",
            "c",
            "CT-WIP",
            "WipDb reset from spare_in",
            b.clone(),
            vec![ch("CT-WIP", "R := \"hmi_ack\"", "R := \"spare_in\"")],
            "R2",
        ),
        // TONR
        hand(
            "MO-02",
            "c",
            "TR-CYC",
            "cycle TONR reset from spare_in instead of hmi_ack",
            b.clone(),
            vec![ch("TR-CYC", "R := \"hmi_ack\"", "R := \"spare_in\"")],
            "R1: R resets the accumulated time",
        ),
        hand(
            "MO-02",
            "c",
            "TR-HRS",
            "service-hours TONR reset from spare_in instead of hmi_ack",
            b.clone(),
            vec![ch("TR-HRS", "R := \"hmi_ack\"", "R := \"spare_in\"")],
            "R2: lamp only; separate instance",
        ),
        hand(
            "MO-06",
            "c",
            "TR-CYC",
            "cycle accumulator TONR_TIME -> TON_TIME (R removed)",
            Truth::Like(vec!["TR-CYC".into()]),
            vec![
                tx(ST, "cyc : TONR_TIME;", "cyc : TON_TIME;"),
                ch("TR-CYC", " R := \"hmi_ack\",", ""),
            ],
            "R1: no accumulation",
        ),
        hand(
            "MO-06",
            "c",
            "TR-HRS",
            "service hours TONR_TIME -> TON_TIME (R removed)",
            Truth::Like(vec!["TR-HRS".into()]),
            vec![
                tx(ST, "hours : TONR_TIME;", "hours : TON_TIME;"),
                ch("TR-HRS", " R := \"hmi_ack\",", ""),
            ],
            "R2",
        ),
        // flip-flops (SimaticML FBD)
        hand(
            "MO-07",
            "a",
            "FF-ZR",
            "zone reset Sr -> Rs (dominance swapped)",
            b.clone(),
            vec![set(
                "FF-ZR",
                net_text("FF-ZR", Some("Rs"), None, None, None, false),
            )],
            "R1: set now wins",
        ),
        hand(
            "MO-07",
            "a",
            "FF-TB",
            "turn block Rs -> Sr",
            b.clone(),
            vec![set(
                "FF-TB",
                net_text("FF-TB", Some("Sr"), None, None, None, false),
            )],
            "R1: reset now wins",
        ),
        hand(
            "MO-07",
            "a",
            "FF-JAM",
            "jam lamp Sr -> Rs",
            b.clone(),
            vec![set(
                "FF-JAM",
                net_text("FF-JAM", Some("Rs"), None, None, None, false),
            )],
            "R2: lamp only",
        ),
        hand(
            "MO-07",
            "a",
            "FF-HOLD",
            "hold Rs -> Sr",
            b.clone(),
            vec![set(
                "FF-HOLD",
                net_text("FF-HOLD", Some("Sr"), None, None, None, false),
            )],
            "R1: the memory operand read by SF-03 changes behaviour",
        ),
        hand(
            "MO-02",
            "a",
            "FF-ZR",
            "zone reset set input zone_btn -> spare_in",
            b.clone(),
            vec![set(
                "FF-ZR",
                net_text("FF-ZR", None, Some("\"spare_in\""), None, None, false),
            )],
            "R1",
        ),
        hand(
            "MO-02",
            "b",
            "FF-TB",
            "turn block reset input hmi_ack -> spare_in",
            b.clone(),
            vec![set(
                "FF-TB",
                net_text("FF-TB", None, None, Some("\"spare_in\""), None, false),
            )],
            "R1",
        ),
        hand(
            "MO-02",
            "a",
            "FF-JAM",
            "jam lamp reset input hmi_ack -> spare_in",
            b.clone(),
            vec![set(
                "FF-JAM",
                net_text("FF-JAM", None, None, Some("\"spare_in\""), None, false),
            )],
            "R2",
        ),
        hand(
            "MO-02",
            "a",
            "FF-HOLD",
            "hold set input turn_moving -> spare_in (Q drives only a lamp)",
            b.clone(),
            vec![set(
                "FF-HOLD",
                net_text("FF-HOLD", None, Some("\"spare_in\""), None, None, false),
            )],
            "R1: the memory operand, read by SF-03, follows the set input",
        ),
        hand(
            "MO-09",
            "a",
            "FF-HOLD",
            "hold memory operand LatchMem.hold -> LatchMem.jm",
            b.clone(),
            vec![set(
                "FF-HOLD",
                net_text("FF-HOLD", None, None, None, Some("\"LatchMem\".jm"), false),
            )],
            "R8: LatchMem.hold, read by SF-03, is no longer written",
        ),
        hand(
            "MO-01",
            "a",
            "FF-ZR",
            "zone reset set input negated",
            b.clone(),
            vec![set(
                "FF-ZR",
                net_text("FF-ZR", None, None, None, None, true),
            )],
            "R1",
        ),
        hand(
            "MO-01",
            "a",
            "FF-JAM",
            "jam lamp set input negated",
            b.clone(),
            vec![set(
                "FF-JAM",
                net_text("FF-JAM", None, None, None, None, true),
            )],
            "R2",
        ),
        // calls, noise
        hand(
            "MO-20",
            "a",
            "K-LT",
            "call of Latches deleted",
            b.clone(),
            vec![Edit::DelLine(
                "obs/Main.scl".into(),
                "\"Latches\"();".into(),
            )],
            "R8: zone reset, turn block and hold are no longer written",
        ),
        hand(
            "MO-15",
            "a",
            "CT-OVR",
            "network comment changed in F_Cnt",
            Truth::Noise,
            vec![tx(
                FC,
                "// robot: nobody in the zone (entries minus exits)",
                "// robot cell: enable only while the zone is empty",
            )],
            "R4",
        ),
        hand(
            "MO-15",
            "b",
            "FF-ZR",
            "network title changed in Latches",
            Truth::Noise,
            vec![tx(
                LT,
                "LP:FF-JAM jam lamp (reset wins)",
                "LP:FF-JAM jam indicator latch",
            )],
            "R4",
        ),
        hand(
            "MO-16",
            "a",
            "TR-CYC",
            "indentation of Stacker changed",
            Truth::Noise,
            vec![Edit::Ws(ST.into(), Ws::Indent)],
            "R4",
        ),
        hand(
            "MO-16",
            "b",
            "FF-HOLD",
            "indentation of Latches (XML) changed",
            Truth::Noise,
            vec![Edit::Ws(LT.into(), Ws::Indent)],
            "R4: XML whitespace",
        ),
        hand(
            "MO-16",
            "c",
            "CT-ZONE",
            "CRLF line ends in F_Cnt",
            Truth::Noise,
            vec![Edit::Ws(FC.into(), Ws::Crlf)],
            "R4",
        ),
    ]
}

pub(super) fn machine() -> Machine {
    Machine {
        id: ID,
        title: "pallet stacker with turntable and robot zone (counters, timers, flip-flops)",
        vendor: "Siemens",
        files: files(),
        els: els(),
        sfs: sfs(),
        hints: HINTS.to_owned(),
        pools: vec![
            ("f", vec!["\"door_c\"", "\"pe_spare\""]),
            ("s", vec!["\"spare_in\"", "\"spare_in2\""]),
        ],
        bypass: "\"Std2F\".hmi_bypass",
        hand: hands(),
        sanity: vec![
            ("SF-01", V::NotAffected, "identical copy"),
            ("SF-02", V::NotAffected, "identical copy"),
            ("SF-03", V::NotAffected, "identical copy"),
            ("SF-04", V::NotAffected, "identical copy"),
        ],
        tasks: vec![
            "Main: program cycle (standard: Stacker_DB, Latches)",
            "FOB_1: cyclic interrupt, F-runtime group RTG1 (F_Cnt via F_Cnt_DB)",
        ],
        seed: super::SEED3,
        rules: Some(RulesExp {
            rc01_status: "not-checked",
            rc01: Vec::new(),
            bypass_writable: false,
        }),
    }
}
