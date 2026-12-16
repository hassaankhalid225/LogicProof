//! `PK`: packaging station (SYNTHETIC), written as SIMATIC SD text. A manual stamping station
//! with two-hand control (NO+NC contact per hand, 500 ms simultaneity, re-arm after release;
//! own logic, `TWO_H_EN` not used because its pins are UNVERIFIED) and an infeed conveyor whose
//! STO depends on E-stop, a side guard and three standard feeders (one through a provisional SD
//! LAD network, one written in a fast cyclic task, one array element written with a variable
//! index).

use serde_json::json;

use super::{
    el, like, remove_el, sp_files, sp_model, st, swap_els, tagged, tags, with_hop, with_q,
};
use crate::corpus::rc::add_stmt;
use crate::model::{Expr, SBody, SdNet, SdUnit, Unit, g, l, lf, nlf, time};
use crate::mutate::rename_all;
use crate::project::{ETag, Project, SfDef, SpecialExpect};

const HDR: &str =
    "// SYNTHETIC LogicProof evaluation corpus (lp-eval); not a vendor export; names invented.\n";

fn two_hand(path: &str, name: &str, prefix: &str, preset: &str, title_id: &str) -> SdUnit {
    let id = |n: u32| format!("{prefix}{n:02}");
    SdUnit {
        path: path.into(),
        head: format!(
            "{{ S7_Optimized := \"TRUE\"; S7_PreferredLanguage := \"SCL\"; S7_Safety := \"TRUE\"; S7_BlockTitle := \"{title_id}\" }}\nFUNCTION_BLOCK \"{name}\"\n    VAR_INPUT\n        enable : Bool;\n    END_VAR\n    VAR\n        bothPressed : Bool;\n        nonePressed : Bool;\n        anyPressed : Bool;\n        rearmed : Bool;\n        cycleOn : Bool;\n        strokes : Int;\n        spare : Bool;\n        syncTmr : TON_TIME;\n    END_VAR\n"
        ),
        end: "END_FUNCTION_BLOCK".into(),
        nets: vec![
            SdNet::Scl(st(
                &id(1),
                SBody::Assign(
                    l("bothPressed"),
                    Expr::And(vec![
                        lf(g("th_l_no")),
                        nlf(g("th_l_nc")),
                        lf(g("th_r_no")),
                        nlf(g("th_r_nc")),
                    ]),
                ),
            )),
            SdNet::Scl(st(
                &id(2),
                SBody::Assign(
                    l("nonePressed"),
                    Expr::And(vec![
                        nlf(g("th_l_no")),
                        lf(g("th_l_nc")),
                        nlf(g("th_r_no")),
                        lf(g("th_r_nc")),
                    ]),
                ),
            )),
            SdNet::Scl(st(
                &id(3),
                SBody::Assign(
                    l("anyPressed"),
                    Expr::Or(vec![lf(g("th_l_no")), lf(g("th_r_no"))]),
                ),
            )),
            SdNet::Scl(st(
                &id(4),
                SBody::Timer {
                    inst: "syncTmr".into(),
                    input: lf(l("anyPressed")),
                    pt: time(preset),
                },
            )),
            SdNet::Scl(st(
                &id(5),
                SBody::Latch {
                    cond: lf(l("nonePressed")),
                    sets: vec![(l("rearmed"), true)],
                },
            )),
            SdNet::Scl(st(
                &id(6),
                SBody::Latch {
                    cond: Expr::And(vec![
                        lf(l("bothPressed")),
                        lf(l("rearmed")),
                        nlf(l("syncTmr.Q")),
                    ]),
                    sets: vec![(l("cycleOn"), true), (l("rearmed"), false)],
                },
            )),
            SdNet::Scl(st(
                &id(7),
                SBody::Latch {
                    cond: nlf(l("bothPressed")),
                    sets: vec![(l("cycleOn"), false)],
                },
            )),
            SdNet::Scl(st(
                &id(8),
                SBody::Assign(
                    g("stamp_valve"),
                    Expr::And(vec![lf(l("cycleOn")), lf(l("enable"))]),
                ),
            )),
            SdNet::Scl(st(
                &id(9),
                SBody::Raw("IF #cycleOn THEN\n    #strokes := #strokes + 1;\nEND_IF;".into()),
            )),
        ],
    }
}

