//! Lead adversarial checks on ADR-0058 F-1 (element-precise variable-index writes), written by
//! the lead without reading the fix agent's route tests: in every case below the changed
//! write can reach the safety output for some index value, so the answer must be "affected"
//! or "unknown", never "not affected". A few cases check that the precision gain is still
//! there where it is provably right. Fixtures are SYNTHETIC; TIA Portal acceptance of the
//! sources is UNVERIFIED.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

mod common;

use common::{ingest_files, register, run, tags_xml};
use lp_impact::{ImpactReport, Verdict};
use lp_intake::IngestOptions;
use lp_slice::SliceMode;

const IO: &[(&str, &str)] = &[
    ("a", "%I0.0"),
    ("b", "%I0.1"),
    ("c", "%I0.2"),
    ("q", "%Q0.0"),
    ("q5", "%Q0.1"),
];

const DB: &str = r#"DATA_BLOCK "D"
   VAR
      arr : Array[0..9] of Bool;
      m : Array[0..3, 0..3] of Bool;
      s : Array[0..9] of Struct
         f : Bool;
         g : Bool;
      END_STRUCT;
      sel : Int;
      sel2 : Int;
      n : Int;
   END_VAR
BEGIN
END_DATA_BLOCK
"#;

fn ob(body: &str) -> String {
    format!(
        "{DB}ORGANIZATION_BLOCK \"Main\"\n   VAR_TEMP\n      k : Int;\n      j : Int;\n      i : Int;\n   END_VAR\nBEGIN\n{body}\n   \"q5\" := \"c\";\nEND_ORGANIZATION_BLOCK\n"
    )
}

fn impact(old: &str, new: &str) -> ImpactReport {
    let tags = tags_xml(IO);
    let opts = IngestOptions::default();
    let ing = |src: &str| {
        let i = ingest_files(
            &[("blocks/main.scl", src), ("PLC tags/IO.xml", &tags)],
            &opts,
        );
        assert!(!i.has_blocking(), "fixture does not ingest:\n{src}");
        i
    };
    run(
        &ing(old),
        &ing(new),
        &register(&[("SF-01", &["\"q\""]), ("SF-05", &["\"q5\""])]),
        SliceMode::CiRefine,
    )
}

fn edit(src: &str, from: &str, to: &str) -> String {
    assert_eq!(src.matches(from).count(), 1, "edit anchor {from:?}");
    src.replacen(from, to, 1)
}

fn verdict(r: &ImpactReport, id: &str) -> Verdict {
    r.function(id).unwrap().verdict
}

fn never_not_affected(old: &str, from: &str, to: &str, what: &str) {
    let new = edit(old, from, to);
    let r = impact(old, &new);
    assert!(
        r.changes.semantic().count() >= 1,
        "{what}: the change must be visible\n{}",
        r.render_text()
    );
    assert_ne!(
        verdict(&r, "SF-01"),
        Verdict::NotAffected,
        "{what}: SF-01 must not be 'not affected'\n{}",
        r.render_text()
    );
    assert_eq!(
        verdict(&r, "SF-05"),
        Verdict::NotAffected,
        "{what}: the unrelated SF-05 stays 'not affected'\n{}",
        r.render_text()
    );
}

