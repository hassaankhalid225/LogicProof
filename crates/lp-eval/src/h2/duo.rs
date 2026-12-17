//! `DUO`: press + robot cell with two F-runtime groups and cross-task data, Siemens mixed
//! SIMATIC SD / SimaticML / SCL (SYNTHETIC).
//!
//! RTG_P (`FOB_Press`, SD F-FB `F_Press`): two-hand control with 500 ms synchronism and seal-in,
//! guard closed and the robot-clear flag from the other group (F-DB `F_X`), press valve (SF-01);
//! it publishes `F_X.press_safe` for the robot group. RTG_R (`FOB_Robot`, SimaticML F_LAD FB
//! `F_Robot`): two-channel fence, an off-delay before the robot STO (SF-02, also needs the
//! standard auto mode), safe reduced speed when the fence is open, in setup or while the press
//! is not safe (SF-03), and the robot-clear flag for the press group. Standard: `Main` → `Line`
//! (modes to `Std2F`), `Cyc100` → `Handshake` (robot handshake status in `DuoDiag`, read by
//! `Line` in the other task). Decoys: an uncalled F-FB writing the robot STO, lamps, counters.
//!
//! UNVERIFIED Siemens assumptions: two F-runtime groups may exchange data through one F-DB
//! read and written directly (real projects use F-runtime group communication, not modelled);
//! F-blocks may read standard DB members directly.

use super::{Edit, El, File, Hand, Kind, Machine, Sf, Truth, Ws, ch, el, hand, rn, tpl, tx};
use crate::model::{
    Coil, Expr, FlgUnit, GlobalDb, Kind as BK, Lang, Net, NetBody, Timer, g, l, lf, mem, nlf, time,
};
use crate::project::V;

const SYN: &str = "// SYNTHETIC: lp-eval holdout2 corpus, machine DUO. Hand-written; not a TIA Portal export; names invented.\n";
const FP: &str = "safety/F_Press.s7dcl";
const FR: &str = "safety/F_Robot.xml";
const LN: &str = "blocks/Line.scl";
const HS: &str = "blocks/Handshake.scl";
const IO: &str = "PLC tags/IO.xml";
const MAIN: &str = "obs/Main.scl";
const CYC: &str = "obs/Cyc100.scl";
const DD: &str = "blocks/DuoDiag.db";

fn net(el: &str, title: &str, body: NetBody) -> Net {
    Net {
        el: el.into(),
        title: title.into(),
        comment: None,
        body,
    }
}
fn logic(expr: Expr, coils: Vec<Coil>) -> NetBody {
    NetBody::Logic { expr, coils }
}

fn tags() -> String {
    let rows: &[(&str, &str, Option<&str>)] = &[
        ("th_l", "%I0.0", None),
        ("th_r", "%I0.1", Some("D-TTR")),
        ("guard_cl", "%I0.2", None),
        ("press_top", "%I0.3", None),
        ("fence_a", "%I0.4", None),
        ("fence_b", "%I0.5", None),
        ("robot_moving", "%I1.0", None),
        ("sel_auto", "%I1.1", None),
        ("sel_setup", "%I1.2", None),
        ("robot_home", "%I1.3", Some("D-TRH")),
        ("hs_timeout", "%I1.4", None),
        ("press_valve", "%Q4.0", None),
        ("robot_sto", "%Q4.1", None),
        ("robot_sls", "%Q4.2", None),
        ("lamp_auto", "%Q0.0", None),
        ("lamp_hs", "%Q0.1", Some("D-TLH")),
    ];
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- SYNTHETIC: lp-eval holdout2 corpus, machine DUO. Hand-written; not a TIA Portal export; names invented. -->\n<Document>\n  <Engineering version=\"V19\" />\n  <SW.Tags.PlcTagTable ID=\"0\">\n    <AttributeList><Name>IO</Name></AttributeList>\n    <ObjectList>\n",
    );
    for (i, (n, a, id)) in rows.iter().enumerate() {
        let row = format!(
            "<SW.Tags.PlcTag ID=\"{}\" CompositionName=\"Tags\"><AttributeList><DataTypeName>Bool</DataTypeName><LogicalAddress>{a}</LogicalAddress><Name>{n}</Name></AttributeList></SW.Tags.PlcTag>",
            i + 1
        );
        match id {
            Some(id) => s.push_str(&format!("      «{id}»{row}«/»\n")),
            None => s.push_str(&format!("      {row}\n")),
        }
    }
    s.push_str("    </ObjectList>\n  </SW.Tags.PlcTagTable>\n</Document>\n");
    s
}

