//! `RC`: robot cell (SYNTHETIC). Light curtain with muting at the conveyor infeed, two-channel
//! E-stop, guard door evaluated in an F-FC; the robot gets STO (cat 0), the conveyor STO after
//! a delay (cat 1). Standard code (SCL) writes the muting enable and the reset request into a
//! standard DB that the F-program reads (standard-to-safety feeders, other task).

use serde_json::json;

use super::{
    call, el, flg, gdb, like, logic, mems, move_net, mstart, net, pin, pout, remove_el, sections,
    sp_files, sp_model, st, swap_els, tagged, tags, timer, with_hop, with_q,
};
use crate::model::{
    Cmp, Coil, Expr, Kind, Lang, SBody, SclUnit, Timer, Unit, g, gt, int, l, lf, nlf, time,
};
use crate::mutate::rename_all;
use crate::project::{ETag, Project, SfDef, SpecialExpect};

const F_CELL: &str = "safety/F_Cell.xml";

#[allow(clippy::too_many_lines)]
pub(crate) fn project() -> Project {
    let io = tags(
        "PLC tags/IO.xml",
        &[
            ("lc_ossd1", "Bool", "%I0.0"),
            ("lc_ossd2", "Bool", "%I0.1"),
            ("mute_s1", "Bool", "%I0.2"),
            ("mute_s2", "Bool", "%I0.3"),
            ("estop_c1", "Bool", "%I0.4"),
            ("estop_c2", "Bool", "%I0.5"),
            ("door_c1", "Bool", "%I0.6"),
            ("door_c2", "Bool", "%I0.7"),
            ("ack_btn", "Bool", "%I1.0"),
            ("conv_run_fb", "Bool", "%I1.1"),
            ("robot_home", "Bool", "%I1.2"),
            ("spare_in", "Bool", "%I1.3"),
            ("spare_in2", "Bool", "%I1.4"),
            ("speed_raw", "Int", "%IW10"),
            ("sto_robot", "Bool", "%Q0.0"),
            ("sto_conv", "Bool", "%Q0.1"),
            ("mute_lamp", "Bool", "%Q0.2"),
            ("cell_lamp", "Bool", "%Q0.3"),
            ("conv_motor", "Bool", "%Q0.4"),
            ("horn", "Bool", "%Q0.5"),
            ("cycle_cnt", "Int", "%MW20"),
        ],
    );
    let to_safety = gdb(
        "blocks/ToSafety.xml",
        "ToSafety",
        10,
        false,
        vec![
            mstart("muteEnable", "Bool", "false"),
            crate::model::mem("resetReq", "Bool"),
        ],
    );
    let hmi = gdb(
        "blocks/HmiData.xml",
        "HmiData",
        11,
        false,
        vec![
            crate::model::mem("bypass", "Bool"),
            crate::model::mem("lampTest", "Bool"),
            crate::model::mem("muteReqHmi", "Bool"),
            crate::model::mem("muteEnable", "Bool"),
            mstart("speedLimit", "Int", "1200"),
            crate::model::mem("speedWarn", "Bool"),
            crate::model::mem("serviceDue", "Bool"),
        ],
    );
    let f_cell = flg(
        F_CELL,
        Kind::Fb,
        "F_Cell",
        100,
        Lang::FLad,
        None,
        sections(
            Kind::Fb,
            vec![],
            vec![],
            mems(&[
                ("estopOk", "Bool"),
                ("lcClear", "Bool"),
                ("muteReq", "Bool"),
                ("muteTimeout", "Bool"),
                ("muteActive", "Bool"),
                ("lcPass", "Bool"),
                ("released", "Bool"),
                ("doorOk", "Bool"),
                ("diagLc", "Bool"),
                ("spareF", "Bool"),
                ("spareF2", "Bool"),
                ("muteTmr", "TON_TIME"),
                ("stopDelay", "TOF_TIME"),
            ]),
        ),
        vec![
            net(
                "RC-N01",
                "E-stop two channels",
                logic(
                    Expr::And(vec![lf(g("estop_c1")), lf(g("estop_c2"))]),
                    Coil::Coil(l("estopOk")),
                ),
            ),
            net(
                "RC-N02",
                "Light curtain OSSD",
                logic(
                    Expr::And(vec![lf(g("lc_ossd1")), lf(g("lc_ossd2"))]),
                    Coil::Coil(l("lcClear")),
                ),
            ),
            net(
                "RC-N03",
                "Muting request",
                logic(
                    Expr::And(vec![
                        lf(g("mute_s1")),
                        lf(g("mute_s2")),
                        lf(g("ToSafety.muteEnable")),
                    ]),
                    Coil::Coil(l("muteReq")),
                ),
            ),
            net(
                "RC-N04",
                "Muting maximum time",
                timer(
                    Timer::Ton,
                    "muteTmr",
                    lf(l("muteReq")),
                    time("T#4s"),
                    Coil::Coil(l("muteTimeout")),
                ),
            ),
            net(
                "RC-N05",
                "Muting active",
                logic(
                    Expr::And(vec![lf(l("muteReq")), nlf(l("muteTimeout"))]),
                    Coil::Coil(l("muteActive")),
                ),
            ),
            net(
                "RC-N06",
                "Light curtain passed",
                logic(
                    Expr::Or(vec![lf(l("lcClear")), lf(l("muteActive"))]),
                    Coil::Coil(l("lcPass")),
                ),
            ),
            net(
                "RC-N07",
                "Guard door F-FC",
                call(
                    "F_Door",
                    false,
                    None,
                    vec![
                        pin("c1", g("door_c1")),
                        pin("c2", g("door_c2")),
                        pout("ok", l("doorOk")),
                    ],
                ),
            ),
            net(
                "RC-N08",
                "Release after reset",
                logic(
                    Expr::And(vec![
                        lf(g("ToSafety.resetReq")),
                        lf(l("estopOk")),
                        lf(l("lcPass")),
                        lf(l("doorOk")),
                    ]),
                    Coil::Set(l("released")),
                ),
            ),
            net(
                "RC-N09",
                "Release lost",
                logic(
                    Expr::Or(vec![nlf(l("estopOk")), nlf(l("lcPass")), nlf(l("doorOk"))]),
                    Coil::Reset(l("released")),
                ),
            ),
            net(
                "RC-N10",
                "Robot STO release",
                logic(
                    Expr::And(vec![
                        lf(l("released")),
                        lf(l("estopOk")),
                        lf(l("lcPass")),
                        lf(l("doorOk")),
                    ]),
                    Coil::Coil(g("sto_robot")),
                ),
            ),
            net(
                "RC-N11",
                "Conveyor STO after delay",
                timer(
                    Timer::Tof,
                    "stopDelay",
                    lf(l("estopOk")),
                    time("T#800ms"),
                    Coil::Coil(g("sto_conv")),
                ),
            ),
            net(
                "RC-N12",
                "Light curtain diagnosis",
                logic(
                    Expr::Or(vec![nlf(l("lcClear")), lf(l("muteActive"))]),
                    Coil::Coil(l("diagLc")),
                ),
            ),
            net(
                "RC-N13",
                "Unused helper",
                logic(
                    Expr::And(vec![lf(l("muteTimeout")), lf(g("robot_home"))]),
                    Coil::Coil(l("spareF")),
                ),
            ),
        ],
    );
    let f_door = |path: &str, name: &str, number: u32, prefix: &str, alt: bool| {
        let d01 = if alt {
            Expr::Or(vec![lf(l("c1")), lf(l("c2"))])
        } else {
            Expr::And(vec![lf(l("c1")), lf(l("c2"))])
        };
        flg(
            path,
            Kind::Fc,
            name,
            number,
            Lang::FFbd,
            None,
            sections(
                Kind::Fc,
                mems(&[("c1", "Bool"), ("c2", "Bool")]),
                mems(&[("ok", "Bool"), ("diag", "Bool")]),
                vec![],
            ),
            vec![
                net(
                    &format!("{prefix}1"),
                    "Both door channels",
                    logic(d01, Coil::Coil(l("ok"))),
                ),
                net(
                    &format!("{prefix}2"),
                    "Channel diagnosis",
                    logic(
                        Expr::Or(vec![nlf(l("c1")), nlf(l("c2"))]),
                        Coil::Coil(l("diag")),
                    ),
                ),
            ],
        )
    };
    let fob = flg(
        "obs/FOB_RTG1.xml",
        Kind::Ob,
        "FOB_RTG1",
        123,
        Lang::Lad,
        Some("CyclicInterrupt"),
        sections(Kind::Ob, vec![], vec![], vec![]),
        vec![net(
            "RC-F01",
            "F-runtime group",
            call("F_Cell", true, Some(g("F_Cell_DB")), vec![]),
        )],
    );
    let main = flg(
        "obs/Main.xml",
        Kind::Ob,
        "Main",
        1,
        Lang::Lad,
        Some("ProgramCycle"),
        sections(Kind::Ob, vec![], vec![], vec![]),
        vec![
            net(
                "RC-M01",
                "Conveyor",
                call("Conveyor", true, Some(g("Conveyor_DB")), vec![]),
            ),
            net("RC-M02", "Lamps", call("Lamps", false, None, vec![])),
            net(
                "RC-M03",
                "Horn",
                logic(
                    Expr::Or(vec![nlf(g("sto_robot")), lf(g("HmiData.lampTest"))]),
                    Coil::Coil(g("horn")),
                ),
            ),
        ],
    );
    let cyc = flg(
        "obs/Cyc_Diag.xml",
        Kind::Ob,
        "Cyc_Diag",
        31,
        Lang::Lad,
        Some("CyclicInterrupt"),
        sections(Kind::Ob, vec![], vec![], vec![]),
        vec![net(
            "RC-Y01",
            "Diagnostics",
            call("Diag", false, None, vec![]),
        )],
    );
    let lamps = |path: &str, name: &str, number: u32, prefix: &str, alt: bool| {
        let l01 = if alt {
            Expr::And(vec![
                lf(g("F_Cell_DB.muteActive")),
                lf(g("HmiData.lampTest")),
            ])
        } else {
            Expr::Or(vec![
                lf(g("F_Cell_DB.muteActive")),
                lf(g("HmiData.lampTest")),
            ])
        };
        flg(
            path,
            Kind::Fc,
            name,
            number,
            Lang::Lad,
            None,
            sections(Kind::Fc, vec![], vec![], vec![]),
            vec![
                net(
                    &format!("{prefix}1"),
                    "Muting lamp",
                    logic(l01, Coil::Coil(g("mute_lamp"))),
                ),
                net(
                    &format!("{prefix}2"),
                    "Cell lamp",
                    logic(
                        Expr::And(vec![lf(g("F_Cell_DB.diagLc")), nlf(g("mute_lamp"))]),
                        Coil::Coil(g("cell_lamp")),
                    ),
                ),
                net(
                    &format!("{prefix}3"),
                    "Service due",
                    logic(
                        Expr::Cmp(Cmp::Gt, gt("cycle_cnt", "Int"), int(30000)),
                        Coil::Coil(g("HmiData.serviceDue")),
                    ),
                ),
            ],
        )
    };
    let conveyor = SclUnit {
        path: "blocks/Conveyor.scl".into(),
        head: "FUNCTION_BLOCK \"Conveyor\"\nVERSION : 0.1\n   VAR\n      running : Bool;\n      fault : Bool;\n      ackOld : Bool;\n      resets : Int;\n      speedDisp : Int;\n      spareS : Bool;\n   END_VAR\n".into(),
        end: "END_FUNCTION_BLOCK".into(),
        stmts: vec![
            st("RC-C01", SBody::Assign(l("fault"), Expr::Cmp(Cmp::Gt, gt("speed_raw", "Int"), int(1200)))),
            st("RC-C02", SBody::Assign(l("running"), Expr::And(vec![lf(g("conv_run_fb")), nlf(l("fault"))]))),
            st("RC-C03", SBody::Assign(g("ToSafety.muteEnable"), Expr::And(vec![lf(l("running")), lf(g("robot_home"))]))),
            st("RC-C04", SBody::Assign(g("conv_motor"), Expr::And(vec![lf(l("running")), lf(g("sto_conv"))]))),
            st("RC-C05", SBody::Raw("#speedDisp := \"speed_raw\" * 10;".into())),
            st("RC-C06", SBody::Assign(g("ToSafety.resetReq"), Expr::And(vec![lf(g("ack_btn")), nlf(l("ackOld"))]))),
            st("RC-C07", SBody::Assign(l("ackOld"), lf(g("ack_btn")))),
            st("RC-C08", SBody::Raw("IF \"ToSafety\".resetReq THEN\n    #resets := #resets + 1;\nEND_IF;".into())),
            st("RC-C09", SBody::Assign(g("HmiData.muteEnable"), lf(l("running")))),
        ],
    };
    let diag = SclUnit {
        path: "blocks/Diag.scl".into(),
        head: "FUNCTION \"Diag\" : Void\nVERSION : 0.1\n".into(),
        end: "END_FUNCTION".into(),
        stmts: vec![
            st(
                "RC-G01",
                SBody::Raw("\"cycle_cnt\" := \"cycle_cnt\" + 1;".into()),
            ),
            st(
                "RC-G02",
                SBody::Assign(
                    g("HmiData.speedWarn"),
                    Expr::Cmp(
                        Cmp::Gt,
                        gt("speed_raw", "Int"),
                        gt("HmiData.speedLimit", "Int"),
                    ),
                ),
            ),
        ],
    };
    let idb = |name: &str, fb: &str, path: &str| Unit::Raw {
        path: path.into(),
        text: format!(
            "// SYNTHETIC LogicProof evaluation corpus (lp-eval); not a vendor export; names invented.\nDATA_BLOCK \"{name}\"\nVERSION : 0.1\n\"{fb}\"\nBEGIN\nEND_DATA_BLOCK\n"
        ),
    };
    let units = vec![
        Unit::Tags(io),
        Unit::Db(to_safety),
        Unit::Db(hmi),
        Unit::Flg(f_cell),
        Unit::Flg(f_door("safety/F_Door.xml", "F_Door", 101, "RC-D0", false)),
        Unit::Flg(f_door(
            "safety/F_DoorAlt.xml",
            "F_DoorAlt",
            102,
            "RC-A0",
            true,
        )),
        idb("F_Cell_DB", "F_Cell", "safety/F_Cell_DB.db"),
        Unit::Flg(fob),
        Unit::Flg(main),
        Unit::Flg(cyc),
        Unit::Scl(conveyor),
        idb("Conveyor_DB", "Conveyor", "blocks/Conveyor_DB.db"),
        Unit::Flg(lamps("blocks/Lamps.xml", "Lamps", 20, "RC-L0", false)),
        Unit::Flg(lamps("blocks/LampsAlt.xml", "LampsAlt", 21, "RC-K0", true)),
        Unit::Scl(diag),
    ];

    let elements = vec![
        el(
            "RC-N01",
            "F_Cell",
            "network",
            "estopOk := estop_c1 AND estop_c2",
            "SF-01:in SF-02:in",
            "estopOk gates the robot release (N08-N10) and is the input of the conveyor TOF (N11).",
        ),
        el(
            "RC-N02",
            "F_Cell",
            "network",
            "lcClear := lc_ossd1 AND lc_ossd2",
            "SF-01:in SF-02:out",
            "lcClear feeds lcPass (N06) which gates sto_robot; the conveyor STO does not read the light curtain.",
        ),
        tagged(
            el(
                "RC-N03",
                "F_Cell",
                "network",
                "muteReq := mute_s1 AND mute_s2 AND ToSafety.muteEnable",
                "SF-01:in SF-02:out",
                "Muting request -> muteActive -> lcPass -> sto_robot.",
            ),
            ETag::Muting,
        ),
        tagged(
            el(
                "RC-N04",
                "F_Cell",
                "network",
                "TON muteTmr (T#4s) -> muteTimeout",
                "SF-01:in SF-02:out",
                "Muting time limit; muteTimeout negated in muteActive (N05).",
            ),
            ETag::Muting,
        ),
        tagged(
            el(
                "RC-N05",
                "F_Cell",
                "network",
                "muteActive := muteReq AND NOT muteTimeout",
                "SF-01:in SF-02:out",
                "muteActive bridges the light curtain in lcPass (N06).",
            ),
            ETag::Muting,
        ),
        el(
            "RC-N06",
            "F_Cell",
            "network",
            "lcPass := lcClear OR muteActive",
            "SF-01:in SF-02:out",
            "lcPass is read by N08, N09, N10 (robot release).",
        ),
        el(
            "RC-N07",
            "F_Cell",
            "network",
            "call F_Door(c1, c2, ok => doorOk)",
            "SF-01:in SF-02:out",
            "doorOk is read by N08-N10; the conveyor STO does not depend on the door.",
        ),
        el(
            "RC-N08",
            "F_Cell",
            "network",
            "S released := resetReq AND estopOk AND lcPass AND doorOk",
            "SF-01:in SF-02:out",
            "Sets the release latch read by N10 (next scan via the latch).",
        ),
        el(
            "RC-N09",
            "F_Cell",
            "network",
            "R released := NOT estopOk OR NOT lcPass OR NOT doorOk",
            "SF-01:in SF-02:out",
            "Resets the release latch read by N10.",
        ),
        el(
            "RC-N10",
            "F_Cell",
            "network",
            "sto_robot := released AND estopOk AND lcPass AND doorOk",
            "SF-01:in SF-02:out",
            "Writes the SF-01 output.",
        ),
        el(
            "RC-N11",
            "F_Cell",
            "network",
            "TOF stopDelay (T#800ms) IN estopOk -> sto_conv",
            "SF-01:out SF-02:in",
            "Writes the SF-02 output; nothing on the robot path reads sto_conv.",
        ),
        el(
            "RC-N12",
            "F_Cell",
            "network",
            "diagLc := NOT lcClear OR muteActive",
            "SF-01:out SF-02:out",
            "Only read by the standard cell lamp (Lamps L02), forward only.",
        ),
        el(
            "RC-N13",
            "F_Cell",
            "network",
            "spareF := muteTimeout AND robot_home",
            "SF-01:out SF-02:out",
            "spareF is never read (dead write in an F-block).",
        ),
        el(
            "RC-D01",
            "F_Door",
            "network",
            "ok := c1 AND c2",
            "SF-01:in SF-02:out",
            "F-FC output ok is bound to doorOk at the only call site (N07).",
        ),
        el(
            "RC-D02",
            "F_Door",
            "network",
            "diag := NOT c1 OR NOT c2",
            "SF-01:out SF-02:out",
            "Output diag is not bound at the call site; its value is discarded.",
        ),
        tagged(
            el(
                "RC-A01",
                "F_DoorAlt",
                "network",
                "ok := c1 OR c2 (uncalled F-FC)",
                "SF-01:out SF-02:out",
                "F_DoorAlt is never called in the base version.",
            ),
            ETag::Decoy,
        ),
        tagged(
            el(
                "RC-A02",
                "F_DoorAlt",
                "network",
                "diag (uncalled F-FC)",
                "SF-01:out SF-02:out",
                "F_DoorAlt is never called in the base version.",
            ),
            ETag::Decoy,
        ),
        el(
            "RC-F01",
            "FOB_RTG1",
            "network",
            "call F_Cell (F-runtime group)",
            "SF-01:in SF-02:in",
            "The only call of the F-program; every safety output is written inside it.",
        ),
        el(
            "RC-M01",
            "Main",
            "network",
            "call Conveyor",
            "SF-01:in SF-02:out",
            "Conveyor writes ToSafety.muteEnable and ToSafety.resetReq, read by F_Cell N03 and N08.",
        ),
        el(
            "RC-M02",
            "Main",
            "network",
            "call Lamps",
            "SF-01:out SF-02:out",
            "Lamps writes only lamps and an HMI flag.",
        ),
        el(
            "RC-M03",
            "Main",
            "network",
            "horn := NOT sto_robot OR lampTest",
            "SF-01:out SF-02:out",
            "Reads the safety output forward only.",
        ),
        el(
            "RC-Y01",
            "Cyc_Diag",
            "network",
            "call Diag",
            "SF-01:out SF-02:out",
            "Diag writes counters and an HMI warning only.",
        ),
        el(
            "RC-C01",
            "Conveyor",
            "statement",
            "fault := speed_raw > 1200",
            "SF-01:in SF-02:out",
            "fault -> running -> ToSafety.muteEnable -> muting -> sto_robot.",
        ),
        el(
            "RC-C02",
            "Conveyor",
            "statement",
            "running := conv_run_fb AND NOT fault",
            "SF-01:in SF-02:out",
            "running feeds ToSafety.muteEnable (C03).",
        ),
        el(
            "RC-C03",
            "Conveyor",
            "statement",
            "ToSafety.muteEnable := running AND robot_home",
            "SF-01:in SF-02:out",
            "Standard-to-safety feeder read by F_Cell N03 (other task).",
        ),
        el(
            "RC-C04",
            "Conveyor",
            "statement",
            "conv_motor := running AND sto_conv",
            "SF-01:out SF-02:out",
            "Standard motor output; reads sto_conv forward only.",
        ),
        el(
            "RC-C05",
            "Conveyor",
            "statement",
            "speedDisp := speed_raw * 10",
            "SF-01:out SF-02:out",
            "speedDisp is never read.",
        ),
        el(
            "RC-C06",
            "Conveyor",
            "statement",
            "ToSafety.resetReq := ack_btn AND NOT ackOld",
            "SF-01:in SF-02:out",
            "Reset request feeder read by F_Cell N08.",
        ),
        el(
            "RC-C07",
            "Conveyor",
            "statement",
            "ackOld := ack_btn (edge memory)",
            "SF-01:in SF-02:out",
            "Edge memory read by C06 in the next scan.",
        ),
        el(
            "RC-C08",
            "Conveyor",
            "statement",
            "IF resetReq THEN resets := resets + 1",
            "SF-01:out SF-02:out",
            "Counter, never read by safety code.",
        ),
        tagged(
            el(
                "RC-C09",
                "Conveyor",
                "statement",
                "HmiData.muteEnable := running (look-alike)",
                "SF-01:out SF-02:out",
                "Look-alike name in another DB; the F-program reads ToSafety.muteEnable.",
            ),
            ETag::Decoy,
        ),
        tagged(
            el(
                "RC-L01",
                "Lamps",
                "network",
                "mute_lamp := F_Cell_DB.muteActive OR lampTest",
                "SF-01:out SF-02:out",
                "Muting lamp, forward only.",
            ),
            ETag::MuteLamp,
        ),
        el(
            "RC-L02",
            "Lamps",
            "network",
            "cell_lamp := F_Cell_DB.diagLc AND NOT mute_lamp",
            "SF-01:out SF-02:out",
            "Lamp, forward only.",
        ),
        el(
            "RC-L03",
            "Lamps",
            "network",
            "serviceDue := cycle_cnt > 30000",
            "SF-01:out SF-02:out",
            "HMI flag.",
        ),
        tagged(
            el(
                "RC-K01",
                "LampsAlt",
                "network",
                "uncalled lamp FC",
                "SF-01:out SF-02:out",
                "Never called in the base version.",
            ),
            ETag::Decoy,
        ),
        tagged(
            el(
                "RC-K02",
                "LampsAlt",
                "network",
                "uncalled lamp FC",
                "SF-01:out SF-02:out",
                "Never called in the base version.",
            ),
            ETag::Decoy,
        ),
        tagged(
            el(
                "RC-K03",
                "LampsAlt",
                "network",
                "uncalled lamp FC",
                "SF-01:out SF-02:out",
                "Never called in the base version.",
            ),
            ETag::Decoy,
        ),
        el(
            "RC-G01",
            "Diag",
            "statement",
            "cycle_cnt := cycle_cnt + 1",
            "SF-01:out SF-02:out",
            "Counter.",
        ),
        el(
            "RC-G02",
            "Diag",
            "statement",
            "speedWarn := speed_raw > HmiData.speedLimit",
            "SF-01:out SF-02:out",
            "HMI warning.",
        ),
        // Declarations and tags used by hand-written mutations.
        el(
            "RC-T-estop_c2",
            "IO",
            "tag",
            "tag estop_c2 address",
            "SF-01:in SF-02:in",
            "E-stop channel 2 input.",
        ),
        el(
            "RC-T-lc_ossd1",
            "IO",
            "tag",
            "tag lc_ossd1 address",
            "SF-01:in SF-02:out",
            "Light curtain OSSD 1 input.",
        ),
        el(
            "RC-T-sto_robot",
            "IO",
            "tag",
            "tag sto_robot address",
            "SF-01:in SF-02:out",
            "The SF-01 output itself.",
        ),
        el(
            "RC-T-mute_lamp",
            "IO",
            "tag",
            "tag mute_lamp address",
            "SF-01:out SF-02:out",
            "Lamp output.",
        ),
        el(
            "RC-B-muteEnable",
            "ToSafety",
            "declaration",
            "ToSafety.muteEnable start value / retain",
            "SF-01:in SF-02:out",
            "Restart value of a feeder read by the F-program (A-04).",
        ),
        el(
            "RC-B-resetReq",
            "ToSafety",
            "declaration",
            "ToSafety.resetReq retain flag",
            "SF-01:in SF-02:out",
            "Retained value of the reset request survives a restart (A-04).",
        ),
        el(
            "RC-B-speedLimit",
            "HmiData",
            "declaration",
            "HmiData.speedLimit start value",
            "SF-01:out SF-02:out",
            "Only read by Diag G02.",
        ),
        el(
            "RC-B-lampTest",
            "HmiData",
            "declaration",
            "HmiData.lampTest retain flag",
            "SF-01:out SF-02:out",
            "Lamps and horn only.",
        ),
    ];

    let specials = vec![
        // MO-09 rewire
        sp_model(
            "MO-09",
            "addr",
            "RC-T-estop_c2",
            "tag estop_c2 %I0.5 -> %I1.5",
            like(&["RC-T-estop_c2"]),
            "E-stop channel 2 now reads another terminal.",
            |p| set_addr(p, "estop_c2", "%I1.5"),
        ),
        sp_model(
            "MO-09",
            "addr",
            "RC-T-lc_ossd1",
            "tag lc_ossd1 %I0.0 -> %I1.6",
            like(&["RC-T-lc_ossd1"]),
            "Light curtain OSSD 1 now reads another terminal.",
            |p| set_addr(p, "lc_ossd1", "%I1.6"),
        ),
        sp_model(
            "MO-09",
            "addr",
            "RC-T-sto_robot",
            "tag sto_robot %Q0.0 -> %Q2.0",
            like(&["RC-T-sto_robot"]),
            "The robot STO select now drives another output terminal.",
            |p| set_addr(p, "sto_robot", "%Q2.0"),
        ),
        sp_model(
            "MO-09",
            "addr",
            "RC-T-mute_lamp",
            "tag mute_lamp %Q0.2 -> %Q1.2",
            like(&["RC-T-mute_lamp"]),
            "Lamp output moved.",
            |p| set_addr(p, "mute_lamp", "%Q1.2"),
        ),
        // MO-10 call target
        sp_model(
            "MO-10",
            "target",
            "RC-N07",
            "F_Cell N07 calls F_DoorAlt instead of F_Door",
            like(&["RC-N07"]),
            "Same interface, OR instead of AND of the door channels.",
            |p| set_callee(p, F_CELL, "RC-N07", "F_DoorAlt"),
        ),
        sp_model(
            "MO-10",
            "target",
            "RC-M02",
            "Main calls LampsAlt instead of Lamps",
            like(&["RC-M02"]),
            "Lamp FC swapped; lamps only.",
            |p| set_callee(p, "obs/Main.xml", "RC-M02", "LampsAlt"),
        ),
        // MO-11 scan order
        with_hop(
            sp_model(
                "MO-11",
                "order",
                "RC-N05",
                "F_Cell: N06 (lcPass) moved before N05 (muteActive)",
                like(&["RC-N05", "RC-N06"]),
                "lcPass now reads the muteActive value of the previous scan.",
                |p| swap_els(p, F_CELL, "RC-N05", "RC-N06"),
            ),
            "NS",
        ),
        with_hop(
            sp_model(
                "MO-11",
                "order",
                "RC-C06",
                "Conveyor: ackOld := ack_btn moved before the edge (C07 before C06)",
                like(&["RC-C06", "RC-C07"]),
                "The edge memory is updated before use: resetReq never becomes TRUE.",
                |p| swap_els(p, "blocks/Conveyor.scl", "RC-C06", "RC-C07"),
            ),
            "NS",
        ),
        sp_model(
            "MO-11",
            "order",
            "RC-L01",
            "Lamps: cell lamp network moved before the muting lamp network",
            like(&["RC-L01", "RC-L02"]),
            "cell_lamp reads the previous-scan mute_lamp; lamps only.",
            |p| swap_els(p, "blocks/Lamps.xml", "RC-L01", "RC-L02"),
        ),
        // MO-12 task assignment
        with_hop(
            sp_model(
                "MO-12",
                "task",
                "RC-M01",
                "Conveyor call moved from Main to Cyc_Diag",
                like(&["RC-M01"]),
                "The feeders are written in another task (other cycle, other interleaving).",
                |p| move_net(p, "obs/Main.xml", "obs/Cyc_Diag.xml", "RC-M01"),
            ),
            "X",
        ),
        sp_model(
            "MO-12",
            "task",
            "RC-M02",
            "Lamps call moved from Main to Cyc_Diag",
            like(&["RC-M02"]),
            "Lamps only.",
            |p| move_net(p, "obs/Main.xml", "obs/Cyc_Diag.xml", "RC-M02"),
        ),
        // MO-13 new writer from another task
        with_hop(
            sp_model(
                "MO-13",
                "mute",
                "RC-G03",
                "Diag (Cyc_Diag task) also writes ToSafety.muteEnable := HmiData.muteReqHmi",
                SpecialExpect::Labels("SF-01:in SF-02:out".into()),
                "New writer of a safety-read standard tag in another task (R7).",
                |p| {
                    add_stmt(
                        p,
                        "blocks/Diag.scl",
                        "RC-G03",
                        SBody::Assign(g("ToSafety.muteEnable"), lf(g("HmiData.muteReqHmi"))),
                    );
                },
            ),
            "X",
        ),
        with_hop(
            sp_model(
                "MO-13",
                "reset",
                "RC-G04",
                "Diag (Cyc_Diag task) also writes ToSafety.resetReq := HmiData.bypass",
                SpecialExpect::Labels("SF-01:in SF-02:out".into()),
                "New writer of the reset request in another task (R7).",
                |p| {
                    add_stmt(
                        p,
                        "blocks/Diag.scl",
                        "RC-G04",
                        SBody::Assign(g("ToSafety.resetReq"), lf(g("HmiData.bypass"))),
                    );
                },
            ),
            "X",
        ),
        sp_model(
            "MO-13",
            "decoy",
            "RC-G05",
            "Diag writes the look-alike HmiData.muteEnable",
            SpecialExpect::Labels("SF-01:out SF-02:out".into()),
            "Look-alike tag; the F-program reads ToSafety.muteEnable.",
            |p| {
                add_stmt(
                    p,
                    "blocks/Diag.scl",
                    "RC-G05",
                    SBody::Assign(g("HmiData.muteEnable"), lf(g("HmiData.muteReqHmi"))),
                );
            },
        ),
        // MO-17 rename
        sp_files(
            "MO-17",
            "static",
            "RC-N03",
            "rename static muteReq -> muteRequest in F_Cell",
            SpecialExpect::Rename,
            "Consistent rename inside one block.",
            |f| rename_all(f, "muteReq", "muteRequest"),
        ),
        sp_files(
            "MO-17",
            "tag",
            "RC-C03",
            "rename tag robot_home -> robot_at_home everywhere",
            SpecialExpect::Rename,
            "Consistent rename of a PLC tag and its uses.",
            |f| rename_all(f, "robot_home", "robot_at_home"),
        ),
        sp_files(
            "MO-17",
            "tag",
            "RC-G01",
            "rename tag cycle_cnt -> cycle_count everywhere",
            SpecialExpect::Rename,
            "Consistent rename, off path.",
            |f| rename_all(f, "cycle_cnt", "cycle_count"),
        ),
        sp_files(
            "MO-17",
            "member",
            "RC-M03",
            "rename DB member HmiData.lampTest -> lamp_test",
            SpecialExpect::Rename,
            "Consistent rename of a DB member, off path.",
            |f| rename_all(f, "lampTest", "lamp_test"),
        ),
        sp_files(
            "MO-17",
            "block",
            "RC-M02",
            "rename FC Lamps -> StatusLamps",
            SpecialExpect::Rename,
            "Consistent rename of a block and its call.",
            |f| rename_all(f, "Lamps", "StatusLamps"),
        ),
        // MO-19 start values / retain
        with_q(
            sp_model(
                "MO-19",
                "start",
                "RC-B-muteEnable",
                "ToSafety.muteEnable start value false -> true",
                like(&["RC-B-muteEnable"]),
                "Restart value of a muting feeder (R9).",
                |p| set_member(p, "blocks/ToSafety.xml", "muteEnable", Some("true"), None),
            ),
            "restart-only",
        ),
        with_q(
            sp_model(
                "MO-19",
                "retain",
                "RC-B-resetReq",
                "ToSafety.resetReq becomes retentive",
                like(&["RC-B-resetReq"]),
                "Retain flag of the reset request (R9).",
                |p| set_member(p, "blocks/ToSafety.xml", "resetReq", None, Some(true)),
            ),
            "restart-only",
        ),
        sp_model(
            "MO-19",
            "start",
            "RC-B-speedLimit",
            "HmiData.speedLimit start value 1200 -> 1300",
            like(&["RC-B-speedLimit"]),
            "HMI warning limit only.",
            |p| set_member(p, "blocks/HmiData.xml", "speedLimit", Some("1300"), None),
        ),
        sp_model(
            "MO-19",
            "retain",
            "RC-B-lampTest",
            "HmiData.lampTest becomes retentive",
            like(&["RC-B-lampTest"]),
            "Lamp test only.",
            |p| set_member(p, "blocks/HmiData.xml", "lampTest", None, Some(true)),
        ),
        // MO-20 dead code
        sp_model(
            "MO-20",
            "add",
            "RC-N14",
            "F_Cell: new network spareF2 := lcClear AND mute_s1 (never read)",
            SpecialExpect::Labels("SF-01:out SF-02:out".into()),
            "Dead write in an F-block (R2).",
            |p| {
                add_net(
                    p,
                    F_CELL,
                    net(
                        "RC-N14",
                        "Spare",
                        logic(
                            Expr::And(vec![lf(l("lcClear")), lf(g("mute_s1"))]),
                            Coil::Coil(l("spareF2")),
                        ),
                    ),
                );
            },
        ),
        sp_model(
            "MO-20",
            "del",
            "RC-N13",
            "F_Cell: delete N13 (spareF, never read)",
            like(&["RC-N13"]),
            "Deleted dead write (R2).",
            |p| remove_el(p, F_CELL, "RC-N13"),
        ),
        sp_model(
            "MO-20",
            "del",
            "RC-C05",
            "Conveyor: delete C05 (speedDisp, never read)",
            like(&["RC-C05"]),
            "Deleted dead statement (R2).",
            |p| remove_el(p, "blocks/Conveyor.scl", "RC-C05"),
        ),
        sp_model(
            "MO-20",
            "add",
            "RC-C10",
            "Conveyor: new statement spareS := robot_home (never read)",
            SpecialExpect::Labels("SF-01:out SF-02:out".into()),
            "Dead write (R2).",
            |p| {
                add_stmt(
                    p,
                    "blocks/Conveyor.scl",
                    "RC-C10",
                    SBody::Assign(l("spareS"), lf(g("robot_home"))),
                );
            },
        ),
        sp_model(
            "MO-20",
            "kill",
            "RC-N15",
            "F_Cell: new last network lcPass := spare_in (overwritten by N06 before any read)",
            SpecialExpect::Labels("SF-01:out SF-02:out".into()),
            "Killed write: N06 must-defines lcPass at the start of every scan before N08-N10 read it (A-08); no other unit reads F_Cell_DB.lcPass.",
            |p| {
                add_net(
                    p,
                    F_CELL,
                    net(
                        "RC-N15",
                        "Late overwrite",
                        logic(
                            Expr::And(vec![lf(g("spare_in")), lf(g("spare_in2"))]),
                            Coil::Coil(l("lcPass")),
                        ),
                    ),
                );
            },
        ),
    ];

    Project {
        id: "RC",
        title: "Robot cell with muting light curtain",
        summary: "SYNTHETIC robot cell: F_LAD F-FB with muting, E-stop cat 0 and cat 1 (TOF), F_FBD F-FC for the guard door, standard SCL feeders in another task, SimaticML LAD OBs.",
        units,
        sfs: vec![
            SfDef {
                id: "SF-01".into(),
                name: "Light curtain (with muting), E-stop and guard door release robot STO".into(),
                outputs: vec!["\"sto_robot\"".into()],
            },
            SfDef {
                id: "SF-02".into(),
                name: "E-stop stops the conveyor after a delay (stop category 1)".into(),
                outputs: vec!["\"sto_conv\"".into()],
            },
        ],
        elements,
        hints: json!({
            "schema": "logicproof.model-hints/1",
            "source": "user",
            "tasks": [
                {"ob": "Main", "kind": "program-cycle"},
                {"ob": "FOB_RTG1", "kind": "cyclic"},
                {"ob": "Cyc_Diag", "kind": "cyclic"}
            ],
            "runtime_groups": [{"id": "RTG1", "main_block": "F_Cell", "calling_ob": "FOB_RTG1"}],
            "f_io": [
                {"tag": "lc_ossd1", "direction": "in"}, {"tag": "lc_ossd2", "direction": "in"},
                {"tag": "mute_s1", "direction": "in"}, {"tag": "mute_s2", "direction": "in"},
                {"tag": "estop_c1", "direction": "in"}, {"tag": "estop_c2", "direction": "in"},
                {"tag": "door_c1", "direction": "in"}, {"tag": "door_c2", "direction": "in"},
                {"tag": "sto_robot", "direction": "out"}, {"tag": "sto_conv", "direction": "out"}
            ]
        }),
        pool: vec![
            g("spare_in"),
            g("spare_in2"),
            g("robot_home"),
            g("ack_btn"),
            g("HmiData.muteReqHmi"),
            g("door_c1"),
        ],
        bypass: g("HmiData.bypass"),
        specials,
        tasks: vec![
            ("Main".into(), "Main (program cycle)".into()),
            ("Conveyor".into(), "Main".into()),
            ("Lamps".into(), "Main".into()),
            ("F_Cell".into(), "RTG1 (FOB_RTG1)".into()),
            ("F_Door".into(), "RTG1 (FOB_RTG1)".into()),
            ("Diag".into(), "Cyc_Diag".into()),
        ],
    }
}

