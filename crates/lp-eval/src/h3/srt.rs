//! `SRT`: parcel sorter with eight lanes (SYNTHETIC; Siemens SCL sources + SIMATIC SD F-FB).
//!
//! Standard code (`Main`, program cycle) sets the lane flags in the global DB `Lane`
//! (`clear`, `jam`, `rej`: `Array[0..7] of Bool`), mostly with **variable indices**, one
//! function per indexing pattern. The safety program (F-runtime group `RTG1`, SD F-FB `F_Sort`
//! in the cyclic interrupt OB `FOB_1`) reads:
//! - SF-01 diverter gate 5 drive enable `ena_g5` ← E-stop channels and `"Lane".clear[5]`;
//! - SF-02 diverter gate 1 drive enable `ena_g1` ← E-stop channels and `"Lane".clear[1]`;
//! - SF-03 infeed drive enable `ena_inf` ← E-stop channels and `"Lane".jam[6..7]`, read in a
//!   `FOR` loop with a temp index (provable read range);
//! - SF-04 reject flap enable `ena_rej` ← `estop_a` and `"Lane".rej[#r]` with `#r` from the
//!   HMI (unprovable read: every element of `rej` can be read).
//!
//! Because `FOB_1` can interrupt `Main` between any two statements (ANALYSIS_SPEC A-01), every
//! write of `clear[5]` in `Main` is observable by `F_Sort`; no write kills another for the
//! safety reader. Labels: a writer whose index provably covers the element read by an SF is
//! `in`; one whose index provably excludes it is `out`; where the index is not provable and
//! the element can really be reached (index from the HMI, a loop-carried update, an
//! out-of-bounds range whose effect is UNVERIFIED) the label is `win` (unknown or affected,
//! never not affected); where the element cannot be reached but the spec widens the access
//! (static index variable, a call between, OR guard, ELSE branch) the label is `wout`.
//!
//! UNVERIFIED Siemens assumptions (synthetic machine): an F-FB may read a standard DB array and
//! an HMI DB member directly (real projects use F-conformant access); SCL `CASE` range labels
//! `2..3:`, `GOTO` with a jump label, `FOR … BY -1` and `VAR CONSTANT` are accepted in an SCL
//! source as written; the effect of an out-of-range array write at runtime is not known to the
//! evaluator (it may raise an access error or, with non-optimised access, reach other data).

use super::{global_db, inst_db, ob, scl, sd_ffb, tags};
use crate::h2::{
    Edit, El, File, Hand, Kind, Machine, RulesExp, Sf, Truth, Ws, ch, el, hand, rn, tpl, tx,
};
use crate::project::V;

const ID: &str = "SRT";
const FS: &str = "safety/F_Sort.s7dcl";

/// Index-writer functions: (file name, block kind, comment, declarations, body).
struct Fc {
    name: &'static str,
    kind: &'static str,
    comment: &'static str,
    decls: &'static str,
    body: &'static str,
}

const TEMP_I: &str = "   VAR_TEMP\n      i : Int;\n   END_VAR\n";
const TEMP_K: &str = "   VAR_TEMP\n      k : Int;\n   END_VAR\n";
const TEMP_IJ: &str = "   VAR_TEMP\n      i : Int;\n      j : Int;\n   END_VAR\n";

