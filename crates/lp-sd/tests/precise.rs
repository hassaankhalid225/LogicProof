//! Precise reading of the documented SD LAD/FBD subset (`DESIGN_NOTES.md` SD-19, IR-39 as
//! amended). All inputs are synthetic and self-authored from the cited syntax (STEP 7 V21 help,
//! "Representation of LAD/FBD program code in SIMATIC SD format", accessed 2026-12-16); no
//! vendor, customer or third-party file.
//!
//! - the equations of `fixtures/documented_subset.s7dcl` are those of the figures on the cited
//!   pages (parallel branches are OR, `Not()` inverts the RLO, a leading `NOT` negates `in1`,
//!   `I_Coil` assigns the negated RLO, the timer box takes the rung as `IN` and passes `Q`);
//! - differential test: the same networks written as SimaticML `FlgNet` (hand-written to the
//!   structure of research/08 §1.2) give the same `network.sem` hashes;
//! - everything outside the subset stays provisional, with its reason.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use lp_ir::{Body, Network, OpKind, OpaqueReason};
use lp_sd::{NetworkKind, SdFile, SdOptions, read_s7dcl};

fn read(text: &str) -> SdFile {
    read_s7dcl(text.as_bytes(), "t.s7dcl", &SdOptions::default())
}

fn networks(f: &SdFile) -> &[Network] {
    match &f.lowered.units[0].body {
        Some(Body::Networks(n)) => n,
        other => panic!("{other:?}"),
    }
}

fn fixture() -> String {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/documented_subset.s7dcl");
    std::fs::read_to_string(p).unwrap()
}

#[test]
fn documented_examples_fold_to_the_figures_equations() {
    let f = read(&fixture());
    assert!(!f.has_blocking());
    let kinds: Vec<NetworkKind> = f.networks.iter().map(|n| n.kind).collect();
    assert_eq!(kinds, vec![NetworkKind::Folded; 4]);
    let dump = lp_sd::dump::file(&f);
    for eq in [
        // LAD figure: d := a∧b∧c, f := (w1∧e) ∨ (w1∧g), j := ¬w1 ∧ ¬i with w1 = a.
        "#Lamp := and(#Guard, #Run, not(#Fault))",
        "#Motor := or(and(#Guard, #Jog), and(#Guard, #Hold))",
        "#Brake := and(not(#Guard), not(#Run))",
        // FBD figure: out := ¬((in1∧in2) ∨ (¬in3∧¬in4)) (`I_Coil` = negate assignment).
        "#Ready := not(or(and(#Guard, #Run), and(not(#Jog), not(#Fault))))",
        // Timer box: IN = rung, Q continues to the coil.
        "inst=#tmr in($tpl:time_type := raw:Time, IN := #Run, PT := #Preset) out(ET => #Elapsed, Q => _)",
        "#Done := op0.Q",
    ] {
        assert!(dump.contains(eq), "missing `{eq}` in\n{dump}");
    }
    assert!(!dump.contains("sd-graphical-provisional"), "{dump}");
    assert!(!dump.contains("sd.graphical-provisional"), "{dump}");
}