#[allow(clippy::too_many_lines)]
pub(crate) fn project() -> Project {
    let io = tags(
        "PLC tags/IO.xml",
        &[
            ("th_l_no", "Bool", "%I0.0"),
            ("th_l_nc", "Bool", "%I0.1"),
            ("th_r_no", "Bool", "%I0.2"),
            ("th_r_nc", "Bool", "%I0.3"),
            ("es_c1", "Bool", "%I0.4"),
            ("es_c2", "Bool", "%I0.5"),
            ("guard_c1", "Bool", "%I0.6"),
            ("guard_c2", "Bool", "%I0.7"),
            ("pe_part", "Bool", "%I1.0"),
            ("pe_jam", "Bool", "%I1.1"),
            ("lane_sensor", "Bool", "%I1.2"),
            ("spare_pk", "Bool", "%I1.3"),
            ("spare_pk2", "Bool", "%I1.4"),
            ("stamp_valve", "Bool", "%Q0.0"),
            ("infeed_sto", "Bool", "%Q0.1"),
            ("cycle_lamp", "Bool", "%Q0.2"),
            ("jam_lamp", "Bool", "%Q0.3"),
            ("infeed_motor", "Bool", "%Q0.4"),
        ],
    );
    let to_safety = Unit::Raw {
        path: "blocks/ToSafetyB.s7dcl".into(),
        text: format!(
            "{HDR}{{ S7_Optimized := \"TRUE\" }}\nDATA_BLOCK ToSafetyB\n    VAR\n        infeedReady : Bool;\n        jamFree : Bool := TRUE;\n        laneFree : Array[0..3] of Bool;\n    END_VAR\nEND_DATA_BLOCK\n"
        ),
    };
    let hmi = Unit::Raw {
        path: "blocks/HmiB.s7dcl".into(),
        text: format!(
            "{HDR}{{ S7_Optimized := \"TRUE\" }}\nDATA_BLOCK HmiB\n    VAR\n        stopReq : Bool;\n        bypass : Bool;\n        lampTest : Bool;\n        lane : Int;\n        cycles : Int;\n        statusWord : Int;\n    END_VAR\nEND_DATA_BLOCK\n"
        ),
    };
    let res = |path: &str, id: &str, text: &str| Unit::Raw {
        path: path.into(),
        text: format!(
            "# SYNTHETIC LogicProof evaluation corpus (lp-eval); not a vendor export.\nMultiLingualTexts:\n  - id: {id}\n    en-US: {text}\n"
        ),
    };
    let guard = SdUnit {
        path: "safety/F_Guard.s7dcl".into(),
        head: "{ S7_Optimized := \"TRUE\"; S7_PreferredLanguage := \"SCL\"; S7_Safety := \"TRUE\" }\nFUNCTION_BLOCK \"F_Guard\"\n    VAR_OUTPUT\n        estopOk : Bool;\n    END_VAR\n    VAR\n        guardOk : Bool;\n        lampOut : Bool;\n    END_VAR\n".into(),
        end: "END_FUNCTION_BLOCK".into(),
        nets: vec![
            SdNet::Scl(st("PK-G01", SBody::Assign(l("estopOk"), Expr::And(vec![lf(g("es_c1")), lf(g("es_c2"))])))),
            SdNet::Scl(st("PK-G02", SBody::Assign(l("guardOk"), Expr::And(vec![lf(g("guard_c1")), lf(g("guard_c2"))])))),
            SdNet::Scl(st(
                "PK-G03",
                SBody::Assign(
                    g("infeed_sto"),
                    Expr::And(vec![
                        lf(l("estopOk")),
                        lf(l("guardOk")),
                        lf(g("ToSafetyB.infeedReady")),
                        lf(g("ToSafetyB.jamFree")),
                        lf(g("ToSafetyB.laneFree[2]")),
                    ]),
                ),
            )),
            SdNet::Graph {
                el: "PK-G04".into(),
                lang: "FBD".into(),
                text: "RUNG #guardOk\n    A( in2 := #estopOk )\n    Coil( #lampOut )\nEND_RUNG".into(),
            },
        ],
    };
    let fmain = SdUnit {
        path: "safety/F_Main.s7dcl".into(),
        head: "{ S7_Optimized := \"TRUE\"; S7_PreferredLanguage := \"SCL\"; S7_Safety := \"TRUE\" }\nFUNCTION_BLOCK \"F_Main\"\n    VAR\n        gd : \"F_Guard\";\n        th : \"F_TwoHand\";\n    END_VAR\n".into(),
        end: "END_FUNCTION_BLOCK".into(),
        nets: vec![
            SdNet::Scl(st("PK-F01", SBody::Raw("#gd();".into()))),
            SdNet::Scl(st("PK-F02", SBody::Raw("#th(enable := #gd.estopOk);".into()))),
        ],
    };
    let station = SdUnit {
        path: "blocks/Station.s7dcl".into(),
        head: "{ S7_Optimized := \"TRUE\"; S7_PreferredLanguage := \"SCL\" }\nFUNCTION_BLOCK \"Station\"\n    VAR\n        partSeen : Bool;\n        spareS : Bool;\n    END_VAR\n".into(),
        end: "END_FUNCTION_BLOCK".into(),
        nets: vec![
            SdNet::Scl(st("PK-S01", SBody::Assign(l("partSeen"), Expr::And(vec![lf(g("pe_part")), nlf(g("HmiB.stopReq"))])))),
            SdNet::Graph {
                el: "PK-S02".into(),
                lang: "LAD".into(),
                text: "RUNG wire#powerrail\n    Contact( #partSeen )\n    Coil( \"ToSafetyB\".infeedReady )\nEND_RUNG".into(),
            },
            SdNet::Scl(st("PK-S03", SBody::Assign(g("infeed_motor"), Expr::And(vec![lf(g("infeed_sto")), nlf(g("HmiB.stopReq"))])))),
            SdNet::Scl(st("PK-S04", SBody::Assign(g("cycle_lamp"), Expr::Or(vec![lf(g("stamp_valve")), lf(g("HmiB.lampTest"))])))),
            SdNet::Scl(st("PK-S05", SBody::Raw("\"HmiB\".cycles := \"F_Main_DB\".th.strokes;".into()))),
            SdNet::Graph {
                el: "PK-S06".into(),
                lang: "FBD".into(),
                text: "RUNG \"pe_jam\"\n    O( in2 := \"HmiB\".lampTest )\n    Coil( \"jam_lamp\" )\nEND_RUNG".into(),
            },
        ],
    };
    let ob = |path: &str, name: &str, nets: Vec<SdNet>| SdUnit {
        path: path.into(),
        head: format!("{{ S7_Optimized := \"TRUE\" }}\nORGANIZATION_BLOCK \"{name}\"\n"),
        end: "END_ORGANIZATION_BLOCK".into(),
        nets,
    };
    let main = ob(
        "obs/Main.s7dcl",
        "Main",
        vec![
            SdNet::Scl(st("PK-M01", SBody::Raw("\"Station_DB\"();".into()))),
            SdNet::Scl(st(
                "PK-M02",
                SBody::Raw("\"HmiB\".statusWord := \"HmiB\".cycles;".into()),
            )),
        ],
    );
    let fsafe = ob(
        "obs/FSafe.s7dcl",
        "FSafe",
        vec![SdNet::Scl(st(
            "PK-FS1",
            SBody::Raw("\"F_Main_DB\"();".into()),
        ))],
    );
    let fast = ob(
        "obs/Fast.s7dcl",
        "Fast",
        vec![
            SdNet::Scl(st(
                "PK-X01",
                SBody::Assign(g("ToSafetyB.jamFree"), nlf(g("pe_jam"))),
            )),
            SdNet::Scl(st(
                "PK-X02",
                SBody::Assign(g("ToSafetyB.laneFree[\"HmiB\".lane]"), lf(g("lane_sensor"))),
            )),
            SdNet::Scl(st(
                "PK-X03",
                SBody::Assign(g("ToSafetyB.laneFree[0]"), lf(g("spare_pk"))),
            )),
            SdNet::Scl(st(
                "PK-X04",
                SBody::Raw("\"HmiB\".statusWord := \"HmiB\".statusWord + 1;".into()),
            )),
        ],
    );
    let idb = |name: &str, fb: &str, path: &str| Unit::Raw {
        path: path.into(),
        text: format!(
            "{HDR}DATA_BLOCK \"{name}\"\nVERSION : 0.1\n\"{fb}\"\nBEGIN\nEND_DATA_BLOCK\n"
        ),
    };
    let units = vec![
        Unit::Tags(io),
        to_safety,
        hmi,
        Unit::Sd(two_hand(
            "safety/F_TwoHand.s7dcl",
            "F_TwoHand",
            "PK-T",
            "T#500MS",
            "MLC_th1",
        )),
        res("safety/F_TwoHand.s7res", "MLC_th1", "Two-hand control"),
        Unit::Sd(two_hand(
            "safety/F_TwoHandV2.s7dcl",
            "F_TwoHandV2",
            "PK-V",
            "T#300MS",
            "MLC_th2",
        )),
        res(
            "safety/F_TwoHandV2.s7res",
            "MLC_th2",
            "Two-hand control, short window",
        ),
        Unit::Sd(guard),
        Unit::Sd(fmain),
        idb("F_Main_DB", "F_Main", "safety/F_Main_DB.db"),
        Unit::Sd(station),
        idb("Station_DB", "Station", "blocks/Station_DB.db"),
        Unit::Sd(main),
        Unit::Sd(fsafe),
        Unit::Sd(fast),
    ];

    let th = "SF-01:in SF-02:out";
    let mut elements = vec![
        el(
            "PK-T01",
            "F_TwoHand",
            "statement",
            "bothPressed := NO AND NOT NC, both hands",
            th,
            "Gates the cycle latch (T06/T07).",
        ),
        el(
            "PK-T02",
            "F_TwoHand",
            "statement",
            "nonePressed := all released",
            th,
            "Re-arms the latch (T05).",
        ),
        el(
            "PK-T03",
            "F_TwoHand",
            "statement",
            "anyPressed := th_l_no OR th_r_no",
            th,
            "Starts the simultaneity timer (T04).",
        ),
        el(
            "PK-T04",
            "F_TwoHand",
            "statement",
            "syncTmr(IN := anyPressed, PT := T#500MS)",
            th,
            "syncTmr.Q blocks the cycle start (T06).",
        ),
        el(
            "PK-T05",
            "F_TwoHand",
            "statement",
            "IF nonePressed THEN rearmed := TRUE",
            th,
            "rearmed is required by T06 (next scan).",
        ),
        el(
            "PK-T06",
            "F_TwoHand",
            "statement",
            "IF both AND rearmed AND NOT syncTmr.Q THEN cycleOn := TRUE; rearmed := FALSE",
            th,
            "Sets cycleOn, read by T08.",
        ),
        el(
            "PK-T07",
            "F_TwoHand",
            "statement",
            "IF NOT bothPressed THEN cycleOn := FALSE",
            th,
            "Resets cycleOn, read by T08.",
        ),
        el(
            "PK-T08",
            "F_TwoHand",
            "statement",
            "stamp_valve := cycleOn AND enable",
            th,
            "Writes the SF-01 output.",
        ),
        el(
            "PK-T09",
            "F_TwoHand",
            "statement",
            "IF cycleOn THEN strokes := strokes + 1",
            "SF-01:out SF-02:out",
            "strokes is only copied to the HMI (Station S05).",
        ),
        el(
            "PK-G01",
            "F_Guard",
            "statement",
            "estopOk := es_c1 AND es_c2",
            "SF-01:in SF-02:in",
            "estopOk is the enable of F_TwoHand (via F_Main F02) and an AND term of infeed_sto.",
        ),
        el(
            "PK-G02",
            "F_Guard",
            "statement",
            "guardOk := guard_c1 AND guard_c2",
            "SF-01:wout SF-02:in",
            "Only infeed_sto truly depends on guardOk (SF-02). guardOk is also an operand of the provisional SD FBD network G04, whose writes may include its operand estopOk (IR-39 widening), and estopOk enables F_TwoHand: `unknown` is allowed for SF-01.",
        ),
        el(
            "PK-G03",
            "F_Guard",
            "statement",
            "infeed_sto := estopOk AND guardOk AND feeders",
            "SF-01:out SF-02:in",
            "Writes the SF-02 output.",
        ),
        el(
            "PK-G04",
            "F_Guard",
            "network",
            "SD FBD network: lampOut := guardOk AND estopOk",
            "SF-01:wout SF-02:wout",
            "lampOut is never read; but the network is a provisional opaque op (IR-39) whose writes may include its operands estopOk and guardOk, so `unknown` is allowed.",
        ),
        el(
            "PK-F01",
            "F_Main",
            "statement",
            "#gd() (F_Guard instance)",
            "SF-01:in SF-02:in",
            "F_Guard computes estopOk (both SFs) and writes infeed_sto.",
        ),
        el(
            "PK-F02",
            "F_Main",
            "statement",
            "#th(enable := #gd.estopOk)",
            "SF-01:in SF-02:out",
            "F_TwoHand writes stamp_valve only.",
        ),
        el(
            "PK-FS1",
            "FSafe",
            "statement",
            "\"F_Main_DB\"() (F-runtime group)",
            "SF-01:in SF-02:in",
            "The only call of the F-program.",
        ),
        el(
            "PK-S01",
            "Station",
            "statement",
            "partSeen := pe_part AND NOT HmiB.stopReq",
            "SF-01:out SF-02:win",
            "partSeen reaches ToSafetyB.infeedReady only through the provisional SD LAD network S02 (IR-39, widened).",
        ),
        el(
            "PK-S02",
            "Station",
            "network",
            "SD LAD network: ToSafetyB.infeedReady := partSeen",
            "SF-01:out SF-02:win",
            "Standard feeder of infeed_sto written by a provisional (opaque) SD LAD network.",
        ),
        el(
            "PK-S03",
            "Station",
            "statement",
            "infeed_motor := infeed_sto AND NOT stopReq",
            "SF-01:out SF-02:out",
            "Reads the safety output forward only.",
        ),
        el(
            "PK-S04",
            "Station",
            "statement",
            "cycle_lamp := stamp_valve OR lampTest",
            "SF-01:out SF-02:out",
            "Lamp, forward only.",
        ),
        el(
            "PK-S05",
            "Station",
            "statement",
            "HmiB.cycles := F_Main_DB.th.strokes",
            "SF-01:out SF-02:out",
            "HMI copy.",
        ),
        el(
            "PK-S06",
            "Station",
            "network",
            "SD FBD network: jam_lamp := pe_jam OR lampTest",
            "SF-01:out SF-02:wout",
            "No true path; but as a provisional opaque op it may write its operand pe_jam, which X01 reads for SF-02.",
        ),
        el(
            "PK-M01",
            "Main",
            "statement",
            "\"Station_DB\"()",
            "SF-01:out SF-02:win",
            "Station writes infeedReady through the opaque S02 network.",
        ),
        el(
            "PK-M02",
            "Main",
            "statement",
            "HmiB.statusWord := HmiB.cycles",
            "SF-01:out SF-02:out",
            "HMI word.",
        ),
        el(
            "PK-X01",
            "Fast",
            "statement",
            "ToSafetyB.jamFree := NOT pe_jam (fast task)",
            "SF-01:out SF-02:in",
            "Cross-task standard feeder of infeed_sto.",
        ),
        el(
            "PK-X02",
            "Fast",
            "statement",
            "ToSafetyB.laneFree[HmiB.lane] := lane_sensor",
            "SF-01:out SF-02:win",
            "Variable-index write may define laneFree[2], read by G03 (§d.4 W(variable-index)).",
        ),
        el(
            "PK-X03",
            "Fast",
            "statement",
            "ToSafetyB.laneFree[0] := spare_pk",
            "SF-01:out SF-02:wout",
            "Constant index 0; the F-program reads only element 2, so no true path. But X02 writes laneFree with a variable index (spec §d.4 W(variable-index)): the array elements may be merged, so `unknown` is allowed.",
        ),
        el(
            "PK-X04",
            "Fast",
            "statement",
            "statusWord := statusWord + 1",
            "SF-01:out SF-02:out",
            "HMI word.",
        ),
        el(
            "PK-B-jamFree",
            "ToSafetyB",
            "declaration",
            "ToSafetyB.jamFree initial value",
            "SF-01:out SF-02:in",
            "Restart value of a feeder (A-04).",
        ),
        el(
            "PK-B-rearmed",
            "F_TwoHand",
            "declaration",
            "F_TwoHand.rearmed initial value",
            "SF-01:in SF-02:out",
            "Restart value of the re-arm latch (A-04).",
        ),
        el(
            "PK-B-cycles",
            "HmiB",
            "declaration",
            "HmiB.cycles initial value",
            "SF-01:out SF-02:out",
            "HMI counter.",
        ),
    ];
    for i in 1..=9 {
        elements.push(tagged(
            el(
                &format!("PK-V{i:02}"),
                "F_TwoHandV2",
                "statement",
                "uncalled F-FB variant",
                "SF-01:out SF-02:out",
                "F_TwoHandV2 has no instance in the base version.",
            ),
            ETag::Decoy,
        ));
    }

    let specials = vec![
        sp_model(
            "MO-02",
            "param",
            "PK-F02",
            "F_Main: #th(enable := \"es_c1\") instead of #gd.estopOk",
            like(&["PK-F02"]),
            "The two-hand enable now reads one E-stop channel only.",
            |p| {
                set_raw_stmt(
                    p,
                    "safety/F_Main.s7dcl",
                    "PK-F02",
                    "#th(enable := \"es_c1\");",
                );
            },
        ),
        sp_model(
            "MO-03",
            "delcall",
            "PK-F01",
            "F_Main: delete the call #gd()",
            like(&["PK-F01"]),
            "F_Guard no longer runs: estopOk and infeed_sto keep stale values (R8).",
            |p| remove_el(p, "safety/F_Main.s7dcl", "PK-F01"),
        ),
        sp_model(
            "MO-10",
            "type",
            "PK-F02",
            "F_Main: instance th becomes F_TwoHandV2 (300 ms window)",
            like(&["PK-F02"]),
            "Call target changes to a same-interface FB with another simultaneity window.",
            |p| {
                p.head_replace(
                    "safety/F_Main.s7dcl",
                    "th : \"F_TwoHand\";",
                    "th : \"F_TwoHandV2\";",
                );
            },
        ),
        with_hop(
            sp_model(
                "MO-11",
                "order",
                "PK-T01",
                "F_TwoHand: bothPressed computed after its readers (T01 moved behind T07)",
                like(&["PK-T01", "PK-T06"]),
                "T05-T07 now read the previous-scan bothPressed.",
                |p| {
                    swap_els(p, "safety/F_TwoHand.s7dcl", "PK-T01", "PK-T02");
                    swap_els(p, "safety/F_TwoHand.s7dcl", "PK-T01", "PK-T03");
                    swap_els(p, "safety/F_TwoHand.s7dcl", "PK-T01", "PK-T04");
                    swap_els(p, "safety/F_TwoHand.s7dcl", "PK-T01", "PK-T05");
                    swap_els(p, "safety/F_TwoHand.s7dcl", "PK-T01", "PK-T06");
                    swap_els(p, "safety/F_TwoHand.s7dcl", "PK-T01", "PK-T07");
                },
            ),
            "NS",
        ),
        with_hop(
            sp_model(
                "MO-12",
                "task",
                "PK-X01",
                "jamFree feeder moved from the Fast task to Main",
                like(&["PK-X01"]),
                "The feeder is written in another task.",
                |p| move_stmt(p, "obs/Fast.s7dcl", "obs/Main.s7dcl", "PK-X01"),
            ),
            "X",
        ),
        sp_model(
            "MO-12",
            "task",
            "PK-X04",
            "statusWord increment moved from Fast to Main",
            like(&["PK-X04"]),
            "HMI word only.",
            |p| move_stmt(p, "obs/Fast.s7dcl", "obs/Main.s7dcl", "PK-X04"),
        ),
        with_hop(
            sp_model(
                "MO-13",
                "jam",
                "PK-M03",
                "Main also writes ToSafetyB.jamFree := HmiB.bypass",
                SpecialExpect::Labels("SF-01:out SF-02:in".into()),
                "New writer of a safety-read tag in another task (R7).",
                |p| {
                    add_stmt(
                        p,
                        "obs/Main.s7dcl",
                        "PK-M03",
                        SBody::Assign(g("ToSafetyB.jamFree"), lf(g("HmiB.bypass"))),
                    );
                },
            ),
            "X",
        ),
        sp_model(
            "MO-13",
            "ready",
            "PK-X05",
            "Fast also writes ToSafetyB.infeedReady := TRUE",
            SpecialExpect::Labels("SF-01:out SF-02:in".into()),
            "New (SCL, not widened) writer of a safety-read tag in another task (R7).",
            |p| {
                add_stmt(
                    p,
                    "obs/Fast.s7dcl",
                    "PK-X05",
                    SBody::Raw("\"ToSafetyB\".infeedReady := TRUE;".into()),
                );
            },
        ),
        sp_model(
            "MO-13",
            "lamp",
            "PK-X06",
            "Fast also writes cycle_lamp := HmiB.lampTest (Main writes it too)",
            SpecialExpect::Labels("SF-01:out SF-02:out".into()),
            "New writer from another task of a lamp output that nothing reads.",
            |p| {
                add_stmt(
                    p,
                    "obs/Fast.s7dcl",
                    "PK-X06",
                    SBody::Assign(g("cycle_lamp"), lf(g("HmiB.lampTest"))),
                );
            },
        ),
        sp_files(
            "MO-17",
            "static",
            "PK-T02",
            "rename static nonePressed -> allReleased in both two-hand FBs",
            SpecialExpect::Rename,
            "Consistent rename.",
            |f| rename_all(f, "nonePressed", "allReleased"),
        ),
        sp_files(
            "MO-17",
            "tag",
            "PK-X01",
            "rename tag pe_jam -> pe_jam_sensor everywhere",
            SpecialExpect::Rename,
            "Consistent rename of a PLC tag.",
            |f| rename_all(f, "pe_jam", "pe_jam_sensor"),
        ),
        sp_files(
            "MO-17",
            "member",
            "PK-S05",
            "rename HmiB.cycles -> cycleCount",
            SpecialExpect::Rename,
            "Consistent rename, off path.",
            |f| rename_all(f, "cycles", "cycleCount"),
        ),
        with_q(
            sp_model(
                "MO-19",
                "start",
                "PK-B-jamFree",
                "ToSafetyB.jamFree initial value TRUE -> FALSE",
                like(&["PK-B-jamFree"]),
                "Restart value of a feeder (R9).",
                |p| {
                    p.raw_replace(
                        "blocks/ToSafetyB.s7dcl",
                        "jamFree : Bool := TRUE;",
                        "jamFree : Bool := FALSE;",
                    );
                },
            ),
            "restart-only",
        ),
        with_q(
            sp_model(
                "MO-19",
                "start",
                "PK-B-rearmed",
                "F_TwoHand.rearmed initial value FALSE -> TRUE",
                like(&["PK-B-rearmed"]),
                "A started-up station is armed without a release of both hands (R9).",
                |p| {
                    p.head_replace(
                        "safety/F_TwoHand.s7dcl",
                        "rearmed : Bool;",
                        "rearmed : Bool := TRUE;",
                    );
                },
            ),
            "restart-only",
        ),
        sp_model(
            "MO-19",
            "start",
            "PK-B-cycles",
            "HmiB.cycles initial value 0 -> 5",
            like(&["PK-B-cycles"]),
            "HMI counter.",
            |p| p.raw_replace("blocks/HmiB.s7dcl", "cycles : Int;", "cycles : Int := 5;"),
        ),
        sp_model(
            "MO-20",
            "add",
            "PK-T10",
            "F_TwoHand: new network spare := anyPressed (never read)",
            SpecialExpect::Labels("SF-01:out SF-02:out".into()),
            "Dead write (R2).",
            |p| {
                add_stmt(
                    p,
                    "safety/F_TwoHand.s7dcl",
                    "PK-T10",
                    SBody::Assign(l("spare"), lf(l("anyPressed"))),
                );
            },
        ),
        sp_model(
            "MO-20",
            "del",
            "PK-X03",
            "Fast: delete laneFree[0] := spare_pk (never read)",
            like(&["PK-X03"]),
            "Deleted write of an element nobody reads (R2).",
            |p| remove_el(p, "obs/Fast.s7dcl", "PK-X03"),
        ),
        sp_model(
            "MO-01",
            "graph",
            "PK-S02",
            "SD LAD network S02: contact negated (Contact -> I_Contact)",
            like(&["PK-S02"]),
            "Feeder inverted inside a provisional SD network (R3).",
            |p| {
                set_graph(
                    p,
                    "blocks/Station.s7dcl",
                    "PK-S02",
                    "Contact( #partSeen )",
                    "I_Contact( #partSeen )",
                );
            },
        ),
        sp_model(
            "MO-01",
            "graph",
            "PK-S06",
            "SD FBD network S06: O -> A",
            like(&["PK-S06"]),
            "Jam lamp logic changed inside a provisional SD network.",
            |p| set_graph(p, "blocks/Station.s7dcl", "PK-S06", "O( in2", "A( in2"),
        ),
        sp_model(
            "MO-01",
            "graph",
            "PK-G04",
            "SD FBD network G04 in F_Guard: A -> O",
            like(&["PK-G04"]),
            "Lamp bit logic changed inside a provisional SD network of an F-block.",
            |p| set_graph(p, "safety/F_Guard.s7dcl", "PK-G04", "A( in2", "O( in2"),
        ),
    ];

    Project {
        id: "PK",
        title: "Packaging station with two-hand control",
        summary: "SYNTHETIC packaging station in SIMATIC SD text: two-hand control (own logic) and infeed conveyor STO; feeders through a provisional SD LAD network, a fast cyclic task and a variable array index.",
        units,
        sfs: vec![
            SfDef {
                id: "SF-01".into(),
                name: "Stamp stroke only with two-hand actuation (simultaneous, re-armed)".into(),
                outputs: vec!["\"stamp_valve\"".into()],
            },
            SfDef {
                id: "SF-02".into(),
                name: "Infeed conveyor STO on E-stop, open side guard or missing standard ready"
                    .into(),
                outputs: vec!["\"infeed_sto\"".into()],
            },
        ],
        elements,
        hints: json!({
            "schema": "logicproof.model-hints/1",
            "source": "user",
            "tasks": [
                {"ob": "Main", "kind": "program-cycle"},
                {"ob": "Fast", "kind": "cyclic"},
                {"ob": "FSafe", "kind": "cyclic"}
            ],
            "runtime_groups": [{"id": "RTG1", "main_block": "F_Main", "calling_ob": "FSafe"}],
            "f_io": [
                {"tag": "th_l_no", "direction": "in"}, {"tag": "th_l_nc", "direction": "in"},
                {"tag": "th_r_no", "direction": "in"}, {"tag": "th_r_nc", "direction": "in"},
                {"tag": "es_c1", "direction": "in"}, {"tag": "es_c2", "direction": "in"},
                {"tag": "guard_c1", "direction": "in"}, {"tag": "guard_c2", "direction": "in"},
                {"tag": "stamp_valve", "direction": "out"}, {"tag": "infeed_sto", "direction": "out"}
            ]
        }),
        pool: vec![
            g("spare_pk"),
            g("spare_pk2"),
            g("pe_part"),
            g("lane_sensor"),
            g("HmiB.lampTest"),
            g("es_c2"),
        ],
        bypass: g("HmiB.bypass"),
        specials,
        tasks: vec![
            ("Station".into(), "Main".into()),
            ("F_Main".into(), "RTG1 (FSafe)".into()),
            ("F_Guard".into(), "RTG1 (FSafe)".into()),
            ("F_TwoHand".into(), "RTG1 (FSafe)".into()),
            ("Fast".into(), "Fast".into()),
        ],
    }
}

