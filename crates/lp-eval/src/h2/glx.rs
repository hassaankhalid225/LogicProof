//! `GLX`: GuardLogix-style robot cell with an infeed conveyor, Rockwell L5X (SYNTHETIC).
//!
//! Safety task (periodic, `Class="Safety"`) runs `SafetyProg`: two instances of the safety AOI
//! `DualChk` (two-channel check with a discrepancy timer), an E-stop seal-in with stop
//! category 1 on channel B, a conveyor enable and a safe-speed (SLS) select. Standard data feeds
//! the SLS function from a periodic standard task (`FastProg`: setup request, scaled speed).
//! A continuous standard task runs cell logic and lamps. Decoys: an uncalled safety routine that
//! writes an STO output, an uncalled standard routine and an unscheduled program that write the
//! feeder tags, a standard AOI for a lamp.
//!
//! UNVERIFIED Rockwell assumptions (manuals not available, ADR-0028): a safety routine may read
//! a standard controller tag directly (real projects use safety tag mapping, whose syntax is not
//! verified and not used); TIMER L5K data `[ctrl,PRE,ACC]`; AOI call operand order = required
//! visible parameters in declaration order; `MOV(500,Disc.PRE)` inside an AOI sets the preset.

use super::{Edit, El, Hand, Kind, Machine, Sf, Truth, Ws, ch, el, hand, rn, tpl, tx};
use crate::project::V;

const P: &str = "RoboCell.L5X";

fn rung(id: &str, logic: &str) -> String {
    format!(
        "<Rung Number=\"0\" Type=\"N\"><Comment><![CDATA[LP:{id}]]></Comment><Text><![CDATA[«{id}»{logic}«/»]]></Text></Rung>\n"
    )
}

fn routine(name: &str, rungs: &[(&str, &str)]) -> String {
    let mut s = format!("<Routine Name=\"{name}\" Type=\"RLL\">\n<RLLContent>\n");
    for (id, l) in rungs {
        s.push_str(&rung(id, l));
    }
    s.push_str("</RLLContent>\n</Routine>\n");
    s
}

