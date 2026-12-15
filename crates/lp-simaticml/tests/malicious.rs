//! Malicious and malformed SimaticML (NFR-020, `THREAT_MODEL.md` SR-029, ADR-0004).
//!
//! Every payload is generated inline. Each must end in a clean, blocking diagnostic and no
//! units (the input is rejected as a whole), or in a bounded opaque element: never a panic, a
//! hang, a network or file access, or unbounded memory use.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::format_collect,
    reason = "test code"
)]

use lp_ir::{Body, Severity};
use lp_lower::graph::LpCatalog;
use lp_model::scope::GlobalScope;
use lp_simaticml::{ReadOptions, SimaticFile, read, read_default};

const FLG: &str = "http://www.siemens.com/automation/Openness/SW/NetworkSource/FlgNet/v5";

fn codes(f: &SimaticFile) -> Vec<String> {
    f.lowered
        .all_diagnostics()
        .filter(|d| d.severity == Severity::Blocking)
        .map(|d| d.code.clone())
        .collect()
}

fn assert_rejected(f: &SimaticFile) {
    assert!(f.lowered.units.is_empty(), "units from a rejected input");
    assert!(!f.lowered.lossless);
    assert!(
        codes(f).iter().any(|c| c == "simaticml.xml-rejected"),
        "{:?}",
        codes(f)
    );
}

/// A block with one LAD network whose `FlgNet` content is `flg`.
fn block(flg: &str) -> String {
    format!(
        "<Document><SW.Blocks.FC ID=\"0\"><AttributeList><Name>M</Name>\
         <ProgrammingLanguage>LAD</ProgrammingLanguage></AttributeList><ObjectList>\
         <SW.Blocks.CompileUnit ID=\"1\" CompositionName=\"CompileUnits\"><AttributeList>\
         <NetworkSource><FlgNet xmlns=\"{FLG}\">{flg}</FlgNet></NetworkSource>\
         <ProgrammingLanguage>LAD</ProgrammingLanguage></AttributeList></SW.Blocks.CompileUnit>\
         </ObjectList></SW.Blocks.FC></Document>"
    )
}

fn network_ops(f: &SimaticFile) -> &lp_ir::NetworkOps {
    let Some(Body::Networks(nets)) = &f.lowered.units[0].body else {
        panic!("expected networks: {:?}", codes(f));
    };
    &nets[0].ops
}

#[test]
fn doctype_and_entities_are_rejected() {
    for payload in [
        r#"<?xml version="1.0"?><!DOCTYPE d [<!ENTITY x SYSTEM "file:///etc/passwd">]><Document>&x;</Document>"#,
        r#"<!DOCTYPE d [<!ENTITY a "aaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;">]><Document>&b;</Document>"#,
        r#"<!DOCTYPE d SYSTEM "http://attacker.invalid/x.dtd"><Document/>"#,
        "<Document>&undefined;</Document>",
    ] {
        assert_rejected(&read_default(payload.as_bytes(), "evil.xml"));
    }
}

#[test]
fn deep_nesting_is_rejected() {
    let depth = 10_000;
    let mut s = String::from("<Document>");
    s.push_str(&"<a>".repeat(depth));
    s.push_str(&"</a>".repeat(depth));
    s.push_str("</Document>");
    assert_rejected(&read_default(s.as_bytes(), "deep.xml"));
}

#[test]
fn oversized_attribute_and_attribute_count_are_rejected() {
    let options = ReadOptions {
        xml_limits: lp_xml::Limits::DEFAULT
            .with_max_attr_value_bytes(1024)
            .with_max_attributes(8),
        ..ReadOptions::default()
    };
    let big = format!(
        "<Document><Engineering version=\"{}\"/></Document>",
        "V".repeat(4096)
    );
    let many: String = (0..64).map(|i| format!(" a{i}=\"x\"")).collect();
    let many = format!("<Document><Engineering{many}/></Document>");
    for payload in [big, many] {
        let f = read(
            payload.as_bytes(),
            "big.xml",
            &options,
            &GlobalScope::new(),
            &LpCatalog::builtin(),
        );
        assert_rejected(&f);
    }
}

#[test]
fn invalid_utf8_and_truncation_are_rejected() {
    let mut bytes = block("<Parts/><Wires/>").into_bytes();
    bytes[20] = 0xFF;
    assert_rejected(&read_default(&bytes, "utf8.xml"));
    let text = block("<Parts/><Wires/>");
    assert_rejected(&read_default(&text.as_bytes()[..text.len() / 2], "cut.xml"));
    assert_rejected(&read_default(
        b"<Document><a></b></Document>",
        "mismatch.xml",
    ));
}

