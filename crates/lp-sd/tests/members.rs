//! SD-05a (ADR-0025 F-3): the operand set of a provisional graphical network keeps DB member
//! paths, so a change elsewhere in the DB does not reach the network. Self-authored SYNTHETIC
//! fixture, not a vendor file.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use lp_sd::{SdOptions, read_s7dcl};

const SRC: &str = r#"{ S7_Optimized := "TRUE"; S7_Version := "0.1" }
DATA_BLOCK "D"
VAR
    a : Bool;
    b : Bool;
    arr : Array[0..3] of Bool;
    i : Int;
END_VAR
BEGIN
END_DATA_BLOCK

{ S7_Optimized := "TRUE"; S7_PreferredLanguage := "FBD"; S7_Version := "0.1" }
FUNCTION "F" : Void
{ S7_Language := "FBD" }
NETWORK
RUNG "D".a
    Coil( "D".b )
END_RUNG
END_NETWORK
{ S7_Language := "FBD" }
NETWORK
RUNG "D".arr[2]
    Coil( "D".arr["D".i] )
END_RUNG
END_NETWORK
END_FUNCTION
"#;

fn graph_lines() -> Vec<String> {
    let f = read_s7dcl(SRC.as_bytes(), "m.s7dcl", &SdOptions::default());
    let dump = lp_sd::dump::file(&f);
    dump.lines()
        .filter(|l| l.contains("sd-graphical-provisional (visible)"))
        .map(str::to_owned)
        .collect()
}

#[test]
fn db_members_stay_member_granular() {
    let l = graph_lines();
    assert_eq!(l.len(), 2, "{l:#?}");
    assert!(
        l[0].contains("::D].a") && l[0].contains("::D].b"),
        "{}",
        l[0]
    );
    assert!(!l[0].contains("::D],"), "whole-DB operand: {}", l[0]);
    assert!(!l[0].contains("::D].arr"), "{}", l[0]);
}

#[test]
fn constant_index_is_an_element_and_variable_index_stays_a_prefix() {
    let l = graph_lines();
    assert!(l[1].contains("::D].arr[2]"), "{}", l[1]);
    // `"D".arr["D".i]`: the element is unknown, so the operand stops at `arr` (all elements).
    assert!(l[1].contains("::D].arr,"), "{}", l[1]);
    assert!(l[1].contains("::D].i"), "{}", l[1]);
}