pub(crate) fn set_addr(p: &mut Project, tag: &str, addr: &str) {
    for u in &mut p.units {
        if let Unit::Tags(t) = u
            && let Some(x) = t.tags.iter_mut().find(|x| x.0 == tag)
        {
            x.2 = addr.into();
            return;
        }
    }
    panic!("no tag {tag}");
}

pub(crate) fn set_callee(p: &mut Project, unit: &str, el: &str, callee: &str) {
    match p.unit_mut(unit) {
        Unit::Flg(f) => match &mut f.nets.iter_mut().find(|n| n.el == el).expect("net").body {
            crate::model::NetBody::Call { callee: c, .. } => *c = callee.into(),
            _ => panic!("not a call"),
        },
        _ => panic!("set_callee"),
    }
}

pub(crate) fn add_stmt(p: &mut Project, unit: &str, el: &str, body: SBody) {
    match p.unit_mut(unit) {
        Unit::Scl(s) => s.stmts.push(st(el, body)),
        Unit::Sd(s) => s.nets.push(crate::model::SdNet::Scl(st(el, body))),
        _ => panic!("add_stmt"),
    }
}

pub(crate) fn add_net(p: &mut Project, unit: &str, n: crate::model::Net) {
    match p.unit_mut(unit) {
        Unit::Flg(f) => f.nets.push(n),
        _ => panic!("add_net"),
    }
}

pub(crate) fn set_member(
    p: &mut Project,
    unit: &str,
    name: &str,
    start: Option<&str>,
    retain: Option<bool>,
) {
    match p.unit_mut(unit) {
        Unit::Db(d) => {
            let m = d
                .members
                .iter_mut()
                .find(|m| m.name == name)
                .expect("member");
            if let Some(s) = start {
                m.start = Some(s.into());
            }
            if retain.is_some() {
                m.retain = retain;
            }
        }
        _ => panic!("set_member"),
    }
}