fn f_press() -> String {
    format!(
        r#"{SYN}{{ S7_Optimized := "TRUE"; S7_PreferredLanguage := "SCL"; S7_Safety := "TRUE" }}
FUNCTION_BLOCK "F_Press"
    VAR
        t_sync : TON_TIME;
        th_ok : Bool;
        guard_ok : Bool;
        strokes : Int;
    END_VAR

    {{ S7_Language := "SCL" }}
    NETWORK
        // two-hand control: both buttons within 500 ms, sealed while both are held
        «D-SYNC»#t_sync(IN := "th_l" OR "th_r", PT := T#500MS);«/» // LP:D-SYNC
        «D-THOK»#th_ok := "th_l" AND "th_r" AND (#th_ok OR NOT #t_sync.Q);«/» // LP:D-THOK
    END_NETWORK

    {{ S7_Language := "SCL" }}
    NETWORK
        «D-GRD»#guard_ok := "guard_cl" AND "F_X".robot_clear;«/» // LP:D-GRD
        «D-VALVE»"press_valve" := #th_ok AND #guard_ok AND "Std2F".press_auto;«/» // LP:D-VALVE
        «D-SAFE»"F_X".press_safe := NOT "press_valve" AND "press_top";«/» // LP:D-SAFE
        «D-DIAG»IF #th_ok THEN #strokes := #strokes + 1; END_IF;«/» // LP:D-DIAG
    END_NETWORK
END_FUNCTION_BLOCK
"#
    )
}

fn robot_nets() -> Vec<Net> {
    vec![
        net(
            "E-FEN",
            "fence two channels",
            logic(
                Expr::And(vec![lf(g("fence_a")), lf(g("fence_b"))]),
                vec![Coil::Coil(l("fen_ok"))],
            ),
        ),
        net(
            "E-TMR",
            "off-delay before STO",
            NetBody::Timer {
                kind: Timer::Tof,
                inst: "stop_dly".into(),
                input: lf(l("fen_ok")),
                pt: time("T#300MS"),
                coil: Coil::Coil(l("fen_dly")),
            },
        ),
        net(
            "E-STO",
            "robot STO",
            logic(
                Expr::And(vec![lf(l("fen_dly")), lf(g("Std2F.robot_auto"))]),
                vec![Coil::Coil(g("robot_sto"))],
            ),
        ),
        net(
            "E-SLS",
            "safe reduced speed",
            logic(
                Expr::Or(vec![
                    nlf(l("fen_ok")),
                    lf(g("Std2F.setup_req")),
                    nlf(g("F_X.press_safe")),
                ]),
                vec![Coil::Coil(g("robot_sls"))],
            ),
        ),
        net(
            "E-CLR",
            "robot clear for the press",
            logic(
                Expr::And(vec![lf(l("fen_ok")), nlf(g("robot_moving"))]),
                vec![Coil::Coil(g("F_X.robot_clear"))],
            ),
        ),
        net(
            "E-DIAG",
            "fence open diagnostics",
            logic(nlf(l("fen_ok")), vec![Coil::Coil(l("diag"))]),
        ),
    ]
}

fn robot(nets: Vec<Net>) -> FlgUnit {
    FlgUnit {
        path: FR.into(),
        kind: BK::Fb,
        name: "F_Robot".into(),
        number: 40,
        lang: Lang::FLad,
        ob_type: None,
        sections: vec![
            ("Input".into(), vec![]),
            ("Output".into(), vec![]),
            (
                "Static".into(),
                vec![
                    mem("fen_ok", "Bool"),
                    mem("stop_dly", "TOF_TIME"),
                    mem("fen_dly", "Bool"),
                    mem("diag", "Bool"),
                ],
            ),
        ],
        nets,
        comment: Some("SYNTHETIC robot F-program".into()),
    }
}

fn robot_old(nets: Vec<Net>) -> FlgUnit {
    FlgUnit {
        path: "safety/F_RobotOld.xml".into(),
        kind: BK::Fb,
        name: "F_RobotOld".into(),
        number: 41,
        lang: Lang::FLad,
        ob_type: None,
        sections: vec![
            ("Input".into(), vec![]),
            ("Output".into(), vec![]),
            ("Static".into(), vec![mem("spare", "Bool")]),
        ],
        nets,
        comment: None,
    }
}

