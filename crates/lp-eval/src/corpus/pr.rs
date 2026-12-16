//! `PR`: hydraulic press with guard locking (SYNTHETIC). The F-program (SimaticML `F_FBD`) allows
//! a stroke only with the guard closed and locked; the guard is unlocked only after a standstill
//! time whose preset comes from a standard parameter DB. Standard SCL code (other tasks) feeds
//! the cycle, unlock and acknowledge requests and a slide-position flag into a standard DB that
//! the F-program reads; the F-program keeps its latches in a global F-DB.

use serde_json::json;

use super::{
    call, el, flg, gdb, like, logic, mems, move_net, mstart, net, remove_el, sections, sp_files,
    sp_model, st, swap_els, tagged, tags, timer, with_hop, with_q,
};
use crate::corpus::rc::{add_net, add_stmt, set_addr, set_callee, set_member};
use crate::model::{
    Cmp, Coil, Expr, Kind, Lang, SBody, SclUnit, Timer, Unit, g, gt, int, l, lf, nlf,
};
use crate::mutate::rename_all;
use crate::project::{ETag, Project, SfDef, SpecialExpect};

const F_PRESS: &str = "safety/F_Press.xml";
const HDR: &str =
    "// SYNTHETIC LogicProof evaluation corpus (lp-eval); not a vendor export; names invented.\n";

