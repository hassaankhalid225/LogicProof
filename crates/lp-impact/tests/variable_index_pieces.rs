//! G-23 / ADR-0058 (holdout3 F-1): one write `arr[#k]` with an unprovable index no longer
//! joins the elements of `arr`; every route by which the write (or any element) really
//! reaches a reader must still be a path. Adversarial checks per route: the write itself
//! reaching every element, a variable-index read, next scan, calls (Fi/Fo, linkage), FB
//! instances, cross-task hubs, startup, IR-19 aliases, kills, writes in other blocks, and
//! seeding of an array-element output. Fixtures are SYNTHETIC (self-authored, not vendor
//! exports); that TIA Portal accepts these sources is UNVERIFIED.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

mod common;

use std::collections::BTreeMap;

use common::{ingest_files, register, run, tags_xml};
use lp_impact::{ImpactReport, Verdict};
use lp_intake::IngestOptions;
use lp_model::ModelHints;
use lp_model::tasks::TaskHint;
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
      arr : Array[1..8] of Bool;
      sel : Int;
   END_VAR
BEGIN
END_DATA_BLOCK
"#;

/// `W1` writes elements 4..6 (a proven range, L-19); `W2` writes one element it cannot prove.
const W1: &str = r#"FUNCTION "W1" : Void
   VAR_TEMP
      i : Int;
   END_VAR