fn f_x(press_safe_start: Option<&str>) -> GlobalDb {
    let mut ps = mem("press_safe", "Bool");
    ps.start = press_safe_start.map(str::to_owned);
    GlobalDb {
        path: "safety/F_X.xml".into(),
        name: "F_X".into(),
        number: 400,
        f_db: true,
        members: vec![ps, mem("robot_clear", "Bool"), mem("spare", "Bool")],
        comment: Some("SYNTHETIC data exchanged between the two F-runtime groups".into()),
    }
}

fn idb(name: &str, fb: &str) -> String {
    format!("{SYN}DATA_BLOCK \"{name}\"\nVERSION : 0.1\n\"{fb}\"\nBEGIN\nEND_DATA_BLOCK\n")
}

fn ob(name: &str, body: &str) -> String {
    format!(
        "{SYN}ORGANIZATION_BLOCK \"{name}\"\n{{ S7_Optimized_Access := 'TRUE' }}\nVERSION : 0.1\nBEGIN\n{body}END_ORGANIZATION_BLOCK\n"
    )
}

fn files() -> Vec<File> {
    vec![
        tpl(IO, &tags()),
        tpl(FP, &f_press()),
        tpl("safety/F_Press_DB.db", &idb("F_Press_DB", "F_Press")),
        File::Flg(robot(robot_nets())),
        tpl("safety/F_Robot_DB.db", &idb("F_Robot_DB", "F_Robot")),
        File::Flg(robot_old(vec![net(
            "R-OLD",
            "old robot STO",
            logic(lf(g("fence_a")), vec![Coil::Coil(g("robot_sto"))]),
        )])),
        File::Db(f_x(None)),
        tpl(
            "blocks/Std2F.db",
            &format!(
                "{SYN}// standard data read by both F-runtime groups\nDATA_BLOCK \"Std2F\"\n{{ S7_Optimized_Access := 'TRUE' }}\nVERSION : 0.1\n   VAR\n      press_auto : Bool;\n      robot_auto : Bool;\n      setup_req : Bool;\n      hmi_bypass : Bool;\n      «D-SPARE»spare : Int;«/»\n   END_VAR\nBEGIN\nEND_DATA_BLOCK\n"
            ),
        ),
        tpl(
            DD,
            &format!(
                "{SYN}DATA_BLOCK \"DuoDiag\"\n{{ S7_Optimized_Access := 'TRUE' }}\nVERSION : 0.1\n   VAR\n      hs_ok : Bool;\n      hs_fault : Bool;\n   END_VAR\nBEGIN\nEND_DATA_BLOCK\n"
            ),
        ),
        tpl(
            LN,
            &format!(
                r#"{SYN}// line modes (standard, main cycle)
FUNCTION_BLOCK "Line"
{{ S7_Optimized_Access := 'TRUE' }}
VERSION : 0.1
BEGIN
	«L-MODE»"Std2F".press_auto := "sel_auto" AND NOT "sel_setup";«/» // LP:L-MODE
	«L-AUTO»"Std2F".robot_auto := "sel_auto" AND "DuoDiag".hs_ok;«/» // LP:L-AUTO
	«L-SET»"Std2F".setup_req := "sel_setup";«/» // LP:L-SET
	«L-LAMP»"lamp_auto" := "sel_auto" AND NOT "sel_setup";«/» // LP:L-LAMP
END_FUNCTION_BLOCK
"#
            ),
        ),
        tpl("blocks/Line_DB.db", &idb("Line_DB", "Line")),
        tpl(
            HS,
            &format!(
                r#"{SYN}// robot handshake (standard, 100 ms cyclic interrupt)
FUNCTION "Handshake" : Void
{{ S7_Optimized_Access := 'TRUE' }}
VERSION : 0.1
BEGIN
	«H-POS»"DuoDiag".hs_ok := "robot_home" AND NOT "DuoDiag".hs_fault;«/» // LP:H-POS
	«H-FLT»IF "hs_timeout" THEN "DuoDiag".hs_fault := TRUE; END_IF;«/» // LP:H-FLT
	«H-LAMP»"lamp_hs" := "DuoDiag".hs_ok OR "DuoDiag".hs_fault;«/» // LP:H-LAMP
END_FUNCTION
"#
            ),
        ),
        tpl(MAIN, &ob("Main", "\t«K-M1»\"Line_DB\"();«/» // LP:K-M1\n")),
        tpl(
            CYC,
            &ob("Cyc100", "\t«K-C1»\"Handshake\"();«/» // LP:K-C1\n"),
        ),
        tpl(
            "obs/FOB_Press.scl",
            &ob("FOB_Press", "\t«K-P»\"F_Press_DB\"();«/» // LP:K-P\n"),
        ),
        tpl(
            "obs/FOB_Robot.scl",
            &ob("FOB_Robot", "\t«K-R»\"F_Robot_DB\"();«/» // LP:K-R\n"),
        ),
    ]
}