#[allow(clippy::too_many_lines)]
pub(crate) fn project() -> Project {
    let io = tags(
        "PLC tags/IO.xml",
        &[
            ("guard_c1", "Bool", "%I0.0"),
            ("guard_c2", "Bool", "%I0.1"),
            ("lock_fb", "Bool", "%I0.2"),
            ("pos_top", "Bool", "%I0.4"),
            ("ack_btn", "Bool", "%I0.5"),
            ("spare_pr", "Bool", "%I0.6"),
            ("spare_pr2", "Bool", "%I0.7"),
            ("pos_mm", "Int", "%IW20"),
            ("valve_down", "Bool", "%Q0.0"),
            ("unlock_sol", "Bool", "%Q0.1"),
            ("press_lamp", "Bool", "%Q0.2"),
            ("ready_lamp", "Bool", "%Q0.3"),
        ],
    );
    let m = crate::model::mem;
    let to_safety = gdb(
        "blocks/ToSafetyP.xml",
        "ToSafetyP",
        30,
        false,
        vec![
            m("cycleReq", "Bool"),
            m("unlockReq", "Bool"),
            m("ackReq", "Bool"),
            m("bdcPassed", "Bool"),
            mstart("lockDelay", "Time", "T#2s"),
            mstart("maxStrokes", "Int", "500"),
        ],
    );
    let state = gdb(
        "blocks/PressState.xml",
        "PressState",
        31,
        false,
        vec![
            m("atTop", "Bool"),
            m("strokes", "Int"),
            m("serviceDue", "Bool"),
            m("posDisplay", "Int"),
        ],
    );
    let hmi = gdb(
        "blocks/HmiP.xml",
        "HmiP",
        32,
        false,
        vec![
            m("openReq", "Bool"),
            m("startReq", "Bool"),
            m("stopReq", "Bool"),
            m("bypass", "Bool"),
            m("lampTest", "Bool"),
        ],
    );
    let f_data = gdb(
        "safety/F_PressData.xml",
        "F_PressData",
        110,
        true,
        vec![
            m("pressEnable", "Bool"),
            m("unlockOk", "Bool"),
            m("faultLatch", "Bool"),
        ],
    );
    let f_press = flg(
        F_PRESS,
        Kind::Fb,
        "F_Press",
        111,
        Lang::FFbd,
        None,
        sections(
            Kind::Fb,
            vec![],
            vec![],
            mems(&[
                ("guardClosed", "Bool"),
                ("lockedOk", "Bool"),
                ("standstill", "Bool"),
                ("lampOut", "Bool"),
                ("spareF", "Bool"),
                ("tStill", "TON_TIME"),
            ]),
        ),
        vec![
            net(
                "PR-P01",
                "Guard closed",
                logic(
                    Expr::And(vec![lf(g("guard_c1")), lf(g("guard_c2"))]),
                    Coil::Coil(l("guardClosed")),
                ),
            ),
            net(
                "PR-P02",
                "Guard locked",
                logic(
                    Expr::And(vec![lf(g("lock_fb")), lf(l("guardClosed"))]),
                    Coil::Coil(l("lockedOk")),
                ),
            ),
            net(
                "PR-P03",
                "Press enable",
                logic(
                    Expr::And(vec![
                        lf(l("guardClosed")),
                        lf(l("lockedOk")),
                        nlf(g("F_PressData.faultLatch")),
                    ]),
                    Coil::Coil(g("F_PressData.pressEnable")),
                ),
            ),
            net(
                "PR-P04",
                "Stroke valve",
                logic(
                    Expr::And(vec![
                        lf(g("F_PressData.pressEnable")),
                        lf(g("ToSafetyP.cycleReq")),
                    ]),
                    Coil::Coil(g("valve_down")),
                ),
            ),
            net(
                "PR-P05",
                "Standstill delay",
                timer(
                    Timer::Ton,
                    "tStill",
                    nlf(g("valve_down")),
                    gt("ToSafetyP.lockDelay", "Time"),
                    Coil::Coil(l("standstill")),
                ),
            ),
            net(
                "PR-P06",
                "Unlock permitted",
                logic(
                    Expr::And(vec![
                        lf(l("standstill")),
                        lf(g("ToSafetyP.unlockReq")),
                        nlf(g("ToSafetyP.bdcPassed")),
                    ]),
                    Coil::Coil(g("F_PressData.unlockOk")),
                ),
            ),
            net(
                "PR-P07",
                "Unlock solenoid",
                logic(
                    Expr::And(vec![
                        lf(g("F_PressData.unlockOk")),
                        nlf(g("F_PressData.pressEnable")),
                    ]),
                    Coil::Coil(g("unlock_sol")),
                ),
            ),
            net(
                "PR-P08",
                "Lock lost during stroke",
                logic(
                    Expr::And(vec![lf(g("valve_down")), nlf(g("lock_fb"))]),
                    Coil::Set(g("F_PressData.faultLatch")),
                ),
            ),
            net(
                "PR-P09",
                "Fault acknowledge",
                logic(
                    Expr::And(vec![lf(g("ToSafetyP.ackReq")), lf(g("lock_fb"))]),
                    Coil::Reset(g("F_PressData.faultLatch")),
                ),
            ),
            net(
                "PR-P10",
                "Press lamp bit",
                logic(
                    Expr::And(vec![
                        lf(g("F_PressData.pressEnable")),
                        lf(l("guardClosed")),
                        lf(l("standstill")),
                    ]),
                    Coil::Coil(l("lampOut")),
                ),
            ),
        ],
    );
    let press_ctl = SclUnit {
        path: "blocks/PressCtl.scl".into(),
        head: "FUNCTION_BLOCK \"PressCtl\"\nVERSION : 0.1\n   VAR\n      ackMem : Bool;\n      downOld : Bool;\n      spareS : Bool;\n   END_VAR\n".into(),
        end: "END_FUNCTION_BLOCK".into(),
        stmts: vec![
            st("PR-C01", SBody::Assign(g("PressState.atTop"), Expr::And(vec![lf(g("pos_top")), nlf(g("valve_down"))]))),
            st(
                "PR-C02",
                SBody::Assign(g("ToSafetyP.cycleReq"), Expr::And(vec![lf(g("HmiP.startReq")), lf(g("PressState.atTop")), nlf(g("HmiP.stopReq"))])),
            ),
            st("PR-C03", SBody::Assign(g("ToSafetyP.unlockReq"), Expr::And(vec![lf(g("HmiP.openReq")), lf(g("PressState.atTop"))]))),
            st("PR-C04", SBody::Assign(g("ToSafetyP.ackReq"), Expr::And(vec![lf(g("ack_btn")), nlf(l("ackMem"))]))),
            st("PR-C05", SBody::Assign(l("ackMem"), lf(g("ack_btn")))),
            st(
                "PR-C06",
                SBody::Raw("IF \"valve_down\" AND NOT #downOld THEN\n    \"PressState\".strokes := \"PressState\".strokes + 1;\nEND_IF;".into()),
            ),
            st("PR-C07", SBody::Assign(l("downOld"), lf(g("valve_down")))),
            st(
                "PR-C08",
                SBody::Assign(g("PressState.serviceDue"), Expr::Cmp(Cmp::Gt, gt("PressState.strokes", "Int"), gt("ToSafetyP.maxStrokes", "Int"))),
            ),
            st("PR-C09", SBody::Assign(g("ready_lamp"), Expr::And(vec![lf(g("F_PressData.pressEnable")), nlf(g("PressState.serviceDue"))]))),
        ],
    };
    let pos_mon = |path: &str, name: &str, prefix: &str, limit: i64| SclUnit {
        path: path.into(),
        head: format!("FUNCTION \"{name}\" : Void\nVERSION : 0.1\n"),
        end: "END_FUNCTION".into(),
        stmts: vec![
            st(
                &format!("{prefix}1"),
                SBody::Assign(
                    g("ToSafetyP.bdcPassed"),
                    Expr::Cmp(Cmp::Gt, gt("pos_mm", "Int"), int(limit)),
                ),
            ),
            st(
                &format!("{prefix}2"),
                SBody::Raw("\"PressState\".posDisplay := \"pos_mm\" / 10;".into()),
            ),
        ],
    };
    let ob = |path: &str, name: &str, number: u32, ty: &str, nets| {
        flg(
            path,
            Kind::Ob,
            name,
            number,
            Lang::Lad,
            Some(ty),
            sections(Kind::Ob, vec![], vec![], vec![]),
            nets,
        )
    };
    let fob = ob(
        "obs/FOB_PR.xml",
        "FOB_PR",
        124,
        "CyclicInterrupt",
        vec![net(
            "PR-F01",
            "F-runtime group",
            call("F_Press", true, Some(g("F_Press_DB")), vec![]),
        )],
    );
    let main = ob(
        "obs/Main.xml",
        "Main",
        1,
        "ProgramCycle",
        vec![
            net(
                "PR-M01",
                "Press control",
                call("PressCtl", true, Some(g("PressCtl_DB")), vec![]),
            ),
            net(
                "PR-M02",
                "Press lamp",
                logic(
                    Expr::Or(vec![lf(g("F_Press_DB.lampOut")), lf(g("HmiP.lampTest"))]),
                    Coil::Coil(g("press_lamp")),
                ),
            ),
        ],
    );
    let cyc = ob(
        "obs/Cyc_Pos.xml",
        "Cyc_Pos",
        32,
        "CyclicInterrupt",
        vec![net(
            "PR-Y01",
            "Position monitor",
            call("PosMon", false, None, vec![]),
        )],
    );
    let idb = |name: &str, fb: &str, path: &str| Unit::Raw {
        path: path.into(),
        text: format!(
            "{HDR}DATA_BLOCK \"{name}\"\nVERSION : 0.1\n\"{fb}\"\nBEGIN\nEND_DATA_BLOCK\n"
        ),
    };
    let units = vec![
        Unit::Tags(io),
        Unit::Db(to_safety),
        Unit::Db(state),
        Unit::Db(hmi),
        Unit::Db(f_data),
        Unit::Flg(f_press),
        idb("F_Press_DB", "F_Press", "safety/F_Press_DB.db"),
        Unit::Flg(fob),
        Unit::Flg(main),
        Unit::Flg(cyc),
        Unit::Scl(press_ctl),
        idb("PressCtl_DB", "PressCtl", "blocks/PressCtl_DB.db"),
        Unit::Scl(pos_mon("blocks/PosMon.scl", "PosMon", "PR-Q0", 350)),
        Unit::Scl(pos_mon("blocks/PosMonAlt.scl", "PosMonAlt", "PR-R0", 300)),
    ];

    let both = "SF-01:in SF-02:in";
    let s2 = "SF-01:out SF-02:in";
    let off = "SF-01:out SF-02:out";
    let elements = vec![
        el(
            "PR-P01",
            "F_Press",
            "network",
            "guardClosed := guard_c1 AND guard_c2",
            both,
            "guardClosed gates pressEnable (P03), which gates valve_down (P04) and, negated, unlock_sol (P07).",
        ),
        el(
            "PR-P02",
            "F_Press",
            "network",
            "lockedOk := lock_fb AND guardClosed",
            both,
            "lockedOk gates pressEnable (P03).",
        ),
        el(
            "PR-P03",
            "F_Press",
            "network",
            "F_PressData.pressEnable := guardClosed AND lockedOk AND NOT faultLatch",
            both,
            "Read by P04 (valve_down) and negated by P07 (unlock_sol).",
        ),
        el(
            "PR-P04",
            "F_Press",
            "network",
            "valve_down := pressEnable AND ToSafetyP.cycleReq",
            both,
            "Writes the SF-01 output; valve_down is the standstill timer input (P05) for SF-02.",
        ),
        el(
            "PR-P05",
            "F_Press",
            "network",
            "TON tStill (IN NOT valve_down, PT ToSafetyP.lockDelay) -> standstill",
            s2,
            "standstill gates unlockOk (P06); SF-01 does not read it.",
        ),
        el(
            "PR-P06",
            "F_Press",
            "network",
            "F_PressData.unlockOk := standstill AND unlockReq AND NOT bdcPassed",
            s2,
            "Read by P07.",
        ),
        el(
            "PR-P07",
            "F_Press",
            "network",
            "unlock_sol := unlockOk AND NOT pressEnable",
            s2,
            "Writes the SF-02 output.",
        ),
        el(
            "PR-P08",
            "F_Press",
            "network",
            "S faultLatch := valve_down AND NOT lock_fb",
            both,
            "faultLatch blocks pressEnable (P03).",
        ),
        el(
            "PR-P09",
            "F_Press",
            "network",
            "R faultLatch := ToSafetyP.ackReq AND lock_fb",
            both,
            "Resets the fault latch read by P03.",
        ),
        el(
            "PR-P10",
            "F_Press",
            "network",
            "lampOut := pressEnable AND guardClosed AND standstill",
            off,
            "lampOut is read only by the standard press lamp (Main M02).",
        ),
        el(
            "PR-F01",
            "FOB_PR",
            "network",
            "call F_Press (F-runtime group)",
            both,
            "The only call of the F-program.",
        ),
        el(
            "PR-M01",
            "Main",
            "network",
            "call PressCtl",
            both,
            "PressCtl writes cycleReq, unlockReq and ackReq, read by F_Press.",
        ),
        el(
            "PR-M02",
            "Main",
            "network",
            "press_lamp := F_Press_DB.lampOut OR lampTest",
            off,
            "Lamp, forward only.",
        ),
        el(
            "PR-Y01",
            "Cyc_Pos",
            "network",
            "call PosMon",
            s2,
            "PosMon writes ToSafetyP.bdcPassed, read by P06.",
        ),
        el(
            "PR-C01",
            "PressCtl",
            "statement",
            "PressState.atTop := pos_top AND NOT valve_down",
            both,
            "atTop feeds cycleReq (C02, SF-01 and the SF-02 standstill) and unlockReq (C03).",
        ),
        el(
            "PR-C02",
            "PressCtl",
            "statement",
            "ToSafetyP.cycleReq := startReq AND atTop AND NOT stopReq",
            both,
            "Standard-to-safety feeder of valve_down (P04); valve_down drives the SF-02 standstill timer.",
        ),
        el(
            "PR-C03",
            "PressCtl",
            "statement",
            "ToSafetyP.unlockReq := openReq AND atTop",
            s2,
            "Feeder of unlockOk (P06).",
        ),
        el(
            "PR-C04",
            "PressCtl",
            "statement",
            "ToSafetyP.ackReq := ack_btn AND NOT ackMem",
            both,
            "Acknowledge edge read by P09.",
        ),
        el(
            "PR-C05",
            "PressCtl",
            "statement",
            "ackMem := ack_btn (edge memory)",
            both,
            "Read by C04 in the next scan.",
        ),
        el(
            "PR-C06",
            "PressCtl",
            "statement",
            "IF valve_down AND NOT downOld THEN strokes := strokes + 1",
            off,
            "Stroke counter for the service flag.",
        ),
        el(
            "PR-C07",
            "PressCtl",
            "statement",
            "downOld := valve_down (edge memory)",
            off,
            "Read only by C06.",
        ),
        el(
            "PR-C08",
            "PressCtl",
            "statement",
            "PressState.serviceDue := strokes > ToSafetyP.maxStrokes",
            off,
            "Read only by the ready lamp.",
        ),
        el(
            "PR-C09",
            "PressCtl",
            "statement",
            "ready_lamp := pressEnable AND NOT serviceDue",
            off,
            "Lamp, forward only.",
        ),
        el(
            "PR-Q01",
            "PosMon",
            "statement",
            "ToSafetyP.bdcPassed := pos_mm > 350",
            s2,
            "Feeder of unlockOk (P06), cyclic task Cyc_Pos.",
        ),
        el(
            "PR-Q02",
            "PosMon",
            "statement",
            "PressState.posDisplay := pos_mm / 10",
            off,
            "HMI display only.",
        ),
        tagged(
            el(
                "PR-R01",
                "PosMonAlt",
                "statement",
                "uncalled FC variant (limit 300)",
                off,
                "PosMonAlt is never called in the base version.",
            ),
            ETag::Decoy,
        ),
        tagged(
            el(
                "PR-R02",
                "PosMonAlt",
                "statement",
                "uncalled FC variant",
                off,
                "PosMonAlt is never called in the base version.",
            ),
            ETag::Decoy,
        ),
        el(
            "PR-T-lock_fb",
            "IO",
            "tag",
            "tag lock_fb address",
            both,
            "Lock feedback input (P02, P08, P09).",
        ),
        el(
            "PR-T-unlock_sol",
            "IO",
            "tag",
            "tag unlock_sol address",
            s2,
            "The SF-02 output itself.",
        ),
        el(
            "PR-T-press_lamp",
            "IO",
            "tag",
            "tag press_lamp address",
            off,
            "Lamp output.",
        ),
        el(
            "PR-B-lockDelay",
            "ToSafetyP",
            "declaration",
            "ToSafetyP.lockDelay start value",
            s2,
            "Never written by any code: the start value is the standstill preset in every scan, not only after a restart.",
        ),
        el(
            "PR-B-maxStrokes",
            "ToSafetyP",
            "declaration",
            "ToSafetyP.maxStrokes start value",
            off,
            "Only read by C08 (service flag).",
        ),
        el(
            "PR-B-atTop",
            "PressState",
            "declaration",
            "PressState.atTop retain flag",
            off,
            "C01 writes atTop unconditionally before C02/C03 read it in the same block; no other unit reads it, so the restart value is never observed (killed, A-08).",
        ),
        el(
            "PR-B-strokes",
            "PressState",
            "declaration",
            "PressState.strokes retain flag",
            off,
            "Service counter only.",
        ),
        el(
            "PR-B-faultLatch",
            "F_PressData",
            "declaration",
            "F_PressData.faultLatch start value",
            both,
            "The latch keeps its start value until acknowledged; it blocks pressEnable (restart-only, A-04).",
        ),
    ];

    let specials = vec![
        sp_model(
            "MO-09",
            "addr",
            "PR-T-lock_fb",
            "tag lock_fb %I0.2 -> %I2.2",
            like(&["PR-T-lock_fb"]),
            "Lock feedback now reads another terminal.",
            |p| set_addr(p, "lock_fb", "%I2.2"),
        ),
        sp_model(
            "MO-09",
            "addr",
            "PR-T-unlock_sol",
            "tag unlock_sol %Q0.1 -> %Q2.1",
            like(&["PR-T-unlock_sol"]),
            "The unlock solenoid output moved to another terminal.",
            |p| set_addr(p, "unlock_sol", "%Q2.1"),
        ),
        sp_model(
            "MO-09",
            "addr",
            "PR-T-press_lamp",
            "tag press_lamp %Q0.2 -> %Q1.2",
            like(&["PR-T-press_lamp"]),
            "Lamp output moved.",
            |p| set_addr(p, "press_lamp", "%Q1.2"),
        ),
        sp_model(
            "MO-10",
            "target",
            "PR-Y01",
            "Cyc_Pos calls PosMonAlt (limit 300) instead of PosMon",
            like(&["PR-Y01"]),
            "Same interface, other BDC limit.",
            |p| set_callee(p, "obs/Cyc_Pos.xml", "PR-Y01", "PosMonAlt"),
        ),
        with_hop(
            sp_model(
                "MO-11",
                "order",
                "PR-P02",
                "F_Press: lockedOk (P02) computed after pressEnable (P03)",
                like(&["PR-P02", "PR-P03"]),
                "pressEnable reads the previous-scan lockedOk.",
                |p| swap_els(p, F_PRESS, "PR-P02", "PR-P03"),
            ),
            "NS",
        ),
        with_hop(
            sp_model(
                "MO-11",
                "order",
                "PR-C04",
                "PressCtl: ackMem := ack_btn moved before the edge (C05 before C04)",
                like(&["PR-C04", "PR-C05"]),
                "The edge memory is updated before use: ackReq never becomes TRUE, the fault latch cannot be acknowledged.",
                |p| swap_els(p, "blocks/PressCtl.scl", "PR-C04", "PR-C05"),
            ),
            "NS",
        ),
        sp_model(
            "MO-11",
            "order",
            "PR-C06",
            "PressCtl: downOld := valve_down moved before the stroke edge",
            like(&["PR-C06", "PR-C07"]),
            "The stroke counter never counts; service flag only.",
            |p| swap_els(p, "blocks/PressCtl.scl", "PR-C06", "PR-C07"),
        ),
        with_hop(
            sp_model(
                "MO-12",
                "task",
                "PR-Y01",
                "PosMon call moved from Cyc_Pos to Main",
                like(&["PR-Y01"]),
                "bdcPassed is written in another task.",
                |p| move_net(p, "obs/Cyc_Pos.xml", "obs/Main.xml", "PR-Y01"),
            ),
            "X",
        ),
        with_hop(
            sp_model(
                "MO-12",
                "task",
                "PR-M01",
                "PressCtl call moved from Main to Cyc_Pos",
                like(&["PR-M01"]),
                "The feeders are written in another task.",
                |p| move_net(p, "obs/Main.xml", "obs/Cyc_Pos.xml", "PR-M01"),
            ),
            "X",
        ),
        sp_model(
            "MO-12",
            "task",
            "PR-M02",
            "Press lamp network moved from Main to Cyc_Pos",
            like(&["PR-M02"]),
            "Lamp only.",
            |p| move_net(p, "obs/Main.xml", "obs/Cyc_Pos.xml", "PR-M02"),
        ),
        with_hop(
            sp_model(
                "MO-13",
                "unlock",
                "PR-Q03",
                "PosMon (Cyc_Pos task) also writes ToSafetyP.unlockReq := HmiP.openReq",
                SpecialExpect::Labels(s2.into()),
                "New writer of a safety-read tag in another task (R7).",
                |p| {
                    add_stmt(
                        p,
                        "blocks/PosMon.scl",
                        "PR-Q03",
                        SBody::Assign(g("ToSafetyP.unlockReq"), lf(g("HmiP.openReq"))),
                    );
                },
            ),
            "X",
        ),
        with_hop(
            sp_model(
                "MO-13",
                "ack",
                "PR-Q04",
                "PosMon (Cyc_Pos task) also writes ToSafetyP.ackReq := HmiP.bypass",
                SpecialExpect::Labels(both.into()),
                "New writer of the acknowledge request in another task (R7).",
                |p| {
                    add_stmt(
                        p,
                        "blocks/PosMon.scl",
                        "PR-Q04",
                        SBody::Assign(g("ToSafetyP.ackReq"), lf(g("HmiP.bypass"))),
                    );
                },
            ),
            "X",
        ),
        sp_model(
            "MO-13",
            "service",
            "PR-Q05",
            "PosMon (Cyc_Pos task) also writes PressState.serviceDue := FALSE",
            SpecialExpect::Labels(off.into()),
            "New writer from another task of a flag read only by the ready lamp.",
            |p| {
                add_stmt(
                    p,
                    "blocks/PosMon.scl",
                    "PR-Q05",
                    SBody::Raw("\"PressState\".serviceDue := FALSE;".into()),
                );
            },
        ),
        sp_files(
            "MO-17",
            "static",
            "PR-P01",
            "rename static guardClosed -> guardIsClosed in F_Press",
            SpecialExpect::Rename,
            "Consistent rename inside one F-block.",
            |f| rename_all(f, "guardClosed", "guardIsClosed"),
        ),
        sp_files(
            "MO-17",
            "member",
            "PR-C03",
            "rename DB member ToSafetyP.unlockReq -> unlockRequest",
            SpecialExpect::Rename,
            "Consistent rename of a feeder member and all its uses.",
            |f| rename_all(f, "unlockReq", "unlockRequest"),
        ),
        sp_files(
            "MO-17",
            "member",
            "PR-Q02",
            "rename DB member PressState.posDisplay -> posDisp",
            SpecialExpect::Rename,
            "Consistent rename, off path.",
            |f| rename_all(f, "posDisplay", "posDisp"),
        ),
        sp_model(
            "MO-19",
            "start",
            "PR-B-lockDelay",
            "ToSafetyP.lockDelay start value T#2s -> T#3s",
            like(&["PR-B-lockDelay"]),
            "The standstill preset changes (never written, so in effect in every scan).",
            |p| set_member(p, "blocks/ToSafetyP.xml", "lockDelay", Some("T#3s"), None),
        ),
        sp_model(
            "MO-19",
            "start",
            "PR-B-maxStrokes",
            "ToSafetyP.maxStrokes start value 500 -> 600",
            like(&["PR-B-maxStrokes"]),
            "Service flag only.",
            |p| set_member(p, "blocks/ToSafetyP.xml", "maxStrokes", Some("600"), None),
        ),
        sp_model(
            "MO-19",
            "retain",
            "PR-B-atTop",
            "PressState.atTop becomes retentive",
            like(&["PR-B-atTop"]),
            "Restart value overwritten before any read (killed).",
            |p| set_member(p, "blocks/PressState.xml", "atTop", None, Some(true)),
        ),
        sp_model(
            "MO-19",
            "retain",
            "PR-B-strokes",
            "PressState.strokes becomes retentive",
            like(&["PR-B-strokes"]),
            "Service counter only.",
            |p| set_member(p, "blocks/PressState.xml", "strokes", None, Some(true)),
        ),
        with_q(
            sp_model(
                "MO-19",
                "start",
                "PR-B-faultLatch",
                "F_PressData.faultLatch start value false -> true",
                like(&["PR-B-faultLatch"]),
                "The press starts up in the fault state until acknowledged (R9).",
                |p| {
                    set_member(
                        p,
                        "safety/F_PressData.xml",
                        "faultLatch",
                        Some("true"),
                        None,
                    );
                },
            ),
            "restart-only",
        ),
        sp_model(
            "MO-20",
            "add",
            "PR-P11",
            "F_Press: new network spareF := lockedOk AND spare_pr (never read)",
            SpecialExpect::Labels(off.into()),
            "Dead write in an F-block (R2).",
            |p| {
                add_net(
                    p,
                    F_PRESS,
                    net(
                        "PR-P11",
                        "Spare",
                        logic(
                            Expr::And(vec![lf(l("lockedOk")), lf(g("spare_pr"))]),
                            Coil::Coil(l("spareF")),
                        ),
                    ),
                );
            },
        ),
        sp_model(
            "MO-20",
            "add",
            "PR-C10",
            "PressCtl: new statement spareS := spare_pr2 (never read)",
            SpecialExpect::Labels(off.into()),
            "Dead write (R2).",
            |p| {
                add_stmt(
                    p,
                    "blocks/PressCtl.scl",
                    "PR-C10",
                    SBody::Assign(l("spareS"), lf(g("spare_pr2"))),
                );
            },
        ),
        sp_model(
            "MO-20",
            "del",
            "PR-Q02",
            "PosMon: delete Q02 (posDisplay, HMI only)",
            like(&["PR-Q02"]),
            "Deleted statement whose target nobody reads (R2).",
            |p| remove_el(p, "blocks/PosMon.scl", "PR-Q02"),
        ),
    ];

    Project {
        id: "PR",
        title: "Hydraulic press with guard locking",
        summary: "SYNTHETIC press: F_FBD F-FB with guard locking and standstill delay (preset from a standard DB), global F-DB latches, standard SCL feeders (cycle, unlock, acknowledge, BDC flag) in two other tasks.",
        units,
        sfs: vec![
            SfDef {
                id: "SF-01".into(),
                name: "Press stroke only with the guard closed and locked".into(),
                outputs: vec!["\"valve_down\"".into()],
            },
            SfDef {
                id: "SF-02".into(),
                name: "Guard unlocked only after standstill delay and with the press disabled"
                    .into(),
                outputs: vec!["\"unlock_sol\"".into()],
            },
        ],
        elements,
        hints: json!({
            "schema": "logicproof.model-hints/1",
            "source": "user",
            "tasks": [
                {"ob": "Main", "kind": "program-cycle"},
                {"ob": "FOB_PR", "kind": "cyclic"},
                {"ob": "Cyc_Pos", "kind": "cyclic"}
            ],
            "runtime_groups": [{"id": "RTG1", "main_block": "F_Press", "calling_ob": "FOB_PR"}],
            "f_io": [
                {"tag": "guard_c1", "direction": "in"}, {"tag": "guard_c2", "direction": "in"},
                {"tag": "lock_fb", "direction": "in"},
                {"tag": "valve_down", "direction": "out"}, {"tag": "unlock_sol", "direction": "out"}
            ]
        }),
        pool: vec![
            g("spare_pr"),
            g("spare_pr2"),
            g("pos_top"),
            g("ack_btn"),
            g("HmiP.lampTest"),
            g("guard_c2"),
        ],
        bypass: g("HmiP.bypass"),
        specials,
        tasks: vec![
            ("PressCtl".into(), "Main".into()),
            ("F_Press".into(), "RTG1 (FOB_PR)".into()),
            ("PosMon".into(), "Cyc_Pos".into()),
        ],
    }
}