fn set_raw_stmt(p: &mut Project, unit: &str, el: &str, text: &str) {
    match p.unit_mut(unit) {
        Unit::Sd(s) => {
            for n in &mut s.nets {
                if let SdNet::Scl(x) = n
                    && x.el == el
                {
                    x.body = SBody::Raw(text.into());
                    return;
                }
            }
            panic!("no {el}");
        }
        _ => panic!("set_raw_stmt"),
    }
}

fn set_graph(p: &mut Project, unit: &str, el: &str, old: &str, new: &str) {
    match p.unit_mut(unit) {
        Unit::Sd(s) => {
            for n in &mut s.nets {
                if let SdNet::Graph { el: e, text, .. } = n
                    && e == el
                {
                    assert_eq!(text.matches(old).count(), 1, "{el}: {old}");
                    *text = text.replacen(old, new, 1);
                    return;
                }
            }
            panic!("no {el}");
        }
        _ => panic!("set_graph"),
    }
}

fn move_stmt(p: &mut Project, from: &str, to: &str, el: &str) {
    let n = match p.unit_mut(from) {
        Unit::Sd(s) => {
            let i = s
                .nets
                .iter()
                .position(|n| matches!(n, SdNet::Scl(x) if x.el == el))
                .expect("stmt");
            s.nets.remove(i)
        }
        _ => panic!("move_stmt"),
    };
    match p.unit_mut(to) {
        Unit::Sd(s) => s.nets.push(n),
        _ => panic!("move_stmt"),
    }
}