const SD_DIFF: &str = r#"{ S7_Optimized := "TRUE"; S7_PreferredLanguage := "LAD"; S7_Version := "0.1" }
FUNCTION_BLOCK "Diff"
    VAR_INPUT
        Guard : Bool;
        Run : Bool;
        Jog : Bool;
        Hold : Bool;
        Fault : Bool;
        Preset : Time;
    END_VAR
    VAR_OUTPUT
        Lamp : Bool;
        Motor : Bool;
        Brake : Bool;
        Done : Bool;
        Ready : Bool;
        Elapsed : Time;
    END_VAR
    VAR
        tmr : TON_TIME;
    END_VAR
    { S7_Language := "LAD" }
    NETWORK
        RUNG wire#w1
            Contact( #Jog )
            wire#w2
            Coil( #Motor )
        END_RUNG
        RUNG wire#powerrail
            Contact( #Guard )
            wire#w1
            Contact( #Run )
            I_Contact( #Fault )
            Coil( #Lamp )
        END_RUNG
        RUNG wire#w1
            Contact( #Hold )
        END_RUNG wire#w2
        RUNG wire#w1
            Not()
            I_Contact( #Run )
            Coil( #Brake )
        END_RUNG
    END_NETWORK
    { S7_Language := "FBD" }
    NETWORK
        RUNG #Guard
            A( in2 := #Run )
            O( in2 := wire#w1 )
            Coil( #Ready )
        END_RUNG
        RUNG #Jog
            NOT A( in2 := NOT #Fault )
        END_RUNG wire#w1
    END_NETWORK
    { S7_Language := "LAD" }
    NETWORK
        RUNG wire#powerrail
            Contact( #Run )
            { S7_Templates := "time_type := Time" }
            #tmr.TON(
                pt := #Preset,
                et => #Elapsed
            )
            Coil( #Done )
        END_RUNG
    END_NETWORK
END_FUNCTION_BLOCK
"#;

fn acc(uid: u32, name: &str) -> String {
    format!(
        "<Access Scope=\"LocalVariable\" UId=\"{uid}\"><Symbol><Component Name=\"{name}\" /></Symbol></Access>"
    )
}

fn wire(uid: u32, from: &str, to: &[&str]) -> String {
    format!("<Wire UId=\"{uid}\">{from}{}</Wire>", to.concat())
}

fn nc(uid: u32, pin: &str) -> String {
    format!("<NameCon UId=\"{uid}\" Name=\"{pin}\" />")
}

fn ic(uid: u32) -> String {
    format!("<IdentCon UId=\"{uid}\" />")
}

fn unit(id: &str, lang: &str, parts: &str, wires: &str) -> String {
    format!(
        "<SW.Blocks.CompileUnit ID=\"{id}\" CompositionName=\"CompileUnits\"><AttributeList><NetworkSource><FlgNet xmlns=\"http://www.siemens.com/automation/Openness/SW/NetworkSource/FlgNet/v5\"><Parts>{parts}</Parts><Wires>{wires}</Wires></FlgNet></NetworkSource><ProgrammingLanguage>{lang}</ProgrammingLanguage></AttributeList></SW.Blocks.CompileUnit>"
    )
}

/// Network 1 of [`SD_DIFF`] as SimaticML parts and wires (the LAD figure of the Siemens page).
fn simaticml_net1() -> (String, String) {
    let n1_parts = [
        acc(21, "Guard"),
        acc(22, "Run"),
        acc(23, "Fault"),
        acc(24, "Lamp"),
        acc(25, "Jog"),
        acc(26, "Motor"),
        acc(27, "Hold"),
        acc(28, "Run"),
        acc(29, "Brake"),
        "<Part Name=\"Contact\" UId=\"30\" />".into(),
        "<Part Name=\"Contact\" UId=\"31\" />".into(),
        "<Part Name=\"Contact\" UId=\"32\"><Negated Name=\"operand\" /></Part>".into(),
        "<Part Name=\"Coil\" UId=\"33\" />".into(),
        "<Part Name=\"Contact\" UId=\"34\" />".into(),
        "<Part Name=\"Contact\" UId=\"35\" />".into(),
        "<Part Name=\"O\" UId=\"36\"><TemplateValue Name=\"Card\" Type=\"Cardinality\">2</TemplateValue></Part>".into(),
        "<Part Name=\"Coil\" UId=\"37\" />".into(),
        "<Part Name=\"Not\" UId=\"38\" />".into(),
        "<Part Name=\"Contact\" UId=\"39\"><Negated Name=\"operand\" /></Part>".into(),
        "<Part Name=\"Coil\" UId=\"40\" />".into(),
    ]
    .concat();
    let n1_wires = [
        wire(50, "<Powerrail />", &[&nc(30, "in")]),
        wire(51, &ic(21), &[&nc(30, "operand")]),
        wire(
            52,
            &nc(30, "out"),
            &[&nc(31, "in"), &nc(34, "in"), &nc(35, "in"), &nc(38, "in")],
        ),
        wire(53, &ic(22), &[&nc(31, "operand")]),
        wire(54, &nc(31, "out"), &[&nc(32, "in")]),
        wire(55, &ic(23), &[&nc(32, "operand")]),
        wire(56, &nc(32, "out"), &[&nc(33, "in")]),
        wire(57, &ic(24), &[&nc(33, "operand")]),
        wire(58, &ic(25), &[&nc(34, "operand")]),
        wire(59, &nc(34, "out"), &[&nc(36, "in1")]),
        wire(60, &ic(27), &[&nc(35, "operand")]),
        wire(61, &nc(35, "out"), &[&nc(36, "in2")]),
        wire(62, &nc(36, "out"), &[&nc(37, "in")]),
        wire(63, &ic(26), &[&nc(37, "operand")]),
        wire(64, &nc(38, "out"), &[&nc(39, "in")]),
        wire(65, &ic(28), &[&nc(39, "operand")]),
        wire(66, &nc(39, "out"), &[&nc(40, "in")]),
        wire(67, &ic(29), &[&nc(40, "operand")]),
    ]
    .concat();
    (n1_parts, n1_wires)
}

/// The same three networks as [`SD_DIFF`], as SimaticML (synthetic, research/08 §1.2 structure).
fn simaticml_diff() -> String {
    let (n1_parts, n1_wires) = simaticml_net1();
    let n2_parts = [
        acc(21, "Guard"),
        acc(22, "Run"),
        acc(23, "Jog"),
        acc(24, "Fault"),
        acc(25, "Ready"),
        "<Part Name=\"A\" UId=\"26\"><TemplateValue Name=\"Card\" Type=\"Cardinality\">2</TemplateValue></Part>".into(),
        "<Part Name=\"A\" UId=\"27\"><Negated Name=\"in1\" /><Negated Name=\"in2\" /><TemplateValue Name=\"Card\" Type=\"Cardinality\">2</TemplateValue></Part>".into(),
        "<Part Name=\"O\" UId=\"28\"><TemplateValue Name=\"Card\" Type=\"Cardinality\">2</TemplateValue></Part>".into(),
        "<Part Name=\"Coil\" UId=\"29\" />".into(),
    ]
    .concat();
    let n2_wires = [
        wire(30, &ic(21), &[&nc(26, "in1")]),
        wire(31, &ic(22), &[&nc(26, "in2")]),
        wire(32, &ic(23), &[&nc(27, "in1")]),
        wire(33, &ic(24), &[&nc(27, "in2")]),
        wire(34, &nc(26, "out"), &[&nc(28, "in1")]),
        wire(35, &nc(27, "out"), &[&nc(28, "in2")]),
        wire(36, &nc(28, "out"), &[&nc(29, "in")]),
        wire(37, &ic(25), &[&nc(29, "operand")]),
    ]
    .concat();
    let n3_parts = [
        acc(21, "Run"),
        acc(22, "Preset"),
        acc(23, "Elapsed"),
        acc(24, "Done"),
        "<Part Name=\"Contact\" UId=\"25\" />".into(),
        "<Part Name=\"TON\" UId=\"26\"><TemplateValue Name=\"time_type\" Type=\"Type\">Time</TemplateValue><Instance Scope=\"LocalVariable\" UId=\"28\"><Component Name=\"tmr\" /></Instance></Part>".into(),
        "<Part Name=\"Coil\" UId=\"27\" />".into(),
    ]
    .concat();
    let n3_wires = [
        wire(30, "<Powerrail />", &[&nc(25, "in")]),
        wire(31, &ic(21), &[&nc(25, "operand")]),
        wire(32, &nc(25, "out"), &[&nc(26, "IN")]),
        wire(33, &ic(22), &[&nc(26, "PT")]),
        wire(34, &nc(26, "ET"), &[&ic(23)]),
        wire(35, &nc(26, "Q"), &[&nc(27, "in")]),
        wire(36, &ic(24), &[&nc(27, "operand")]),
    ]
    .concat();
    let members = |names: &[&str], ty: &str| -> String {
        names
            .iter()
            .flat_map(|n| ["<Member Name=\"", n, "\" Datatype=\"", ty, "\" />"])
            .collect()
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><Document><Engineering version=\"V19\" /><SW.Blocks.FB ID=\"0\"><AttributeList><Interface><Sections xmlns=\"http://www.siemens.com/automation/Openness/SW/Interface/v5\"><Section Name=\"Input\">{}<Member Name=\"Preset\" Datatype=\"Time\" /></Section><Section Name=\"Output\">{}<Member Name=\"Elapsed\" Datatype=\"Time\" /></Section><Section Name=\"InOut\" /><Section Name=\"Static\"><Member Name=\"tmr\" Datatype=\"TON_TIME\" Version=\"1.0\" /></Section><Section Name=\"Temp\" /><Section Name=\"Constant\" /></Sections></Interface><MemoryLayout>Optimized</MemoryLayout><Name>Diff</Name><ProgrammingLanguage>LAD</ProgrammingLanguage></AttributeList><ObjectList>{}{}{}</ObjectList></SW.Blocks.FB></Document>",
        members(&["Guard", "Run", "Jog", "Hold", "Fault"], "Bool"),
        members(&["Lamp", "Motor", "Brake", "Done", "Ready"], "Bool"),
        unit("1", "LAD", &n1_parts, &n1_wires),
        unit("2", "FBD", &n2_parts, &n2_wires),
        unit("3", "LAD", &n3_parts, &n3_wires),
    )
}

#[test]
fn sd_and_simaticml_of_the_same_networks_have_the_same_network_hashes() {
    let sd = read(SD_DIFF);
    assert!(!sd.has_blocking(), "{}", lp_sd::dump::file(&sd));
    let xml = simaticml_diff();
    let flg = lp_simaticml::read_default(xml.as_bytes(), "diff.xml");
    let flg_unit = &flg.lowered.units[0];
    let Some(Body::Networks(flg_nets)) = &flg_unit.body else {
        panic!("{:?}", flg.lowered.diagnostics);
    };
    let text_nets = networks(&sd);
    assert_eq!(text_nets.len(), 3);
    assert_eq!(flg_nets.len(), 3);
    for (a, b) in text_nets.iter().zip(flg_nets) {
        assert_eq!(
            a.sem_hash().unwrap(),
            b.sem_hash().unwrap(),
            "network {}:\nSD {:#?}\nSimaticML {:#?}",
            a.ordinal,
            a.ops,
            b.ops
        );
    }
}

fn lad_fb(rungs: &str) -> String {
    format!(
        "{{ S7_Optimized := \"TRUE\"; S7_PreferredLanguage := \"LAD\" }}\nFUNCTION_BLOCK \"P\"\n    VAR\n        a : Bool;\n        b : Bool;\n        c : Bool;\n        es : ESTOP1;\n        t : TON_TIME;\n        h : \"HelperFb\";\n    END_VAR\n    {{ S7_Language := \"LAD\" }}\n    NETWORK\n{rungs}\n    END_NETWORK\nEND_FUNCTION_BLOCK\n"
    )
}

#[test]
fn constructs_outside_the_subset_stay_provisional_with_a_reason() {
    for (rungs, why) in [
        (
            "RUNG wire#powerrail Contact( #a ) S_Coil( #b ) END_RUNG",
            "instruction `S_Coil`",
        ),
        (
            "RUNG wire#powerrail P_Contact( operand := #a, bit := #b ) Coil( #c ) END_RUNG",
            "instruction `P_Contact`",
        ),
        (
            "RUNG wire#powerrail Contact( #a ) #h( x := #b ) END_RUNG",
            "a block call",
        ),
        (
            "RUNG wire#powerrail Contact( #a ) #es.ESTOP1( ACK := #b ) END_RUNG",
            "`.ESTOP1`",
        ),
        (
            "RUNG wire#powerrail Contact( #a )\n NOT Coil( #b ) END_RUNG",
            "a leading NOT on `Coil`",
        ),
        (
            "RUNG wire#powerrail Contact( #a ) END_RUNG",
            "a rung that ends without a coil",
        ),
        (
            "RUNG wire#powerrail Contact( \"Missing\".x ) Coil( #b ) END_RUNG",
            "unresolved global",
        ),
        (
            "RUNG wire#powerrail Contact( #a ) Coil( #b ) Coil( #c ) END_RUNG",
            "an element after a coil",
        ),
        (
            "RUNG wire#powerrail Contact( #a ) Coil( #b ) END_RUNG wire#w1 \
             RUNG wire#w1 Coil( #c ) END_RUNG",
            "END_RUNG wire# after a coil",
        ),
        (
            "RUNG wire#powerrail Contact( #a ) { S7_Templates := \"time_type := Time\" } \
             #t.TON( pt := T#1S, et => ) END_RUNG",
            "a rung that ends without a coil",
        ),
    ] {
        let f = read(&lad_fb(rungs));
        let n = &f.networks[0];
        assert_eq!(n.kind, NetworkKind::Graphical, "{rungs}");
        let reason = n.provisional.as_deref().unwrap_or_default();
        assert!(reason.contains(why), "{rungs}: {reason}");
        let net = &networks(&f)[0];
        assert!(
            net.ops.ops.iter().all(|o| matches!(
                &o.kind,
                OpKind::Opaque {
                    reason: OpaqueReason::SdGraphicalProvisional,
                    ..
                }
            )),
            "{rungs}"
        );
        let unit_diag = f.lowered.units[0]
            .diagnostics
            .iter()
            .find(|d| d.code == "sd.graphical-provisional")
            .expect("provisional info");
        assert!(unit_diag.message.contains(why), "{}", unit_diag.message);
    }
}

#[test]
fn an_inferred_network_language_stays_provisional() {
    // No network pragma: the language comes from the header (inferred, not exported).
    let text = "{ S7_Optimized := \"TRUE\"; S7_PreferredLanguage := \"LAD\"; S7_Language := \"LAD\" }\nFUNCTION_BLOCK \"P\"\n    VAR\n        a : Bool;\n        b : Bool;\n    END_VAR\n    NETWORK\n        RUNG wire#powerrail Contact( #a ) Coil( #b ) END_RUNG\n    END_NETWORK\nEND_FUNCTION_BLOCK\n";
    let f = read(text);
    assert_eq!(f.networks[0].kind, NetworkKind::Graphical);
    assert!(
        f.networks[0]
            .provisional
            .as_deref()
            .unwrap_or_default()
            .contains("exported"),
        "{:?}",
        f.networks[0]
    );
}

#[test]
fn folded_networks_are_deterministic() {
    let a = lp_sd::dump::file(&read(&fixture()));
    let b = lp_sd::dump::file(&read(&fixture()));
    assert_eq!(a, b);
}
