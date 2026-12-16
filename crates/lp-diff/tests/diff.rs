//! Diff scenarios (`ANALYSIS_SPEC.md` §f, §m.2): categories, tags, seeds, renames, noise.
//! SYNTHETIC SCL and SimaticML fixtures written for these tests; not vendor exports.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

mod common;

use common::{cats, diff_of, diff_scl, ingest_files, ingest_scl, sem};
use lp_diff::{Category, ElementRef, SeedRef, Tag, UnitStatus};

const IO: &[(&str, &str)] = &[
    ("a", "%I0.0"),
    ("b", "%I0.1"),
    ("c", "%I0.2"),
    ("e", "%I0.3"),
    ("Q_SF1", "%Q0.0"),
    ("lamp", "%Q0.1"),
];

fn edit(src: &str, from: &str, to: &str) -> String {
    assert_eq!(src.matches(from).count(), 1, "edit anchor {from:?}");
    src.replacen(from, to, 1)
}

const MAIN: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Q_SF1" := "a" AND "b";
  "lamp" := "c";
  "FC_Check"(x := "a", r => "D".r);
END_ORGANIZATION_BLOCK
FUNCTION "FC_Check" : Void
VAR_INPUT x : Bool; END_VAR
VAR_OUTPUT r : Bool; END_VAR
BEGIN
  #r := #x;
END_FUNCTION
DATA_BLOCK "D"
VAR r : Bool; n : Int := 3; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn identical_projects_give_no_records() {
    let cs = diff_scl(MAIN, MAIN, IO);
    assert!(cs.records.is_empty());
    assert!(cs.is_empty());
    assert!(cs.units.iter().all(|u| u.status == UnitStatus::Unchanged));
}

#[test]
fn logic_change_seeds_the_op_in_both_versions() {
    let cs = diff_scl(MAIN, &edit(MAIN, "\"a\" AND \"b\"", "\"a\" OR \"b\""), IO);
    let r = sem(&cs);
    assert_eq!(r.len(), 1);
    assert_eq!(cats(r[0]), ["logic"]);
    assert!(matches!(
        r[0].seeds_old.first(),
        Some(SeedRef::Op { net: 1, op: 0, .. })
    ));
    assert_eq!(r[0].seeds_old, r[0].seeds_new);
    assert_eq!(r[0].source_old, ["main.scl:4:3"]);
    assert!(cs.units.iter().any(|u| u.status == UnitStatus::Modified));
}

#[test]
fn constant_and_operand_changes_are_parameter_and_wiring() {
    let cs = diff_scl(
        MAIN,
        &edit(MAIN, "\"lamp\" := \"c\"", "\"lamp\" := TRUE"),
        IO,
    );
    assert_eq!(
        cats(sem(&cs)[0]),
        ["wiring"],
        "an operand replaced by a constant"
    );
    let cs = diff_scl(
        MAIN,
        &edit(MAIN, "\"lamp\" := \"c\"", "\"lamp\" := \"e\""),
        IO,
    );
    assert_eq!(cats(sem(&cs)[0]), ["wiring"]);
    let cs = diff_scl(MAIN, &edit(MAIN, "x := \"a\"", "x := \"e\""), IO);
    assert_eq!(cats(sem(&cs)[0]), ["wiring"]);
}

#[test]
fn start_value_change_is_restart_only_with_an_init_seed() {
    let cs = diff_scl(MAIN, &edit(MAIN, "n : Int := 3", "n : Int := 4"), IO);
    let r = sem(&cs);
    assert_eq!(r.len(), 1);
    assert_eq!(cats(r[0]), ["attribute"]);
    assert!(r[0].tags.contains(&Tag::RestartOnly));
    assert!(matches!(r[0].seeds_new.first(), Some(SeedRef::Init(_))));
    assert!(matches!(r[0].element_new, Some(ElementRef::Member { .. })));
}