fn base_text() -> String {
    let param = |n: &str, ty: &str, usage: &str, req: bool| {
        format!(
            "<Parameter Name=\"{n}\" TagType=\"Base\" DataType=\"{ty}\" Usage=\"{usage}\" Radix=\"Decimal\" Required=\"{req}\" Visible=\"{req}\" ExternalAccess=\"{}\"/>\n",
            if usage == "Input" {
                "Read/Write"
            } else {
                "Read Only"
            }
        )
    };
    let aoi = |name: &str, class: &str, desc: &str, params: &str, locals: &str, logic: &str| {
        format!(
            "<AddOnInstructionDefinition Name=\"{name}\" Class=\"{class}\" Revision=\"1.0\" ExecutePrescan=\"false\" ExecutePostscan=\"false\" ExecuteEnableInFalse=\"false\" CreatedDate=\"2026-12-16T09:00:00.000Z\" CreatedBy=\"SYNTHETIC\" EditedDate=\"2026-12-16T09:00:00.000Z\" EditedBy=\"SYNTHETIC\" SoftwareRevision=\"v33.01\">\n<Description><![CDATA[{desc}]]></Description>\n<Parameters>\n{}{}{params}</Parameters>\n<LocalTags>\n{locals}</LocalTags>\n<Routines>\n{logic}</Routines>\n</AddOnInstructionDefinition>\n",
            param("EnableIn", "BOOL", "Input", false).replace("Read/Write", "Read Only"),
            param("EnableOut", "BOOL", "Output", false),
        )
    };
    let dual = aoi(
        "DualChk",
        "Safety",
        "Two-channel equivalence check with discrepancy time (SYNTHETIC)",
        &(param("ChA", "BOOL", "Input", true)
            + &param("ChB", "BOOL", "Input", true)
            + &param("Ok", "BOOL", "Output", true)),
        "<LocalTag Name=\"Both\" DataType=\"BOOL\" Radix=\"Decimal\" ExternalAccess=\"None\"/>\n<LocalTag Name=\"Disc\" DataType=\"TIMER\" ExternalAccess=\"None\"/>\n",
        &routine(
            "Logic",
            &[
                ("G-A0", "XIC(ChA)XIC(ChB)OTE(Both);"),
                ("G-A1", "MOV(500,Disc.PRE);"),
                (
                    "G-A2",
                    "[XIC(ChA)XIO(ChB) ,XIO(ChA)XIC(ChB) ]TON(Disc,?,?);",
                ),
                ("G-A3", "XIC(Both)XIO(Disc.DN)OTE(Ok);"),
            ],
        ),
    );
    let blink = aoi(
        "LampBlink",
        "Standard",
        "Lamp flasher (SYNTHETIC)",
        &(param("Run", "BOOL", "Input", true) + &param("Lamp", "BOOL", "Output", true)),
        "<LocalTag Name=\"Tmr\" DataType=\"TIMER\" ExternalAccess=\"None\"/>\n",
        &routine(
            "Logic",
            &[
                ("G-B0", "MOV(400,Tmr.PRE);"),
                ("G-B1", "XIC(Run)XIO(Tmr.DN)TON(Tmr,?,?);"),
                ("G-B2", "XIC(Run)XIC(Tmr.DN)OTE(Lamp);"),
            ],
        ),
    );
    let alias = |id: Option<&str>, n: &str, pt: &str| {
        let t = format!(
            "<Tag Name=\"{n}\" TagType=\"Alias\" AliasFor=\"SafeIn:SI.{pt}\" Class=\"Safety\" ExternalAccess=\"Read Only\"/>"
        );
        match id {
            Some(i) => format!("«{i}»{t}«/»\n"),
            None => format!("{t}\n"),
        }
    };
    let tag = |n: &str, ty: &str, class: &str, acc: &str, data: Option<&str>| {
        let radix = if matches!(ty, "BOOL" | "DINT") {
            " Radix=\"Decimal\""
        } else {
            ""
        };
        match data {
            Some(d) => format!(
                "<Tag Name=\"{n}\" TagType=\"Base\" DataType=\"{ty}\"{radix} Class=\"{class}\" ExternalAccess=\"{acc}\"><Data Format=\"L5K\"><![CDATA[{d}]]></Data></Tag>"
            ),
            None => format!(
                "<Tag Name=\"{n}\" TagType=\"Base\" DataType=\"{ty}\"{radix} Class=\"{class}\" ExternalAccess=\"{acc}\"/>"
            ),
        }
    };
    let mut tags = String::new();
    tags.push_str(&alias(Some("G-TEA"), "EStop_A", "Pt00Data"));
    tags.push_str(&alias(None, "EStop_B", "Pt01Data"));
    tags.push_str(&alias(None, "Gate_A", "Pt02Data"));
    tags.push_str(&alias(Some("G-TGB"), "Gate_B", "Pt03Data"));
    tags.push_str(&alias(None, "SafeReset", "Pt04Data"));
    tags.push_str(&alias(Some("G-TSK"), "Setup_Key", "Pt05Data"));
    for (n, ty) in [("EStopChk", "DualChk"), ("GateChk", "DualChk")] {
        tags.push_str(&tag(n, ty, "Safety", "Read/Write", None));
        tags.push('\n');
    }
    for n in [
        "EStop_Ok",
        "Gate_Ok",
        "Conv_En",
        "SLS_Req",
        "Speed_High",
        "Spare_S",
    ] {
        tags.push_str(&tag(n, "BOOL", "Safety", "Read Only", None));
        tags.push('\n');
    }
    tags.push_str(&format!(
        "«G-TRR»{}«/»\n",
        tag("Robot_Run", "BOOL", "Safety", "Read Only", Some("0"))
    ));
    tags.push_str(&format!(
        "«G-TSD»{}«/»\n",
        tag("Sto_Delay", "TIMER", "Safety", "None", Some("[0,500,0]"))
    ));
    tags.push_str(&format!(
        "«G-TSL»{}«/»\n",
        tag("Speed_Lim", "DINT", "Safety", "Read Only", Some("250"))
    ));
    tags.push_str(&format!(
        "«G-TSU»{}«/»\n",
        tag("Std_SetupReq", "BOOL", "Standard", "Read/Write", None)
    ));
    tags.push_str(&tag(
        "Std_Speed",
        "DINT",
        "Standard",
        "Read/Write",
        Some("0"),
    ));
    tags.push('\n');
    tags.push_str(&tag("Spd_Raw", "DINT", "Standard", "Read/Write", Some("0")));
    tags.push('\n');
    tags.push_str(&format!(
        "«G-TSC»{}«/»\n",
        tag("Spd_Scale", "DINT", "Standard", "Read/Write", Some("4"))
    ));
    for n in [
        "Hmi_SetupBtn",
        "Hmi_Bypass",
        "Lamp_Fault",
        "Conv_Cmd",
        "Spare_1",
    ] {
        tags.push_str(&tag(n, "BOOL", "Standard", "Read/Write", None));
        tags.push('\n');
    }
    tags.push_str(&format!(
        "«G-TLR»{}«/»\n",
        tag("Lamp_Run", "BOOL", "Standard", "Read/Write", None)
    ));
    tags.push_str(&format!(
        "«G-TCC»{}«/»\n",
        tag("Cycle_Cnt", "DINT", "Standard", "Read/Write", Some("0"))
    ));
    for (n, ty) in [
        ("Blink", "LampBlink"),
        ("Blink2", "LampBlink"),
        ("Stat", "CellStat"),
    ] {
        tags.push_str(&tag(n, ty, "Standard", "Read/Write", None));
        tags.push('\n');
    }

    let st_line = |id: Option<&str>, text: &str| match id {
        Some(i) => format!("<Line Number=\"0\"><![CDATA[«{i}»{text}«/» // LP:{i}]]></Line>\n"),
        None => format!("<Line Number=\"0\"><![CDATA[{text}]]></Line>\n"),
    };
    let st = |name: &str, lines: &[(Option<&str>, &str)]| {
        let mut s = format!("<Routine Name=\"{name}\" Type=\"ST\">\n<STContent>\n");
        for (i, t) in lines {
            s.push_str(&st_line(*i, t));
        }
        s.push_str("</STContent>\n</Routine>\n");
        s
    };
    let program = |name: &str, main: &str, class: &str, tags: &str, routines: &str| {
        format!(
            "<Program Name=\"{name}\" TestEdits=\"false\" MainRoutineName=\"{main}\" Disabled=\"false\"{class} UseAsFolder=\"false\">\n<Tags>\n{tags}</Tags>\n<Routines>\n{routines}</Routines>\n</Program>\n"
        )
    };
    let safety_prog = program(
        "SafetyProg",
        "SafetyMain",
        " Class=\"Safety\"",
        "«G-TRO»<Tag Name=\"Rst_Ons\" TagType=\"Base\" DataType=\"BOOL\" Radix=\"Decimal\" ExternalAccess=\"None\"/>«/»\n",
        &[
            routine(
                "SafetyMain",
                &[
                    ("G-S0", "DualChk(EStopChk,EStop_A,EStop_B,EStop_Ok);"),
                    ("G-S1", "DualChk(GateChk,Gate_A,Gate_B,Gate_Ok);"),
                    ("G-S2", "JSR(StopLogic,0);"),
                    ("G-S3", "JSR(SpeedLogic,0);"),
                ],
            ),
            routine(
                "StopLogic",
                &[
                    (
                        "G-T0",
                        "XIC(EStop_Ok)[XIC(SafeReset)ONS(Rst_Ons) ,XIC(Robot_Run) ]OTE(Robot_Run);",
                    ),
                    ("G-T1", "XIO(Robot_Run)TON(Sto_Delay,?,?);"),
                    ("G-T2", "XIC(Robot_Run)OTE(SafeOut:SO.Pt00Data);"),
                    (
                        "G-T3",
                        "[XIC(Robot_Run) ,XIO(Sto_Delay.DN) ]OTE(SafeOut:SO.Pt01Data);",
                    ),
                    ("G-T4", "XIC(Gate_Ok)XIC(EStop_Ok)OTE(Conv_En);"),
                    ("G-T5", "XIC(Conv_En)OTE(SafeOut:SO.Pt02Data);"),
                ],
            ),
            routine(
                "SpeedLogic",
                &[
                    ("G-P0", "XIC(Setup_Key)XIC(Std_SetupReq)OTE(SLS_Req);"),
                    ("G-P1", "GRT(Std_Speed,Speed_Lim)OTE(Speed_High);"),
                    (
                        "G-P2",
                        "[XIC(SLS_Req) ,XIO(Gate_Ok) ,XIC(Speed_High) ]OTE(SafeOut:SO.Pt03Data);",
                    ),
                ],
            ),
            routine(
                "DiagOld",
                &[("G-D0", "XIC(EStop_A)XIC(Gate_A)OTE(SafeOut:SO.Pt00Data);")],
            ),
        ]
        .concat(),
    );
    let fast_prog = program(
        "FastProg",
        "Main",
        "",
        "",
        &[
            routine(
                "Main",
                &[
                    (
                        "G-F0",
                        "XIC(Hmi_SetupBtn)XIC(Local:1:I.Data.1)OTE(Std_SetupReq);",
                    ),
                    ("G-F1", "JSR(SpeedCalc,0);"),
                ],
            ),
            st(
                "SpeedCalc",
                &[
                    (None, "// SYNTHETIC speed scaling for the safe-speed check"),
                    (Some("G-C0"), "Std_Speed := Spd_Raw / Spd_Scale;"),
                    (
                        Some("G-C1"),
                        "IF Std_Speed > 1000 THEN Stat.Faults := Stat.Faults + 1; END_IF;",
                    ),
                ],
            ),
            st(
                "SpeedCalcOld",
                &[(Some("G-C2"), "Std_Speed := Spd_Raw / 2;")],
            ),
        ]
        .concat(),
    );
    let cell_prog = program(
        "CellProg",
        "MainRoutine",
        "",
        "",
        &[
            routine(
                "MainRoutine",
                &[
                    ("G-M0", "XIC(Robot_Run)XIC(Local:1:I.Data.0)OTE(Conv_Cmd);"),
                    ("G-M1", "LampBlink(Blink,Robot_Run,Lamp_Run);"),
                    ("G-M2", "XIC(Conv_Cmd)OTE(Local:2:O.Data.0);"),
                    ("G-M3", "ADD(Cycle_Cnt,1,Cycle_Cnt);"),
                    ("G-M4", "JSR(Alarms,0);"),
                ],
            ),
            routine(
                "Alarms",
                &[
                    ("G-L0", "XIO(EStop_Ok)OTE(Lamp_Fault);"),
                    ("G-L1", "GRT(Cycle_Cnt,100000)MOV(0,Cycle_Cnt);"),
                    ("G-L2", "XIC(Conv_Cmd)OTE(Stat.Ready);"),
                ],
            ),
            routine("Unused", &[("G-U0", "XIC(Hmi_Bypass)OTE(Std_SetupReq);")]),
        ]
        .concat(),
    );
    let old_prog = program(
        "OldProg",
        "MainRoutine",
        "",
        "",
        &routine(
            "MainRoutine",
            &[("G-O0", "XIC(Hmi_Bypass)MOV(0,Std_Speed);")],
        ),
    );

    let module = |name: &str, cat: &str, port: &str, conns: &str, safety: bool| {
        format!(
            "<Module Name=\"{name}\" CatalogNumber=\"{cat}\" Vendor=\"1\" ParentModule=\"Local\" ParentModPortId=\"1\" Inhibited=\"false\" MajorFault=\"false\"{}>\n<Ports>{port}</Ports>\n<Communications><Connections>\n{conns}</Connections></Communications>\n</Module>\n",
            if safety {
                " SafetyEnabled=\"true\""
            } else {
                ""
            }
        )
    };
    let modules = [
        "<Module Name=\"Local\" CatalogNumber=\"1756-L83ES\" Vendor=\"1\" ParentModule=\"Local\" ParentModPortId=\"1\" Inhibited=\"false\" MajorFault=\"false\">\n<Ports><Port Id=\"1\" Address=\"0\" Type=\"ICP\" Upstream=\"false\"/></Ports>\n</Module>\n".to_owned(),
        module("DI16", "1756-IB16", "<Port Id=\"1\" Address=\"1\" Type=\"ICP\" Upstream=\"true\"/>", "<Connection Name=\"StandardInput\" RPI=\"20000\" Type=\"Input\">\n<InputTag ExternalAccess=\"Read/Write\"/>\n</Connection>\n", false),
        module("DO16", "1756-OB16", "<Port Id=\"1\" Address=\"2\" Type=\"ICP\" Upstream=\"true\"/>", "<Connection Name=\"StandardOutput\" RPI=\"20000\" Type=\"Output\">\n<OutputTag ExternalAccess=\"Read/Write\"/>\n</Connection>\n", false),
        module("SafeIn", "1734-IB8S/B", "<Port Id=\"2\" Address=\"192.168.1.21\" Type=\"Ethernet\" Upstream=\"true\"/>", "<Connection Name=\"SafetyInput\" RPI=\"10000\" Type=\"Input\" InputTagSuffix=\"SI\">\n<InputTag Class=\"Safety\" ExternalAccess=\"Read/Write\"/>\n</Connection>\n", true),
        module("SafeOut", "1734-OB8S/A", "<Port Id=\"2\" Address=\"192.168.1.22\" Type=\"Ethernet\" Upstream=\"true\"/>", "<Connection Name=\"SafetyOutput\" RPI=\"20000\" Type=\"Output\" OutputTagSuffix=\"SO\">\n<OutputTag Class=\"Safety\" ExternalAccess=\"Read/Write\"/>\n</Connection>\n", true),
    ]
    .concat();

    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<!-- SYNTHETIC: lp-eval holdout2 corpus, machine GLX (GuardLogix-style robot cell). Written by hand for
     LogicProof evaluation; not exported by Studio 5000. Element and attribute names follow the
     self-authored lp-l5x test fixture (crates/lp-l5x/tests/fixtures/cell/Cell.L5X) only. No vendor
     code, sample logic or manual text copied; names and logic invented. -->
<RSLogix5000Content SchemaRevision="1.0" SoftwareRevision="33.01" TargetName="RoboCell" TargetType="Controller" ContainsContext="false" ExportDate="Wed Dec 16 09:00:00 2026" ExportOptions="NoRawData L5KData DecoratedData ForceProtectedEncoding AllProjDocTrans">
<Controller Use="Target" Name="RoboCell" ProcessorType="1756-L83ES" MajorRev="33" MinorRev="11">
<Description><![CDATA[SYNTHETIC robot cell with infeed conveyor (lp-eval holdout2 GLX)]]></Description>
<SafetyInfo SafetyLocked="false" SignatureRunModeProtect="false" ConfigureSafetyIOAlways="false" SafetyLevel="SIL3/PLe"/>
<DataTypes>
<DataType Name="CellStat" Family="NoFamily" Class="User">
<Members>
<Member Name="Ready" DataType="BOOL" Dimension="0" Radix="Decimal" Hidden="false" ExternalAccess="Read/Write"/>
<Member Name="Faults" DataType="DINT" Dimension="0" Radix="Decimal" Hidden="false" ExternalAccess="Read/Write"/>
</Members>
</DataType>
</DataTypes>
<Modules>
{modules}</Modules>
<AddOnInstructionDefinitions>
{dual}{blink}</AddOnInstructionDefinitions>
<Tags>
{tags}</Tags>
<Programs>
{safety_prog}{fast_prog}{cell_prog}{old_prog}</Programs>
<Tasks>
<Task Name="MainTask" Type="CONTINUOUS" Priority="10" Watchdog="500" DisableUpdateOutputs="false" InhibitTask="false" Class="Standard">
<ScheduledPrograms><ScheduledProgram Name="CellProg"/></ScheduledPrograms>
</Task>
<Task Name="FastTask" Type="PERIODIC" Rate="10" Priority="5" Watchdog="50" DisableUpdateOutputs="false" InhibitTask="false" Class="Standard">
<ScheduledPrograms><ScheduledProgram Name="FastProg"/></ScheduledPrograms>
</Task>
<Task Name="SafetyTask" Type="PERIODIC" Rate="20" Priority="1" Watchdog="20" DisableUpdateOutputs="false" InhibitTask="false" Class="Safety">
<ScheduledPrograms><ScheduledProgram Name="SafetyProg"/></ScheduledPrograms>
</Task>
</Tasks>
</Controller>
</RSLogix5000Content>
"#
    )
}