/// A precise write kills element 1, then an unprovable write may overwrite it (k = 1).
#[test]
fn an_unprovable_write_after_a_precise_kill_reaches_the_reader() {
    let old = ob(r#"   "D".arr[1] := FALSE;
   #k := "D".sel;
   "D".arr[#k] := "a";
   "q" := "D".arr[1];"#);
    never_not_affected(
        &old,
        r#""D".arr[#k] := "a";"#,
        r#""D".arr[#k] := "b";"#,
        "kill then unprovable",
    );
}

/// The kill after the unprovable write: changing the kill's value must reach the reader.
#[test]
fn a_precise_kill_after_an_unprovable_write_still_reaches_the_reader() {
    let old = ob(r#"   #k := "D".sel;
   "D".arr[#k] := "a";
   "D".arr[1] := "b";
   "q" := "D".arr[1];"#);
    never_not_affected(
        &old,
        r#""D".arr[1] := "b";"#,
        r#""D".arr[1] := "c";"#,
        "unprovable then kill",
    );
}

/// The index computation changes; the written value does not.
#[test]
fn a_changed_index_computation_reaches_the_reader() {
    let old = ob(r#"   #k := "D".sel + 1;
   "D".arr[#k] := "a";
   "q" := "D".arr[1];"#);
    never_not_affected(
        &old,
        r#"#k := "D".sel + 1;"#,
        r#"#k := "D".sel + 2;"#,
        "index computation",
    );
}

/// A precise writer and an unprovable reader.
#[test]
fn an_unprovable_read_sees_a_precise_write() {
    let old = ob(r#"   "D".arr[4] := "a";
   #k := "D".sel;
   "q" := "D".arr[#k];"#);
    never_not_affected(
        &old,
        r#""D".arr[4] := "a";"#,
        r#""D".arr[4] := "b";"#,
        "unprovable read",
    );
}

/// Two-dimensional array, one index unprovable.
#[test]
fn a_two_dimensional_write_with_one_unprovable_index_reaches_the_reader() {
    let old = ob(r#"   #k := "D".sel;
   "D".m[#k, 2] := "a";
   "q" := "D".m[1, 2];"#);
    never_not_affected(
        &old,
        r#""D".m[#k, 2] := "a";"#,
        r#""D".m[#k, 2] := "b";"#,
        "2-D one index",
    );
}

/// Two-dimensional array, both indices unprovable.
#[test]
fn a_two_dimensional_write_with_two_unprovable_indices_reaches_the_reader() {
    let old = ob(r#"   #k := "D".sel;
   #j := "D".sel2;
   "D".m[#k, #j] := "a";
   "q" := "D".m[3, 0];"#);
    never_not_affected(
        &old,
        r#""D".m[#k, #j] := "a";"#,
        r#""D".m[#k, #j] := "b";"#,
        "2-D both",
    );
}

/// Array of structures: the same member through an unprovable index.
#[test]
fn a_struct_member_through_an_unprovable_index_reaches_the_reader() {
    let old = ob(r#"   #k := "D".sel;
   "D".s[#k].f := "a";
   "q" := "D".s[1].f;"#);
    never_not_affected(
        &old,
        r#""D".s[#k].f := "a";"#,
        r#""D".s[#k].f := "b";"#,
        "struct member",
    );
}

/// A loop with an unknown bound reads elements; a precise element write changes.
#[test]
fn a_loop_with_an_unknown_bound_reads_the_changed_element() {
    let old = ob(r#"   "D".arr[7] := "a";
   "q" := FALSE;
   FOR #i := 0 TO "D".n DO
      "q" := "q" OR "D".arr[#i];
   END_FOR;"#);
    never_not_affected(
        &old,
        r#""D".arr[7] := "a";"#,
        r#""D".arr[7] := "b";"#,
        "unknown loop bound",
    );
}

/// The element value flows through an FC parameter before reaching the output.
#[test]
fn an_unprovable_element_passed_to_a_function_reaches_its_output() {
    let old = format!(
        "FUNCTION \"F\" : Void\n   VAR_INPUT\n      p : Bool;\n   END_VAR\nBEGIN\n   \"q\" := #p;\nEND_FUNCTION\n{}",
        ob(r#"   "D".arr[3] := "a";
   #k := "D".sel;
   "F"(p := "D".arr[#k]);"#)
    );
    never_not_affected(
        &old,
        r#""D".arr[3] := "a";"#,
        r#""D".arr[3] := "b";"#,
        "FC parameter",
    );
}

/// The unprovable write happens in a function that receives the whole array as `IN_OUT` from
/// one call site.
#[test]
fn an_in_out_array_written_with_an_unprovable_index_in_a_callee_reaches_the_reader() {
    let old = format!(
        "FUNCTION \"W\" : Void\n   VAR_IN_OUT\n      p : Array[0..9] of Bool;\n   END_VAR\n   VAR_INPUT\n      x : Int;\n      v : Bool;\n   END_VAR\nBEGIN\n   #p[#x] := #v;\nEND_FUNCTION\n{}",
        ob(r#"   "W"(p := "D".arr, x := "D".sel, v := "a");
   "q" := "D".arr[1];"#)
    );
    never_not_affected(&old, "#p[#x] := #v;", "#p[#x] := NOT #v;", "IN_OUT callee");
}

/// Precision is kept where it is provably right: a proven element that the reader never
/// reads, next to an unprovable write of another value.
#[test]
fn a_proven_other_element_does_not_reach_the_reader() {
    let old = ob(r#"   "D".arr[4] := "a";
   #k := "D".sel;
   "D".arr[#k] := "b";
   "q" := "D".arr[1];"#);
    let new = edit(&old, r#""D".arr[4] := "a";"#, r#""D".arr[4] := "c";"#);
    let r = impact(&old, &new);
    assert_eq!(
        verdict(&r, "SF-01"),
        Verdict::NotAffected,
        "{}",
        r.render_text()
    );
}

/// The array lives in an FB's static data; two instances; the unprovable write is inside the
/// FB and the reader reads one instance's element from outside.
#[test]
fn an_unprovable_write_in_an_fb_reaches_a_reader_of_one_instance() {
    let fb = r#"FUNCTION_BLOCK "Fb"
   VAR_INPUT
      x : Int;
      v : Bool;
   END_VAR
   VAR
      a : Array[0..9] of Bool;
   END_VAR
BEGIN
   #a[#x] := #v;
END_FUNCTION_BLOCK
DATA_BLOCK "I1"
"Fb"
BEGIN
END_DATA_BLOCK
DATA_BLOCK "I2"
"Fb"
BEGIN
END_DATA_BLOCK
"#;
    let old = format!(
        "{fb}{}",
        ob(r#"   "I1"(x := "D".sel, v := "a");
   "I2"(x := "D".sel2, v := "b");
   "q" := "I1".a[2];"#)
    );
    never_not_affected(
        &old,
        "#a[#x] := #v;",
        "#a[#x] := NOT #v;",
        "FB static array",
    );
    // The argument of the instance the reader reads.
    never_not_affected(
        &old,
        r#""I1"(x := "D".sel, v := "a");"#,
        r#""I1"(x := "D".sel, v := "c");"#,
        "argument of the read instance",
    );
}