#[test]
fn interface_change_seeds_entry_and_call_sites() {
    let new = edit(
        MAIN,
        "VAR_INPUT x : Bool; END_VAR",
        "VAR_INPUT x : Int; END_VAR",
    );
    let cs = diff_scl(MAIN, &new, IO);
    let r = sem(&cs)
        .into_iter()
        .find(|r| r.categories.contains(&Category::Interface))
        .expect("interface record");
    assert!(
        r.seeds_new
            .iter()
            .any(|s| matches!(s, SeedRef::Entry { .. }))
    );
    assert!(
        r.seeds_new
            .iter()
            .any(|s| matches!(s, SeedRef::Op { unit, .. } if unit.as_str().ends_with("Main"))),
        "{:?}",
        r.seeds_new
    );
}

#[test]
fn call_target_change() {
    let src = edit(
        MAIN,
        "END_FUNCTION\n",
        "END_FUNCTION\nFUNCTION \"FC_Other\" : Void\nVAR_INPUT x : Bool; END_VAR\nVAR_OUTPUT r : Bool; END_VAR\nBEGIN\n  #r := NOT #x;\nEND_FUNCTION\n",
    );
    let new = edit(&src, "\"FC_Check\"(x", "\"FC_Other\"(x");
    let cs = diff_scl(&src, &new, IO);
    let r = sem(&cs);
    // The call-target record, plus one execution record per unit whose contexts changed
    // (DF-19): FC_Check leaves Main's task, FC_Other enters it.
    assert_eq!(r.len(), 3, "{}", cs.render_text());
    let call: Vec<_> = r.iter().filter(|x| cats(x) == ["call-target"]).collect();
    assert_eq!(call.len(), 1, "{}", cs.render_text());
    let exec: Vec<_> = r
        .iter()
        .filter(|x| x.edits.iter().any(|e| e.at == "execution"))
        .collect();
    assert_eq!(exec.len(), 2, "{}", cs.render_text());
    for x in exec {
        assert_eq!(cats(x), ["attribute"]);
        assert!(!x.seeds_old.is_empty() && !x.seeds_new.is_empty());
    }
}

#[test]
fn renamed_unit_with_equal_content_is_informational_and_callers_unchanged() {
    let new = MAIN.replace("FC_Check", "FC_Renamed");
    let cs = diff_scl(MAIN, &new, IO);
    assert!(cs.is_empty(), "{}", cs.render_text());
    assert_eq!(cs.records.len(), 1);
    assert_eq!(cats(&cs.records[0]), ["renamed"]);
    assert!(cs.records[0].seeds_old.is_empty() && cs.records[0].seeds_new.is_empty());
    assert_eq!(cs.renames.units.len(), 1);
    assert!(cs.units.iter().any(|u| u.status == UnitStatus::Renamed));
}

#[test]
fn renamed_and_modified_unit_is_matched_by_similarity() {
    let body = |name: &str, extra: &str| {
        format!(
            "FUNCTION \"{name}\" : Void\nVAR_INPUT x : Bool; END_VAR\nVAR_OUTPUT r : Bool; s : Bool; t : Bool; u : Bool; v : Bool; END_VAR\nBEGIN\n  #r := #x;\n  #s := NOT #x;\n  #t := #x AND #r;\n  #u := #x OR #s;\n  #v := #t;\n{extra}END_FUNCTION\n"
        )
    };
    let old = body("FC_A", "");
    let new = body("FC_B", "  #v := #u;\n");
    let cs = diff_scl(&old, &new, &[]);
    assert_eq!(cs.renames.units.len(), 1, "{}", cs.render_text());
    assert!(
        cs.records
            .iter()
            .any(|r| r.categories.contains(&Category::Renamed))
    );
    let added: Vec<_> = sem(&cs);
    assert_eq!(added.len(), 1, "{}", cs.render_text());
    assert!(added[0].categories.contains(&Category::Added));
    assert!(
        cs.units
            .iter()
            .any(|u| u.status == UnitStatus::RenamedModified)
    );
}