BEGIN
   FOR #i := 4 TO 6 DO
      "D".arr[#i] := "a";
   END_FOR;
END_FUNCTION
"#;

const W2: &str = r#"FUNCTION "W2" : Void
   VAR_TEMP
      k : Int;
   END_VAR
BEGIN
   #k := "D".sel;
   "D".arr[#k] := "b";
END_FUNCTION
"#;

fn main_ob(name: &str, body: &str) -> String {
    format!(
        "ORGANIZATION_BLOCK \"{name}\"\n   VAR_TEMP\n      k : Int;\n   END_VAR\nBEGIN\n{body}\nEND_ORGANIZATION_BLOCK\n"
    )
}

const READERS: &str = "   \"q\" := \"D\".arr[1];\n   \"q5\" := \"D\".arr[4];";

/// SF-01 = `"q"`, SF-05 = `"q5"`, SF-07 = `"D".arr[1]` (an array element as output).
fn impact_h(old: &str, new: &str, hints: Option<&ModelHints>) -> ImpactReport {
    let tags = tags_xml(IO);
    let opts = IngestOptions {
        hints: hints.cloned().unwrap_or_default(),
        ..IngestOptions::default()
    };
    let ing = |src: &str| {
        let i = ingest_files(
            &[("blocks/main.scl", src), ("PLC tags/IO.xml", &tags)],
            &opts,
        );
        assert!(!i.has_blocking());
        i
    };
    run(
        &ing(old),
        &ing(new),
        &register(&[
            ("SF-01", &["\"q\""]),
            ("SF-05", &["\"q5\""]),
            ("SF-07", &["\"D\".arr[1]"]),
        ]),
        SliceMode::CiRefine,
    )
}

fn impact(old: &str, new: &str) -> ImpactReport {
    impact_h(old, new, None)
}

fn edit(src: &str, from: &str, to: &str) -> String {
    assert_eq!(src.matches(from).count(), 1, "edit anchor {from:?}");
    src.replacen(from, to, 1)
}

fn verdict(r: &ImpactReport, id: &str) -> Verdict {
    r.function(id).unwrap().verdict
}

/// The function must not be "not affected" (the change reaches it).
fn reached(r: &ImpactReport, id: &str, what: &str) {
    assert!(
        r.changes.semantic().count() >= 1,
        "{what}: no change\n{}",
        r.render_text()
    );
    assert_ne!(
        verdict(r, id),
        Verdict::NotAffected,
        "{what}: {id} must not be 'not affected'\n{}",
        r.render_text()
    );
}

/// The function is reached only through the unprovable write: unknown (V3), never V2.
fn widened(r: &ImpactReport, id: &str, what: &str) {
    reached(r, id, what);
    let f = r.function(id).unwrap();
    assert_eq!(
        f.verdict,
        Verdict::Unknown,
        "{what}: {id}\n{}",
        r.render_text()
    );
    assert!(f.rule.starts_with("V3"), "{what}: {id} {}", f.rule);
}

fn project(main_body: &str) -> String {
    format!("{DB}{W1}{W2}{}", main_ob("Main", main_body))
}

// ---------------------------------------------------------------------------------------
// Precision: the F-1 reproduction.

#[test]
fn f1_a_proven_writer_does_not_reach_other_elements_through_the_unprovable_write() {
    for order in ["   \"W1\"();\n   \"W2\"();", "   \"W2\"();\n   \"W1\"();"] {
        let old = project(&format!("{order}\n{READERS}"));
        let new = edit(&old, "\"D\".arr[#i] := \"a\";", "\"D\".arr[#i] := \"c\";");
        let r = impact(&old, &new);
        assert_eq!(
            verdict(&r, "SF-05"),
            Verdict::Affected,
            "{order}\n{}",
            r.render_text()
        );
        assert_eq!(
            verdict(&r, "SF-01"),
            Verdict::NotAffected,
            "{order}: arr[4..6] never reaches arr[1]\n{}",
            r.render_text()
        );
        assert_eq!(
            verdict(&r, "SF-07"),
            Verdict::NotAffected,
            "{order}\n{}",
            r.render_text()
        );
    }
}

// ---------------------------------------------------------------------------------------
// Soundness: each route of the unprovable write (or of an element) to a reader.

#[test]
fn the_unprovable_write_still_reaches_every_element() {
    let old = project(&format!("   \"W1\"();\n   \"W2\"();\n{READERS}"));
    let new = edit(&old, "\"D\".arr[#k] := \"b\";", "\"D\".arr[#k] := \"c\";");
    let r = impact(&old, &new);
    for id in ["SF-01", "SF-05", "SF-07"] {
        widened(&r, id, "value of the unprovable write");
    }
    // The index too.
    let new = edit(&old, "#k := \"D\".sel;", "#k := \"D\".sel + 1;");
    let r = impact(&old, &new);
    for id in ["SF-01", "SF-05"] {
        widened(&r, id, "index of the unprovable write");
    }
}

#[test]
fn a_variable_index_read_sees_every_element() {
    let old = project("   \"W1\"();\n   #k := \"D\".sel;\n   \"q\" := \"D\".arr[#k];");
    let new = edit(&old, "\"D\".arr[#i] := \"a\";", "\"D\".arr[#i] := \"c\";");
    reached(
        &impact(&old, &new),
        "SF-01",
        "proven writer to a variable-index reader",
    );
    // Also when the element is written by the unprovable write only.
    let old = project("   \"W2\"();\n   #k := \"D\".sel;\n   \"q\" := \"D\".arr[#k];");
    let new = edit(&old, "\"D\".arr[#k] := \"b\";", "\"D\".arr[#k] := \"c\";");
    widened(
        &impact(&old, &new),
        "SF-01",
        "unprovable writer to a variable-index reader",
    );
}

#[test]
fn the_write_reaches_a_reader_in_the_next_scan() {
    // The reader runs before the writer: only the next-scan edge (Post -> NS -> Pre) connects.
    let old = project(&format!("{READERS}\n   \"W2\"();"));
    let new = edit(&old, "\"D\".arr[#k] := \"b\";", "\"D\".arr[#k] := \"c\";");
    let r = impact(&old, &new);
    for id in ["SF-01", "SF-05"] {
        widened(&r, id, "next scan");
    }
    // An element written precisely reaches its reader in the next scan too.
    let old = project("   \"q\" := \"D\".arr[4];\n   \"W1\"();\n   \"W2\"();");
    let new = edit(&old, "\"D\".arr[#i] := \"a\";", "\"D\".arr[#i] := \"c\";");
    reached(
        &impact(&old, &new),
        "SF-01",
        "precise element, next scan, past the wild write",
    );
}

#[test]
fn the_write_in_the_caller_reaches_a_reader_in_a_callee_and_back() {
    let reader = "FUNCTION \"R1\" : Void\nBEGIN\n   \"q\" := \"D\".arr[1];\nEND_FUNCTION\n";
    let old = format!(
        "{DB}{reader}{}",
        main_ob(
            "Main",
            "   #k := \"D\".sel;\n   \"D\".arr[#k] := \"b\";\n   \"R1\"();"
        )
    );
    let new = edit(&old, "\"D\".arr[#k] := \"b\";", "\"D\".arr[#k] := \"c\";");
    widened(
        &impact(&old, &new),
        "SF-01",
        "caller write, callee read (Ai/Fi)",
    );
    // Callee write (W2), read in the caller after the call (Fo/Ao).
    let old = project(&format!("   \"W2\"();\n{READERS}"));
    let new = edit(&old, "\"D\".arr[#k] := \"b\";", "\"D\".arr[#k] := \"c\";");
    widened(
        &impact(&old, &new),
        "SF-01",
        "callee write, caller read (Fo/Ao)",
    );
    // The old value of an element passes through the call that may write it.
    let old = project("   \"D\".arr[1] := \"a\";\n   \"W2\"();\n   \"q\" := \"D\".arr[1];");
    let new = edit(&old, "\"D\".arr[1] := \"a\";", "\"D\".arr[1] := \"c\";");
    let r = impact(&old, &new);
    assert_eq!(
        verdict(&r, "SF-01"),
        Verdict::Affected,
        "{}",
        r.render_text()
    );
}

const XSTAT: &str = r#"FUNCTION_BLOCK "X_Stat"
   VAR
      sidx : Int;
   END_VAR
BEGIN
   #sidx := "D".sel;
   "D".arr[#sidx] := "b";
END_FUNCTION_BLOCK
DATA_BLOCK "X_Stat_DB"
"X_Stat"
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn an_fb_instance_write_reaches_readers_and_its_deletion_stays_widened() {
    let old = format!(
        "{DB}{XSTAT}{}",
        main_ob("Main", &format!("   \"X_Stat_DB\"();\n{READERS}"))
    );
    let new = edit(
        &old,
        "\"D\".arr[#sidx] := \"b\";",
        "\"D\".arr[#sidx] := \"c\";",
    );
    widened(&impact(&old, &new), "SF-01", "FB instance write");
    // Deleting the call (the holdout3 SRT-169 shape): the linkage carries the flag.
    let new = edit(&old, "   \"X_Stat_DB\"();\n", "");
    let r = impact(&old, &new);
    for id in ["SF-01", "SF-05"] {
        widened(&r, id, "deleted call of the writer");
    }
}

#[test]
fn a_write_in_another_task_reaches_the_reader() {
    let mut tasks = BTreeMap::new();
    tasks.insert(
        "Cyc".to_owned(),
        TaskHint {
            kind: Some(lp_ir::TaskKind::Cyclic),
            priority: Some(12),
            ..TaskHint::default()
        },
    );
    tasks.insert("Main".to_owned(), TaskHint::default());
    let hints = ModelHints {
        tasks,
        ..ModelHints::default()
    };
    let old = format!(
        "{DB}{W1}{W2}{}{}",
        main_ob("Cyc", "   \"W2\"();"),
        main_ob("Main", &format!("   \"W1\"();\n{READERS}"))
    );
    let new = edit(&old, "\"D\".arr[#k] := \"b\";", "\"D\".arr[#k] := \"c\";");
    let r = impact_h(&old, &new, Some(&hints));
    for id in ["SF-01", "SF-05"] {
        widened(&r, id, "cross-task hub");
    }
    // A precise element written in the other task still reaches its reader.
    let new = edit(&old, "\"D\".arr[#i] := \"a\";", "\"D\".arr[#i] := \"c\";");
    let r = impact_h(&old, &new, Some(&hints));
    assert_ne!(
        verdict(&r, "SF-05"),
        Verdict::NotAffected,
        "{}",
        r.render_text()
    );
}

#[test]
fn a_write_in_the_startup_task_reaches_the_reader() {
    let mut tasks = BTreeMap::new();
    tasks.insert(
        "Startup".to_owned(),
        TaskHint {
            kind: Some(lp_ir::TaskKind::Startup),
            restart_only: true,
            ..TaskHint::default()
        },
    );
    tasks.insert("Main".to_owned(), TaskHint::default());
    let hints = ModelHints {
        tasks,
        ..ModelHints::default()
    };
    let old = format!(
        "{DB}{W1}{W2}{}{}",
        main_ob("Startup", "   \"W2\"();"),
        main_ob("Main", READERS)
    );
    let new = edit(&old, "\"D\".arr[#k] := \"b\";", "\"D\".arr[#k] := \"c\";");
    let r = impact_h(&old, &new, Some(&hints));
    for id in ["SF-01", "SF-05"] {
        reached(&r, id, "startup R edge");
    }
}

#[test]
fn an_in_out_array_written_with_a_variable_index_from_two_call_sites() {
    // IR-19 alias of a formal with several call sites: not expanded, still reaches.
    let wa = r#"FUNCTION "WA" : Void
   VAR_INPUT
      k : Int;
   END_VAR
   VAR_IN_OUT
      x : Array[1..8] of Bool;
   END_VAR
BEGIN
   #x[#k] := "b";
END_FUNCTION
"#;
    let old = format!(
        "{DB}{W1}{wa}{}",
        main_ob(
            "Main",
            &format!(
                "   \"W1\"();\n   \"WA\"(k := \"D\".sel, x := \"D\".arr);\n   \"WA\"(k := 2, x := \"D\".arr);\n{READERS}"
            )
        )
    );
    let new = edit(&old, "#x[#k] := \"b\";", "#x[#k] := \"c\";");
    let r = impact(&old, &new);
    for id in ["SF-01", "SF-05"] {
        reached(&r, id, "alias write");
    }
}

#[test]
fn a_precise_kill_of_one_element_does_not_kill_the_others() {
    let old = project(&format!(
        "   \"W2\"();\n   \"D\".arr[1] := \"a\";\n{READERS}"
    ));
    let new = edit(&old, "\"D\".arr[#k] := \"b\";", "\"D\".arr[#k] := \"c\";");
    let r = impact(&old, &new);
    widened(&r, "SF-05", "element 4 after a kill of element 1");
    // arr[1] is overwritten every scan after the unprovable write and before every read.
    assert_eq!(
        verdict(&r, "SF-01"),
        Verdict::NotAffected,
        "{}",
        r.render_text()
    );
}

#[test]
fn unprovable_writes_in_two_blocks_each_reach_every_element() {
    let w3 = r#"FUNCTION "W3" : Void
   VAR_TEMP
      j : Int;
   END_VAR
BEGIN
   #j := "D".sel - 1;
   "D".arr[#j] := "a";
END_FUNCTION
"#;
    let old = format!(
        "{DB}{W2}{w3}{}",
        main_ob("Main", &format!("   \"W2\"();\n   \"W3\"();\n{READERS}"))
    );
    for (from, to) in [
        ("\"D\".arr[#j] := \"a\";", "\"D\".arr[#j] := \"c\";"),
        ("\"D\".arr[#k] := \"b\";", "\"D\".arr[#k] := \"c\";"),
    ] {
        let r = impact(&old, &edit(&old, from, to));
        for id in ["SF-01", "SF-05"] {
            widened(&r, id, from);
        }
    }
}

#[test]
fn a_whole_array_copy_still_carries_every_element() {
    // A container access (`"D".arr` as a whole) keeps its overlaps with every element.
    let db2 = "DATA_BLOCK \"E\"\n   VAR\n      arr : Array[1..8] of Bool;\n   END_VAR\nBEGIN\nEND_DATA_BLOCK\n";
    let old = format!(
        "{DB}{db2}{W1}{W2}{}",
        main_ob(
            "Main",
            "   \"W1\"();\n   \"W2\"();\n   \"E\".arr := \"D\".arr;\n   \"q\" := \"E\".arr[4];"
        )
    );
    let new = edit(&old, "\"D\".arr[#i] := \"a\";", "\"D\".arr[#i] := \"c\";");
    reached(&impact(&old, &new), "SF-01", "whole-array copy");
}