const P13: &str = "SF-01:in SF-03:in";

fn elements() -> Vec<El> {
    use Kind::{Flg, Other, Scl};
    vec![
        el(
            "D-SYNC",
            Scl,
            P13,
            "01 03 06",
            "two-hand synchronism timer",
            "th_ok gates the press valve; press_valve feeds F_X.press_safe, read by the robot SLS",
        )
        .pool("press"),
        el(
            "D-THOK",
            Scl,
            P13,
            "01 02 03 08",
            "two-hand ok with seal-in",
            "gates the press valve (and through press_safe the robot SLS)",
        )
        .pool("press"),
        el(
            "D-GRD",
            Scl,
            P13,
            "01 02 03",
            "guard and robot clear",
            "gates the press valve",
        )
        .pool("press"),
        el(
            "D-VALVE",
            Scl,
            P13,
            "01 02 03 08",
            "press valve",
            "writes the SF-01 output; press_safe reads it",
        )
        .pool("press"),
        el(
            "D-SAFE",
            Scl,
            "SF-03:in",
            "01 02 03",
            "press safe flag for the robot group",
            "F_X.press_safe is an SLS condition",
        )
        .pool("press"),
        el(
            "D-DIAG",
            Scl,
            "",
            "01",
            "stroke counter (never read)",
            "strokes is not read",
        )
        .decoy(),
        el(
            "E-FEN",
            Flg,
            "SF-01:in SF-02:in SF-03:in",
            "01 02 03 08",
            "fence two channels",
            "fen_ok drives the STO delay, the SLS and the robot-clear flag read by the press group",
        )
        .pool("robot"),
        el(
            "E-TMR",
            Flg,
            "SF-02:in",
            "01 06",
            "off-delay of the robot STO",
            "fen_dly gates the robot STO",
        ),
        el(
            "E-STO",
            Flg,
            "SF-02:in",
            "01 02 03 07 08",
            "robot STO",
            "writes the SF-02 output",
        )
        .pool("robot"),
        el(
            "E-SLS",
            Flg,
            "SF-03:in",
            "01 02 03 07",
            "robot safe reduced speed",
            "writes the SF-03 output",
        )
        .pool("robot"),
        el(
            "E-CLR",
            Flg,
            P13,
            "01 02 03 07",
            "robot clear flag for the press group",
            "F_X.robot_clear gates the press guard ok",
        )
        .pool("robot"),
        el(
            "E-DIAG",
            Flg,
            "",
            "01 07",
            "fence diagnostics static (never read)",
            "diag is not read",
        )
        .decoy(),
        el(
            "R-OLD",
            Flg,
            "",
            "01 08",
            "uncalled F-FB writing the robot STO",
            "F_RobotOld is not called",
        )
        .decoy(),
        el(
            "L-MODE",
            Scl,
            P13,
            "01 02 03",
            "press auto mode (standard feeder)",
            "Std2F.press_auto gates the press valve",
        )
        .pool("std"),
        el(
            "L-AUTO",
            Scl,
            "SF-02:in",
            "01 02 03 08",
            "robot auto mode (standard feeder; handshake from another task)",
            "Std2F.robot_auto gates the robot STO",
        )
        .pool("std"),
        el(
            "L-SET",
            Scl,
            "SF-03:in",
            "01 02 03",
            "setup request (standard feeder)",
            "Std2F.setup_req is an SLS condition",
        )
        .pool("std"),
        el("L-LAMP", Scl, "", "01 02 03", "auto lamp", "lamp only").pool("std"),
        el(
            "H-POS",
            Scl,
            "SF-02:in",
            "01 02 03",
            "handshake ok (Cyc100)",
            "DuoDiag.hs_ok feeds the robot auto mode in Main",
        )
        .pool("std"),
        el(
            "H-FLT",
            Scl,
            "SF-02:in",
            "01 03",
            "handshake fault latch (Cyc100)",
            "hs_fault blocks hs_ok",
        )
        .pool("std"),
        el("H-LAMP", Scl, "", "01 02", "handshake lamp", "lamp only").pool("std"),
        el(
            "K-M1",
            Other,
            "SF-01:in SF-02:in SF-03:in",
            "",
            "Main calls Line",
            "Line writes all three feeders",
        ),
        el(
            "K-C1",
            Other,
            "SF-02:in",
            "",
            "Cyc100 calls Handshake",
            "Handshake writes hs_ok/hs_fault",
        ),
        el(
            "K-P",
            Other,
            P13,
            "",
            "FOB_Press calls F_Press",
            "press F-program",
        ),
        el(
            "K-R",
            Other,
            "SF-01:in SF-02:in SF-03:in",
            "",
            "FOB_Robot calls F_Robot",
            "robot F-program",
        ),
        el(
            "D-TTR",
            Other,
            P13,
            "",
            "tag th_r address",
            "two-hand right button",
        ),
        el(
            "D-TRH",
            Other,
            "SF-02:in",
            "",
            "tag robot_home address",
            "handshake input",
        ),
        el("D-TLH", Other, "", "", "tag lamp_hs address", "lamp only"),
        el("D-SPARE", Other, "", "", "Std2F.spare", "never read"),
        el(
            "D-PSAFE",
            Other,
            "SF-03:in",
            "",
            "F_X.press_safe start value",
            "read by the robot group; written each cycle by the press group",
        ),
        el(
            "D-HSF",
            Other,
            "SF-02:in",
            "",
            "DuoDiag.hs_fault retentivity",
            "latched handshake fault, never reset",
        ),
    ]
}