#[test]
fn renamed_tag_is_matched_and_its_readers_are_unchanged() {
    let tags_new: Vec<(&str, &str)> = IO
        .iter()
        .map(|(n, a)| if *n == "c" { ("c_new", *a) } else { (*n, *a) })
        .collect();
    let new = MAIN.replace("\"lamp\" := \"c\"", "\"lamp\" := \"c_new\"");
    let cs = diff_of(&ingest_scl(MAIN, IO), &ingest_scl(&new, &tags_new));
    assert!(cs.is_empty(), "{}", cs.render_text());
    assert_eq!(cs.renames.tags.len(), 1);
}

#[test]
fn added_and_removed_units() {
    let new = MAIN.replace(
        "DATA_BLOCK \"D\"",
        "FUNCTION \"FC_New\" : Void\nBEGIN\n  \"lamp\" := FALSE;\nEND_FUNCTION\nDATA_BLOCK \"D\"",
    );
    let cs = diff_scl(MAIN, &new, IO);
    let r = sem(&cs);
    assert!(r.iter().any(|r| r.categories.contains(&Category::Added)
        && matches!(r.element_new, Some(ElementRef::Unit { .. }))));
    let back = diff_scl(&new, MAIN, IO);
    assert!(
        sem(&back)
            .iter()
            .any(|r| r.categories.contains(&Category::Removed))
    );
}

#[test]
fn moved_statement_into_a_branch_is_a_control_flow_change() {
    let old = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  IF "c" THEN
    "Q_SF1" := "a";
  END_IF;
  "lamp" := "b";
END_ORGANIZATION_BLOCK
"#;
    let new = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  IF "c" THEN
    "Q_SF1" := "a";
    "lamp" := "b";
  END_IF;
END_ORGANIZATION_BLOCK
"#;
    let cs = diff_scl(old, new, IO);
    let r = sem(&cs);
    assert_eq!(r.len(), 1, "{}", cs.render_text());
    assert_eq!(cats(r[0]), ["control-flow"]);
}

#[test]
fn timer_preset_is_tagged_timing() {
    let src = |pt: &str| {
        format!(
            "FUNCTION_BLOCK \"F\"\nVAR_INPUT x : Bool; END_VAR\nVAR_OUTPUT q : Bool; END_VAR\nVAR t1 : TON; END_VAR\nBEGIN\n  #t1(IN := #x, PT := {pt});\n  #q := #t1.Q;\nEND_FUNCTION_BLOCK\n"
        )
    };
    let cs = diff_scl(&src("T#500ms"), &src("T#300ms"), &[]);
    let r = sem(&cs);
    assert_eq!(cats(r[0]), ["timer-preset"]);
    assert!(r[0].tags.contains(&Tag::Timing));
    let e = &r[0].edits[0];
    assert_eq!(
        (e.old.as_deref(), e.new.as_deref()),
        (Some("T#500ms"), Some("T#300ms"))
    );
}

