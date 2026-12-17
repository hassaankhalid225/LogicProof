//! `PAL`: palletiser with light-curtain muting, Siemens (SYNTHETIC).
//!
//! F-runtime group RTG1 (`FOB_RTG1`, main block `F_Main`, SIMATIC SD `.s7dcl`): an `ESTOP1`
//! E-stop evaluation, a two-channel light curtain, a muting multi-instance `F_Mute` (two
//! muting sensors, enable from standard data, maximum muting time from the F-DB `F_Par`), the
//! infeed conveyor STO (SF-01), the layer hoist STO with door and layer-limit hold (SF-02) and
//! the pallet discharge STO in an FBD network (SF-03). Standard code (`Main` OB → `Pallet` FB)
//! feeds `PalData` (conveyor run request, muting enable, layer counter) to the F-program.
//! `Startup` sets the muting enable once. Decoys: a killed temp definition, an uncalled F-FB
//! and an uncalled standard FC that write SF outputs or feeders, lamps.
//!
//! UNVERIFIED Siemens assumptions: an F-program may read standard DB members and standard
//! input tags directly (real projects need F-conformant access, not modelled); SD SCL networks
//! accept multi-instance calls and IEC timer calls like SCL sources; an SCL source OB is
//! accepted next to SD blocks.

use super::{Edit, El, File, Hand, Kind, Machine, Sf, Truth, Ws, ch, el, hand, rn, tpl, tx};
use crate::model::{GlobalDb, Member, mem};
use crate::project::V;

const FM: &str = "safety/F_Main.s7dcl";
const FMU: &str = "safety/F_Mute.s7dcl";
const PL: &str = "blocks/Pallet.scl";
const IO: &str = "PLC tags/IO.xml";
const MAIN: &str = "obs/Main.scl";
const FOB: &str = "obs/FOB_RTG1.scl";
const SU: &str = "obs/Startup.scl";
const HMI: &str = "blocks/Hmi.scl";
const PD: &str = "blocks/PalData.db";

const SYN_SD: &str = "// SYNTHETIC: lp-eval holdout2 corpus, machine PAL. Hand-written; not a TIA Portal export; names invented.\n";
const SYN: &str = "// SYNTHETIC: lp-eval holdout2 corpus, machine PAL. Hand-written; not a TIA Portal export; names invented.\n";