fn moved<F: Fn(&mut Vec<Net>)>(f: F) -> Vec<Net> {
    let mut v = robot_nets();
    f(&mut v);
    v
}

fn hands() -> Vec<Hand> {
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
    let lb = |s: &str| Truth::Labels(s.into());
    let lk = |ids: &[&str]| Truth::Like(ids.iter().map(|s| (*s).to_owned()).collect());
    let mut rc = robot(robot_nets());
    rc.comment = Some("SYNTHETIC robot F-program (fence, STO delay, SLS)".into());
    let mut e_sls_c = robot_nets().remove(3);
    e_sls_c.comment = Some("reduced speed when fence open, setup or press not safe".into());
    vec![
        n("c1", "D-SYNC", "network comment changed", vec![tx(FP, "// two-hand control: both buttons within 500 ms, sealed while both are held", "// two-hand control (500 ms synchronism, seal-in)")]),
        n("c2", "E-SLS", "network comment added", vec![Edit::Net("E-SLS".into(), e_sls_c)]),
        n("c3", "E-FEN", "block comment changed", vec![Edit::File(File::Flg(rc))]),
        n("c4", "H-POS", "header comment changed", vec![tx(HS, "// robot handshake (standard, 100 ms cyclic interrupt)", "// robot handshake, OB Cyc100")]),
        n("c5", "L-AUTO", "end-of-line comment changed", vec![tx(LN, "// LP:L-AUTO", "// LP:L-AUTO auto needs handshake")]),
        n("l1", "D-VALVE", "blank lines after statements", vec![Edit::Ws(FP.into(), Ws::Blank)]),
        n("l2", "L-MODE", "trailing spaces", vec![Edit::Ws(LN.into(), Ws::Trailing)]),
        n("l3", "H-POS", "UTF-8 BOM", vec![Edit::Ws(HS.into(), Ws::Bom)]),
        n("l4", "E-STO", "UId renumbering in SimaticML", vec![Edit::Lay(crate::model::Layout { uid_base: 50, ..Default::default() })]),
        n("l5", "K-M1", "CRLF line endings in the OB", vec![Edit::Ws(MAIN.into(), Ws::Crlf)]),
        // MO-09
        hand("MO-09", "a", "D-TTR", "tag th_r %I0.1 -> %I2.1", Truth::Beh, vec![ch("D-TTR", "%I0.1", "%I2.1")], "two-hand right button read from another input"),
        hand("MO-09", "b", "E-FEN", "fence channels swapped", Truth::Refactor, vec![Edit::Net("E-FEN".into(), net("E-FEN", "fence two channels", logic(Expr::And(vec![lf(g("fence_b")), lf(g("fence_a"))]), vec![Coil::Coil(l("fen_ok"))])))], "AND of both channels is symmetric"),
        hand("MO-09", "c", "D-TRH", "tag robot_home %I1.3 -> %I1.7", Truth::Beh, vec![ch("D-TRH", "%I1.3", "%I1.7")], "handshake input read from another address"),
        hand("MO-09", "d", "D-TLH", "tag lamp_hs %Q0.1 -> %Q0.6", Truth::Beh, vec![ch("D-TLH", "%Q0.1", "%Q0.6")], "lamp only"),
        // MO-10
        hand("MO-10", "a", "K-R", "FOB_Robot also calls the old F-FB", lb("SF-02:in"), vec![ch("K-R", "\"F_Robot_DB\"();", "\"F_Robot_DB\"();\n\t\"F_RobotOld_DB\"();"), Edit::Add(tpl("safety/F_RobotOld_DB.db", &idb("F_RobotOld_DB", "F_RobotOld")))], "F_RobotOld now runs in the robot group and rewrites the robot STO from one fence channel"),
        hand("MO-10", "b", "K-P", "FOB_Press calls F_Press twice", lb(P13), vec![ch("K-P", "\"F_Press_DB\"();", "\"F_Press_DB\"();\n\t\"F_Press_DB\"();")], "timer and seal-in evaluated twice per cycle"),
        // MO-11
        hand("MO-11", "a", "D-THOK", "two-hand ok evaluated before the synchronism timer", lk(&["D-SYNC", "D-THOK"]), vec![Edit::Swap(FP.into(), "LP:D-SYNC".into(), "LP:D-THOK".into())], "th_ok reads last scan's timer output").hop("NS"),
        hand("MO-11", "b", "E-STO", "robot STO network moved before the off-delay", lk(&["E-TMR", "E-STO"]), vec![Edit::File(File::Flg(robot(moved(|v| v.swap(1, 2)))))], "STO reads last scan's delayed fence state").hop("NS"),
        hand("MO-11", "c", "D-SAFE", "press-safe flag written before the valve", lb("SF-03:in"), vec![Edit::Swap(FP.into(), "LP:D-VALVE".into(), "LP:D-SAFE".into())], "press_safe reads last scan's valve; the valve itself is unchanged (SF-01 not affected)"),
        // MO-12
        hand("MO-12", "a", "K-C1", "Handshake call moved from Cyc100 to Main", Truth::Beh, vec![Edit::DelLine(CYC.into(), "LP:K-C1".into()), Edit::LineBefore(MAIN.into(), "LP:K-M1".into(), "\"Handshake\"(); // moved".into())], "handshake now in the same task as Line"),
        hand("MO-12", "b", "K-M1", "Line call moved from Main to Cyc100", Truth::Beh, vec![Edit::DelLine(MAIN.into(), "LP:K-M1".into()), Edit::LineBefore(CYC.into(), "LP:K-C1".into(), "\"Line_DB\"(); // moved".into())], "all feeders now written in another task"),
        // MO-13
        hand("MO-13", "a", "L-MODE", "Cyc100 clears the press auto mode on handshake timeout", lb(P13), vec![tx(HS, "END_FUNCTION", "\tIF \"hs_timeout\" THEN \"Std2F\".press_auto := FALSE; END_IF; // new\nEND_FUNCTION")], "second writer of a safety-read standard flag in another task").hop("X"),
        hand("MO-13", "b", "L-SET", "Cyc100 sets the setup request on handshake timeout", lb("SF-03:in"), vec![tx(HS, "END_FUNCTION", "\t\"Std2F\".setup_req := \"sel_setup\" OR \"hs_timeout\"; // new\nEND_FUNCTION")], "second writer of a safety-read standard flag in another task").hop("X"),
        hand("MO-13", "c", "E-CLR", "press group also writes the robot-clear flag", lb(P13), vec![ch("D-DIAG", "IF #th_ok THEN #strokes := #strokes + 1; END_IF;", "IF #th_ok THEN #strokes := #strokes + 1; END_IF;\n        \"F_X\".robot_clear := \"guard_cl\";")], "second writer of the cross-group flag in another F-runtime group").hop("X"),
        // MO-17
        hand("MO-17", "a", "D-THOK", "static th_ok -> hands_ok", Truth::Rename, vec![rn(FP, "th_ok", "hands_ok")], "consistent rename"),
        hand("MO-17", "b", "E-CLR", "F_X member robot_clear -> robot_free", Truth::Rename, vec![rn("safety/F_X.xml", "robot_clear", "robot_free"), rn(FP, "robot_clear", "robot_free"), rn(FR, "robot_clear", "robot_free")], "consistent rename across both F-runtime groups"),
        hand("MO-17", "c", "H-POS", "DuoDiag member hs_ok -> hs_good", Truth::Rename, vec![rn(DD, "hs_ok", "hs_good"), rn(LN, "hs_ok", "hs_good"), rn(HS, "hs_ok", "hs_good")], "consistent rename across tasks"),
        hand("MO-17", "d", "L-LAMP", "tag lamp_auto -> lamp_mode", Truth::Rename, vec![rn(IO, "lamp_auto", "lamp_mode"), rn(LN, "lamp_auto", "lamp_mode")], "consistent rename off the paths"),
        hand("MO-17", "e", "E-TMR", "F_Robot static stop_dly -> off_dly", Truth::Rename, vec![rn(FR, "stop_dly", "off_dly")], "consistent rename"),
        // MO-18
        hand("MO-18", "a", "D-VALVE", "AND terms reordered", Truth::Refactor, vec![ch("D-VALVE", "#th_ok AND #guard_ok AND \"Std2F\".press_auto", "\"Std2F\".press_auto AND #guard_ok AND #th_ok")], "commutativity"),
        hand("MO-18", "b", "E-SLS", "OR terms reordered", Truth::Refactor, vec![Edit::Net("E-SLS".into(), net("E-SLS", "safe reduced speed", logic(Expr::Or(vec![nlf(g("F_X.press_safe")), nlf(l("fen_ok")), lf(g("Std2F.setup_req"))]), vec![Coil::Coil(g("robot_sls"))])))], "commutativity"),
        hand("MO-18", "c", "H-POS", "De Morgan", Truth::Refactor, vec![ch("H-POS", "\"robot_home\" AND NOT \"DuoDiag\".hs_fault", "NOT (NOT \"robot_home\" OR \"DuoDiag\".hs_fault)")], "De Morgan"),
        hand("MO-18", "d", "D-SAFE", "double negation", Truth::Refactor, vec![ch("D-SAFE", "NOT \"press_valve\" AND \"press_top\"", "NOT (NOT (NOT \"press_valve\" AND \"press_top\"))")], "double negation"),
        // MO-19
        hand("MO-19", "a", "D-PSAFE", "F_X.press_safe start value TRUE", Truth::Beh, vec![Edit::File(File::Db(f_x(Some("TRUE"))))], "the robot group may run before the press group after a restart").qual("restart-only"),
        hand("MO-19", "b", "D-SPARE", "Std2F.spare start value 0 -> 7", Truth::Beh, vec![ch("D-SPARE", "spare : Int;", "spare : Int := 7;")], "never read"),
        hand("MO-19", "c", "D-HSF", "DuoDiag.hs_fault made retentive", Truth::Beh, vec![tx(DD, "      hs_fault : Bool;\n   END_VAR\n", "   END_VAR\n   VAR RETAIN\n      hs_fault : Bool;\n   END_VAR\n")], "a latched handshake fault survives a restart").qual("restart-only"),
        // MO-20
        hand("MO-20", "a", "H-LAMP", "handshake lamp statement deleted", lb(""), vec![Edit::DelLine(HS.into(), "LP:H-LAMP".into())], "lamp_hs is not read"),
        hand("MO-20", "b", "R-OLD", "uncalled F_RobotOld also writes the SLS output", lb(""), vec![Edit::File(File::Flg(robot_old(vec![
            net("R-OLD", "old robot STO", logic(lf(g("fence_a")), vec![Coil::Coil(g("robot_sto"))])),
            net("R-OLD2", "old SLS", logic(lf(g("fence_b")), vec![Coil::Coil(g("robot_sls"))])),
        ])))], "F_RobotOld stays uncalled"),
        hand("MO-20", "c", "D-DIAG", "stroke counter statement deleted", lb(""), vec![Edit::DelLine(FP.into(), "LP:D-DIAG".into())], "strokes is not read"),
        hand("MO-20", "d", "E-DIAG", "diagnostics network deleted", lb(""), vec![Edit::File(File::Flg(robot(moved(|v| {
            v.pop();
        }))))], "diag is not read"),
    ]
}

