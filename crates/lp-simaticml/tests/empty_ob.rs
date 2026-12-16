//! SM-15 (ADR-0025 F-6): an OB without compile units is an empty body only when the export is
//! complete in every other respect; any other shape stays opaque. Self-authored SYNTHETIC
//! documents, not TIA Portal exports (how TIA exports an OB without networks is UNVERIFIED).
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use lp_ir::{Body, OpaqueReason};
use lp_simaticml::read_default;

/// An OB document; `attrs` replaces the default attribute lines, `objects` the object list.
fn ob(attrs: &str, objects: Option<&str>) -> String {
    let list = objects.map_or_else(String::new, |o| {
        format!("    <ObjectList>\n{o}    </ObjectList>\n")
    });
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- SYNTHETIC LogicProof test fixture (lp-simaticml). Not a TIA Portal export. -->\n<Document>\n  <Engineering version=\"V19\" />\n  <SW.Blocks.OB ID=\"0\">\n    <AttributeList>\n{attrs}    </AttributeList>\n{list}  </SW.Blocks.OB>\n</Document>\n"
    )
}

const INTERFACE: &str = "      <Interface><Sections xmlns=\"http://www.siemens.com/automation/Openness/SW/Interface/v5\"><Section Name=\"Input\" /><Section Name=\"Temp\" /><Section Name=\"Constant\" /></Sections></Interface>\n";
const KHP_FALSE: &str = "      <IsKnowHowProtected>false</IsKnowHowProtected>\n";
const NAME: &str = "      <Name>Idle</Name>\n      <Number>1</Number>\n";
const LANG: &str = "      <ProgrammingLanguage>LAD</ProgrammingLanguage>\n";
const TITLE: &str = "      <MultilingualText ID=\"1\" CompositionName=\"Title\"><ObjectList><MultilingualTextItem ID=\"2\" CompositionName=\"Items\"><AttributeList><Culture>en-US</Culture><Text>Idle</Text></AttributeList></MultilingualTextItem></ObjectList></MultilingualText>\n";

fn body(xml: &str) -> (Body, Vec<String>) {
    let f = read_default(xml.as_bytes(), "ob.xml");
    assert_eq!(f.lowered.units.len(), 1);
    let u = &f.lowered.units[0];
    let codes = u.diagnostics.iter().map(|d| d.code.clone()).collect();
    (u.body.clone().unwrap(), codes)
}

fn is_not_exported(b: &Body) -> bool {
    matches!(b, Body::Opaque(o) if o.reason == OpaqueReason::Other("body-not-exported".to_owned()))
}

#[test]
fn complete_ob_without_networks_is_an_empty_body() {
    let attrs = format!("{INTERFACE}{KHP_FALSE}{NAME}{LANG}");
    let (b, codes) = body(&ob(&attrs, Some(TITLE)));
    assert!(matches!(&b, Body::Networks(n) if n.is_empty()), "{b:?}");
    assert!(
        codes.iter().any(|c| c == "simaticml.empty-body"),
        "{codes:?}"
    );
}

#[test]
fn ambiguous_shapes_stay_opaque() {
    let cases = [
        // No object list at all.
        (format!("{INTERFACE}{KHP_FALSE}{NAME}{LANG}"), None),
        // No interface.
        (format!("{KHP_FALSE}{NAME}{LANG}"), Some(TITLE)),
        // Protection not stated by the export.
        (format!("{INTERFACE}{NAME}{LANG}"), Some(TITLE)),
        // No programming language.
        (format!("{INTERFACE}{KHP_FALSE}{NAME}"), Some(TITLE)),
    ];
    for (attrs, objects) in cases {
        let (b, codes) = body(&ob(&attrs, objects));
        assert!(is_not_exported(&b), "{attrs}: {b:?}");
        assert!(
            codes.iter().any(|c| c == "simaticml.body-not-exported"),
            "{codes:?}"
        );
    }
}

#[test]
fn an_fc_without_networks_stays_opaque() {
    let attrs = format!("{INTERFACE}{KHP_FALSE}{NAME}{LANG}");
    let xml = ob(&attrs, Some(TITLE)).replace("SW.Blocks.OB", "SW.Blocks.FC");
    let (b, _) = body(&xml);
    assert!(is_not_exported(&b), "{b:?}");
}