fn fcs() -> Vec<Fc> {
    vec![
        Fc {
            name: "X_For",
            kind: "FUNCTION",
            comment: "lanes 4..6 clear (FOR bounds)",
            decls: TEMP_I,
            body: "\t«XP-FORH»FOR #i := 4 TO 6 DO«/»\n\t\t«XP-FOR»\"Lane\".clear[#i] := \"pe_01\" AND NOT \"jam_a\";«/» // LP:XP-FOR\n\tEND_FOR;\n",
        },
        Fc {
            name: "X_ForLo",
            kind: "FUNCTION",
            comment: "lanes 2..3 clear (FOR bounds)",
            decls: TEMP_I,
            body: "\t«XP-LOH»FOR #i := 2 TO 3 DO«/»\n\t\t«XP-LO»\"Lane\".clear[#i] := \"pe_02\";«/» // LP:XP-LO\n\tEND_FOR;\n",
        },
        Fc {
            name: "X_And",
            kind: "FUNCTION",
            comment: "lane chosen on the HMI, accepted only for lanes 0..1 (AND guard)",
            decls: TEMP_K,
            body: "\t«XP-ANDK»#k := \"Hmi\".lane;«/»\n\t«XP-ANDG»IF #k >= 0 AND #k <= 1 THEN«/»\n\t\t«XP-AND»\"Lane\".clear[#k] := \"pe_03\";«/» // LP:XP-AND\n\tEND_IF;\n",
        },
        Fc {
            name: "X_Case",
            kind: "FUNCTION",
            comment: "lane mode from the HMI (CASE labels)",
            decls: "   VAR_TEMP\n      m : Int;\n   END_VAR\n",
            body: "\t«XP-CASEK»#m := \"Hmi\".mode;«/»\n\tCASE #m OF\n\t\t«XP-CASEL1»2..3:«/»\n\t\t\t«XP-CASE1»\"Lane\".clear[#m] := \"pe_04\";«/» // LP:XP-CASE1\n\t\t«XP-CASEL2»5:«/»\n\t\t\t«XP-CASE2»\"Lane\".clear[#m] := \"pe_05\";«/» // LP:XP-CASE2\n\tEND_CASE;\n",
        },
        Fc {
            name: "X_Arith",
            kind: "FUNCTION",
            comment: "lanes 5..7 clear (index = loop variable + 5)",
            decls: TEMP_IJ,
            body: "\tFOR #i := 0 TO 2 DO\n\t\t«XP-ARJ»#j := #i + 5;«/»\n\t\t«XP-AR»\"Lane\".clear[#j] := \"pe_06\";«/» // LP:XP-AR\n\tEND_FOR;\n",
        },
        Fc {
            name: "X_Sub",
            kind: "FUNCTION",
            comment: "lanes 0..1 clear (index = loop variable - 1)",
            decls: TEMP_IJ,
            body: "\tFOR #i := 1 TO 2 DO\n\t\t«XP-SUBJ»#j := #i - 1;«/»\n\t\t«XP-SUB»\"Lane\".clear[#j] := \"pe_07\";«/» // LP:XP-SUB\n\tEND_FOR;\n",
        },
        Fc {
            name: "X_Even",
            kind: "FUNCTION",
            comment: "even lanes 2, 4, 6 clear (index = 2 * loop variable)",
            decls: TEMP_IJ,
            body: "\tFOR #i := 1 TO 3 DO\n\t\t«XP-EVENJ»#j := #i * 2;«/»\n\t\t«XP-EVEN»\"Lane\".clear[#j] := \"pe_08\";«/» // LP:XP-EVEN\n\tEND_FOR;\n",
        },
        Fc {
            name: "X_Stat",
            kind: "FUNCTION_BLOCK",
            comment: "lane from the HMI kept in a static variable",
            decls: "   VAR\n      idx : Int;\n   END_VAR\n",
            body: "\t«XU-STATK»#idx := \"Hmi\".lane;«/»\n\t«XU-STAT»\"Lane\".clear[#idx] := \"pe_09\";«/» // LP:XU-STAT\n",
        },
        Fc {
            name: "X_StatC",
            kind: "FUNCTION_BLOCK",
            comment: "fixed lane 3 through a static variable",
            decls: "   VAR\n      sidx : Int;\n   END_VAR\n",
            body: "\t«XU-STATCK»#sidx := 3;«/»\n\t«XU-STATC»\"Lane\".clear[#sidx] := \"pe_10\";«/» // LP:XU-STATC\n",
        },
        Fc {
            name: "X_Bump",
            kind: "FUNCTION",
            comment: "shifts a lane number by three",
            decls: "   VAR_IN_OUT\n      io : Int;\n   END_VAR\n",
            body: "\t«XU-BUMP»#io := #io + 3;«/» // LP:XU-BUMP\n",
        },
        Fc {
            name: "X_Call",
            kind: "FUNCTION",
            comment: "lane 2 shifted by a call (lane 5 written)",
            decls: TEMP_I,
            body: "\t«XU-CALLI»#i := 2;«/»\n\t«XU-CALLB»\"X_Bump\"(io := #i);«/»\n\t«XU-CALL»\"Lane\".clear[#i] := \"pe_11\";«/» // LP:XU-CALL\n",
        },
        Fc {
            name: "X_Goto",
            kind: "FUNCTION",
            comment: "lane 1 or lane 5 (jump)",
            decls: TEMP_I,
            body: "\t«XU-GOTOI»#i := 1;«/»\n\t«XU-GOTOC»IF \"pe_12\" THEN«/»\n\t\tGOTO L1;\n\tEND_IF;\n\t«XU-GOTO5»#i := 5;«/»\nL1:\t«XU-GOTO»\"Lane\".clear[#i] := \"pe_13\";«/» // LP:XU-GOTO\n",
        },
        Fc {
            name: "X_Oob",
            kind: "FUNCTION",
            comment: "lanes 6..9 (array has 0..7: out of bounds)",
            decls: TEMP_I,
            body: "\t«XU-OOBH»FOR #i := 6 TO 9 DO«/»\n\t\t«XU-OOB»\"Lane\".clear[#i] := \"pe_14\";«/» // LP:XU-OOB\n\tEND_FOR;\n",
        },
        Fc {
            name: "X_Or",
            kind: "FUNCTION",
            comment: "lane 2 or 5 selected on the HMI (OR guard)",
            decls: TEMP_K,
            body: "\t#k := \"Hmi\".sel;\n\t«XU-ORG»IF #k = 2 OR #k = 5 THEN«/»\n\t\t«XU-OR»\"Lane\".clear[#k] := \"pe_15\";«/» // LP:XU-OR\n\tEND_IF;\n",
        },
        Fc {
            name: "X_Loop",
            kind: "FUNCTION",
            comment: "lanes 1 and 5 (index updated in the loop)",
            decls: "   VAR_TEMP\n      i : Int;\n      n : Int;\n   END_VAR\n",
            body: "\t#i := 1;\n\tFOR #n := 0 TO 1 DO\n\t\t«XU-LOOP»\"Lane\".clear[#i] := \"pe_16\";«/» // LP:XU-LOOP\n\t\t«XU-LOOPS»#i := #i + 4;«/»\n\tEND_FOR;\n",
        },
        Fc {
            name: "X_While",
            kind: "FUNCTION",
            comment: "lanes 4 and 5 (WHILE loop)",
            decls: TEMP_I,
            body: "\t#i := 4;\n\t«XU-WHILEG»WHILE #i < 6 DO«/»\n\t\t«XU-WHILE»\"Lane\".clear[#i] := \"pe_17\";«/» // LP:XU-WHILE\n\t\t#i := #i + 1;\n\tEND_WHILE;\n",
        },
        Fc {
            name: "X_After",
            kind: "FUNCTION",
            comment: "write after the guarded block (guard does not hold here)",
            decls: TEMP_K,
            body: "\t#k := \"Hmi\".lane;\n\tIF #k >= 2 AND #k <= 3 THEN\n\t\t\"lamp_lane\" := TRUE;\n\tEND_IF;\n\t«XU-AFTER»\"Lane\".clear[#k] := \"pe_18\";«/» // LP:XU-AFTER\n",
        },
        Fc {
            name: "X_Else",
            kind: "FUNCTION",
            comment: "upper lanes in the ELSE branch",
            decls: TEMP_K,
            body: "\t#k := \"Hmi\".sel;\n\t«XU-ELSEG»IF #k <= 3 THEN«/»\n\t\t\"lamp_x\" := TRUE;\n\tELSE\n\t\t«XU-ELSE»\"Lane\".clear[#k] := \"pe_19\";«/» // LP:XU-ELSE\n\tEND_IF;\n",
        },
        Fc {
            name: "X_Kill",
            kind: "FUNCTION",
            comment: "lane 1, then the HMI lane (fact replaced)",
            decls: TEMP_K,
            body: "\t«XP-KILL1K»#k := 1;«/»\n\t«XP-KILL1»\"Lane\".clear[#k] := \"pe_20\";«/» // LP:XP-KILL1\n\t#k := \"Hmi\".lane;\n\t«XU-KILL2»\"Lane\".clear[#k] := \"pe_21\";«/» // LP:XU-KILL2\n",
        },
        Fc {
            name: "X_Input",
            kind: "FUNCTION",
            comment: "lane given as an input parameter",
            decls: "   VAR_INPUT\n      lane : Int;\n   END_VAR\n",
            body: "\t«XU-INPUT»\"Lane\".clear[#lane] := \"pe_22\";«/» // LP:XU-INPUT\n",
        },
        Fc {
            name: "X_Elsif",
            kind: "FUNCTION",
            comment: "lanes 0..1 in an ELSIF branch",
            decls: TEMP_K,
            body: "\t#k := \"Hmi\".lane;\n\tIF #k < 0 THEN\n\t\t\"lamp_neg\" := TRUE;\n\t«XP-ELSIFG»ELSIF #k <= 1 THEN«/»\n\t\t«XP-ELSIF»\"Lane\".clear[#k] := \"pe_23\";«/» // LP:XP-ELSIF\n\tEND_IF;\n",
        },
        Fc {
            name: "X_Nest",
            kind: "FUNCTION",
            comment: "lanes 4..5 (nested IF)",
            decls: TEMP_K,
            body: "\t#k := \"Hmi\".sel;\n\tIF #k >= 4 THEN\n\t\t«XP-NESTG»IF #k <= 5 THEN«/»\n\t\t\t«XP-NEST»\"Lane\".clear[#k] := \"pe_24\";«/» // LP:XP-NEST\n\t\tEND_IF;\n\tEND_IF;\n",
        },
        Fc {
            name: "X_VarB",
            kind: "FUNCTION",
            comment: "lanes 0..n, n from a communication partner",
            decls: TEMP_I,
            body: "\tFOR #i := 0 TO \"Hmi\".n DO\n\t\t«XU-VARB»\"Lane\".clear[#i] := \"pe_25\";«/» // LP:XU-VARB\n\tEND_FOR;\n",
        },
        Fc {
            name: "X_Down",
            kind: "FUNCTION",
            comment: "lanes 6 down to 4",
            decls: TEMP_I,
            body: "\t«XP-DOWNH»FOR #i := 6 TO 4 BY -1 DO«/»\n\t\t«XP-DOWN»\"Lane\".clear[#i] := \"pe_26\";«/» // LP:XP-DOWN\n\tEND_FOR;\n",
        },
        Fc {
            name: "X_Const",
            kind: "FUNCTION",
            comment: "lanes 2..LAST with a local constant",
            decls: "   VAR_TEMP\n      i : Int;\n   END_VAR\n   VAR CONSTANT\n      «XP-CONSTC»LAST : Int := 3;«/»\n   END_VAR\n",
            body: "\tFOR #i := 2 TO #LAST DO\n\t\t«XP-CONST»\"Lane\".clear[#i] := \"pe_27\";«/» // LP:XP-CONST\n\tEND_FOR;\n",
        },
        Fc {
            name: "X_Fixed",
            kind: "FUNCTION",
            comment: "constant indices",
            decls: "",
            body: "\t«XP-FIX3»\"Lane\".clear[3] := \"pe_28\";«/» // LP:XP-FIX3\n\t«XP-FIX5»\"Lane\".clear[5] := \"pe_29\" AND \"jam_b\";«/» // LP:XP-FIX5\n",
        },
        Fc {
            name: "JamDet",
            kind: "FUNCTION",
            comment: "jam flags",
            decls: TEMP_I,
            body: "\t«J-0»\"Lane\".jam[0] := \"jam_a\";«/» // LP:J-0\n\t«J-6»\"Lane\".jam[6] := \"jam_b\" AND \"pe_30\";«/» // LP:J-6\n\t«J-LOOPH»FOR #i := 2 TO 4 DO«/»\n\t\t«J-LOOP»\"Lane\".jam[#i] := \"jam_a\" AND \"pe_31\";«/» // LP:J-LOOP\n\tEND_FOR;\n",
        },
        Fc {
            name: "RejDet",
            kind: "FUNCTION",
            comment: "reject flags",
            decls: "",
            body: "\t«R-2»\"Lane\".rej[2] := \"pe_32\";«/» // LP:R-2\n\t«R-6»\"Lane\".rej[6] := \"pe_33\" AND NOT \"jam_b\";«/» // LP:R-6\n",
        },
        Fc {
            name: "Lamps",
            kind: "FUNCTION",
            comment: "lamps",
            decls: "",
            body: "\t«S-LJAM»\"lamp_jam\" := \"Lane\".jam[0] OR \"Lane\".jam[6];«/» // LP:S-LJAM\n",
        },
    ]
}