pub(super) fn machine() -> Machine {
    Machine {
        id: "DUO",
        title: "Press and robot cell with two F-runtime groups",
        vendor: "siemens",
        files: files(),
        els: elements(),
        sfs: vec![
            Sf { id: "SF-01", name: "Press valve (two-hand, guard, robot clear)", outputs: vec!["\"press_valve\""], inputs: vec!["\"th_l\"", "\"th_r\""] },
            Sf { id: "SF-02", name: "Robot STO (fence, off-delay, auto mode)", outputs: vec!["\"robot_sto\""], inputs: vec!["\"fence_a\"", "\"fence_b\""] },
            Sf { id: "SF-03", name: "Robot safe reduced speed (fence, setup, press not safe)", outputs: vec!["\"robot_sls\""], inputs: vec![] },
        ],
        hints: r#"{
  "schema": "logicproof.model-hints/1",
  "source": "user",
  "tasks": [
    { "ob": "Main", "kind": "program-cycle" },
    { "ob": "Cyc100", "kind": "cyclic" },
    { "ob": "FOB_Press", "kind": "cyclic" },
    { "ob": "FOB_Robot", "kind": "cyclic" }
  ],
  "runtime_groups": [
    { "id": "RTG_P", "main_block": "F_Press", "calling_ob": "FOB_Press" },
    { "id": "RTG_R", "main_block": "F_Robot", "calling_ob": "FOB_Robot" }
  ],
  "f_io": [
    { "tag": "th_l", "direction": "in", "module": "F-DI 8x24VDC", "channel": "0" },
    { "tag": "th_r", "direction": "in", "module": "F-DI 8x24VDC", "channel": "1" },
    { "tag": "guard_cl", "direction": "in", "module": "F-DI 8x24VDC", "channel": "2" },
    { "tag": "press_top", "direction": "in", "module": "F-DI 8x24VDC", "channel": "3" },
    { "tag": "fence_a", "direction": "in", "module": "F-DI 8x24VDC", "channel": "4" },
    { "tag": "fence_b", "direction": "in", "module": "F-DI 8x24VDC", "channel": "5" },
    { "tag": "press_valve", "direction": "out", "module": "F-DQ 4x24VDC", "channel": "0" },
    { "tag": "robot_sto", "direction": "out", "module": "F-DQ 4x24VDC", "channel": "1" },
    { "tag": "robot_sls", "direction": "out", "module": "F-DQ 4x24VDC", "channel": "2" }
  ],
  "standard_io": ["robot_moving", "sel_auto", "sel_setup", "robot_home", "hs_timeout", "lamp_auto", "lamp_hs"]
}
"#
        .into(),
        pools: vec![
            ("press", vec!["\"th_l\"", "\"th_r\"", "\"guard_cl\"", "\"press_top\"", "#th_ok", "#guard_ok"]),
            ("robot", vec!["g:fence_a", "g:fence_b", "g:robot_moving", "l:fen_ok", "l:fen_dly"]),
            ("std", vec!["\"sel_auto\"", "\"sel_setup\"", "\"robot_home\"", "\"hs_timeout\""]),
        ],
        bypass: "\"Std2F\".hmi_bypass",
        hand: hands(),
        sanity: vec![
            ("SF-01", V::NotAffected, "identical copy: no change"),
            ("SF-02", V::NotAffected, "identical copy: no change"),
            ("SF-03", V::NotAffected, "identical copy: no change"),
        ],
        tasks: vec![
            "Main (program-cycle): Line (Line_DB)",
            "Cyc100 (cyclic): Handshake",
            "FOB_Press (cyclic): F-runtime group RTG_P, main block F_Press (SD)",
            "FOB_Robot (cyclic): F-runtime group RTG_R, main block F_Robot (SimaticML F_LAD)",
            "not called: F_RobotOld",
        ],
        seed: super::SEED2,
        rules: None,
    }
}