fn tags() -> String {
    let rows: &[(&str, &str, &str, Option<&str>)] = &[
        ("lc_a", "Bool", "%I0.0", None),
        ("lc_b", "Bool", "%I0.1", Some("P-TLC")),
        ("mute_s1", "Bool", "%I0.2", None),
        ("mute_s2", "Bool", "%I0.3", None),
        ("es_ch", "Bool", "%I0.4", None),
        ("door_closed", "Bool", "%I0.5", Some("P-TDC")),
        ("ack_btn", "Bool", "%I0.6", None),
        ("pallet_present", "Bool", "%I1.0", Some("P-TPP")),
        ("layer_done", "Bool", "%I1.1", None),
        ("pallet_removed", "Bool", "%I1.2", None),
        ("conv_sto", "Bool", "%Q4.0", None),
        ("hoist_sto", "Bool", "%Q4.1", None),
        ("disch_sto", "Bool", "%Q4.2", None),
        ("lamp_run", "Bool", "%Q0.0", None),
        ("lamp_mute", "Bool", "%Q0.1", Some("P-TLM")),
    ];
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- SYNTHETIC: lp-eval holdout2 corpus, machine PAL. Hand-written; not a TIA Portal export; names invented. -->\n<Document>\n  <Engineering version=\"V19\" />\n  <SW.Tags.PlcTagTable ID=\"0\">\n    <AttributeList><Name>IO</Name></AttributeList>\n    <ObjectList>\n",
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

fn f_main() -> String {
    format!(
        r#"{SYN_SD}{{ S7_Optimized := "TRUE"; S7_PreferredLanguage := "SCL"; S7_Safety := "TRUE" }}
FUNCTION_BLOCK "F_Main"
    VAR
        es : ESTOP1;
        mute : "F_Mute";
        mute2 : "F_Mute";
        es_ok : Bool;
        lc_ok : Bool;
        muted : Bool;
        hoist_hold : Bool;
        lc_trip : Bool;
    END_VAR
    VAR_TEMP
        t_ok : Bool;
    END_VAR

    {{ S7_Language := "FBD" }}
    NETWORK
        // LP:P-ES E-stop evaluation
        RUNG
            «P-ES»#es.ESTOP1(
                E_STOP := "es_ch",
                ACK_NEC := TRUE,
                ACK := "ack_btn",
                Q => #es_ok
            )«/»
        END_RUNG
    END_NETWORK

    {{ S7_Language := "SCL" }}
    NETWORK
        «P-LC»#lc_ok := "lc_a" AND "lc_b";«/» // LP:P-LC light curtain, both channels
        «P-MUTE»#mute(s1 := "mute_s1", s2 := "mute_s2", lc_ok := #lc_ok, en := "PalData".mute_en, active => #muted);«/» // LP:P-MUTE
    END_NETWORK

    {{ S7_Language := "SCL" }}
    NETWORK
        «P-KILL»#t_ok := "PalHmi".force_on;«/» // LP:P-KILL
        «P-CTMP»#t_ok := "door_closed" AND #lc_ok;«/» // LP:P-CTMP
        «P-CONV»"conv_sto" := #es_ok AND (#lc_ok OR #muted) AND "PalData".conv_run;«/» // LP:P-CONV
    END_NETWORK

    {{ S7_Language := "SCL" }}
    NETWORK
        «P-HL»IF "PalData".layer_cnt >= "PalData".max_layers THEN #hoist_hold := TRUE; END_IF;«/» // LP:P-HL
        «P-HR»IF "ack_btn" AND NOT "PalData".conv_run THEN #hoist_hold := FALSE; END_IF;«/» // LP:P-HR
        «P-HOIST»"hoist_sto" := #es_ok AND "door_closed" AND NOT #hoist_hold;«/» // LP:P-HOIST
        «P-DIAG»IF NOT #lc_ok THEN #lc_trip := TRUE; END_IF;«/» // LP:P-DIAG
    END_NETWORK

    {{ S7_Language := "FBD" }}
    NETWORK
        // LP:P-DISCH pallet discharge
        RUNG #t_ok
            «P-DISCH»A( in2 := #es_ok )«/»
            Coil( "disch_sto" )
        END_RUNG
    END_NETWORK
END_FUNCTION_BLOCK
"#
    )
}

fn f_mute() -> String {
    format!(
        r#"{SYN_SD}{{ S7_Optimized := "TRUE"; S7_PreferredLanguage := "SCL"; S7_Safety := "TRUE" }}
FUNCTION_BLOCK "F_Mute"
    VAR_INPUT
        s1 : Bool;
        s2 : Bool;
        lc_ok : Bool;
        en : Bool;
    END_VAR
    VAR_OUTPUT
        active : Bool;
    END_VAR
    VAR
        t_mute : TON_TIME;
        both : Bool;
    END_VAR

    {{ S7_Language := "SCL" }}
    NETWORK
        // two-sensor muting with maximum muting time
        «M-BOTH»#both := #s1 AND #s2 AND #en;«/» // LP:M-BOTH
        «M-TMR»#t_mute(IN := #both AND NOT #lc_ok, PT := "F_Par".mute_max);«/» // LP:M-TMR
        «M-ACT»#active := #both AND NOT #t_mute.Q;«/» // LP:M-ACT
    END_NETWORK
END_FUNCTION_BLOCK
"#
    )
}

fn f_old() -> String {
    format!(
        r#"{SYN_SD}{{ S7_Optimized := "TRUE"; S7_PreferredLanguage := "SCL"; S7_Safety := "TRUE" }}
FUNCTION_BLOCK "F_MainOld"
    VAR_INPUT
        en : Bool;
    END_VAR

    {{ S7_Language := "SCL" }}
    NETWORK
        «P-OLD»"hoist_sto" := "door_closed" AND #en;«/» // LP:P-OLD (not called)
    END_NETWORK
END_FUNCTION_BLOCK
"#
    )
}

fn idb(name: &str, fb: &str) -> String {
    format!("{SYN}DATA_BLOCK \"{name}\"\nVERSION : 0.1\n\"{fb}\"\nBEGIN\nEND_DATA_BLOCK\n")
}

fn fpar(t: &str) -> GlobalDb {
    let mut m: Member = mem("mute_max", "Time");
    m.start = Some(t.into());
    GlobalDb {
        path: "blocks/F_Par.xml".into(),
        name: "F_Par".into(),
        number: 300,
        f_db: true,
        members: vec![m, mem("spare_t", "Time")],
        comment: Some("SYNTHETIC muting parameters".into()),
    }
}

fn files() -> Vec<File> {
    vec![
        tpl(IO, &tags()),
        tpl(FM, &f_main()),
        tpl(FMU, &f_mute()),
        tpl("safety/F_MainOld.s7dcl", &f_old()),
        tpl("safety/F_Main_DB.db", &idb("F_Main_DB", "F_Main")),
        File::Db(fpar("T#8S")),
        tpl(
            PD,
            &format!(
                "{SYN}// standard data read by the F-program\nDATA_BLOCK \"PalData\"\n{{ S7_Optimized_Access := 'TRUE' }}\nVERSION : 0.1\n   VAR\n      conv_run : Bool;\n      mute_en : Bool;\n      layer_cnt : Int;\n      «PD-MAX»max_layers : Int := 8;«/»\n      spare : Int;\n   END_VAR\nBEGIN\nEND_DATA_BLOCK\n"
            ),
        ),
        tpl(
            "blocks/PalHmi.db",
            &format!(
                "{SYN}DATA_BLOCK \"PalHmi\"\n{{ S7_Optimized_Access := 'TRUE' }}\nVERSION : 0.1\n   VAR\n      auto : Bool;\n      maint : Bool;\n      force_on : Bool;\n      bypass : Bool;\n      full_lamp : Bool;\n      mute_lamp : Bool;\n      ack : Bool;\n   END_VAR\nBEGIN\nEND_DATA_BLOCK\n"
            ),
        ),
        tpl(
            PL,
            &format!(
                r#"{SYN}// palletiser sequence (standard)
FUNCTION_BLOCK "Pallet"
{{ S7_Optimized_Access := 'TRUE' }}
VERSION : 0.1
   VAR
      edge_mem : Bool;
      edge_done : Bool;
   END_VAR
BEGIN
	«PL-RUN»"PalData".conv_run := "pallet_present" AND "PalHmi".auto AND NOT "PalHmi".maint;«/» // LP:PL-RUN
	«PL-MEN»"PalData".mute_en := "PalHmi".auto AND "pallet_present";«/» // LP:PL-MEN
	«PL-EDGE»#edge_done := "layer_done" AND NOT #edge_mem;«/» // LP:PL-EDGE
	«PL-EMEM»#edge_mem := "layer_done";«/» // LP:PL-EMEM
	«PL-LAY»IF #edge_done THEN "PalData".layer_cnt := "PalData".layer_cnt + 1; END_IF;«/» // LP:PL-LAY
	«PL-FULL»IF "pallet_removed" THEN "PalData".layer_cnt := 0; END_IF;«/» // LP:PL-FULL
	«PL-LAMP»"lamp_run" := "PalData".conv_run AND NOT "PalHmi".maint;«/» // LP:PL-LAMP
	«PL-HBLK»"PalHmi".full_lamp := "PalData".layer_cnt > 5;«/» // LP:PL-HBLK
END_FUNCTION_BLOCK
"#
            ),
        ),
        tpl("blocks/Pallet_DB.db", &idb("Pallet_DB", "Pallet")),
        tpl(
            HMI,
            &format!(
                "{SYN}FUNCTION \"Hmi\" : Void\n{{ S7_Optimized_Access := 'TRUE' }}\nVERSION : 0.1\nBEGIN\n\t«H-ML»\"lamp_mute\" := \"PalHmi\".mute_lamp OR \"mute_s1\";«/» // LP:H-ML\n\t«H-ACK»\"PalHmi\".ack := \"ack_btn\";«/» // LP:H-ACK\nEND_FUNCTION\n"
            ),
        ),
        tpl(
            "blocks/OldMute.scl",
            &format!(
                "{SYN}// old muting enable, no longer called\nFUNCTION \"OldMute\" : Void\n{{ S7_Optimized_Access := 'TRUE' }}\nVERSION : 0.1\nBEGIN\n\t«O-M»\"PalData\".mute_en := TRUE;«/» // LP:O-M\n\t«O-R»\"PalData\".conv_run := \"pallet_present\";«/» // LP:O-R\nEND_FUNCTION\n"
            ),
        ),
        tpl(
            MAIN,
            &format!(
                "{SYN}ORGANIZATION_BLOCK \"Main\"\n{{ S7_Optimized_Access := 'TRUE' }}\nVERSION : 0.1\nBEGIN\n\t«K-PAL»\"Pallet_DB\"();«/» // LP:K-PAL\n\t«K-HMI»\"Hmi\"();«/» // LP:K-HMI\nEND_ORGANIZATION_BLOCK\n"
            ),
        ),
        tpl(
            FOB,
            &format!(
                "{SYN}ORGANIZATION_BLOCK \"FOB_RTG1\"\n{{ S7_Optimized_Access := 'TRUE' }}\nVERSION : 0.1\nBEGIN\n\t«K-F»\"F_Main_DB\"();«/» // LP:K-F\nEND_ORGANIZATION_BLOCK\n"
            ),
        ),
        tpl(
            SU,
            &format!(
                "{SYN}ORGANIZATION_BLOCK \"Startup\"\n{{ S7_Optimized_Access := 'TRUE' }}\nVERSION : 0.1\nBEGIN\n\t«K-SU»\"PalData\".mute_en := FALSE;«/» // LP:K-SU\nEND_ORGANIZATION_BLOCK\n"
            ),
        ),
    ]
}

const ALL: &str = "SF-01:in SF-02:in SF-03:in";

fn elements() -> Vec<El> {
    use Kind::{Other, Scl};
    vec![
        el(
            "P-ES",
            Other,
            ALL,
            "",
            "ESTOP1 E-stop evaluation (FBD)",
            "es_ok gates all three STO outputs",
        ),
        el(
            "P-LC",
            Scl,
            "SF-01:in SF-03:in",
            "01 02 03 08",
            "light curtain two-channel AND",
            "lc_ok gates the conveyor STO (with muting) and the discharge temp",
        )
        .pool("fin"),
        el(
            "P-MUTE",
            Other,
            "SF-01:in",
            "",
            "F_Mute multi-instance call",
            "muted bridges the light curtain for the conveyor STO only",
        ),
        el(
            "P-KILL",
            Scl,
            "",
            "01 02 03 08",
            "temp t_ok from an HMI flag, overwritten in the next statement",
            "killed definition: P-CTMP rewrites t_ok before any read",
        )
        .pool("std")
        .decoy(),
        el(
            "P-CTMP",
            Scl,
            "SF-03:in",
            "01 02 03",
            "discharge temp from door and light curtain",
            "t_ok is the FBD discharge network's rung input",
        )
        .pool("fin"),
        el(
            "P-CONV",
            Scl,
            "SF-01:in",
            "01 02 03 08",
            "infeed conveyor STO",
            "writes the SF-01 output",
        )
        .pool("fin"),
        el(
            "P-HL",
            Scl,
            "SF-02:in",
            "04",
            "hoist hold set at the layer limit",
            "hoist_hold gates the hoist STO",
        ),
        el(
            "P-HR",
            Scl,
            "SF-02:in",
            "01 03",
            "hoist hold reset by acknowledge when the conveyor is stopped",
            "hoist_hold gates the hoist STO",
        )
        .pool("std"),
        el(
            "P-HOIST",
            Scl,
            "SF-02:in",
            "01 02 03 08",
            "layer hoist STO",
            "writes the SF-02 output",
        )
        .pool("fin"),
        el(
            "P-DIAG",
            Scl,
            "",
            "01",
            "light-curtain trip flag (static, never read)",
            "lc_trip is not read anywhere",
        )
        .decoy(),
        el(
            "P-DISCH",
            Other,
            "SF-03:in",
            "",
            "discharge STO (FBD AND box)",
            "writes the SF-03 output",
        ),
        el(
            "M-BOTH",
            Scl,
            "SF-01:in",
            "01 02 03",
            "both muting sensors and enable",
            "F_Mute output bridges the light curtain for SF-01",
        )
        .pool("mute"),
        el(
            "M-TMR",
            Scl,
            "SF-01:in",
            "01 03",
            "maximum muting time",
            "timer Q ends muting",
        )
        .pool("mute"),
        el(
            "M-ACT",
            Scl,
            "SF-01:in",
            "01 03 08",
            "muting active output",
            "F_Mute output to F_Main muted",
        )
        .pool("mute"),
        el(
            "P-OLD",
            Scl,
            "",
            "01 02",
            "uncalled F-FB writing the hoist STO",
            "F_MainOld is not called from the F-runtime group",
        )
        .pool("fin")
        .decoy(),
        el(
            "PL-RUN",
            Scl,
            "SF-01:in SF-02:in",
            "01 02 03 08",
            "conveyor run request (standard feeder)",
            "PalData.conv_run is read by the conveyor STO and by the hoist-hold reset",
        )
        .pool("std"),
        el(
            "PL-MEN",
            Scl,
            "SF-01:in",
            "01 02 03",
            "muting enable (standard feeder)",
            "PalData.mute_en enables muting",
        )
        .pool("std"),
        el(
            "PL-EDGE",
            Scl,
            "SF-02:in",
            "01 03",
            "layer-done rising edge",
            "edge increments the layer counter read by the hoist hold",
        )
        .pool("std"),
        el(
            "PL-EMEM",
            Scl,
            "SF-02:in",
            "01 02",
            "edge memory",
            "edge memory of the layer counter edge",
        )
        .pool("std"),
        el(
            "PL-LAY",
            Scl,
            "SF-02:in",
            "01",
            "layer counter increment",
            "PalData.layer_cnt is compared with the layer limit",
        ),
        el(
            "PL-FULL",
            Scl,
            "SF-02:in",
            "01 02",
            "layer counter reset on pallet removal",
            "writes PalData.layer_cnt",
        )
        .pool("std"),
        el("PL-LAMP", Scl, "", "01 02 03", "run lamp", "lamp only").pool("std"),
        el(
            "PL-HBLK",
            Scl,
            "",
            "04 05",
            "full lamp from the layer counter",
            "reads the counter, writes only an HMI lamp",
        )
        .decoy(),
        el("H-ML", Scl, "", "01 02 03", "muting lamp", "lamp only").pool("std"),
        el(
            "H-ACK",
            Scl,
            "",
            "01 02",
            "HMI acknowledge copy",
            "PalHmi.ack is not read by the F-program",
        )
        .pool("std"),
        el(
            "O-M",
            Scl,
            "",
            "",
            "uncalled FC: muting enable TRUE",
            "OldMute is not called",
        )
        .decoy(),
        el(
            "O-R",
            Scl,
            "",
            "01 02",
            "uncalled FC: conveyor run request",
            "OldMute is not called",
        )
        .pool("std")
        .decoy(),
        el(
            "K-PAL",
            Other,
            "SF-01:in SF-02:in",
            "",
            "Main OB calls Pallet",
            "Pallet writes the SF-01/SF-02 feeders",
        ),
        el(
            "K-HMI",
            Other,
            "",
            "",
            "Main OB calls Hmi",
            "Hmi writes lamps only",
        ),
        el(
            "K-F",
            Other,
            ALL,
            "",
            "FOB_RTG1 calls the F-runtime group main block",
            "the F-program",
        ),
        el(
            "K-SU",
            Other,
            "SF-01:in",
            "",
            "Startup OB clears the muting enable",
            "start value of the muting enable until the first Pallet call (restart only)",
        ),
        el(
            "PD-MAX",
            Other,
            "SF-02:in",
            "",
            "PalData.max_layers start value 8",
            "layer limit of the hoist hold; never written by code",
        ),
        el(
            "P-TLC",
            Other,
            "SF-01:in SF-03:in",
            "",
            "tag lc_b address",
            "light curtain channel B",
        ),
        el(
            "P-TDC",
            Other,
            "SF-02:in SF-03:in",
            "",
            "tag door_closed address",
            "door switch of the hoist and discharge STO",
        ),
        el(
            "P-TPP",
            Other,
            "SF-01:in SF-02:in",
            "",
            "tag pallet_present address",
            "standard input of the conveyor run request and muting enable (SF-01); hoist hold reset reads conv_run (SF-02)",
        ),
        el("P-TLM", Other, "", "", "tag lamp_mute address", "lamp only"),
        el(
            "PF-MAX",
            Other,
            "SF-01:in",
            "",
            "F_Par.mute_max start value T#8S",
            "maximum muting time",
        ),
    ]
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
    let lk = |ids: &[&str]| Truth::Like(ids.iter().map(|s| (*s).to_owned()).collect());
    let lb = |s: &str| Truth::Labels(s.into());
    vec![
        n(
            "c1",
            "P-LC",
            "SCL line comment added before the light-curtain statement",
            vec![Edit::LineBefore(
                FM.into(),
                "LP:P-LC".into(),
                "// both channels must be on".into(),
            )],
        ),
        n(
            "c2",
            "P-HOIST",
            "end-of-line comment text changed",
            vec![tx(
                FM,
                "// LP:P-HOIST",
                "// LP:P-HOIST hoist STO (door, E-stop, hold)",
            )],
        ),
        n(
            "c3",
            "PL-RUN",
            "block header comment changed",
            vec![tx(
                PL,
                "// palletiser sequence (standard)",
                "// palletiser sequence, standard part (rev B)",
            )],
        ),
        n(
            "c4",
            "M-TMR",
            "network comment changed",
            vec![tx(
                FMU,
                "// two-sensor muting with maximum muting time",
                "// muting: both sensors, enable, time limit",
            )],
        ),
        n(
            "c5",
            "PD-MAX",
            "DB comment changed",
            vec![tx(
                PD,
                "// standard data read by the F-program",
                "// data from the standard program to the F-program",
            )],
        ),
        n(
            "c6",
            "P-ES",
            "FBD network comment changed",
            vec![tx(
                FM,
                "// LP:P-ES E-stop evaluation",
                "// LP:P-ES E-stop evaluation (ESTOP1, ack needed)",
            )],
        ),
        n(
            "c7",
            "K-PAL",
            "OB statement comment changed",
            vec![tx(MAIN, "// LP:K-PAL", "// LP:K-PAL palletiser sequence")],
        ),
        n(
            "l1",
            "PL-RUN",
            "indentation tabs to spaces",
            vec![Edit::Ws(PL.into(), Ws::Indent)],
        ),
        n(
            "l2",
            "P-CONV",
            "blank line after every statement",
            vec![Edit::Ws(FM.into(), Ws::Blank)],
        ),
        n(
            "l3",
            "H-ML",
            "trailing spaces",
            vec![Edit::Ws(HMI.into(), Ws::Trailing)],
        ),
        n(
            "l4",
            "PL-LAY",
            "CRLF line endings",
            vec![Edit::Ws(PL.into(), Ws::Crlf)],
        ),
        n(
            "l5",
            "K-PAL",
            "UTF-8 BOM added",
            vec![Edit::Ws(MAIN.into(), Ws::Bom)],
        ),
        n(
            "l6",
            "M-BOTH",
            "indentation spaces to tabs",
            vec![Edit::Ws(FMU.into(), Ws::Indent)],
        ),
        // MO-09 rewire input
        hand(
            "MO-09",
            "a",
            "P-TLC",
            "tag lc_b %I0.1 -> %I0.7",
            Truth::Beh,
            vec![ch("P-TLC", "%I0.1", "%I0.7")],
            "light-curtain channel B read from another input",
        ),
        hand(
            "MO-09",
            "b",
            "P-MUTE",
            "muting sensors swapped in the F_Mute call",
            Truth::Refactor,
            vec![ch(
                "P-MUTE",
                "s1 := \"mute_s1\", s2 := \"mute_s2\"",
                "s1 := \"mute_s2\", s2 := \"mute_s1\"",
            )],
            "F_Mute uses s1 AND s2 symmetrically: same behaviour, different wiring",
        ),
        hand(
            "MO-09",
            "c",
            "P-TDC",
            "tag door_closed %I0.5 -> %I2.5",
            Truth::Beh,
            vec![ch("P-TDC", "%I0.5", "%I2.5")],
            "door switch read from another input",
        ),
        hand(
            "MO-09",
            "d",
            "P-TPP",
            "tag pallet_present %I1.0 -> %I1.4",
            Truth::Beh,
            vec![ch("P-TPP", "%I1.0", "%I1.4")],
            "standard input of the feeders",
        ),
        hand(
            "MO-09",
            "e",
            "P-TLM",
            "tag lamp_mute %Q0.1 -> %Q0.5",
            Truth::Beh,
            vec![ch("P-TLM", "%Q0.1", "%Q0.5")],
            "lamp output only",
        ),
        // MO-10 call target / instance
        hand(
            "MO-10",
            "a",
            "P-MUTE",
            "F_Mute multi-instance mute -> mute2",
            Truth::Beh,
            vec![ch("P-MUTE", "#mute(", "#mute2(")],
            "instance (timer state) of the muting function changed",
        ),
        hand(
            "MO-10",
            "b",
            "K-HMI",
            "Main calls OldMute instead of Hmi",
            lb("SF-01:in SF-02:in"),
            vec![ch("K-HMI", "\"Hmi\"();", "\"OldMute\"();")],
            "OldMute now runs and writes the muting enable TRUE and the conveyor run request (SF-01; the hoist hold reset reads conv_run: SF-02)",
        ),
        hand(
            "MO-10",
            "c",
            "K-F",
            "F-runtime group calls F_Main_DB twice",
            lb(ALL),
            vec![ch(
                "K-F",
                "\"F_Main_DB\"();",
                "\"F_Main_DB\"();\n\t\"F_Main_DB\"();",
            )],
            "every F-program statement now runs twice per cycle (timers, edges)",
        ),
        // MO-06 timers
        hand(
            "MO-06",
            "a",
            "M-TMR",
            "muting max time from F_Par -> literal T#30S",
            Truth::Beh,
            vec![ch("M-TMR", "\"F_Par\".mute_max", "T#30S")],
            "maximum muting time",
        ),
        hand(
            "MO-06",
            "b",
            "PF-MAX",
            "F_Par.mute_max start value T#8S -> T#30S",
            Truth::Beh,
            vec![Edit::File(File::Db(fpar("T#30S")))],
            "F-DB parameter never written: value read at runtime (R1)",
        ),
        hand(
            "MO-06",
            "c",
            "M-TMR",
            "muting timer TON_TIME -> TOF_TIME",
            Truth::Beh,
            vec![tx(FMU, "t_mute : TON_TIME;", "t_mute : TOF_TIME;")],
            "timer kind of the maximum muting time",
        ),
        // MO-14 muting
        hand(
            "MO-14",
            "a",
            "P-MUTE",
            "muting enable -> TRUE",
            Truth::Beh,
            vec![ch("P-MUTE", "en := \"PalData\".mute_en", "en := TRUE")],
            "muting enable source removed",
        ),
        hand(
            "MO-14",
            "b",
            "P-MUTE",
            "muting enable -> HMI maintenance flag",
            Truth::Beh,
            vec![ch(
                "P-MUTE",
                "en := \"PalData\".mute_en",
                "en := \"PalHmi\".maint",
            )],
            "muting enable source changed",
        ),
        hand(
            "MO-14",
            "c",
            "M-ACT",
            "maximum muting time no longer ends muting",
            Truth::Beh,
            vec![ch("M-ACT", " AND NOT #t_mute.Q", "")],
            "muting unlimited",
        ),
        hand(
            "MO-14",
            "d",
            "H-ML",
            "muting lamp from sensor 2",
            Truth::Beh,
            vec![ch("H-ML", "\"mute_s1\"", "\"mute_s2\"")],
            "muting lamp only (R2)",
        ),
        hand(
            "MO-14",
            "e",
            "PL-MEN",
            "muting enable also needs not-maintenance",
            Truth::Beh,
            vec![ch(
                "PL-MEN",
                "\"PalHmi\".auto AND",
                "\"PalHmi\".auto AND NOT \"PalHmi\".maint AND",
            )],
            "muting enable feeder",
        ),
        // MO-11 order / scans
        hand(
            "MO-11",
            "a",
            "PL-EDGE",
            "edge memory written before the edge is evaluated",
            lk(&["PL-EDGE", "PL-EMEM"]),
            vec![Edit::Swap(
                PL.into(),
                "LP:PL-EDGE".into(),
                "LP:PL-EMEM".into(),
            )],
            "edge never fires: layer counter frozen",
        ),
        hand(
            "MO-11",
            "b",
            "P-KILL",
            "killed temp definition moved after its redefinition",
            lb("SF-03:in"),
            vec![Edit::Swap(
                FM.into(),
                "LP:P-KILL".into(),
                "LP:P-CTMP".into(),
            )],
            "t_ok now comes from the HMI flag: the discharge STO follows PalHmi.force_on",
        ),
        hand(
            "MO-11",
            "c",
            "P-HR",
            "hoist hold reset before set (set now dominates)",
            lk(&["P-HL", "P-HR"]),
            vec![Edit::Swap(FM.into(), "LP:P-HL".into(), "LP:P-HR".into())],
            "dominance of the hold latch changes",
        ),
        // MO-12 task assignment
        hand(
            "MO-12",
            "a",
            "K-HMI",
            "Hmi call moved from Main to Startup",
            Truth::Beh,
            vec![
                Edit::DelLine(MAIN.into(), "LP:K-HMI".into()),
                Edit::LineBefore(SU.into(), "LP:K-SU".into(), "\"Hmi\"(); // moved".into()),
            ],
            "lamps only",
        ),
        hand(
            "MO-12",
            "b",
            "K-PAL",
            "Pallet call moved from Main to FOB_RTG1",
            lb("SF-01:in SF-02:in"),
            vec![
                Edit::DelLine(MAIN.into(), "LP:K-PAL".into()),
                Edit::LineBefore(
                    FOB.into(),
                    "LP:K-F".into(),
                    "\"Pallet_DB\"(); // moved".into(),
                ),
            ],
            "feeders of SF-01/SF-02 now written in the F-runtime group's OB",
        ),
        hand(
            "MO-12",
            "c",
            "K-SU",
            "muting-enable clear moved from Startup to the end of Main",
            lb("SF-01:in"),
            vec![
                Edit::DelLine(SU.into(), "LP:K-SU".into()),
                tx(
                    MAIN,
                    "END_ORGANIZATION_BLOCK",
                    "\t\"PalData\".mute_en := FALSE; // moved\nEND_ORGANIZATION_BLOCK",
                ),
            ],
            "the muting enable is now cleared every cycle after Pallet sets it",
        ),
        // MO-13 cross-task writes
        hand(
            "MO-13",
            "a",
            "PL-RUN",
            "FOB_RTG1 writes the conveyor run request",
            lb("SF-01:in SF-02:in"),
            vec![Edit::LineBefore(
                FOB.into(),
                "LP:K-F".into(),
                "\"PalData\".conv_run := \"pallet_present\"; // new".into(),
            )],
            "second writer of a feeder in another task",
        )
        .hop("X"),
        hand(
            "MO-13",
            "b",
            "PL-LAY",
            "FOB_RTG1 clears the layer counter",
            lb("SF-02:in"),
            vec![Edit::LineBefore(
                FOB.into(),
                "LP:K-F".into(),
                "\"PalData\".layer_cnt := 0; // new".into(),
            )],
            "second writer of the layer counter in another task",
        )
        .hop("X"),
        hand(
            "MO-13",
            "c",
            "H-ACK",
            "Hmi (Main) writes the muting enable",
            lb("SF-01:in"),
            vec![tx(
                HMI,
                "END_FUNCTION",
                "\t\"PalData\".mute_en := \"PalHmi\".maint; // new\nEND_FUNCTION",
            )],
            "second writer of the muting enable (same task as Pallet, after it)",
        ),
        // MO-17 rename
        hand(
            "MO-17",
            "a",
            "P-HL",
            "static hoist_hold -> hoist_inhibit",
            Truth::Rename,
            vec![rn(FM, "hoist_hold", "hoist_inhibit")],
            "consistent rename",
        ),
        hand(
            "MO-17",
            "b",
            "P-CTMP",
            "temp t_ok -> t_disch",
            Truth::Rename,
            vec![rn(FM, "t_ok", "t_disch")],
            "consistent rename",
        ),
        hand(
            "MO-17",
            "c",
            "PL-HBLK",
            "PalHmi member full_lamp -> lamp_full",
            Truth::Rename,
            vec![
                rn("blocks/PalHmi.db", "full_lamp", "lamp_full"),
                rn(PL, "full_lamp", "lamp_full"),
            ],
            "consistent rename off the paths",
        ),
        hand(
            "MO-17",
            "d",
            "PL-EDGE",
            "static edge_mem -> edge_prev",
            Truth::Rename,
            vec![rn(PL, "edge_mem", "edge_prev")],
            "consistent rename",
        ),
        hand(
            "MO-17",
            "e",
            "PL-LAMP",
            "tag lamp_run -> lamp_conv",
            Truth::Rename,
            vec![
                rn(IO, "lamp_run", "lamp_conv"),
                rn(PL, "lamp_run", "lamp_conv"),
            ],
            "consistent rename off the paths",
        ),
        hand(
            "MO-17",
            "f",
            "M-BOTH",
            "F_Mute static both -> both_on",
            Truth::Rename,
            vec![rn(FMU, "both", "both_on")],
            "consistent rename",
        ),
        // MO-18 refactor
        hand(
            "MO-18",
            "a",
            "P-CONV",
            "AND/OR terms reordered",
            Truth::Refactor,
            vec![ch(
                "P-CONV",
                "#es_ok AND (#lc_ok OR #muted) AND \"PalData\".conv_run",
                "\"PalData\".conv_run AND (#muted OR #lc_ok) AND #es_ok",
            )],
            "commutativity",
        ),
        hand(
            "MO-18",
            "b",
            "P-HOIST",
            "De Morgan",
            Truth::Refactor,
            vec![ch(
                "P-HOIST",
                "#es_ok AND \"door_closed\" AND NOT #hoist_hold",
                "#es_ok AND NOT (NOT \"door_closed\" OR #hoist_hold)",
            )],
            "De Morgan",
        ),
        hand(
            "MO-18",
            "c",
            "P-LC",
            "double negation",
            Truth::Refactor,
            vec![ch(
                "P-LC",
                "\"lc_a\" AND \"lc_b\"",
                "NOT (NOT (\"lc_a\" AND \"lc_b\"))",
            )],
            "double negation",
        ),
        hand(
            "MO-18",
            "d",
            "M-ACT",
            "De Morgan on the muting output",
            Truth::Refactor,
            vec![ch(
                "M-ACT",
                "#both AND NOT #t_mute.Q",
                "NOT (NOT #both OR #t_mute.Q)",
            )],
            "De Morgan",
        ),
        hand(
            "MO-18",
            "e",
            "PL-RUN",
            "terms reordered in the run request",
            Truth::Refactor,
            vec![ch(
                "PL-RUN",
                "\"pallet_present\" AND \"PalHmi\".auto AND NOT \"PalHmi\".maint",
                "NOT \"PalHmi\".maint AND \"PalHmi\".auto AND \"pallet_present\"",
            )],
            "commutativity",
        ),
        // MO-19 start values
        hand(
            "MO-19",
            "a",
            "PD-MAX",
            "PalData.max_layers 8 -> 6",
            Truth::Beh,
            vec![ch("PD-MAX", ":= 8;", ":= 6;")],
            "layer limit never written by code: start value read at runtime (R1)",
        ),
        hand(
            "MO-19",
            "b",
            "K-SU",
            "Startup sets the muting enable TRUE",
            Truth::Beh,
            vec![ch("K-SU", ":= FALSE;", ":= TRUE;")],
            "restart-only: until Pallet first runs, muting is enabled",
        )
        .qual("restart-only"),
        hand(
            "MO-19",
            "c",
            "PL-HBLK",
            "PalData.spare start value 0 -> 3",
            Truth::Labels(String::new()),
            vec![tx(PD, "spare : Int;", "spare : Int := 3;")],
            "member never read",
        ),
        // MO-20 dead code
        hand(
            "MO-20",
            "a",
            "PL-HBLK",
            "full-lamp statement deleted (target never read)",
            Truth::Labels(String::new()),
            vec![Edit::DelLine(PL.into(), "LP:PL-HBLK".into())],
            "PalHmi.full_lamp is not read",
        ),
        hand(
            "MO-20",
            "b",
            "O-M",
            "uncalled FC OldMute deleted",
            Truth::Labels(String::new()),
            vec![Edit::Remove("blocks/OldMute.scl".into())],
            "dead block",
        ),
        hand(
            "MO-20",
            "c",
            "O-R",
            "uncalled FC also clears the layer counter",
            Truth::Labels(String::new()),
            vec![ch(
                "O-R",
                "\"PalData\".conv_run := \"pallet_present\";",
                "\"PalData\".conv_run := \"pallet_present\";\n\t\"PalData\".layer_cnt := 0;",
            )],
            "OldMute stays uncalled",
        ),
        hand(
            "MO-20",
            "d",
            "P-DIAG",
            "diagnostic static also counts trips",
            Truth::Labels(String::new()),
            vec![
                tx(
                    FM,
                    "        lc_trip : Bool;\n",
                    "        lc_trip : Bool;\n        trips : Int;\n",
                ),
                ch(
                    "P-DIAG",
                    "#lc_trip := TRUE;",
                    "#lc_trip := TRUE; #trips := #trips + 1;",
                ),
            ],
            "new statics never read",
        ),
        hand(
            "MO-20",
            "e",
            "P-OLD",
            "uncalled F-FB writes the conveyor STO too",
            Truth::Labels(String::new()),
            vec![ch(
                "P-OLD",
                "\"hoist_sto\" := \"door_closed\" AND #en;",
                "\"hoist_sto\" := \"door_closed\" AND #en;\n        \"conv_sto\" := #en;",
            )],
            "F_MainOld stays uncalled",
        ),
        // graphical / misc
        hand(
            "MO-01",
            "c",
            "P-DISCH",
            "FBD AND input negated",
            Truth::Beh,
            vec![ch("P-DISCH", "in2 := #es_ok", "in2 := NOT #es_ok")],
            "discharge STO",
        ),
        hand(
            "MO-03",
            "c",
            "P-DISCH",
            "FBD AND box -> OR box",
            Truth::Beh,
            vec![ch("P-DISCH", "A( in2", "O( in2")],
            "discharge STO",
        ),
        hand(
            "MO-02",
            "c",
            "P-ES",
            "ESTOP1 acknowledge from the HMI",
            Truth::Beh,
            vec![ch("P-ES", "ACK := \"ack_btn\"", "ACK := \"PalHmi\".ack")],
            "acknowledge source of the E-stop",
        ),
        hand(
            "MO-05",
            "c",
            "P-ES",
            "ESTOP1 ACK_NEC TRUE -> FALSE",
            Truth::Beh,
            vec![ch("P-ES", "ACK_NEC := TRUE", "ACK_NEC := FALSE")],
            "automatic restart after E-stop",
        ),
        hand(
            "MO-05",
            "d",
            "PL-LAY",
            "layer counter increment 1 -> 2",
            Truth::Beh,
            vec![ch("PL-LAY", "+ 1;", "+ 2;")],
            "layer count reaches the limit earlier",
        ),
        hand(
            "MO-07",
            "a",
            "P-HL",
            "hoist hold set -> cleared at the limit",
            Truth::Beh,
            vec![ch("P-HL", "#hoist_hold := TRUE;", "#hoist_hold := FALSE;")],
            "hold never set",
        ),
        hand(
            "MO-07",
            "b",
            "P-DIAG",
            "trip flag set -> cleared",
            Truth::Beh,
            vec![ch("P-DIAG", ":= TRUE;", ":= FALSE;")],
            "static never read",
        ),
    ]
}

pub(super) fn machine() -> Machine {
    Machine {
        id: "PAL",
        title: "Palletiser with light-curtain muting",
        vendor: "siemens",
        files: files(),
        els: elements(),
        sfs: vec![
            Sf { id: "SF-01", name: "Infeed conveyor STO (light curtain with muting, E-stop)", outputs: vec!["\"conv_sto\""], inputs: vec!["\"lc_a\"", "\"lc_b\""] },
            Sf { id: "SF-02", name: "Layer hoist STO (door, E-stop, layer limit hold)", outputs: vec!["\"hoist_sto\""], inputs: vec!["\"door_closed\""] },
            Sf { id: "SF-03", name: "Pallet discharge STO (door, light curtain, E-stop)", outputs: vec!["\"disch_sto\""], inputs: vec![] },
        ],
        hints: r#"{
  "schema": "logicproof.model-hints/1",
  "source": "user",
  "tasks": [
    { "ob": "Main", "kind": "program-cycle" },
    { "ob": "FOB_RTG1", "kind": "cyclic" },
    { "ob": "Startup", "kind": "startup", "restart_only": true }
  ],
  "runtime_groups": [
    { "id": "RTG1", "main_block": "F_Main", "calling_ob": "FOB_RTG1" }
  ],
  "f_io": [
    { "tag": "lc_a", "direction": "in", "module": "F-DI 8x24VDC", "channel": "0" },
    { "tag": "lc_b", "direction": "in", "module": "F-DI 8x24VDC", "channel": "1" },
    { "tag": "mute_s1", "direction": "in", "module": "F-DI 8x24VDC", "channel": "2" },
    { "tag": "mute_s2", "direction": "in", "module": "F-DI 8x24VDC", "channel": "3" },
    { "tag": "es_ch", "direction": "in", "module": "F-DI 8x24VDC", "channel": "4" },
    { "tag": "door_closed", "direction": "in", "module": "F-DI 8x24VDC", "channel": "5" },
    { "tag": "conv_sto", "direction": "out", "module": "F-DQ 4x24VDC", "channel": "0" },
    { "tag": "hoist_sto", "direction": "out", "module": "F-DQ 4x24VDC", "channel": "1" },
    { "tag": "disch_sto", "direction": "out", "module": "F-DQ 4x24VDC", "channel": "2" }
  ],
  "standard_io": ["ack_btn", "pallet_present", "layer_done", "pallet_removed", "lamp_run", "lamp_mute"]
}
"#
        .into(),
        pools: vec![
            ("fin", vec!["\"lc_a\"", "\"lc_b\"", "\"door_closed\"", "\"es_ch\"", "#es_ok", "#lc_ok", "#muted", "\"mute_s1\""]),
            ("mute", vec!["#s1", "#s2", "#en", "#lc_ok"]),
            ("std", vec!["\"pallet_present\"", "\"layer_done\"", "\"pallet_removed\"", "\"PalHmi\".auto", "\"PalHmi\".maint", "\"PalHmi\".force_on"]),
        ],
        bypass: "\"PalHmi\".bypass",
        hand: hands(),
        sanity: vec![
            ("SF-01", V::NotAffected, "identical copy: no change"),
            ("SF-02", V::NotAffected, "identical copy: no change"),
            ("SF-03", V::NotAffected, "identical copy: no change"),
        ],
        tasks: vec![
            "Main (program-cycle): Pallet (Pallet_DB), Hmi",
            "FOB_RTG1 (cyclic): F-runtime group RTG1, main block F_Main (F_Main_DB) -> F_Mute (multi-instance)",
            "Startup (startup, restart only): clears PalData.mute_en",
            "not called: F_MainOld (F-FB), OldMute (FC)",
        ],
        seed: super::SEED2,
        rules: None,
    }
}