#[test]
fn non_simaticml_roots_are_reported_without_units() {
    for payload in ["<html><body/></html>", "<ObjectList/>", ""] {
        let f = read_default(payload.as_bytes(), "other.xml");
        assert!(f.lowered.units.is_empty());
        if !payload.is_empty() {
            assert!(codes(&f).iter().any(|c| c == "simaticml.not-simaticml"));
        }
    }
}

#[test]
fn subtree_limit_makes_the_element_opaque_not_the_process_large() {
    let parts: String = (0..500)
        .map(|i| format!("<Access Scope=\"LocalVariable\" UId=\"{}\"><Symbol><Component Name=\"v{i}\"/></Symbol></Access>", 100 + i))
        .collect();
    let xml = block(&format!("<Parts>{parts}</Parts><Wires/>"));
    let options = ReadOptions {
        max_subtree_nodes: 200,
        ..ReadOptions::default()
    };
    let f = read(
        xml.as_bytes(),
        "large.xml",
        &options,
        &GlobalScope::new(),
        &LpCatalog::builtin(),
    );
    assert!(
        codes(&f).iter().any(|c| c == "simaticml.too-large"),
        "{:?}",
        codes(&f)
    );
}

#[test]
fn wire_to_a_missing_part_and_cycles_are_opaque_networks() {
    // A wire whose IdentCon references no part.
    let dangling = block(
        "<Parts><Part Name=\"Coil\" UId=\"21\"/></Parts>\
         <Wires><Wire UId=\"30\"><Powerrail/><NameCon UId=\"21\" Name=\"in\"/></Wire>\
         <Wire UId=\"31\"><IdentCon UId=\"99\"/><NameCon UId=\"21\" Name=\"operand\"/></Wire></Wires>",
    );
    // Two AND boxes feeding each other.
    let cycle = block(
        "<Parts><Part Name=\"A\" UId=\"21\"><TemplateValue Name=\"Card\" Type=\"Cardinality\">2</TemplateValue></Part>\
         <Part Name=\"A\" UId=\"22\"><TemplateValue Name=\"Card\" Type=\"Cardinality\">2</TemplateValue></Part></Parts>\
         <Wires><Wire UId=\"30\"><NameCon UId=\"21\" Name=\"out\"/><NameCon UId=\"22\" Name=\"in1\"/></Wire>\
         <Wire UId=\"31\"><NameCon UId=\"22\" Name=\"out\"/><NameCon UId=\"21\" Name=\"in1\"/></Wire></Wires>",
    );
    // Two drivers on one input pin.
    let multi = block(
        "<Parts><Part Name=\"Coil\" UId=\"21\"/>\
         <Access Scope=\"LocalVariable\" UId=\"22\"><Symbol><Component Name=\"a\"/></Symbol></Access>\
         <Access Scope=\"LocalVariable\" UId=\"23\"><Symbol><Component Name=\"b\"/></Symbol></Access></Parts>\
         <Wires><Wire UId=\"30\"><IdentCon UId=\"22\"/><NameCon UId=\"21\" Name=\"in\"/></Wire>\
         <Wire UId=\"31\"><IdentCon UId=\"23\"/><NameCon UId=\"21\" Name=\"in\"/></Wire></Wires>",
    );
    for (xml, code) in [
        (dangling, "graph.dangling-reference"),
        (cycle, "graph.cycle"),
        (multi, "graph.multi-driver-pin"),
    ] {
        let f = read_default(xml.as_bytes(), "g.xml");
        assert!(
            codes(&f).iter().any(|c| c == code),
            "{code}: {:?}",
            codes(&f)
        );
        let ops = network_ops(&f);
        assert_eq!(ops.ops.len(), 1);
        assert!(matches!(ops.ops[0].kind, lp_ir::OpKind::Opaque { .. }));
    }
}

#[test]
fn huge_uid_and_hostile_names_do_not_panic() {
    let xml = block(
        "<Parts><Part Name=\"&lt;script&gt;\u{202e}\" UId=\"18446744073709551615\"/>\
         <Access Scope=\"LocalVariable\" UId=\"-1\"><Symbol><Component Name=\"\"/></Symbol></Access></Parts>\
         <Wires><Wire UId=\"99999999999999999999999\"><Powerrail/><NameCon UId=\"18446744073709551615\" Name=\"in\"/></Wire></Wires>",
    );
    let a = read_default(xml.as_bytes(), "h.xml");
    let b = read_default(xml.as_bytes(), "h.xml");
    assert_eq!(a, b);
}