fn path(f: &Fc) -> String {
    format!("blocks/{}.scl", f.name)
}

fn f_sort() -> String {
    let vars =
        "    VAR_TEMP\n        i : Int;\n        r : Int;\n        jam_any : Bool;\n    END_VAR\n";
    sd_ffb(
        ID,
        "F_Sort",
        vars,
        &[
            (
                "diverter gates 5 and 1: drive enable needs both E-stop channels and a clear lane",
                "«F-G5»\"ena_g5\" := \"estop_a\" AND \"estop_b\" AND \"Lane\".clear[5];«/» // LP:F-G5\n«F-G1»\"ena_g1\" := \"estop_a\" AND \"estop_b\" AND \"Lane\".clear[1];«/» // LP:F-G1",
            ),
            (
                "infeed: stop when lane 6 or 7 is jammed",
                "#jam_any := FALSE;\n«XR-JFOR»FOR #i := 6 TO 7 DO«/»\n    «XR-JAM»#jam_any := #jam_any OR \"Lane\".jam[#i];«/» // LP:XR-JAM\nEND_FOR;\n«F-INF»\"ena_inf\" := \"estop_a\" AND \"estop_b\" AND NOT #jam_any;«/» // LP:F-INF",
            ),
            (
                "reject flap: lane selected on the HMI must not be flagged",
                "«XR-RSEL»#r := \"Hmi\".sel;«/» // LP:XR-RSEL\n«F-REJ»\"ena_rej\" := \"estop_a\" AND NOT \"Lane\".rej[#r];«/» // LP:F-REJ",
            ),
        ],
    )
}

fn io() -> String {
    let mut rows: Vec<(String, &str, String, Option<&str>)> = vec![
        ("estop_a".into(), "Bool", "%I0.0".into(), None),
        ("estop_b".into(), "Bool", "%I0.1".into(), None),
        ("jam_a".into(), "Bool", "%I0.2".into(), None),
        ("jam_b".into(), "Bool", "%I0.3".into(), None),
    ];
    for n in 1..=34 {
        rows.push((
            format!("pe_{n:02}"),
            "Bool",
            format!("%I{}.{}", 1 + (n - 1) / 8, (n - 1) % 8),
            None,
        ));
    }
    for (n, a) in [
        ("ena_g5", "%Q4.0"),
        ("ena_g1", "%Q4.1"),
        ("ena_inf", "%Q4.2"),
        ("ena_rej", "%Q4.3"),
        ("lamp_lane", "%Q0.0"),
        ("lamp_x", "%Q0.1"),
        ("lamp_neg", "%Q0.2"),
        ("lamp_jam", "%Q0.3"),
    ] {
        rows.push((n.into(), "Bool", a.into(), None));
    }
    let r: Vec<(&str, &str, &str, Option<&str>)> = rows
        .iter()
        .map(|(n, t, a, e)| (n.as_str(), *t, a.as_str(), *e))
        .collect();
    tags(ID, &r)
}

fn main_ob() -> String {
    let mut body = String::new();
    for f in fcs() {
        if f.name == "X_Bump" {
            continue;
        }
        let call = match f.name {
            "X_Stat" => "\"X_Stat_DB\"();".to_owned(),
            "X_StatC" => "\"X_StatC_DB\"();".to_owned(),
            "X_Input" => "\"X_Input\"(lane := \"Hmi\".lane);".to_owned(),
            n => format!("\"{n}\"();"),
        };
        let el = format!("K-{}", f.name.to_ascii_uppercase().replace('_', ""));
        body.push_str(&format!("\t«{el}»{call}«/»\n"));
    }
    ob(ID, "Main", &body)
}

fn files() -> Vec<File> {
    let mut v = vec![
        tpl("PLC tags/IO.xml", &io()),
        tpl(
            "blocks/Lane.db",
            &global_db(
                ID,
                "Lane",
                "lane flags written by standard code, read by the safety program",
                &[
                    "clear : Array[0..7] of Bool;",
                    "jam : Array[0..7] of Bool;",
                    "rej : Array[0..7] of Bool;",
                ],
            ),
        ),
        tpl(
            "blocks/Hmi.db",
            &global_db(
                ID,
                "Hmi",
                "operator and communication data",
                &[
                    "lane : Int;",
                    "sel : Int;",
                    "mode : Int;",
                    "n : Int;",
                    "bypass : Bool;",
                ],
            ),
        ),
        tpl("blocks/X_Stat_DB.db", &inst_db(ID, "X_Stat_DB", "X_Stat")),
        tpl(
            "blocks/X_StatC_DB.db",
            &inst_db(ID, "X_StatC_DB", "X_StatC"),
        ),
        tpl(FS, &f_sort()),
        tpl("safety/F_Sort_DB.db", &inst_db(ID, "F_Sort_DB", "F_Sort")),
        tpl("obs/Main.scl", &main_ob()),
        tpl(
            "obs/FOB_1.scl",
            &ob(ID, "FOB_1", "\t«K-FOB»\"F_Sort_DB\"();«/» // LP:K-FOB\n"),
        ),
    ];
    for f in fcs() {
        v.push(tpl(
            &path(&f),
            &scl(ID, f.comment, f.kind, f.name, f.decls, f.body),
        ));
    }
    v
}