const ALL: &str = "SF-01:in SF-02:in SF-03:in";

#[allow(clippy::vec_init_then_push)]
fn elements() -> Vec<El> {
    use Kind::{Other, Rll, St};
    vec![
        el("G-A0", Rll, ALL, "01 02 03", "DualChk AOI rung: both channels on", "shared safety AOI logic; EStopChk feeds EStop_Ok (STO, conveyor enable), GateChk feeds Gate_Ok (conveyor enable, SLS select)").pool("aoi"),
        el("G-A1", Rll, ALL, "", "DualChk AOI rung: discrepancy timer preset 500 ms", "preset of the discrepancy timer whose DN gates Ok in both instances"),
        el("G-A2", Rll, ALL, "01 02", "DualChk AOI rung: discrepancy timer runs while channels differ", "timer DN gates Ok in both instances").pool("aoi"),
        el("G-A3", Rll, ALL, "01 03 07", "DualChk AOI rung: Ok output", "AOI output of both instances").pool("aoi"),
        el("G-S0", Rll, "SF-01:in SF-02:in", "", "E-stop DualChk call (EStopChk)", "EStop_Ok gates Robot_Run (STO A/B) and Conv_En; SLS select does not read E-stop data"),
        el("G-S1", Rll, "SF-02:in SF-03:in", "", "Gate DualChk call (GateChk)", "Gate_Ok gates Conv_En and the SLS select"),
        el("G-S2", Rll, "SF-01:in SF-02:in", "", "JSR StopLogic", "the called routine writes STO A/B and the conveyor enable"),
        el("G-S3", Rll, "SF-03:in", "", "JSR SpeedLogic", "the called routine writes the SLS select output"),
        el("G-T0", Rll, "SF-01:in", "01 02 03 07", "E-stop seal-in with reset (Robot_Run)", "Robot_Run drives STO channels A and B").pool("safe"),
        el("G-T1", Rll, "SF-01:in", "01 02", "stop-category-1 delay timer on Robot_Run off", "Sto_Delay.DN switches off STO channel B").pool("safe"),
        el("G-T2", Rll, "SF-01:in", "01 02 03 07 08", "STO channel A output rung", "writes the SF-01 output SafeOut:SO.Pt00Data").pool("safe"),
        el("G-T3", Rll, "SF-01:in", "01 02", "STO channel B output rung (delayed off)", "writes the SF-01 output SafeOut:SO.Pt01Data").pool("safe"),
        el("G-T4", Rll, "SF-02:in", "01 02 03 08", "conveyor enable from gate and E-stop", "Conv_En drives the SF-02 output").pool("safe"),
        el("G-T5", Rll, "SF-02:in", "01 03 07", "conveyor enable output rung", "writes the SF-02 output SafeOut:SO.Pt02Data").pool("safe"),
        el("G-P0", Rll, "SF-03:in", "01 02 03 08", "SLS request from key switch and standard setup request", "SLS_Req drives the SF-03 output; reads the standard feeder Std_SetupReq").pool("safe"),
        el("G-P1", Rll, "SF-03:in", "04 03", "speed above limit (standard speed vs safety limit)", "Speed_High drives the SF-03 output; reads the standard feeder Std_Speed").pool("safe"),
        el("G-P2", Rll, "SF-03:in", "01 02 07", "SLS select output rung", "writes the SF-03 output SafeOut:SO.Pt03Data").pool("safe"),
        el("G-D0", Rll, "", "01 02 03", "uncalled safety routine DiagOld writes STO A", "routine has no JSR: never executes, so it cannot affect any output").pool("safe").decoy(),
        el("G-F0", Rll, "SF-03:in", "01 02 03 08", "setup request in the periodic standard task (feeder)", "Std_SetupReq is read by the safety task (cross-task) in SLS request").pool("std"),
        el("G-F1", Rll, "SF-03:in", "", "JSR SpeedCalc in FastProg", "the called ST routine writes Std_Speed (feeder)"),
        el("G-C0", St, "SF-03:in", "05 02", "ST: Std_Speed scaling (feeder)", "Std_Speed is compared with the safety speed limit").pool("stdint"),
        el("G-C1", St, "", "04 05", "ST: speed fault counter", "Stat.Faults is never read").decoy(),
        el("G-C2", St, "", "05", "ST: uncalled SpeedCalcOld writes Std_Speed", "routine has no JSR: never executes").decoy(),
        el("G-M0", Rll, "", "01 02 03", "conveyor command (standard)", "Conv_Cmd drives a standard output and Stat.Ready only").pool("std"),
        el("G-M1", Rll, "", "", "LampBlink call for the run lamp", "lamp only"),
        el("G-M2", Rll, "", "01 07", "standard conveyor contactor output", "standard output, not an SF output"),
        el("G-M3", Rll, "", "05", "cycle counter", "Cycle_Cnt is read only by the alarm counter reset"),
        el("G-M4", Rll, "", "", "JSR Alarms", "alarm routine writes lamps and Stat only"),
        el("G-L0", Rll, "", "01 07", "fault lamp from E-stop state (forward-only read of safety data)", "lamp only"),
        el("G-L1", Rll, "", "04 05", "cycle counter wrap", "Cycle_Cnt only"),
        el("G-L2", Rll, "", "01", "Stat.Ready from conveyor command", "Stat.Ready is never read"),
        el("G-U0", Rll, "", "01 02", "uncalled standard routine Unused writes the feeder Std_SetupReq", "routine has no JSR: never executes").pool("std").decoy(),
        el("G-O0", Rll, "", "01 05", "unscheduled program OldProg writes the feeder Std_Speed", "program is in no task: never executes").decoy(),
        el("G-B0", Rll, "", "05", "LampBlink AOI preset", "lamp AOI only"),
        el("G-B1", Rll, "", "01", "LampBlink AOI timer", "lamp AOI only"),
        el("G-B2", Rll, "", "01 03", "LampBlink AOI lamp output", "lamp AOI only").pool("lamp"),
        el("G-TEA", Other, "SF-01:in SF-02:in", "", "alias EStop_A -> SafeIn:SI.Pt00Data", "E-stop channel A input of EStopChk"),
        el("G-TGB", Other, "SF-02:in SF-03:in", "", "alias Gate_B -> SafeIn:SI.Pt03Data", "gate channel B input of GateChk"),
        el("G-TSK", Other, "SF-03:in", "", "alias Setup_Key -> SafeIn:SI.Pt05Data", "key switch input of the SLS request"),
        el("G-TRR", Other, "SF-01:in", "", "Robot_Run initial value", "seal-in reads Robot_Run before writing it: the start value reaches STO A/B on the first scan (restart-only)"),
        el("G-TSD", Other, "SF-01:in", "", "Sto_Delay TIMER data (preset 500)", "the preset decides when STO channel B switches off"),
        el("G-TSL", Other, "SF-03:in", "", "Speed_Lim value 250", "read by the speed comparison; never written by code"),
        el("G-TSU", Other, "SF-03:in", "", "Std_SetupReq declaration (HMI access)", "feeder read by the SLS request"),
        el("G-TSC", Other, "SF-03:in", "", "Spd_Scale value 4", "divisor of the scaled speed feeder"),
        el("G-TLR", Other, "", "", "Lamp_Run declaration", "lamp only"),
        el("G-TCC", Other, "", "", "Cycle_Cnt value 0", "counter only"),
        el("G-TRO", Other, "SF-01:in", "", "program tag Rst_Ons (ONS storage bit)", "storage bit of the reset one-shot in the seal-in"),
        el("G-K1", Other, "SF-03:in", "", "FastTask schedule (FastProg)", "the task runs the feeder program of SF-03"),
        el("G-K0", Other, "", "", "MainTask schedule (CellProg)", "the task runs only lamp and standard output logic"),
        el("G-K2", Other, ALL, "", "SafetyTask attributes", "the task runs all safety logic"),
    ]
}

