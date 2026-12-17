//! `MIX`: batch mixer with lid interlock, Siemens SimaticML LAD / F_LAD / F_FBD (SYNTHETIC).
//!
//! F-runtime group RTG1 (`FOB_RTG1`, main block `F_MixMain`, F_LAD): two-channel lid switch,
//! two-channel E-stop, an acknowledge that must be held 2 s, a run-enable latch (set / reset
//! coils), the agitator STO (SF-01, also needs the standard agitate request), the dosing valve
//! (SF-02, also needs the level below the F-independent maximum from standard data) and a call
//! of the F_FBD FC `F_LockLogic` that locks the lid while the agitator turns (SF-03; speed from
//! a standard input word, standstill flag from standard code in another task). Standard code:
//! `Main` → `Mixer` (LAD FB, agitate request), `Lamps` (LAD FC); `FastCyc` → `Scale` (SCL FC:
//! level, standstill, temperature). Decoys: an uncalled F-FB writing the agitator STO, an
//! uncalled alternative lock FC, heater and lamps.
//!
//! UNVERIFIED Siemens assumptions: F-blocks may read standard DB members and standard inputs
//! directly; `F_LAD`/`F_FBD` accept the same parts as LAD/FBD for these networks; an F-FC may
//! take an `Int` input from a standard input word.

use super::{Edit, El, File, Hand, Kind, Machine, Sf, Truth, Ws, el, hand, rn, tpl};
use crate::model::{
    Cmp, Coil, Expr, FlgUnit, GlobalDb, Kind as BK, Lang, Layout, Net, NetBody, Opd, Param, Timer,
    g, gt, int, l, lf, mem, nlf, time,
};
use crate::project::V;

const SYN: &str = "// SYNTHETIC: lp-eval holdout2 corpus, machine MIX. Hand-written; not a TIA Portal export; names invented.\n";
const IO: &str = "PLC tags/IO.xml";
const SC: &str = "blocks/Scale.scl";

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
fn and(v: Vec<Expr>) -> Expr {
    Expr::And(v)
}
fn or(v: Vec<Expr>) -> Expr {
    Expr::Or(v)
}
fn gi(p: &str) -> Opd {
    gt(p, "Int")
}
fn call(
    en: Option<Expr>,
    callee: &str,
    inst: Option<Opd>,
    params: Vec<(&str, bool, Opd)>,
) -> NetBody {
    NetBody::Call {
        en,
        callee: callee.into(),
        fb: inst.is_some(),
        inst,
        params: params
            .into_iter()
            .map(|(n, o, opd)| Param {
                name: n.into(),
                output: o,
                opd,
            })
            .collect(),
    }
}