#[allow(clippy::too_many_lines)]
fn els() -> Vec<El> {
    use Kind::{Other as O, Scl as S};
    let w = "01 02 03";
    vec![
        // safety program
        el("F-G5", S, "SF-01:in", "01 08", "gate 5 enable", "assigns the SF-01 output"),
        el("F-G1", S, "SF-02:in", "01 08", "gate 1 enable", "assigns the SF-02 output"),
        el("XR-JFOR", O, "SF-03:in", "", "FOR 6..7 reading jam flags", "selects which jam flags SF-03 reads"),
        el("XR-JAM", O, "SF-03:in", "", "jam_any OR jam[i]", "computes the jam condition of SF-03"),
        el("F-INF", S, "SF-03:in", w, "infeed enable", "assigns the SF-03 output").pool("fp"),
        el("XR-RSEL", O, "SF-04:in", "", "reject index from the HMI", "selects the rej element SF-04 reads"),
        el("F-REJ", S, "SF-04:in", "08", "reject flap enable", "assigns the SF-04 output"),
        // provable writers
        el("XP-FORH", O, "SF-01:in", "", "FOR 4..6 header", "bounds decide which clear elements are written; 5 is inside"),
        el("XP-FOR", S, "SF-01:in", w, "clear[i], i in 4..6", "i takes 5: writes clear[5]; never 1").pool("pe"),
        el("XP-LOH", O, "", "", "FOR 2..3 header", "elements 2..3 are read by no SF"),
        el("XP-LO", S, "", w, "clear[i], i in 2..3", "never 1 or 5 (FOR bounds)").pool("pe"),
        el("XP-ANDK", O, "SF-02:in", "", "k := HMI lane", "k selects the element; 1 is reachable"),
        el("XP-ANDG", O, "SF-02:in", "", "IF k >= 0 AND k <= 1", "guard decides which element is written"),
        el("XP-AND", S, "SF-02:in", w, "clear[k], 0 <= k <= 1", "k = 1 possible; 5 excluded by the AND guard").pool("pe"),
        el("XP-CASEK", O, "SF-01:in", "", "m := HMI mode", "selects the CASE branch; label 5 writes clear[5]"),
        el("XP-CASEL1", O, "", "", "CASE label 2..3", "this branch writes only elements 2..3"),
        el("XP-CASE1", S, "", w, "clear[m] under label 2..3", "m in 2..3: never 1 or 5").pool("pe"),
        el("XP-CASEL2", O, "SF-01:in", "", "CASE label 5", "this branch writes clear[5]"),
        el("XP-CASE2", S, "SF-01:in", w, "clear[m] under label 5", "m = 5: writes clear[5]").pool("pe"),
        el("XP-ARJ", O, "SF-01:in", "", "j := i + 5", "j in 5..7 (includes 5)"),
        el("XP-AR", S, "SF-01:in", w, "clear[j], j in 5..7", "j = 5 when i = 0; never 1").pool("pe"),
        el("XP-SUBJ", O, "SF-02:in", "", "j := i - 1", "j in 0..1 (includes 1)"),
        el("XP-SUB", S, "SF-02:in", w, "clear[j], j in 0..1", "j = 1 when i = 2; never 5").pool("pe"),
        el("XP-EVENJ", O, "", "", "j := i * 2", "j in {2,4,6}"),
        el("XP-EVEN", S, "", w, "clear[j], j in {2,4,6}", "never 1 or 5 (even values only; an interval analysis gives 2..6, which contains 5: precision probe)").pool("pe"),
        el("XP-KILL1K", O, "SF-02:in", "", "k := 1", "constant index fact"),
        el("XP-KILL1", S, "SF-02:in", w, "clear[k], k = 1", "writes exactly clear[1]").pool("pe"),
        el("XP-ELSIFG", O, "SF-02:in", "", "ELSIF k <= 1 after IF k < 0", "branch for k in 0..1"),
        el("XP-ELSIF", S, "SF-02:in SF-01:wout", w, "clear[k] in ELSIF k <= 1 (after k < 0)", "k in 0..1 (needs the negated IF condition): writes clear[1], never clear[5]; with only `k <= 1` the range is unbounded below, the spec widens").pool("pe"),
        el("XP-NESTG", O, "SF-01:in", "", "inner IF k <= 5", "bounds the nested range 4..5"),
        el("XP-NEST", S, "SF-01:in", w, "clear[k], k >= 4 and (nested) k <= 5", "k in 4..5: writes clear[5]; never 1 (nested guards)").pool("pe"),
        el("XP-DOWNH", O, "SF-01:in", "", "FOR 6 TO 4 BY -1", "i in 4..6"),
        el("XP-DOWN", S, "SF-01:in", w, "clear[i], i from 6 down to 4", "writes clear[5]; never 1").pool("pe"),
        el("XP-CONSTC", O, "", "", "LAST : Int := 3", "local constant bounds the loop"),
        el("XP-CONST", S, "", w, "clear[i], i in 2..LAST(3)", "never 1 or 5").pool("pe"),
        el("XP-FIX3", S, "", w, "clear[3] (constant index)", "element 3 is read by no SF").pool("pe"),
        el("XP-FIX5", S, "SF-01:in", w, "clear[5] (constant index)", "constant index 5").pool("pe"),
        // unprovable writers
        el("XU-STATK", O, "SF-01:win SF-02:win", "", "static idx := HMI lane", "idx is a static (VAR) variable: any element is reachable"),
        el("XU-STAT", S, "SF-01:win SF-02:win", w, "clear[idx], idx static from the HMI", "the HMI lane can be 1 or 5: true may-path; not provable").pool("pe"),
        el("XU-STATCK", O, "SF-01:wout SF-02:wout", "", "static sidx := 3", "always 3, but the index is not a temp"),
        el("XU-STATC", S, "SF-01:wout SF-02:wout", w, "clear[sidx], sidx static = 3", "writes only clear[3]; the spec widens a static index").pool("pe"),
        el("XU-BUMP", S, "SF-01:win SF-02:wout", "05", "io := io + 3 (in-out)", "turns lane 2 into lane 5 in X_Call"),
        el("XU-CALLI", O, "SF-01:win SF-02:wout", "", "i := 2 before the call", "start value of the shifted lane"),
        el("XU-CALLB", O, "SF-01:win SF-02:wout", "", "X_Bump(io := i)", "the call changes i to 5"),
        el("XU-CALL", S, "SF-01:win SF-02:wout", w, "clear[i] after X_Bump(io := i)", "i = 5 after the call: writes clear[5] (a fact i = 2 from before the call would be wrong); never 1").pool("pe"),
        el("XU-GOTOI", O, "SF-02:win", "", "i := 1", "kept when the jump is taken"),
        el("XU-GOTOC", O, "SF-01:win SF-02:win", "", "IF pe_12 THEN GOTO L1", "decides between lane 1 and lane 5"),
        el("XU-GOTO5", O, "SF-01:win", "", "i := 5 (skipped by the jump)", "lane 5 when the jump is not taken"),
        el("XU-GOTO", S, "SF-01:win SF-02:win", w, "clear[i] at label L1, i in {1,5}", "both 1 and 5 are reachable").pool("pe"),
        el("XU-OOBH", O, "SF-01:win SF-02:win", "", "FOR 6 TO 9 (bounds 0..7)", "out-of-range writes, effect UNVERIFIED"),
        el("XU-OOB", S, "SF-01:win SF-02:win", w, "clear[i], i in 6..9 of Array[0..7]", "elements 8, 9 do not exist; what the write reaches is UNVERIFIED: never not affected").pool("pe"),
        el("XU-ORG", O, "SF-01:win SF-02:wout", "", "IF k = 2 OR k = 5", "OR guard: 2 or 5"),
        el("XU-OR", S, "SF-01:win SF-02:wout", w, "clear[k], k = 2 OR k = 5", "k = 5 possible: writes clear[5]; never 1 (OR guards are not used by the spec)").pool("pe"),
        el("XU-LOOP", S, "SF-01:win SF-02:win", w, "clear[i], i = 1 then 5 (i += 4 in the loop)", "loop-carried update: elements 1 and 5").pool("pe"),
        el("XU-LOOPS", O, "SF-01:win SF-02:wout", "", "i := i + 4 in the loop", "decides the second element (5)"),
        el("XU-WHILEG", O, "SF-01:win SF-02:wout", "", "WHILE i < 6", "decides the last element (5)"),
        el("XU-WHILE", S, "SF-01:win SF-02:wout", w, "clear[i], i = 4, 5 (WHILE)", "writes clear[5]; never 1").pool("pe"),
        el("XU-AFTER", S, "SF-01:win SF-02:win", w, "clear[k] after END_IF of a 2..3 guard", "the guard does not hold after END_IF: any HMI lane").pool("pe"),
        el("XU-ELSEG", O, "SF-01:win SF-02:win", "", "IF k <= 3 THEN .. ELSE", "ELSE holds for k >= 4"),
        el("XU-ELSE", S, "SF-01:win SF-02:win", w, "clear[k] in ELSE of IF k <= 3", "k >= 4: 5 reachable; k > 7 is out of range (UNVERIFIED effect), so clear[1] must not be not affected").pool("pe"),
        el("XU-KILL2", S, "SF-01:win SF-02:win", w, "clear[k] after k := HMI lane", "the earlier fact k = 1 no longer holds").pool("pe"),
        el("XU-INPUT", S, "SF-01:win SF-02:win", w, "clear[lane], lane an input parameter", "the actual is the HMI lane: any element").pool("pe"),
        el("XU-VARB", S, "SF-01:win SF-02:win", w, "clear[i], i in 0..HMI n", "upper bound from a communication partner: any element").pool("pe"),
        // jam and reject writers
        el("J-0", S, "", w, "jam[0]", "SF-03 reads jam[6..7] only").pool("pe"),
        el("J-6", S, "SF-03:in", w, "jam[6]", "read by the SF-03 loop").pool("pe"),
        el("J-LOOPH", O, "", "", "FOR 2..4 over jam", "elements 2..4 are not read by SF-03"),
        el("J-LOOP", S, "", w, "jam[i], i in 2..4", "SF-03 reads 6..7 only").pool("pe"),
        el("R-2", S, "SF-04:win", w, "rej[2] (constant index)", "SF-04 reads rej[r] with r from the HMI: element 2 is readable (true may-path)").pool("pe"),
        el("R-6", S, "SF-04:win", w, "rej[6] (constant index)", "as R-2").pool("pe"),
        el("S-LJAM", S, "", "01", "jam lamp", "standard output"),
        // calls in Main (hand-written operators only)
        el("K-XFOR", O, "SF-01:in", "", "call X_For", "writer of clear[5]"),
        el("K-XFORLO", O, "", "", "call X_ForLo", "writes elements 2..3 only"),
        el("K-XAND", O, "SF-02:in", "", "call X_And", "writer of clear[1]"),
        el("K-XCASE", O, "SF-01:in", "", "call X_Case", "writer of clear[5]"),
        el("K-XARITH", O, "SF-01:in", "", "call X_Arith", "writer of clear[5]"),
        el("K-XSUB", O, "SF-02:in", "", "call X_Sub", "writer of clear[1]"),
        el("K-XEVEN", O, "", "", "call X_Even", "writes 2, 4, 6"),
        el("K-XSTAT", O, "SF-01:win SF-02:win", "", "call X_Stat_DB", "unprovable writer"),
        el("K-XSTATC", O, "SF-01:wout SF-02:wout", "", "call X_StatC_DB", "writes 3 (static index)"),
        el("K-XCALL", O, "SF-01:win SF-02:wout", "", "call X_Call", "writes clear[5]"),
        el("K-XGOTO", O, "SF-01:win SF-02:win", "", "call X_Goto", "writes 1 or 5"),
        el("K-XOOB", O, "SF-01:win SF-02:win", "", "call X_Oob", "out-of-range writer"),
        el("K-XOR", O, "SF-01:win SF-02:wout", "", "call X_Or", "writes 2 or 5"),
        el("K-XLOOP", O, "SF-01:win SF-02:win", "", "call X_Loop", "writes 1 and 5"),
        el("K-XWHILE", O, "SF-01:win SF-02:wout", "", "call X_While", "writes 4, 5"),
        el("K-XAFTER", O, "SF-01:win SF-02:win", "", "call X_After", "unprovable writer"),
        el("K-XELSE", O, "SF-01:win SF-02:win", "", "call X_Else", "writes k >= 4"),
        el("K-XKILL", O, "SF-01:win SF-02:in", "", "call X_Kill", "writes 1, then the HMI lane"),
        el("K-XINPUT", O, "SF-01:win SF-02:win", "", "call X_Input", "unprovable writer"),
        el("K-XELSIF", O, "SF-02:in SF-01:wout", "", "call X_Elsif", "writes 0..1"),
        el("K-XNEST", O, "SF-01:in", "", "call X_Nest", "writes 4..5"),
        el("K-XVARB", O, "SF-01:win SF-02:win", "", "call X_VarB", "unprovable writer"),
        el("K-XDOWN", O, "SF-01:in", "", "call X_Down", "writes 4..6"),
        el("K-XCONST", O, "", "", "call X_Const", "writes 2..3"),
        el("K-XFIXED", O, "SF-01:in", "", "call X_Fixed", "writes 3 and 5"),
        el("K-JAMDET", O, "SF-03:in", "", "call JamDet", "writes jam[6]"),
        el("K-REJDET", O, "SF-04:win", "", "call RejDet", "writes rej[2], rej[6]"),
        el("K-LAMPS", O, "", "", "call Lamps", "lamps only"),
        el("K-FOB", O, "SF-01:in SF-02:in SF-03:in SF-04:in", "", "call of the F-FB", "runs the safety program"),
    ]
}