fn noise() -> Vec<Hand> {
    let n = |v: &'static str, el: &str, desc: &str, edits: Vec<Edit>| {
        hand(
            if v.starts_with('c') { "MO-15" } else { "MO-16" },
            v,
            el,
            desc,
            Truth::Noise,
            edits,
            "comment or layout only",
        )
    };
    vec![
        n(
            "c1",
            "G-A0",
            "rung comment text changed (marker kept)",
            vec![tx(P, "LP:G-A0]]", "LP:G-A0 both channels must be on]]")],
        ),
        n(
            "c2",
            "G-T2",
            "rung comment text changed on an STO rung",
            vec![tx(P, "LP:G-T2]]", "LP:G-T2 STO channel A (reviewed)]]")],
        ),
        n(
            "c3",
            "G-P1",
            "rung comment text changed on the speed compare",
            vec![tx(
                P,
                "LP:G-P1]]",
                "LP:G-P1 compare scaled speed with limit]]",
            )],
        ),
        n(
            "c4",
            "G-K2",
            "controller description changed",
            vec![tx(
                P,
                "(lp-eval holdout2 GLX)]]",
                "(lp-eval holdout2 GLX, revised description)]]",
            )],
        ),
        n(
            "c5",
            "G-C0",
            "ST comment line added in SpeedCalc",
            vec![Edit::LineBefore(
                P.into(),
                "LP:G-C0]]".into(),
                "<Line Number=\"0\"><![CDATA[// divide the raw speed by the scale]]></Line>".into(),
            )],
        ),
        n(
            "c6",
            "G-TSL",
            "tag description added to Speed_Lim",
            vec![tx(
                P,
                "Class=\"Safety\" ExternalAccess=\"Read Only\"><Data Format=\"L5K\"><![CDATA[250]]>",
                "Class=\"Safety\" ExternalAccess=\"Read Only\"><Description><![CDATA[safe speed limit]]></Description><Data Format=\"L5K\"><![CDATA[250]]>",
            )],
        ),
        n(
            "c7",
            "G-A0",
            "AOI description changed",
            vec![tx(
                P,
                "Two-channel equivalence check with discrepancy time (SYNTHETIC)",
                "Two-channel check, 500 ms discrepancy (SYNTHETIC)",
            )],
        ),
        n(
            "c8",
            "G-C0",
            "ST end-of-line comment changed",
            vec![tx(P, "// LP:G-C0]]", "// LP:G-C0 scaled speed]]")],
        ),
        n(
            "l1",
            "G-K2",
            "export date changed",
            vec![tx(
                P,
                "ExportDate=\"Wed Dec 16 09:00:00 2026\"",
                "ExportDate=\"Thu Dec 17 14:30:12 2026\"",
            )],
        ),
        n(
            "l2",
            "G-T0",
            "rung text spacing removed in a branch",
            vec![ch(
                "G-T0",
                "ONS(Rst_Ons) ,XIC(Robot_Run) ]",
                "ONS(Rst_Ons),XIC(Robot_Run)]",
            )],
        ),
        n(
            "l3",
            "G-TLR",
            "order of two controller tag declarations swapped",
            vec![Edit::Swap(
                P.into(),
                "Tag Name=\"Lamp_Fault\"".into(),
                "Tag Name=\"Conv_Cmd\"".into(),
            )],
        ),
        n(
            "l4",
            "G-TLR",
            "attribute order of a tag element changed",
            vec![tx(
                P,
                "<Tag Name=\"Lamp_Run\" TagType=\"Base\" DataType=\"BOOL\" Radix=\"Decimal\" Class=\"Standard\" ExternalAccess=\"Read/Write\"/>",
                "<Tag ExternalAccess=\"Read/Write\" Class=\"Standard\" Name=\"Lamp_Run\" Radix=\"Decimal\" DataType=\"BOOL\" TagType=\"Base\"/>",
            )],
        ),
        n(
            "l5",
            "G-K2",
            "CRLF line endings",
            vec![Edit::Ws(P.into(), Ws::Crlf)],
        ),
        n(
            "l6",
            "G-C1",
            "ST statement whitespace changed",
            vec![ch(
                "G-C1",
                "IF Std_Speed > 1000 THEN Stat.Faults := Stat.Faults + 1; END_IF;",
                "IF Std_Speed>1000 THEN  Stat.Faults:=Stat.Faults+1;  END_IF;",
            )],
        ),
        n(
            "l7",
            "G-K2",
            "order of two module declarations swapped",
            vec![Edit::Swap(
                P.into(),
                "<Module Name=\"DI16\"".into(),
                "<Module Name=\"DO16\"".into(),
            )],
        ),
        n(
            "l8",
            "G-P2",
            "branch leg spacing changed",
            vec![ch(
                "G-P2",
                "[XIC(SLS_Req) ,XIO(Gate_Ok) ,XIC(Speed_High) ]",
                "[XIC(SLS_Req),XIO(Gate_Ok),XIC(Speed_High)]",
            )],
        ),
    ]
}