/// A LAD FB with one network: contact `a` feeds two coils; `first`/`second` are the two
/// coil parts in document order. SYNTHETIC, hand-written to the structure of
/// `docs/research/08-format-samples.md`.
fn lad(first: &str, second: &str) -> String {
    let p1 = format!(
        "<Part Name=\"{}\" UId=\"25\" />",
        first.split(':').next().unwrap()
    );
    let p2 = format!(
        "<Part Name=\"{}\" UId=\"26\" />",
        second.split(':').next().unwrap()
    );
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<!-- SYNTHETIC LogicProof test fixture (lp-diff). Not a TIA Portal export. -->
<Document>
  <Engineering version="V19" />
  <SW.Blocks.FB ID="0">
    <AttributeList>
      <Interface>
        <Sections xmlns="http://www.siemens.com/automation/Openness/SW/Interface/v5">
          <Section Name="Input"><Member Name="a" Datatype="Bool" /></Section>
          <Section Name="Output"><Member Name="q" Datatype="Bool" /></Section>
          <Section Name="Static"><Member Name="m" Datatype="Bool" /><Member Name="x" Datatype="Bool" /><Member Name="y" Datatype="Bool" /></Section>
        </Sections>
      </Interface>
      <MemoryLayout>Optimized</MemoryLayout>
      <Name>FB_Order</Name>
      <Number>7</Number>
      <ProgrammingLanguage>LAD</ProgrammingLanguage>
    </AttributeList>
    <ObjectList>
      <SW.Blocks.CompileUnit ID="1" CompositionName="CompileUnits">
        <AttributeList>
          <NetworkSource><FlgNet xmlns="http://www.siemens.com/automation/Openness/SW/NetworkSource/FlgNet/v5"><Parts><Access Scope="LocalVariable" UId="21"><Symbol><Component Name="a" /></Symbol></Access><Access Scope="LocalVariable" UId="22"><Symbol><Component Name="{op1}" /></Symbol></Access><Access Scope="LocalVariable" UId="23"><Symbol><Component Name="{op2}" /></Symbol></Access><Part Name="Contact" UId="24" />{p1}{p2}</Parts><Wires><Wire UId="30"><Powerrail /><NameCon UId="24" Name="in" /></Wire><Wire UId="31"><IdentCon UId="21" /><NameCon UId="24" Name="operand" /></Wire><Wire UId="32"><NameCon UId="24" Name="out" /><NameCon UId="25" Name="in" /><NameCon UId="26" Name="in" /></Wire><Wire UId="33"><IdentCon UId="22" /><NameCon UId="25" Name="operand" /></Wire><Wire UId="34"><IdentCon UId="23" /><NameCon UId="26" Name="operand" /></Wire></Wires></FlgNet></NetworkSource>
          <ProgrammingLanguage>LAD</ProgrammingLanguage>
        </AttributeList>
      </SW.Blocks.CompileUnit>
    </ObjectList>
  </SW.Blocks.FB>
</Document>
"#,
        op1 = first.split(':').nth(1).unwrap(),
        op2 = second.split(':').nth(1).unwrap(),
    )
}

/// The same network with the two coil parts in the other document order.
fn lad_swapped(first: &str, second: &str) -> String {
    let s = lad(first, second);
    let (p1, p2) = (
        format!(
            "<Part Name=\"{}\" UId=\"25\" />",
            first.split(':').next().unwrap()
        ),
        format!(
            "<Part Name=\"{}\" UId=\"26\" />",
            second.split(':').next().unwrap()
        ),
    );
    s.replace(&format!("{p1}{p2}"), &format!("{p2}{p1}"))
}

#[test]
fn o06a_order_swap_of_an_order_sensitive_pair() {
    let old = ingest_files(&[("blocks/FB_Order.xml", &lad("SCoil:m", "RCoil:m"))]);
    let new = ingest_files(&[("blocks/FB_Order.xml", &lad_swapped("SCoil:m", "RCoil:m"))]);
    let cs = diff_of(&old, &new);
    let r = sem(&cs);
    assert_eq!(r.len(), 1, "{}", cs.render_text());
    assert_eq!(cats(r[0]), ["order"]);
    assert_eq!(r[0].seeds_new.len(), 2);
}

#[test]
fn o06b_order_swap_of_independent_coils_is_noise() {
    let old = ingest_files(&[("blocks/FB_Order.xml", &lad("Coil:x", "Coil:y"))]);
    let new = ingest_files(&[("blocks/FB_Order.xml", &lad_swapped("Coil:x", "Coil:y"))]);
    let cs = diff_of(&old, &new);
    assert!(cs.records.is_empty(), "{}", cs.render_text());
}

#[test]
fn o31_comments_layout_and_commutative_operands_are_noise() {
    let noise = MAIN
        .replace("\"a\" AND \"b\"", "\"b\"   AND\n      \"a\" (* swapped *)")
        .replace(
            "BEGIN\n  \"Q_SF1\"",
            "BEGIN\n  // new comment\n\n  \"Q_SF1\"",
        );
    let cs = diff_scl(MAIN, &noise, IO);
    assert!(cs.records.is_empty(), "{}", cs.render_text());
}