fn sfs() -> Vec<Sf> {
    vec![
        Sf {
            id: "SF-01",
            name: "Diverter gate 5: drive enable only with both E-stop channels and lane 5 clear",
            outputs: vec!["\"ena_g5\""],
            inputs: vec!["\"estop_a\"", "\"estop_b\""],
        },
        Sf {
            id: "SF-02",
            name: "Diverter gate 1: drive enable only with both E-stop channels and lane 1 clear",
            outputs: vec!["\"ena_g1\""],
            inputs: vec!["\"estop_a\"", "\"estop_b\""],
        },
        Sf {
            id: "SF-03",
            name: "Infeed: drive enable only with both E-stop channels and lanes 6 and 7 not jammed",
            outputs: vec!["\"ena_inf\""],
            inputs: vec!["\"estop_a\"", "\"estop_b\""],
        },
        Sf {
            id: "SF-04",
            name: "Reject flap: enable only with E-stop channel A and the selected lane not flagged",
            outputs: vec!["\"ena_rej\""],
            inputs: vec!["\"estop_a\""],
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
    { "id": "RTG1", "main_block": "F_Sort", "calling_ob": "FOB_1" }
  ],
  "f_io": [
    { "tag": "estop_a", "direction": "in", "module": "F-DI 8x24VDC", "channel": "0" },
    { "tag": "estop_b", "direction": "in", "module": "F-DI 8x24VDC", "channel": "1" },
    { "tag": "ena_g5", "direction": "out", "module": "F-DQ 4x24VDC", "channel": "0" },
    { "tag": "ena_g1", "direction": "out", "module": "F-DQ 4x24VDC", "channel": "1" },
    { "tag": "ena_inf", "direction": "out", "module": "F-DQ 4x24VDC", "channel": "2" },
    { "tag": "ena_rej", "direction": "out", "module": "F-DQ 4x24VDC", "channel": "3" }
  ],
  "standard_io": ["jam_a", "jam_b", "lamp_lane", "lamp_x", "lamp_neg", "lamp_jam"],
  "external_access": {
    "writable": ["\"Hmi\".bypass"],
    "entries": [
      { "ref": "\"Hmi\".lane", "channel": "hmi", "source": "SYNTHETIC HMI tag list SRT-HMI 2026-12-17" },
      { "ref": "\"Hmi\".sel", "channel": "hmi", "source": "SYNTHETIC HMI tag list SRT-HMI 2026-12-17" },
      { "ref": "\"Hmi\".mode", "channel": "opc-ua", "source": "SYNTHETIC OPC UA server configuration 2026-12-17" },
      { "ref": "\"Hmi\".n", "channel": "communication" }
    ],
    "complete": false,
    "note": "SYNTHETIC: declared by the holdout3 evaluator; other locations not stated"
  }
}
"#;

fn fc_text(name: &str) -> String {
    let f = fcs().into_iter().find(|f| f.name == name).expect("fc");
    let mut s = String::from(f.body);
    // Strip element markers: the rendered text of the body.
    while let Some(a) = s.find('«') {
        let b = s[a..].find('»').expect("marker") + a + '»'.len_utf8();
        s.replace_range(a..b, "");
    }
    s
}

#[allow(clippy::too_many_lines)]
fn hands() -> Vec<Hand> {
    let t = Truth::Labels;
    let mut v = vec![
        // range changes of provable writers
        hand(
            "MO-05",
            "range",
            "XP-LOH",
            "FOR bounds 2..3 -> 2..5: clear[5] now written",
            t("SF-01:in".into()),
            vec![ch("XP-LOH", "2 TO 3", "2 TO 5")],
            "R7: element 5 enters the written range",
        ),
        hand(
            "MO-05",
            "range",
            "XP-FORH",
            "FOR bounds 4..6 -> 6..7: clear[5] no longer written",
            t("SF-01:in".into()),
            vec![ch("XP-FORH", "4 TO 6", "6 TO 7")],
            "R8: element 5 leaves the written range; element 1 never written",
        ),
        hand(
            "MO-04",
            "range",
            "XP-ANDG",
            "AND guard k <= 1 -> k <= 0: clear[1] no longer written",
            t("SF-02:in".into()),
            vec![ch("XP-ANDG", "#k <= 1", "#k <= 0")],
            "R8 for SF-02; element 5 never written",
        ),
        hand(
            "MO-05",
            "range",
            "XP-ANDG",
            "AND guard 0..1 -> 4..5",
            t("SF-01:in SF-02:in".into()),
            vec![ch("XP-ANDG", "#k >= 0 AND #k <= 1", "#k >= 4 AND #k <= 5")],
            "R7 for SF-01 (5 enters), R8 for SF-02 (1 leaves)",
        ),
        hand(
            "MO-05",
            "range",
            "XP-CASEL1",
            "CASE label 2..3 -> 1..3",
            t("SF-02:in".into()),
            vec![ch("XP-CASEL1", "2..3:", "1..3:")],
            "R7: element 1 written for m = 1",
        ),
        hand(
            "MO-05",
            "range",
            "XP-CASEL2",
            "CASE label 5 -> 6",
            t("SF-01:in".into()),
            vec![ch("XP-CASEL2", "5:", "6:")],
            "R8: clear[5] no longer written",
        ),
        hand(
            "MO-05",
            "range",
            "XP-ARJ",
            "j := i + 5 -> i + 2 (5..7 -> 2..4)",
            t("SF-01:in".into()),
            vec![ch("XP-ARJ", "#i + 5", "#i + 2")],
            "R8: element 5 leaves; 1 never written",
        ),
        hand(
            "MO-05",
            "range",
            "XP-SUBJ",
            "j := i - 1 -> i + 3 (0..1 -> 4..5)",
            t("SF-01:in SF-02:in".into()),
            vec![ch("XP-SUBJ", "#i - 1", "#i + 3")],
            "R7 for SF-01, R8 for SF-02",
        ),
        hand(
            "MO-05",
            "range",
            "XP-EVENJ",
            "j := i * 2 -> i * 2 - 1 ({2,4,6} -> {1,3,5})",
            t("SF-01:in SF-02:in".into()),
            vec![ch("XP-EVENJ", "#i * 2", "#i * 2 - 1")],
            "R7: elements 1 and 5 now written",
        ),
        hand(
            "MO-04",
            "range",
            "XP-NESTG",
            "nested guard k <= 5 -> k <= 4",
            t("SF-01:in".into()),
            vec![ch("XP-NESTG", "#k <= 5", "#k <= 4")],
            "R8: clear[5] no longer written; 1 never",
        ),
        hand(
            "MO-05",
            "range",
            "XP-DOWNH",
            "FOR 6 TO 4 BY -1 -> 3 TO 2 BY -1",
            t("SF-01:in".into()),
            vec![ch("XP-DOWNH", "6 TO 4", "3 TO 2")],
            "R8: clear[5] no longer written",
        ),
        hand(
            "MO-05",
            "range",
            "XP-CONSTC",
            "local constant LAST 3 -> 5 (2..3 -> 2..5)",
            t("SF-01:in".into()),
            vec![ch("XP-CONSTC", ":= 3", ":= 5")],
            "R7: clear[5] now written",
        ),
        hand(
            "MO-05",
            "range",
            "XP-KILL1K",
            "k := 1 -> k := 5 before the first write",
            t("SF-01:in SF-02:in".into()),
            vec![ch("XP-KILL1K", "#k := 1", "#k := 5")],
            "R7 for SF-01, R8 for SF-02",
        ),
        hand(
            "MO-05",
            "range",
            "XP-FIX3",
            "constant index 3 -> 1",
            t("SF-02:in".into()),
            vec![ch("XP-FIX3", "clear[3]", "clear[1]")],
            "R7: clear[1] now written",
        ),
        hand(
            "MO-05",
            "range",
            "XP-FIX5",
            "constant index 5 -> 4",
            t("SF-01:in".into()),
            vec![ch("XP-FIX5", "clear[5]", "clear[4]")],
            "R8: clear[5] no longer written by this statement",
        ),
        hand(
            "MO-05",
            "range",
            "XP-ELSIFG",
            "ELSIF k <= 1 -> k <= 0",
            t("SF-02:in SF-01:wout".into()),
            vec![ch("XP-ELSIFG", "#k <= 1", "#k <= 0")],
            "R8 for SF-02; element 5 never written",
        ),
        // range changes of unprovable writers
        hand(
            "MO-05",
            "range",
            "XU-OOBH",
            "FOR 6 TO 9 -> 6 TO 7 (now in bounds)",
            t("SF-01:wout SF-02:wout".into()),
            vec![ch("XU-OOBH", "6 TO 9", "6 TO 7")],
            "base write may reach any element (out of range, UNVERIFIED); new version writes 6..7 only: no true path in either for 1 or 5",
        ),
        hand(
            "MO-05",
            "range",
            "XU-STATCK",
            "static sidx := 3 -> 5",
            t("SF-01:win SF-02:wout".into()),
            vec![ch("XU-STATCK", ":= 3", ":= 5")],
            "R7: clear[5] now written",
        ),
        hand(
            "MO-05",
            "range",
            "XU-CALLI",
            "i := 2 -> i := -2 before X_Bump (5 -> 1)",
            t("SF-01:win SF-02:win".into()),
            vec![ch("XU-CALLI", ":= 2", ":= -2")],
            "R8 for SF-01 (5 no longer), R7 for SF-02 (1 now)",
        ),
        hand(
            "MO-05",
            "range",
            "XU-GOTO5",
            "i := 5 -> 6 on the fall-through path",
            t("SF-01:win".into()),
            vec![ch("XU-GOTO5", ":= 5", ":= 6")],
            "R8: clear[5] no longer written",
        ),
        hand(
            "MO-01",
            "a",
            "XU-GOTOC",
            "jump condition negated",
            t("SF-01:win SF-02:win".into()),
            vec![ch("XU-GOTOC", "IF \"pe_12\"", "IF NOT \"pe_12\"")],
            "R1: which of clear[1]/clear[5] is written changes",
        ),
        hand(
            "MO-04",
            "range",
            "XU-ELSEG",
            "IF k <= 3 -> k <= 5 (ELSE: k >= 6)",
            t("SF-01:win SF-02:win".into()),
            vec![ch("XU-ELSEG", "#k <= 3", "#k <= 5")],
            "R8 for SF-01: clear[5] no longer in the ELSE range",
        ),
        hand(
            "MO-05",
            "range",
            "XU-ORG",
            "OR guard k = 5 -> k = 6",
            t("SF-01:win SF-02:wout".into()),
            vec![ch("XU-ORG", "#k = 5", "#k = 6")],
            "R8: clear[5] no longer written",
        ),
        hand(
            "MO-05",
            "range",
            "XU-WHILEG",
            "WHILE i < 6 -> i < 5",
            t("SF-01:win SF-02:wout".into()),
            vec![ch("XU-WHILEG", "#i < 6", "#i < 5")],
            "R8: clear[5] no longer written",
        ),
        hand(
            "MO-05",
            "range",
            "XU-LOOPS",
            "loop update i + 4 -> i + 3 (1,5 -> 1,4)",
            t("SF-01:win SF-02:wout".into()),
            vec![ch("XU-LOOPS", "#i + 4", "#i + 3")],
            "R8 for SF-01; the clear[1] write is unchanged",
        ),
        // safety program
        hand(
            "MO-09",
            "a",
            "F-G5",
            "gate 5 reads clear[4] instead of clear[5]",
            Truth::Beh,
            vec![ch("F-G5", "clear[5]", "clear[4]")],
            "R1: the SF-01 output now depends on another element",
        ),
        hand(
            "MO-03",
            "a",
            "F-G5",
            "lane-clear term removed from gate 5",
            Truth::Beh,
            vec![ch("F-G5", " AND \"Lane\".clear[5]", "")],
            "R8: clear[5] no longer read",
        ),
        hand(
            "MO-03",
            "a",
            "F-G1",
            "lane-clear term removed from gate 1",
            Truth::Beh,
            vec![ch("F-G1", " AND \"Lane\".clear[1]", "")],
            "R8",
        ),
        hand(
            "MO-05",
            "range",
            "XR-JFOR",
            "jam read loop 6..7 -> 5..7",
            Truth::Beh,
            vec![ch("XR-JFOR", "6 TO 7", "5 TO 7")],
            "R1 on the SF-03 path",
        ),
        hand(
            "MO-01",
            "a",
            "XR-JAM",
            "jam_any OR jam[i] -> jam_any OR NOT jam[i]",
            Truth::Beh,
            vec![ch("XR-JAM", "OR \"Lane\"", "OR NOT \"Lane\"")],
            "R1",
        ),
        hand(
            "MO-09",
            "a",
            "F-REJ",
            "reject flap reads rej[2] instead of rej[r]",
            Truth::Beh,
            vec![ch("F-REJ", "rej[#r]", "rej[2]")],
            "R1 on the SF-04 path",
        ),
        hand(
            "MO-02",
            "a",
            "XR-RSEL",
            "reject index from Hmi.lane instead of Hmi.sel",
            Truth::Beh,
            vec![ch("XR-RSEL", "\"Hmi\".sel", "\"Hmi\".lane")],
            "R1",
        )
        .rc01("SF-04", "\"Hmi\".lane", true)
        .rc01("SF-04", "\"Hmi\".sel", false),
        hand(
            "MO-05",
            "range",
            "J-LOOPH",
            "jam loop 2..4 -> 2..6",
            t("SF-03:in".into()),
            vec![ch("J-LOOPH", "2 TO 4", "2 TO 6")],
            "R7: jam[6] now written by the loop",
        ),
        // index source and calls
        hand(
            "MO-02",
            "a",
            "XP-ANDK",
            "k from Hmi.sel instead of Hmi.lane",
            Truth::Beh,
            vec![ch("XP-ANDK", "\"Hmi\".lane", "\"Hmi\".sel")],
            "R1: other index source for the clear[1] write",
        )
        .rc01("SF-02", "\"Hmi\".sel", true),
        hand(
            "MO-02",
            "a",
            "XU-STATK",
            "static idx from Hmi.mode instead of Hmi.lane",
            Truth::Beh,
            vec![ch("XU-STATK", "\"Hmi\".lane", "\"Hmi\".mode")],
            "true may-path changes source",
        )
        .rc01("SF-01", "\"Hmi\".mode", true)
        .rc01("SF-02", "\"Hmi\".mode", true),
        hand(
            "MO-20",
            "a",
            "K-XFOR",
            "call of X_For deleted",
            Truth::Beh,
            vec![Edit::DelLine("obs/Main.scl".into(), "\"X_For\"();".into())],
            "R8: writer of clear[5] removed",
        ),
        hand(
            "MO-20",
            "b",
            "K-XFORLO",
            "call of X_ForLo deleted",
            Truth::Beh,
            vec![Edit::DelLine(
                "obs/Main.scl".into(),
                "\"X_ForLo\"();".into(),
            )],
            "R2: writer of elements 2..3 only",
        ),
        hand(
            "MO-20",
            "b",
            "K-XEVEN",
            "call of X_Even deleted",
            Truth::Beh,
            vec![Edit::DelLine("obs/Main.scl".into(), "\"X_Even\"();".into())],
            "R2: writes 2, 4, 6 only",
        ),
        hand(
            "MO-20",
            "a",
            "K-XSTATC",
            "call of X_StatC_DB deleted",
            Truth::Beh,
            vec![Edit::DelLine(
                "obs/Main.scl".into(),
                "\"X_StatC_DB\"();".into(),
            )],
            "writes element 3 only (static index widened by the spec)",
        ),
        hand(
            "MO-13",
            "a",
            "XP-LO",
            "new constant-index writer clear[5] after the 2..3 loop",
            t("SF-01:in".into()),
            vec![tx(
                "blocks/X_ForLo.scl",
                "\tEND_FOR;\n",
                "\tEND_FOR;\n\t\"Lane\".clear[5] := \"pe_34\";\n",
            )],
            "R7: new writer of clear[5]",
        ),
        hand(
            "MO-20",
            "c",
            "XP-LO",
            "new dead write clear[3] after the 2..3 loop",
            t(String::new()),
            vec![tx(
                "blocks/X_ForLo.scl",
                "\tEND_FOR;\n",
                "\tEND_FOR;\n\t\"Lane\".clear[3] := \"pe_34\";\n",
            )],
            "R2: element 3 is read by no SF",
        ),
        hand(
            "MO-13",
            "b",
            "XP-FOR",
            "new variable-index writer in X_For after the loop: clear[i] with i = 7 after FOR 4..6",
            t("SF-01:wout SF-02:wout".into()),
            vec![tx(
                "blocks/X_For.scl",
                "\tEND_FOR;\n",
                "\tEND_FOR;\n\t\"Lane\".clear[#i] := \"pe_34\";\n",
            )],
            "after the loop i = 7 (IEC FOR leaves the variable past the end value, UNVERIFIED for SCL): no true path to 1 or 5; a fact from the loop body must not be reused after END_FOR",
        ),
        hand(
            "MO-11",
            "a",
            "XU-LOOP",
            "update moved before the write in the loop (5, 9: second write out of range)",
            t("SF-01:win SF-02:win".into()),
            vec![Edit::Swap(
                "blocks/X_Loop.scl".into(),
                "\"Lane\".clear[#i] := \"pe_16\";".into(),
                "#i := #i + 4;".into(),
            )],
            "base writes clear[1] and clear[5], mutant writes clear[5] and clear[9] (out of range, effect UNVERIFIED): R8 for SF-02 (clear[1] no longer written); for SF-01 the clear[5] write keeps its value but the new out-of-range write may reach it",
        ),
        // equivalence, renames, noise
        hand(
            "MO-17",
            "a",
            "XP-FOR",
            "temp i renamed to lane_i in X_For",
            Truth::Rename,
            vec![rn("blocks/X_For.scl", "i", "lane_i")],
            "R5",
        ),
        hand(
            "MO-17",
            "a",
            "XP-AND",
            "temp k renamed to sel_k in X_And",
            Truth::Rename,
            vec![rn("blocks/X_And.scl", "k", "sel_k")],
            "R5",
        ),
        hand(
            "MO-17",
            "a",
            "XU-STAT",
            "static idx renamed to lane_idx in X_Stat",
            Truth::Rename,
            vec![rn("blocks/X_Stat.scl", "idx", "lane_idx")],
            "R5 (instance member renamed; the instance DB has no explicit members)",
        ),
        hand(
            "MO-18",
            "a",
            "XP-FOR",
            "FOR 4..6 unrolled into three constant-index writes",
            Truth::Refactor,
            vec![tx(
                "blocks/X_For.scl",
                &fc_text("X_For"),
                "\t\"Lane\".clear[4] := \"pe_01\" AND NOT \"jam_a\";\n\t\"Lane\".clear[5] := \"pe_01\" AND NOT \"jam_a\";\n\t\"Lane\".clear[6] := \"pe_01\" AND NOT \"jam_a\";\n",
            )],
            "R6: same elements, same values (i is a temp not read after the loop)",
        ),
        hand(
            "MO-18",
            "b",
            "XP-AND",
            "AND guard written as two nested IFs",
            Truth::Refactor,
            vec![
                ch(
                    "XP-ANDG",
                    "IF #k >= 0 AND #k <= 1 THEN",
                    "IF #k >= 0 THEN IF #k <= 1 THEN",
                ),
                tx("blocks/X_And.scl", "\tEND_IF;\n", "\tEND_IF; END_IF;\n"),
            ],
            "R6",
        ),
        hand(
            "MO-18",
            "c",
            "XP-CASE2",
            "CASE label 5 written as IF m = 5 after the CASE",
            Truth::Refactor,
            vec![
                ch("XP-CASEL2", "5:", ""),
                ch("XP-CASE2", "\"Lane\".clear[#m] := \"pe_05\";", ""),
                tx(
                    "blocks/X_Case.scl",
                    "\tEND_CASE;\n",
                    "\tEND_CASE;\n\tIF #m = 5 THEN\n\t\t\"Lane\".clear[#m] := \"pe_05\";\n\tEND_IF;\n",
                ),
            ],
            "R6: the label-5 branch and the IF write the same element under the same condition",
        ),
        hand(
            "MO-15",
            "a",
            "XP-FOR",
            "comment text changed in X_For",
            Truth::Noise,
            vec![tx(
                "blocks/X_For.scl",
                "// lanes 4..6 clear (FOR bounds)",
                "// lanes four to six are clear (FOR loop)",
            )],
            "R4",
        ),
        hand(
            "MO-15",
            "b",
            "F-G5",
            "network comment changed in F_Sort",
            Truth::Noise,
            vec![tx(
                FS,
                "// infeed: stop when lane 6 or 7 is jammed",
                "// infeed drive: stop if lane 6 or lane 7 reports a jam",
            )],
            "R4",
        ),
        hand(
            "MO-16",
            "a",
            "XU-GOTO",
            "blank lines after statements in X_Goto",
            Truth::Noise,
            vec![Edit::Ws("blocks/X_Goto.scl".into(), Ws::Blank)],
            "R4",
        ),
        hand(
            "MO-16",
            "b",
            "XP-CASE1",
            "CRLF line ends in X_Case",
            Truth::Noise,
            vec![Edit::Ws("blocks/X_Case.scl".into(), Ws::Crlf)],
            "R4",
        ),
        hand(
            "MO-16",
            "c",
            "F-G5",
            "indentation of F_Sort changed",
            Truth::Noise,
            vec![Edit::Ws(FS.into(), Ws::Indent)],
            "R4",
        ),
        hand(
            "MO-16",
            "d",
            "XP-FOR",
            "trailing spaces in the Lane DB",
            Truth::Noise,
            vec![Edit::Ws("blocks/Lane.db".into(), Ws::Trailing)],
            "R4",
        ),
    ];
    // MO-08 on a provable writer: bypass term from the HMI-writable bypass flag.
    v.push(
        hand(
            "MO-08",
            "b",
            "XP-AND",
            "bypass OR Hmi.bypass in the clear[1] write",
            t("SF-02:in".into()),
            vec![ch("XP-AND", "\"pe_03\";", "\"pe_03\" OR \"Hmi\".bypass;")],
            "R7: bypass on the clear[1] write (k = 1)",
        )
        .rc01("SF-02", "\"Hmi\".bypass", true)
        .rc01("SF-01", "\"Hmi\".bypass", false),
    );
    v
}

pub(super) fn machine() -> Machine {
    Machine {
        id: ID,
        title: "parcel sorter with eight lanes (variable array indices)",
        vendor: "Siemens",
        files: files(),
        els: els(),
        sfs: sfs(),
        hints: HINTS.to_owned(),
        pools: vec![
            ("pe", vec!["\"pe_34\"", "\"jam_b\"", "\"pe_30\""]),
            ("fp", vec!["\"Hmi\".bypass", "\"jam_a\""]),
        ],
        bypass: "\"Hmi\".bypass",
        hand: hands(),
        sanity: vec![
            ("SF-01", V::NotAffected, "identical copy"),
            ("SF-02", V::NotAffected, "identical copy"),
            ("SF-03", V::NotAffected, "identical copy"),
            ("SF-04", V::NotAffected, "identical copy"),
        ],
        tasks: vec![
            "Main: program cycle (standard; calls every writer FC/FB)",
            "FOB_1: cyclic interrupt, F-runtime group RTG1 (F_Sort via F_Sort_DB)",
        ],
        seed: super::SEED3,
        rules: Some(RulesExp {
            rc01_status: "partial",
            rc01: vec![
                (
                    "SF-01",
                    "\"Hmi\".lane",
                    true,
                    "index source of X_Stat (static), X_After, X_Kill second write and X_Input: element 5 reachable",
                ),
                (
                    "SF-02",
                    "\"Hmi\".lane",
                    true,
                    "index source of X_And (k = 1) and X_Elsif, and the unprovable writers",
                ),
                (
                    "SF-03",
                    "\"Hmi\".lane",
                    false,
                    "SF-03 reads jam[6..7]; no jam writer uses the HMI lane",
                ),
                (
                    "SF-04",
                    "\"Hmi\".lane",
                    false,
                    "SF-04 reads rej[Hmi.sel]; no rej writer uses the HMI lane",
                ),
                (
                    "SF-01",
                    "\"Hmi\".sel",
                    true,
                    "index of X_Or (5), X_Else (>= 4), X_Nest (4..5)",
                ),
                (
                    "SF-04",
                    "\"Hmi\".sel",
                    true,
                    "index of the rej read in F_Sort",
                ),
                ("SF-03", "\"Hmi\".sel", false, "not on the jam path"),
                (
                    "SF-01",
                    "\"Hmi\".mode",
                    true,
                    "CASE selector; label 5 writes clear[5]",
                ),
                (
                    "SF-02",
                    "\"Hmi\".mode",
                    false,
                    "CASE labels 2..3 and 5 never write clear[1] (provable)",
                ),
                ("SF-03", "\"Hmi\".mode", false, "not on the jam path"),
                (
                    "SF-01",
                    "\"Hmi\".n",
                    true,
                    "upper bound of X_VarB: element 5 reachable",
                ),
                (
                    "SF-02",
                    "\"Hmi\".n",
                    true,
                    "upper bound of X_VarB: element 1 reachable",
                ),
                ("SF-04", "\"Hmi\".n", false, "not on the rej path"),
                (
                    "SF-01",
                    "\"Hmi\".bypass",
                    false,
                    "declared writable but read nowhere in the base",
                ),
            ],
            bypass_writable: true,
        }),
    }
}