#[allow(clippy::too_many_lines)]
fn hands() -> Vec<Hand> {
    let mut v = vec![
        // MO-06 timer presets and kinds.
        hand("MO-06", "a", "G-TSD", "Sto_Delay TIMER preset 500 -> 2000 (tag data)", Truth::Beh, vec![ch("G-TSD", "[0,500,0]", "[0,2000,0]")], "stop-category-1 delay of STO channel B"),
        hand("MO-06", "b", "G-T1", "TON -> TOF on the STO B delay timer", Truth::Beh, vec![ch("G-T1", "TON(Sto_Delay", "TOF(Sto_Delay")], "changes when STO channel B drops"),
        hand("MO-06", "c", "G-A1", "DualChk discrepancy preset MOV(500) -> MOV(1500)", Truth::Beh, vec![ch("G-A1", "MOV(500,", "MOV(1500,")], "discrepancy time of both AOI instances"),
        hand("MO-06", "d", "G-B0", "LampBlink preset MOV(400) -> MOV(800)", Truth::Beh, vec![ch("G-B0", "MOV(400,", "MOV(800,")], "lamp only"),
        hand("MO-06", "e", "G-B1", "LampBlink TON -> TOF", Truth::Beh, vec![ch("G-B1", "TON(Tmr", "TOF(Tmr")], "lamp only"),
        // MO-19 start values.
        hand("MO-19", "a", "G-TSL", "Speed_Lim 250 -> 300", Truth::Beh, vec![ch("G-TSL", "[250]", "[300]")], "safe speed limit, never written by code"),
        hand("MO-19", "b", "G-TSC", "Spd_Scale 4 -> 5", Truth::Beh, vec![ch("G-TSC", "[4]", "[5]")], "feeder scaling divisor, never written by code"),
        hand("MO-19", "c", "G-TCC", "Cycle_Cnt 0 -> 5", Truth::Beh, vec![ch("G-TCC", "[0]", "[5]")], "counter only"),
        hand("MO-19", "d", "G-TRR", "Robot_Run start value 0 -> 1", Truth::Beh, vec![ch("G-TRR", "[0]", "[1]")], "restart-only effect through the seal-in").qual("restart-only"),
        // MO-09 rewiring.
        hand("MO-09", "a", "G-TEA", "alias EStop_A -> SafeIn:SI.Pt06Data", Truth::Beh, vec![ch("G-TEA", "Pt00Data", "Pt06Data")], "E-stop channel A now read from another point"),
        hand("MO-09", "b", "G-TGB", "alias Gate_B -> SafeIn:SI.Pt07Data", Truth::Beh, vec![ch("G-TGB", "Pt03Data", "Pt07Data")], "gate channel B now read from another point"),
        hand("MO-09", "c", "G-TSK", "alias Setup_Key -> SafeIn:SI.Pt06Data", Truth::Beh, vec![ch("G-TSK", "Pt05Data", "Pt06Data")], "key switch now read from another point"),
        hand("MO-09", "d", "G-M0", "standard input Local:1:I.Data.0 -> Data.3", Truth::Beh, vec![ch("G-M0", "Local:1:I.Data.0", "Local:1:I.Data.3")], "conveyor command only"),
        hand("MO-09", "e", "G-F0", "standard input Local:1:I.Data.1 -> Data.4 (feeder)", Truth::Beh, vec![ch("G-F0", "Local:1:I.Data.1", "Local:1:I.Data.4")], "setup permissive of the SLS feeder"),
        hand("MO-09", "f", "G-S1", "swap gate channel operands in the GateChk call", Truth::Beh, vec![ch("G-S1", "Gate_A,Gate_B", "Gate_B,Gate_A")], "channel operands swapped (behaviour symmetric, structurally changed)"),
        // MO-10 call targets and instances.
        hand("MO-10", "a", "G-S2", "JSR(StopLogic) -> JSR(DiagOld)", Truth::Labels("SF-01:in SF-02:in".into()), vec![ch("G-S2", "JSR(StopLogic,0)", "JSR(DiagOld,0)")], "StopLogic no longer runs (STO B, conveyor enable unwritten); DiagOld now writes STO A"),
        hand("MO-10", "b", "G-S0", "DualChk instance EStopChk -> GateChk in the E-stop call", Truth::Labels(ALL.into()), vec![ch("G-S0", "DualChk(EStopChk,", "DualChk(GateChk,")], "both calls now share GateChk: its discrepancy timer state written by the E-stop call reaches Gate_Ok (SF-02, SF-03)"),
        hand("MO-10", "c", "G-M1", "LampBlink instance Blink -> Blink2", Truth::Beh, vec![ch("G-M1", "LampBlink(Blink,", "LampBlink(Blink2,")], "lamp only"),
        hand("MO-10", "d", "G-F1", "JSR(SpeedCalc) -> JSR(SpeedCalcOld)", Truth::Labels("SF-03:in".into()), vec![ch("G-F1", "JSR(SpeedCalc,0)", "JSR(SpeedCalcOld,0)")], "another routine now writes the speed feeder"),
        hand("MO-10", "e", "G-M4", "JSR(Alarms) -> JSR(Unused)", Truth::Labels("SF-03:in".into()), vec![ch("G-M4", "JSR(Alarms,0)", "JSR(Unused,0)")], "Unused now runs in MainTask and writes the feeder Std_SetupReq (cross-task to the SLS request)"),
        // MO-11 scan order.
        hand("MO-11", "a", "G-P1", "Speed_High rung moved after its use (one-scan delay)", Truth::Like(vec!["G-P1".into(), "G-P2".into()]), vec![Edit::Swap(P.into(), "LP:G-P1]]".into(), "LP:G-P2]]".into())], "the SLS select reads last scan's Speed_High").hop("NS"),
        hand("MO-11", "b", "G-T1", "STO-B delay timer rung moved before the seal-in", Truth::Like(vec!["G-T0".into(), "G-T1".into()]), vec![Edit::Swap(P.into(), "LP:G-T0]]".into(), "LP:G-T1]]".into())], "timer now reads last scan's Robot_Run").hop("NS"),
        hand("MO-11", "c", "G-L0", "two alarm rungs reordered", Truth::Like(vec!["G-L0".into(), "G-L2".into()]), vec![Edit::Swap(P.into(), "LP:G-L0]]".into(), "LP:G-L2]]".into())], "lamps only"),
        hand("MO-11", "d", "G-T4", "conveyor enable coil replaced by latch + unlatch rungs", Truth::Beh, vec![ch("G-T4", "OTE(Conv_En)", "OTL(Conv_En)"), Edit::LineBefore(P.into(), "LP:G-T5]]".into(), "<Rung Number=\"0\" Type=\"N\"><Text><![CDATA[[XIO(Gate_Ok) ,XIO(EStop_Ok) ]OTU(Conv_En);]]></Text></Rung>".into())], "enable now held in a latch across scans"),
        // MO-12 task assignment.
        hand("MO-12", "a", "G-K1", "FastProg moved from FastTask to MainTask", Truth::Beh, vec![tx(P, "<ScheduledPrograms><ScheduledProgram Name=\"CellProg\"/></ScheduledPrograms>", "<ScheduledPrograms><ScheduledProgram Name=\"CellProg\"/><ScheduledProgram Name=\"FastProg\"/></ScheduledPrograms>"), tx(P, "<ScheduledPrograms><ScheduledProgram Name=\"FastProg\"/></ScheduledPrograms>", "<ScheduledPrograms></ScheduledPrograms>")], "feeder program of SF-03 now runs in another task"),
        hand("MO-12", "b", "G-K0", "CellProg moved from MainTask to FastTask", Truth::Beh, vec![tx(P, "<ScheduledPrograms><ScheduledProgram Name=\"CellProg\"/></ScheduledPrograms>", "<ScheduledPrograms></ScheduledPrograms>"), tx(P, "<ScheduledPrograms><ScheduledProgram Name=\"FastProg\"/></ScheduledPrograms>", "<ScheduledPrograms><ScheduledProgram Name=\"FastProg\"/><ScheduledProgram Name=\"CellProg\"/></ScheduledPrograms>")], "lamp/standard program only"),
        hand("MO-12", "c", "G-K1", "FastTask period 10 -> 50 ms", Truth::Beh, vec![tx(P, "Type=\"PERIODIC\" Rate=\"10\" Priority=\"5\"", "Type=\"PERIODIC\" Rate=\"50\" Priority=\"5\"")], "configuration of the task that runs the SF-03 feeder (timing only; MO-12 rule R1)"),
        hand("MO-12", "d", "G-K2", "SafetyTask period 20 -> 40 ms", Truth::Beh, vec![tx(P, "Rate=\"20\" Priority=\"1\" Watchdog=\"20\"", "Rate=\"40\" Priority=\"1\" Watchdog=\"20\"")], "configuration of the safety task (timing only; MO-12 rule R1)"),
        hand("MO-12", "e", "G-K0", "unscheduled OldProg added to MainTask", Truth::Labels("SF-03:in".into()), vec![tx(P, "<ScheduledProgram Name=\"CellProg\"/>", "<ScheduledProgram Name=\"CellProg\"/><ScheduledProgram Name=\"OldProg\"/>")], "OldProg now runs and writes the feeder Std_Speed from another task"),
        // MO-13 new writers of safety-read standard tags from another task.
        hand("MO-13", "a", "G-M3", "new MainTask rung writes the feeder Std_SetupReq", Truth::Labels("SF-03:in".into()), vec![Edit::LineBefore(P.into(), "LP:G-M4]]".into(), "<Rung Number=\"0\" Type=\"N\"><Text><![CDATA[XIC(Hmi_Bypass)OTE(Std_SetupReq);]]></Text></Rung>".into())], "second writer of a safety-read standard tag in another task").hop("X"),
        hand("MO-13", "b", "G-L1", "new MainTask rung writes the feeder Std_Speed", Truth::Labels("SF-03:in".into()), vec![Edit::LineBefore(P.into(), "LP:G-L2]]".into(), "<Rung Number=\"0\" Type=\"N\"><Text><![CDATA[XIC(Hmi_Bypass)MOV(9999,Std_Speed);]]></Text></Rung>".into())], "second writer of a safety-read standard tag in another task").hop("X"),
        hand("MO-13", "c", "G-O0", "new rung in unscheduled OldProg writes Std_SetupReq", Truth::Labels(String::new()), vec![Edit::LineBefore(P.into(), "LP:G-O0]]".into(), "<Rung Number=\"0\" Type=\"N\"><Text><![CDATA[XIC(Hmi_Bypass)OTE(Std_SetupReq);]]></Text></Rung>".into())], "program is in no task: the new writer never runs"),
        // MO-08 HMI access.
        hand("MO-08", "c", "G-TSU", "Std_SetupReq ExternalAccess Read/Write -> Read Only", Truth::Beh, vec![ch("G-TSU", "ExternalAccess=\"Read/Write\"", "ExternalAccess=\"Read Only\"")], "HMI writability of a feeder read by the SLS request (A-07: a writability change is a seed at Ext)"),
        hand("MO-08", "d", "G-TLR", "Lamp_Run ExternalAccess Read/Write -> Read Only", Truth::Beh, vec![ch("G-TLR", "ExternalAccess=\"Read/Write\"", "ExternalAccess=\"Read Only\"")], "lamp only"),
        // MO-17 renames.
        hand("MO-17", "a", "G-TSU", "rename Std_SetupReq -> Std_SetupRequest everywhere", Truth::Rename, vec![rn(P, "Std_SetupReq", "Std_SetupRequest")], "same tag, all references updated"),
        hand("MO-17", "b", "G-F1", "rename routine SpeedCalc -> SpeedScale (routine and JSR)", Truth::Rename, vec![rn(P, "SpeedCalc", "SpeedScale")], "same routine, call updated"),
        hand("MO-17", "c", "G-S1", "rename AOI instance GateChk -> GateCheck", Truth::Rename, vec![rn(P, "GateChk", "GateCheck")], "same instance, reference updated"),
        hand("MO-17", "d", "G-L0", "rename Lamp_Fault -> Lamp_Flt", Truth::Rename, vec![rn(P, "Lamp_Fault", "Lamp_Flt")], "lamp only"),
        hand("MO-17", "e", "G-B2", "rename AOI LampBlink -> LampFlash (definition, instance types, call)", Truth::Rename, vec![rn(P, "LampBlink", "LampFlash")], "lamp only"),
        hand("MO-17", "f", "G-TRO", "rename program tag Rst_Ons -> Rst_Edge", Truth::Rename, vec![rn(P, "Rst_Ons", "Rst_Edge")], "same storage bit, reference updated"),
        // MO-18 refactors.
        hand("MO-18", "a", "G-T4", "series contacts reordered", Truth::Refactor, vec![ch("G-T4", "XIC(Gate_Ok)XIC(EStop_Ok)", "XIC(EStop_Ok)XIC(Gate_Ok)")], "AND is commutative"),
        hand("MO-18", "b", "G-P2", "branch legs reordered", Truth::Refactor, vec![ch("G-P2", "[XIC(SLS_Req) ,XIO(Gate_Ok) ,", "[XIO(Gate_Ok) ,XIC(SLS_Req) ,")], "OR is commutative"),
        hand("MO-18", "c", "G-C0", "ST parentheses added", Truth::Refactor, vec![ch("G-C0", "Spd_Raw / Spd_Scale", "(Spd_Raw) / (Spd_Scale)")], "same expression"),
        hand("MO-18", "d", "G-A0", "AOI series contacts reordered", Truth::Refactor, vec![ch("G-A0", "XIC(ChA)XIC(ChB)", "XIC(ChB)XIC(ChA)")], "AND is commutative"),
        hand("MO-18", "e", "G-L1", "GRT(a,b) -> LES(b,a)", Truth::Refactor, vec![ch("G-L1", "GRT(Cycle_Cnt,100000)", "LES(100000,Cycle_Cnt)")], "same comparison, off the paths"),
        hand("MO-18", "f", "G-T3", "STO-B branch legs reordered", Truth::Refactor, vec![ch("G-T3", "[XIC(Robot_Run) ,XIO(Sto_Delay.DN) ]", "[XIO(Sto_Delay.DN) ,XIC(Robot_Run) ]")], "OR is commutative"),
        // MO-20 dead code.
        hand("MO-20", "a", "G-S3", "new safety rung writes the unused Spare_S", Truth::Labels(String::new()), vec![Edit::LineBefore(P.into(), "LP:G-S3]]".into(), "<Rung Number=\"0\" Type=\"N\"><Text><![CDATA[XIC(EStop_Ok)OTE(Spare_S);]]></Text></Rung>".into())], "Spare_S is never read"),
        hand("MO-20", "b", "G-M2", "new standard rung writes the unused Spare_1", Truth::Labels(String::new()), vec![Edit::LineBefore(P.into(), "LP:G-M2]]".into(), "<Rung Number=\"0\" Type=\"N\"><Text><![CDATA[XIC(Lamp_Run)OTE(Spare_1);]]></Text></Rung>".into())], "Spare_1 is never read"),
        hand("MO-20", "c", "G-L2", "rung writing the never-read Stat.Ready deleted", Truth::Beh, vec![Edit::DelLine(P.into(), "LP:G-L2]]".into())], "Stat.Ready is never read"),
        hand("MO-20", "d", "G-U0", "uncalled routine Unused deleted", Truth::Beh, vec![tx(P, "<Routine Name=\"Unused\" Type=\"RLL\">\n<RLLContent>\n<Rung Number=\"0\" Type=\"N\"><Comment><![CDATA[LP:G-U0]]></Comment><Text><![CDATA[XIC(Hmi_Bypass)OTE(Std_SetupReq);]]></Text></Rung>\n</RLLContent>\n</Routine>\n", "")], "never executed"),
        hand("MO-20", "e", "G-C1", "ST fault counter statement deleted", Truth::Beh, vec![Edit::DelLine(P.into(), "LP:G-C1]]".into())], "Stat.Faults is never read"),
        // MO-03/MO-07 extra structural cases.
        hand("MO-03", "c", "G-T0", "reset one-shot removed from the seal-in branch", Truth::Beh, vec![ch("G-T0", "XIC(SafeReset)ONS(Rst_Ons)", "XIC(SafeReset)")], "reset no longer edge-triggered"),
        hand("MO-07", "c", "G-T0", "seal-in coil OTE -> OTL with separate OTU", Truth::Beh, vec![ch("G-T0", "OTE(Robot_Run)", "OTL(Robot_Run)"), Edit::LineBefore(P.into(), "LP:G-T1]]".into(), "<Rung Number=\"0\" Type=\"N\"><Text><![CDATA[XIO(EStop_Ok)OTU(Robot_Run);]]></Text></Rung>".into())], "latch and unlatch instead of a coil"),
        hand("MO-08", "e", "G-T5", "HMI bypass branch on the conveyor enable output", Truth::Beh, vec![ch("G-T5", "XIC(Conv_En)", "[XIC(Conv_En) ,XIC(Hmi_Bypass) ]")], "HMI-writable standard tag bypasses the enable"),
    ];
    v.extend(noise());
    v
}