fn tags() -> String {
    let rows: &[(&str, &str, &str, Option<&str>)] = &[
        ("lid_closed", "Bool", "%I0.0", Some("X-TLC")),
        ("lid_locked_fb", "Bool", "%I0.1", None),
        ("es_a", "Bool", "%I0.2", None),
        ("es_b", "Bool", "%I0.3", None),
        ("ack", "Bool", "%I0.4", None),
        ("start_btn", "Bool", "%I1.0", None),
        ("stop_btn", "Bool", "%I1.1", None),
        ("enc_speed", "Int", "%IW64", Some("X-TES")),
        ("level_raw", "Int", "%IW66", None),
        ("temp_raw", "Int", "%IW68", None),
        ("agit_sto", "Bool", "%Q4.0", None),
        ("dose_valve", "Bool", "%Q4.1", None),
        ("lid_lock", "Bool", "%Q4.2", None),
        ("heat_on", "Bool", "%Q0.0", None),
        ("lamp_run", "Bool", "%Q0.1", None),
        ("lamp_alarm", "Bool", "%Q0.2", Some("X-TLA")),
    ];
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- SYNTHETIC: lp-eval holdout2 corpus, machine MIX. Hand-written; not a TIA Portal export; names invented. -->\n<Document>\n  <Engineering version=\"V19\" />\n  <SW.Tags.PlcTagTable ID=\"0\">\n    <AttributeList><Name>IO</Name></AttributeList>\n    <ObjectList>\n",
    );
    for (i, (n, t, a, id)) in rows.iter().enumerate() {
        let row = format!(
            "<SW.Tags.PlcTag ID=\"{}\" CompositionName=\"Tags\"><AttributeList><DataTypeName>{t}</DataTypeName><LogicalAddress>{a}</LogicalAddress><Name>{n}</Name></AttributeList></SW.Tags.PlcTag>",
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

fn f_main_nets() -> Vec<Net> {
    vec![
        net(
            "X-LID",
            "lid closed, two channels",
            logic(
                and(vec![lf(g("lid_closed")), lf(g("lid_locked_fb"))]),
                vec![Coil::Coil(l("lid_ok"))],
            ),
        ),
        net(
            "X-ES",
            "E-stop, two channels",
            logic(
                and(vec![lf(g("es_a")), lf(g("es_b"))]),
                vec![Coil::Coil(l("es_ok"))],
            ),
        ),
        net(
            "X-ACKT",
            "acknowledge held 2 s",
            NetBody::Timer {
                kind: Timer::Ton,
                inst: "ack_tmr".into(),
                input: lf(g("ack")),
                pt: time("T#2S"),
                coil: Coil::Coil(l("ack_long")),
            },
        ),
        net(
            "X-SET",
            "run enable set",
            logic(
                and(vec![lf(l("es_ok")), lf(l("lid_ok")), lf(l("ack_long"))]),
                vec![Coil::Set(l("run_en"))],
            ),
        ),
        net(
            "X-RST",
            "run enable reset",
            logic(
                or(vec![nlf(l("es_ok")), nlf(l("lid_ok"))]),
                vec![Coil::Reset(l("run_en"))],
            ),
        ),
        net(
            "X-AGIT",
            "agitator STO",
            logic(
                and(vec![lf(l("run_en")), lf(g("MixData.agit_req"))]),
                vec![Coil::Coil(g("agit_sto"))],
            ),
        ),
        net(
            "X-DOSE",
            "dosing valve",
            logic(
                and(vec![
                    lf(l("run_en")),
                    Expr::Cmp(Cmp::Lt, gi("MixData.level"), gi("MixData.max_level")),
                ]),
                vec![Coil::Coil(g("dose_valve"))],
            ),
        ),
        net(
            "X-LOCK",
            "lid lock",
            call(
                None,
                "F_LockLogic",
                None,
                vec![
                    ("speed", false, gi("enc_speed")),
                    ("still", false, g("MixData.standstill")),
                    ("lock", true, g("lid_lock")),
                ],
            ),
        ),
        net(
            "X-DIAG",
            "lid open diagnostics",
            logic(nlf(l("lid_ok")), vec![Coil::Coil(l("diag_lid"))]),
        ),
    ]
}

fn f_main(nets: Vec<Net>) -> FlgUnit {
    FlgUnit {
        path: "safety/F_MixMain.xml".into(),
        kind: BK::Fb,
        name: "F_MixMain".into(),
        number: 10,
        lang: Lang::FLad,
        ob_type: None,
        sections: vec![
            ("Input".into(), vec![]),
            ("Output".into(), vec![]),
            (
                "Static".into(),
                vec![
                    mem("lid_ok", "Bool"),
                    mem("es_ok", "Bool"),
                    mem("ack_tmr", "TON_TIME"),
                    mem("ack_long", "Bool"),
                    mem("run_en", "Bool"),
                    mem("diag_lid", "Bool"),
                ],
            ),
        ],
        nets,
        comment: Some("SYNTHETIC mixer F-program main block".into()),
    }
}

fn lock_fc(path: &str, name: &str, number: u32, el: &str, limit: i64) -> FlgUnit {
    FlgUnit {
        path: path.into(),
        kind: BK::Fc,
        name: name.into(),
        number,
        lang: Lang::FFbd,
        ob_type: None,
        sections: vec![
            (
                "Input".into(),
                vec![mem("speed", "Int"), mem("still", "Bool")],
            ),
            ("Output".into(), vec![mem("lock", "Bool")]),
            ("Return".into(), vec![mem("Ret_Val", "Void")]),
        ],
        nets: vec![net(
            el,
            "lock while turning",
            logic(
                or(vec![
                    Expr::Cmp(Cmp::Gt, gt("speed", "Int").local(), int(limit)),
                    nlf(l("still")),
                ]),
                vec![Coil::Coil(l("lock"))],
            ),
        )],
        comment: None,
    }
}

trait Local {
    fn local(self) -> Opd;
}
impl Local for Opd {
    fn local(mut self) -> Opd {
        self.scope = crate::model::Scope::Local;
        self
    }
}

fn mixer(nets: Vec<Net>) -> FlgUnit {
    FlgUnit {
        path: "blocks/Mixer.xml".into(),
        kind: BK::Fb,
        name: "Mixer".into(),
        number: 20,
        lang: Lang::Lad,
        ob_type: None,
        sections: vec![
            ("Input".into(), vec![]),
            ("Output".into(), vec![]),
            ("Static".into(), vec![mem("running", "Bool")]),
        ],
        nets,
        comment: None,
    }
}

fn mixer_nets() -> Vec<Net> {
    vec![
        net(
            "S-RUN",
            "run latch",
            logic(
                and(vec![
                    or(vec![lf(g("start_btn")), lf(l("running"))]),
                    nlf(g("stop_btn")),
                ]),
                vec![Coil::Coil(l("running"))],
            ),
        ),
        net(
            "S-REQ",
            "agitate request to the F-program",
            logic(
                and(vec![lf(l("running")), nlf(g("MixHmi.maint"))]),
                vec![Coil::Coil(g("MixData.agit_req"))],
            ),
        ),
        net(
            "S-HEAT",
            "heater",
            logic(
                and(vec![
                    lf(l("running")),
                    Expr::Cmp(Cmp::Lt, gi("MixData.temp"), int(80)),
                ]),
                vec![Coil::Coil(g("heat_on"))],
            ),
        ),
        net(
            "S-FULL",
            "full indication",
            logic(
                Expr::Cmp(Cmp::Ge, gi("MixData.level"), gi("MixData.max_level")),
                vec![Coil::Coil(g("MixHmi.full"))],
            ),
        ),
    ]
}

fn lamps(nets: Vec<Net>) -> FlgUnit {
    FlgUnit {
        path: "blocks/Lamps.xml".into(),
        kind: BK::Fc,
        name: "Lamps".into(),
        number: 21,
        lang: Lang::Lad,
        ob_type: None,
        sections: vec![
            ("Input".into(), vec![]),
            ("Output".into(), vec![]),
            ("Return".into(), vec![mem("Ret_Val", "Void")]),
        ],
        nets,
        comment: None,
    }
}

fn lamps_nets() -> Vec<Net> {
    vec![
        net(
            "L-LAMP",
            "run lamp",
            logic(lf(g("MixData.agit_req")), vec![Coil::Coil(g("lamp_run"))]),
        ),
        net(
            "L-ALARM",
            "alarm lamp",
            logic(
                or(vec![nlf(g("lid_closed")), lf(g("MixHmi.full"))]),
                vec![Coil::Coil(g("lamp_alarm"))],
            ),
        ),
    ]
}

fn ob(path: &str, name: &str, number: u32, ty: &str, nets: Vec<Net>) -> FlgUnit {
    FlgUnit {
        path: path.into(),
        kind: BK::Ob,
        name: name.into(),
        number,
        lang: Lang::Lad,
        ob_type: Some(ty.into()),
        sections: vec![("Temp".into(), vec![]), ("Constant".into(), vec![])],
        nets,
        comment: None,
    }
}

fn main_nets() -> Vec<Net> {
    vec![
        net(
            "K-M1",
            "mixer sequence",
            call(None, "Mixer", Some(g("Mixer_DB")), vec![]),
        ),
        net("K-M2", "lamps", call(None, "Lamps", None, vec![])),
    ]
}
fn fast_nets() -> Vec<Net> {
    vec![net("K-F1", "scaling", call(None, "Scale", None, vec![]))]
}

fn mix_data(max: &str, agit_retain: Option<bool>) -> GlobalDb {
    let mut mx = mem("max_level", "Int");
    mx.start = Some(max.into());
    let mut ar = mem("agit_req", "Bool");
    ar.retain = agit_retain;
    GlobalDb {
        path: "blocks/MixData.xml".into(),
        name: "MixData".into(),
        number: 30,
        f_db: false,
        members: vec![
            ar,
            mem("level", "Int"),
            mx,
            mem("standstill", "Bool"),
            mem("temp", "Int"),
        ],
        comment: Some("standard data read by the F-program".into()),
    }
}
fn mix_hmi(full_start: Option<&str>) -> GlobalDb {
    let mut f = mem("full", "Bool");
    f.start = full_start.map(str::to_owned);
    GlobalDb {
        path: "blocks/MixHmi.xml".into(),
        name: "MixHmi".into(),
        number: 31,
        f_db: false,
        members: vec![
            mem("maint", "Bool"),
            f,
            mem("bypass", "Bool"),
            mem("spare", "Bool"),
        ],
        comment: None,
    }
}

fn idb(name: &str, fb: &str) -> String {
    format!("{SYN}DATA_BLOCK \"{name}\"\nVERSION : 0.1\n\"{fb}\"\nBEGIN\nEND_DATA_BLOCK\n")
}

fn old_fb(nets: Vec<Net>) -> FlgUnit {
    FlgUnit {
        path: "safety/F_MixOld.xml".into(),
        kind: BK::Fb,
        name: "F_MixOld".into(),
        number: 13,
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

fn files() -> Vec<File> {
    vec![
        tpl(IO, &tags()),
        File::Flg(f_main(f_main_nets())),
        File::Flg(lock_fc(
            "safety/F_LockLogic.xml",
            "F_LockLogic",
            11,
            "Y-LOCK",
            5,
        )),
        File::Flg(lock_fc(
            "safety/F_LockAlt.xml",
            "F_LockAlt",
            12,
            "Y-ALT",
            50,
        )),
        File::Flg(old_fb(vec![net(
            "Q-OLD",
            "old agitator STO",
            logic(lf(g("lid_closed")), vec![Coil::Coil(g("agit_sto"))]),
        )])),
        tpl("safety/F_MixMain_DB.db", &idb("F_MixMain_DB", "F_MixMain")),
        File::Flg(mixer(mixer_nets())),
        tpl("blocks/Mixer_DB.db", &idb("Mixer_DB", "Mixer")),
        File::Flg(lamps(lamps_nets())),
        tpl(
            SC,
            &format!(
                "{SYN}// scaling of raw inputs (standard, fast cyclic)\nFUNCTION \"Scale\" : Void\n{{ S7_Optimized_Access := 'TRUE' }}\nVERSION : 0.1\nBEGIN\n\t«Z-LVL»\"MixData\".level := \"level_raw\" / 4;«/» // LP:Z-LVL\n\t«Z-STILL»\"MixData\".standstill := \"enc_speed\" < 2;«/» // LP:Z-STILL\n\t«Z-TMP»\"MixData\".temp := \"temp_raw\" / 10;«/» // LP:Z-TMP\nEND_FUNCTION\n"
            ),
        ),
        File::Db(mix_data("900", None)),
        File::Db(mix_hmi(None)),
        File::Flg(ob("obs/Main.xml", "Main", 1, "ProgramCycle", main_nets())),
        File::Flg(ob(
            "obs/FastCyc.xml",
            "FastCyc",
            30,
            "CyclicInterrupt",
            fast_nets(),
        )),
        File::Flg(ob(
            "obs/FOB_RTG1.xml",
            "FOB_RTG1",
            123,
            "CyclicInterrupt",
            vec![net(
                "K-R1",
                "F-runtime group",
                call(None, "F_MixMain", Some(g("F_MixMain_DB")), vec![]),
            )],
        )),
    ]
}

const AB: &str = "SF-01:in SF-02:in";

fn elements() -> Vec<El> {
    use Kind::{Flg, Other, Scl};
    vec![
        el(
            "X-LID",
            Flg,
            AB,
            "01 02 03 08",
            "two-channel lid switch",
            "lid_ok sets/resets run_en (agitator, dosing)",
        )
        .pool("fmain"),
        el(
            "X-ES",
            Flg,
            AB,
            "01 02 03",
            "two-channel E-stop",
            "es_ok sets/resets run_en",
        )
        .pool("fmain"),
        el(
            "X-ACKT",
            Flg,
            AB,
            "01 06",
            "acknowledge held 2 s",
            "ack_long sets run_en",
        ),
        el(
            "X-SET",
            Flg,
            AB,
            "01 02 03 07",
            "run enable set",
            "run_en gates agitator and dosing",
        )
        .pool("fmain"),
        el(
            "X-RST",
            Flg,
            AB,
            "01 02 07",
            "run enable reset",
            "run_en gates agitator and dosing",
        )
        .pool("fmain"),
        el(
            "X-AGIT",
            Flg,
            "SF-01:in",
            "01 02 03 07 08",
            "agitator STO",
            "writes the SF-01 output",
        )
        .pool("fmain"),
        el(
            "X-DOSE",
            Flg,
            "SF-02:in",
            "01 03 04 08",
            "dosing valve with level limit",
            "writes the SF-02 output",
        )
        .pool("fmain"),
        el(
            "X-LOCK",
            Other,
            "SF-03:in",
            "",
            "call of F_LockLogic",
            "writes the SF-03 output through the FC output",
        ),
        el(
            "X-DIAG",
            Flg,
            "",
            "01 02",
            "lid open diagnostic static (never read)",
            "diag_lid is not read",
        )
        .pool("fmain")
        .decoy(),
        el(
            "Y-LOCK",
            Flg,
            "SF-03:in",
            "01 04 05 08",
            "lock while speed > 5 or not standstill",
            "FC output wired to the SF-03 output",
        ),
        el(
            "Y-ALT",
            Flg,
            "",
            "01 04 05",
            "alternative lock FC (not called)",
            "F_LockAlt is not called",
        )
        .decoy(),
        el(
            "Q-OLD",
            Flg,
            "",
            "01 08",
            "uncalled F-FB writing the agitator STO",
            "F_MixOld is not called",
        )
        .decoy(),
        el(
            "S-RUN",
            Flg,
            "SF-01:in",
            "01 02 03",
            "mixer run latch",
            "running drives the agitate request",
        )
        .pool("mixer"),
        el(
            "S-REQ",
            Flg,
            "SF-01:in",
            "01 02 03 07",
            "agitate request to the F-program",
            "MixData.agit_req gates the agitator STO",
        )
        .pool("mixer"),
        el(
            "S-HEAT",
            Flg,
            "",
            "01 03 04 05",
            "heater",
            "heater output only",
        )
        .pool("mixer"),
        el(
            "S-FULL",
            Flg,
            "",
            "04 07",
            "full indication",
            "reads the level and limit, writes only an HMI flag",
        )
        .decoy(),
        el("L-LAMP", Flg, "", "01 02 07", "run lamp", "lamp only")
            .pool("stdg")
            .decoy(),
        el("L-ALARM", Flg, "", "01 02 03", "alarm lamp", "lamp only").pool("stdg"),
        el(
            "Z-LVL",
            Scl,
            "SF-02:in",
            "05",
            "level scaling (fast cyclic task)",
            "MixData.level is compared with the maximum level",
        ),
        el(
            "Z-STILL",
            Scl,
            "SF-03:in",
            "04 05",
            "standstill flag (fast cyclic task)",
            "MixData.standstill feeds the lid lock",
        ),
        el("Z-TMP", Scl, "", "05", "temperature scaling", "heater only"),
        el(
            "K-M1",
            Other,
            "SF-01:in",
            "",
            "Main calls Mixer",
            "Mixer writes the agitate request",
        ),
        el("K-M2", Other, "", "", "Main calls Lamps", "lamps only"),
        el(
            "K-F1",
            Other,
            "SF-02:in SF-03:in",
            "",
            "FastCyc calls Scale",
            "Scale writes level and standstill",
        ),
        el(
            "K-R1",
            Other,
            "SF-01:in SF-02:in SF-03:in",
            "",
            "FOB_RTG1 calls F_MixMain",
            "the F-program",
        ),
        el(
            "X-TLC",
            Other,
            AB,
            "",
            "tag lid_closed address",
            "lid switch channel 1",
        ),
        el(
            "X-TES",
            Other,
            "SF-03:in",
            "",
            "tag enc_speed address",
            "speed input of the lid lock and the standstill flag",
        ),
        el(
            "X-TLA",
            Other,
            "",
            "",
            "tag lamp_alarm address",
            "lamp only",
        ),
        el(
            "D-MAX",
            Other,
            "SF-02:in",
            "",
            "MixData.max_level start value 900",
            "never written by code: limit of the dosing valve",
        ),
        el(
            "D-AREQ",
            Other,
            "SF-01:in",
            "",
            "MixData.agit_req retain flag",
            "written every scan by Mixer; read by the F-program in another task",
        ),
        el(
            "D-FULL",
            Other,
            "",
            "",
            "MixHmi.full start value",
            "lamp and HMI only",
        ),
    ]
}

fn moved<F: Fn(&mut Vec<Net>)>(base: Vec<Net>, f: F) -> Vec<Net> {
    let mut v = base;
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
    let with_comment = |el: &str, c: &str| {
        let mut x = f_main_nets().into_iter().find(|n| n.el == el).expect("net");
        x.comment = Some(c.into());
        Edit::Net(el.into(), x)
    };
    let with_title = |el: &str, t: &str| {
        let mut x = f_main_nets().into_iter().find(|n| n.el == el).expect("net");
        x.title = t.into();
        Edit::Net(el.into(), x)
    };
    let mut fm_c = f_main(f_main_nets());
    fm_c.comment = Some("SYNTHETIC mixer F-program main block (lid interlock, rev 2)".into());
    let mut md_c = mix_data("900", None);
    md_c.comment = Some("data from the standard program to the F-program".into());
    let lay = |f: fn(&mut Layout)| {
        let mut x = Layout::default();
        f(&mut x);
        Edit::Lay(x)
    };
    vec![
        n(
            "c1",
            "X-AGIT",
            "network comment added",
            vec![with_comment(
                "X-AGIT",
                "agitator only with run enable and request",
            )],
        ),
        n(
            "c2",
            "X-LID",
            "block comment changed",
            vec![Edit::File(File::Flg(fm_c))],
        ),
        n(
            "c3",
            "X-DOSE",
            "network title changed (marker kept)",
            vec![with_title("X-DOSE", "dosing valve, level below maximum")],
        ),
        n(
            "c4",
            "D-MAX",
            "DB comment changed",
            vec![Edit::File(File::Db(md_c))],
        ),
        n(
            "c5",
            "X-LID",
            "second culture texts (de-DE) on all titles and comments",
            vec![lay(|l| l.second_culture = true)],
        ),
        n(
            "c6",
            "Z-STILL",
            "SCL end-of-line comment changed",
            vec![super::tx(
                SC,
                "// LP:Z-STILL",
                "// LP:Z-STILL encoder below 2 rpm",
            )],
        ),
        n(
            "l1",
            "X-SET",
            "UId renumbering",
            vec![lay(|l| l.uid_base = 40)],
        ),
        n(
            "l2",
            "X-SET",
            "ID renumbering",
            vec![lay(|l| l.id_base = 10)],
        ),
        n(
            "l3",
            "X-DOSE",
            "wire sink order reversed (driver first)",
            vec![lay(|l| l.reverse_sinks = true)],
        ),
        n(
            "l4",
            "X-ES",
            "pretty-printed network source",
            vec![lay(|l| l.pretty = true)],
        ),
        n(
            "l5",
            "X-ES",
            "export date changed",
            vec![lay(|l| l.created = "2026-12-18T14:22:05.1234567Z".into())],
        ),
        n(
            "l6",
            "Z-LVL",
            "SCL indentation tabs to spaces",
            vec![Edit::Ws(SC.into(), Ws::Indent)],
        ),
        n(
            "l7",
            "Z-LVL",
            "SCL CRLF line endings",
            vec![Edit::Ws(SC.into(), Ws::Crlf)],
        ),
        n(
            "l8",
            "X-ES",
            "pretty-printed network source indented with spaces",
            vec![lay(|l| {
                l.pretty = true;
                l.indent = "  ".into();
            })],
        ),
        // MO-09
        hand(
            "MO-09",
            "a",
            "X-TLC",
            "tag lid_closed %I0.0 -> %I0.6",
            Truth::Beh,
            vec![super::ch("X-TLC", "%I0.0", "%I0.6")],
            "lid switch read from another input",
        ),
        hand(
            "MO-09",
            "b",
            "X-ES",
            "E-stop channels swapped",
            Truth::Refactor,
            vec![Edit::Net(
                "X-ES".into(),
                net(
                    "X-ES",
                    "E-stop, two channels",
                    logic(
                        and(vec![lf(g("es_b")), lf(g("es_a"))]),
                        vec![Coil::Coil(l("es_ok"))],
                    ),
                ),
            )],
            "AND of both channels is symmetric",
        ),
        hand(
            "MO-09",
            "c",
            "X-TES",
            "tag enc_speed %IW64 -> %IW70",
            Truth::Beh,
            vec![super::ch("X-TES", "%IW64", "%IW70")],
            "speed word read from another address",
        ),
        hand(
            "MO-09",
            "d",
            "X-TLA",
            "tag lamp_alarm %Q0.2 -> %Q0.5",
            Truth::Beh,
            vec![super::ch("X-TLA", "%Q0.2", "%Q0.5")],
            "lamp only",
        ),
        // MO-10
        hand(
            "MO-10",
            "a",
            "X-LOCK",
            "lid lock calls F_LockAlt (limit 50) instead of F_LockLogic",
            Truth::Beh,
            vec![Edit::Net(
                "X-LOCK".into(),
                net(
                    "X-LOCK",
                    "lid lock",
                    call(
                        None,
                        "F_LockAlt",
                        None,
                        vec![
                            ("speed", false, gi("enc_speed")),
                            ("still", false, g("MixData.standstill")),
                            ("lock", true, g("lid_lock")),
                        ],
                    ),
                ),
            )],
            "same interface, different speed limit",
        ),
        hand(
            "MO-10",
            "b",
            "K-R1",
            "FOB_RTG1 also calls the old F-FB F_MixOld (new instance DB)",
            lb("SF-01:in"),
            vec![
                Edit::File(File::Flg(ob(
                    "obs/FOB_RTG1.xml",
                    "FOB_RTG1",
                    123,
                    "CyclicInterrupt",
                    vec![
                        net(
                            "K-R1",
                            "F-runtime group",
                            call(None, "F_MixMain", Some(g("F_MixMain_DB")), vec![]),
                        ),
                        net(
                            "K-R2",
                            "old",
                            call(None, "F_MixOld", Some(g("F_MixOld_DB")), vec![]),
                        ),
                    ],
                ))),
                Edit::Add(tpl(
                    "safety/F_MixOld_DB.db",
                    &idb("F_MixOld_DB", "F_MixOld"),
                )),
            ],
            "F_MixOld now runs in the F-runtime group and writes the agitator STO from the lid switch alone",
        ),
        // MO-11
        hand(
            "MO-11",
            "a",
            "X-SET",
            "run-enable set network moved after the agitator network",
            lk(&["X-SET", "X-AGIT"]),
            vec![Edit::File(File::Flg(f_main(moved(f_main_nets(), |v| {
                let x = v.remove(3);
                v.insert(5, x);
            }))))],
            "agitator reads last scan's run enable",
        )
        .hop("NS"),
        hand(
            "MO-11",
            "b",
            "X-AGIT",
            "agitator coil replaced by set coil (reset network added)",
            Truth::Beh,
            vec![Edit::File(File::Flg(f_main(moved(f_main_nets(), |v| {
                v[5] = net(
                    "X-AGIT",
                    "agitator STO",
                    logic(
                        and(vec![lf(l("run_en")), lf(g("MixData.agit_req"))]),
                        vec![Coil::Set(g("agit_sto"))],
                    ),
                );
                v.insert(
                    6,
                    net(
                        "X-AGR",
                        "agitator STO reset",
                        logic(
                            or(vec![nlf(l("run_en")), nlf(g("MixData.agit_req"))]),
                            vec![Coil::Reset(g("agit_sto"))],
                        ),
                    ),
                );
            }))))],
            "latch instead of a coil (same steady state, structural change across scans)",
        ),
        hand(
            "MO-11",
            "c",
            "L-ALARM",
            "lamp networks reordered",
            lb(""),
            vec![Edit::File(File::Flg(lamps(moved(lamps_nets(), |v| {
                v.swap(0, 1);
            }))))],
            "lamps only",
        ),
        // MO-12
        hand(
            "MO-12",
            "a",
            "K-F1",
            "Scale call moved from FastCyc to Main",
            Truth::Beh,
            vec![
                Edit::File(File::Flg(ob(
                    "obs/Main.xml",
                    "Main",
                    1,
                    "ProgramCycle",
                    moved(main_nets(), |v| v.extend(fast_nets())),
                ))),
                Edit::File(File::Flg(ob(
                    "obs/FastCyc.xml",
                    "FastCyc",
                    30,
                    "CyclicInterrupt",
                    vec![],
                ))),
            ],
            "feeders of SF-02/SF-03 now written in another task",
        ),
        hand(
            "MO-12",
            "b",
            "K-M2",
            "Lamps call moved from Main to FastCyc",
            Truth::Beh,
            vec![
                Edit::File(File::Flg(ob(
                    "obs/Main.xml",
                    "Main",
                    1,
                    "ProgramCycle",
                    moved(main_nets(), |v| {
                        v.pop();
                    }),
                ))),
                Edit::File(File::Flg(ob(
                    "obs/FastCyc.xml",
                    "FastCyc",
                    30,
                    "CyclicInterrupt",
                    moved(fast_nets(), |v| {
                        v.push(net("K-M2", "lamps", call(None, "Lamps", None, vec![])));
                    }),
                ))),
            ],
            "lamps only",
        ),
        // MO-13
        hand(
            "MO-13",
            "a",
            "Z-STILL",
            "Main writes the standstill flag from the HMI",
            lb("SF-03:in"),
            vec![Edit::File(File::Flg(ob(
                "obs/Main.xml",
                "Main",
                1,
                "ProgramCycle",
                moved(main_nets(), |v| {
                    v.push(net(
                        "K-M3",
                        "standstill override",
                        logic(
                            lf(g("MixHmi.maint")),
                            vec![Coil::Coil(g("MixData.standstill"))],
                        ),
                    ));
                }),
            )))],
            "second writer of a safety-read standard flag in another task",
        )
        .hop("X"),
        hand(
            "MO-13",
            "b",
            "S-REQ",
            "FastCyc writes the agitate request from the start button",
            lb("SF-01:in"),
            vec![Edit::File(File::Flg(ob(
                "obs/FastCyc.xml",
                "FastCyc",
                30,
                "CyclicInterrupt",
                moved(fast_nets(), |v| {
                    v.push(net(
                        "K-F2",
                        "agitate request",
                        logic(lf(g("start_btn")), vec![Coil::Coil(g("MixData.agit_req"))]),
                    ));
                }),
            )))],
            "second writer of a safety-read standard flag in another task",
        )
        .hop("X"),
        // MO-17
        hand(
            "MO-17",
            "a",
            "X-SET",
            "static run_en -> run_ok",
            Truth::Rename,
            vec![rn("safety/F_MixMain.xml", "run_en", "run_ok")],
            "consistent rename",
        ),
        hand(
            "MO-17",
            "b",
            "Z-STILL",
            "MixData member standstill -> still_flag",
            Truth::Rename,
            vec![
                rn("blocks/MixData.xml", "standstill", "still_flag"),
                rn("safety/F_MixMain.xml", "standstill", "still_flag"),
                rn(SC, "standstill", "still_flag"),
            ],
            "consistent rename",
        ),
        hand(
            "MO-17",
            "c",
            "S-HEAT",
            "tag heat_on -> heater_on",
            Truth::Rename,
            vec![
                rn(IO, "heat_on", "heater_on"),
                rn("blocks/Mixer.xml", "heat_on", "heater_on"),
            ],
            "consistent rename off the paths",
        ),
        hand(
            "MO-17",
            "d",
            "Y-LOCK",
            "F-FC F_LockLogic -> F_LidLock",
            Truth::Rename,
            vec![
                rn("safety/F_LockLogic.xml", "F_LockLogic", "F_LidLock"),
                rn("safety/F_MixMain.xml", "F_LockLogic", "F_LidLock"),
            ],
            "consistent block rename",
        ),
        hand(
            "MO-17",
            "e",
            "S-RUN",
            "Mixer static running -> is_running",
            Truth::Rename,
            vec![rn("blocks/Mixer.xml", "running", "is_running")],
            "consistent rename",
        ),
        // MO-18
        hand(
            "MO-18",
            "a",
            "X-RST",
            "OR terms reordered",
            Truth::Refactor,
            vec![Edit::Net(
                "X-RST".into(),
                net(
                    "X-RST",
                    "run enable reset",
                    logic(
                        or(vec![nlf(l("lid_ok")), nlf(l("es_ok"))]),
                        vec![Coil::Reset(l("run_en"))],
                    ),
                ),
            )],
            "commutativity",
        ),
        hand(
            "MO-18",
            "b",
            "X-SET",
            "AND terms reordered",
            Truth::Refactor,
            vec![Edit::Net(
                "X-SET".into(),
                net(
                    "X-SET",
                    "run enable set",
                    logic(
                        and(vec![lf(l("ack_long")), lf(l("lid_ok")), lf(l("es_ok"))]),
                        vec![Coil::Set(l("run_en"))],
                    ),
                ),
            )],
            "commutativity",
        ),
        hand(
            "MO-18",
            "c",
            "Y-LOCK",
            "OR terms reordered",
            Truth::Refactor,
            vec![Edit::Net(
                "Y-LOCK".into(),
                net(
                    "Y-LOCK",
                    "lock while turning",
                    logic(
                        or(vec![
                            nlf(l("still")),
                            Expr::Cmp(Cmp::Gt, gt("speed", "Int").local(), int(5)),
                        ]),
                        vec![Coil::Coil(l("lock"))],
                    ),
                ),
            )],
            "commutativity",
        ),
        hand(
            "MO-18",
            "d",
            "X-DOSE",
            "comparison operands swapped (a < b -> b > a)",
            Truth::Refactor,
            vec![Edit::Net(
                "X-DOSE".into(),
                net(
                    "X-DOSE",
                    "dosing valve",
                    logic(
                        and(vec![
                            lf(l("run_en")),
                            Expr::Cmp(Cmp::Gt, gi("MixData.max_level"), gi("MixData.level")),
                        ]),
                        vec![Coil::Coil(g("dose_valve"))],
                    ),
                ),
            )],
            "same comparison",
        ),
        hand(
            "MO-18",
            "e",
            "S-REQ",
            "De Morgan with a NOT box",
            Truth::Refactor,
            vec![Edit::Net(
                "S-REQ".into(),
                net(
                    "S-REQ",
                    "agitate request to the F-program",
                    logic(
                        Expr::Not(Box::new(or(vec![nlf(l("running")), lf(g("MixHmi.maint"))]))),
                        vec![Coil::Coil(g("MixData.agit_req"))],
                    ),
                ),
            )],
            "De Morgan",
        ),
        // MO-19
        hand(
            "MO-19",
            "a",
            "D-MAX",
            "MixData.max_level start value 900 -> 950",
            Truth::Beh,
            vec![Edit::File(File::Db(mix_data("950", None)))],
            "never written by code: start value read at runtime (R1)",
        ),
        hand(
            "MO-19",
            "b",
            "D-AREQ",
            "MixData.agit_req made retentive",
            Truth::Beh,
            vec![Edit::File(File::Db(mix_data("900", Some(true))))],
            "restart value of the agitate request until Mixer first writes it",
        )
        .qual("restart-only"),
        hand(
            "MO-19",
            "c",
            "D-FULL",
            "MixHmi.full start value TRUE",
            Truth::Beh,
            vec![Edit::File(File::Db(mix_hmi(Some("TRUE"))))],
            "lamp/HMI flag only",
        ),
        // MO-20
        hand(
            "MO-20",
            "a",
            "L-LAMP",
            "Lamps writes an unused spare flag",
            lb(""),
            vec![Edit::File(File::Flg(lamps(moved(lamps_nets(), |v| {
                v.push(net(
                    "L-SPARE",
                    "spare",
                    logic(lf(g("lid_closed")), vec![Coil::Coil(g("MixHmi.spare"))]),
                ));
            }))))],
            "MixHmi.spare is not read",
        ),
        hand(
            "MO-20",
            "b",
            "L-ALARM",
            "alarm-lamp network deleted",
            lb(""),
            vec![Edit::File(File::Flg(lamps(moved(lamps_nets(), |v| {
                v.pop();
            }))))],
            "lamp_alarm is not read",
        ),
        hand(
            "MO-20",
            "c",
            "Q-OLD",
            "uncalled F_MixOld deleted",
            lb(""),
            vec![Edit::Remove("safety/F_MixOld.xml".into())],
            "dead block",
        ),
        hand(
            "MO-20",
            "d",
            "Q-OLD",
            "uncalled F_MixOld also writes the dosing valve",
            lb(""),
            vec![Edit::File(File::Flg(old_fb(vec![
                net(
                    "Q-OLD",
                    "old agitator STO",
                    logic(lf(g("lid_closed")), vec![Coil::Coil(g("agit_sto"))]),
                ),
                net(
                    "Q-OLD2",
                    "old dosing",
                    logic(lf(g("es_a")), vec![Coil::Coil(g("dose_valve"))]),
                ),
            ])))],
            "F_MixOld stays uncalled",
        ),
        // misc
        hand(
            "MO-02",
            "c",
            "X-LOCK",
            "lid lock standstill input from the HMI",
            Truth::Beh,
            vec![Edit::Net(
                "X-LOCK".into(),
                net(
                    "X-LOCK",
                    "lid lock",
                    call(
                        None,
                        "F_LockLogic",
                        None,
                        vec![
                            ("speed", false, gi("enc_speed")),
                            ("still", false, g("MixHmi.maint")),
                            ("lock", true, g("lid_lock")),
                        ],
                    ),
                ),
            )],
            "standstill source changed",
        ),
        hand(
            "MO-05",
            "c",
            "Z-LVL",
            "level scale divisor 4 -> 5",
            Truth::Beh,
            vec![super::ch("Z-LVL", "/ 4;", "/ 5;")],
            "scaled level compared with the dosing limit",
        ),
    ]
}

pub(super) fn machine() -> Machine {
    Machine {
        id: "MIX",
        title: "Batch mixer with lid interlock",
        vendor: "siemens",
        files: files(),
        els: elements(),
        sfs: vec![
            Sf { id: "SF-01", name: "Agitator STO (lid closed, E-stop, acknowledged)", outputs: vec!["\"agit_sto\""], inputs: vec!["\"lid_closed\"", "\"es_a\""] },
            Sf { id: "SF-02", name: "Dosing valve off (lid, E-stop, maximum level)", outputs: vec!["\"dose_valve\""], inputs: vec![] },
            Sf { id: "SF-03", name: "Lid lock while the agitator turns", outputs: vec!["\"lid_lock\""], inputs: vec![] },
        ],
        hints: r#"{
  "schema": "logicproof.model-hints/1",
  "source": "user",
  "tasks": [
    { "ob": "Main", "kind": "program-cycle" },
    { "ob": "FastCyc", "kind": "cyclic" },
    { "ob": "FOB_RTG1", "kind": "cyclic" }
  ],
  "runtime_groups": [
    { "id": "RTG1", "main_block": "F_MixMain", "calling_ob": "FOB_RTG1" }
  ],
  "f_io": [
    { "tag": "lid_closed", "direction": "in", "module": "F-DI 8x24VDC", "channel": "0" },
    { "tag": "lid_locked_fb", "direction": "in", "module": "F-DI 8x24VDC", "channel": "1" },
    { "tag": "es_a", "direction": "in", "module": "F-DI 8x24VDC", "channel": "2" },
    { "tag": "es_b", "direction": "in", "module": "F-DI 8x24VDC", "channel": "3" },
    { "tag": "agit_sto", "direction": "out", "module": "F-DQ 4x24VDC", "channel": "0" },
    { "tag": "dose_valve", "direction": "out", "module": "F-DQ 4x24VDC", "channel": "1" },
    { "tag": "lid_lock", "direction": "out", "module": "F-DQ 4x24VDC", "channel": "2" }
  ],
  "standard_io": ["ack", "start_btn", "stop_btn", "enc_speed", "level_raw", "temp_raw", "heat_on", "lamp_run", "lamp_alarm"]
}
"#
        .into(),
        pools: vec![
            ("fmain", vec!["g:lid_closed", "g:lid_locked_fb", "g:es_a", "g:es_b", "l:es_ok", "l:lid_ok", "l:ack_long", "l:run_en"]),
            ("mixer", vec!["g:start_btn", "g:stop_btn", "g:MixHmi.maint", "l:running"]),
            ("stdg", vec!["g:start_btn", "g:stop_btn", "g:MixHmi.maint", "g:MixHmi.full", "g:lid_closed"]),
        ],
        bypass: "g:MixHmi.bypass",
        hand: hands(),
        sanity: vec![
            ("SF-01", V::NotAffected, "identical copy: no change"),
            ("SF-02", V::NotAffected, "identical copy: no change"),
            ("SF-03", V::NotAffected, "identical copy: no change"),
        ],
        tasks: vec![
            "Main (program-cycle, OB1): Mixer (Mixer_DB), Lamps",
            "FastCyc (cyclic, OB30): Scale",
            "FOB_RTG1 (cyclic, OB123): F-runtime group RTG1, main block F_MixMain (F_MixMain_DB) -> F_LockLogic",
            "not called: F_MixOld (F-FB), F_LockAlt (F-FC)",
        ],
        seed: super::SEED2,
        rules: None,
    }
}