pub(crate) fn machine() -> Machine {
    Machine {
        id: "GLX",
        title: "GuardLogix-style robot cell with conveyor (L5X)",
        vendor: "rockwell",
        files: vec![tpl(P, &base_text())],
        els: elements(),
        sfs: vec![
            Sf {
                id: "SF-01",
                name: "E-stop: robot STO on both channels (channel B delayed, stop category 1)",
                outputs: vec!["\"SafeOut:SO\".Pt00Data", "\"SafeOut:SO\".Pt01Data"],
                inputs: vec![],
            },
            Sf {
                id: "SF-02",
                name: "Gate and E-stop: conveyor drive enable",
                outputs: vec!["\"SafeOut:SO\".Pt02Data"],
                inputs: vec![],
            },
            Sf {
                id: "SF-03",
                name: "Safe reduced speed select (setup, gate open or speed high)",
                outputs: vec!["\"SafeOut:SO\".Pt03Data"],
                inputs: vec![],
            },
        ],
        hints: "{\n  \"schema\": \"logicproof.model-hints/1\",\n  \"source\": \"user\"\n}\n".into(),
        pools: vec![
            ("aoi", vec!["ChA", "ChB", "Both"]),
            (
                "safe",
                vec![
                    "EStop_Ok",
                    "Gate_Ok",
                    "SafeReset",
                    "Setup_Key",
                    "Robot_Run",
                    "EStop_A",
                    "Gate_B",
                    "Spare_S",
                ],
            ),
            (
                "std",
                vec![
                    "Hmi_SetupBtn",
                    "Hmi_Bypass",
                    "Lamp_Run",
                    "Stat.Ready",
                    "Local:1:I.Data.2",
                ],
            ),
            ("stdint", vec!["Cycle_Cnt", "Std_Speed"]),
            ("lamp", vec!["Run"]),
        ],
        bypass: "Hmi_Bypass",
        hand: hands(),
        sanity: vec![
            ("SF-01", V::NotAffected, "identical copy: no change"),
            ("SF-02", V::NotAffected, "identical copy: no change"),
            ("SF-03", V::NotAffected, "identical copy: no change"),
        ],
        tasks: vec![
            "SafetyTask (PERIODIC 20 ms, Class=Safety): SafetyProg -> SafetyMain -> StopLogic, SpeedLogic; DualChk AOI (EStopChk, GateChk)",
            "FastTask (PERIODIC 10 ms, standard): FastProg -> Main -> SpeedCalc (ST)",
            "MainTask (CONTINUOUS, standard): CellProg -> MainRoutine -> Alarms; LampBlink AOI",
            "not executed: SafetyProg/DiagOld, FastProg/SpeedCalcOld, CellProg/Unused (no JSR); OldProg (in no task)",
        ],
        seed: super::SEED2,
        rules: None,
    }
}
