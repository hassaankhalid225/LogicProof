//! Impact through the standard functions of catalogue `2026.12.5` (ADR-0058): `ENO => x`
//! is a write of `x` that depends on every argument (and the old `x`), the function value
//! does not depend on the ENO target, and `MUX` with a selector that may be negative stays
//! unknown. Every fixture is SYNTHETIC (self-authored, not a vendor export). That TIA Portal
//! accepts `ENO => x` in SCL is UNVERIFIED (ADR-0058).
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
    ("d", "%I0.3"),
    ("q", "%Q0.0"),
    ("q5", "%Q0.1"),
    ("q6", "%Q0.2"),
];

fn main_ob(body: &str) -> String {
    format!(
        "ORGANIZATION_BLOCK \"Main\"\nVAR_TEMP\n   ok : Bool;\n   k : UInt;\n   s : Int;\nEND_VAR\nBEGIN\n{body}\nEND_ORGANIZATION_BLOCK\n"
    )
}

/// SF-01 = `"q"`, SF-05 = `"q5"`, SF-06 = `"q6"`.
fn impact(old: &str, new: &str) -> ImpactReport {
    let tags = tags_xml(IO);
    let ing = |b: &str| {
        let src = main_ob(b);
        let i = ingest_files(
            &[("blocks/main.scl", &src), ("PLC tags/IO.xml", &tags)],
            &IngestOptions::default(),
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
            ("SF-06", &["\"q6\""]),
        ]),
        SliceMode::CiRefine,
    )
}

fn verdict(r: &ImpactReport, id: &str) -> Verdict {
    r.function(id).unwrap().verdict
}

const SEL_ENO: &str =
    "   \"q\" := SEL(G := \"a\", IN0 := \"b\", IN1 := \"c\", ENO => \"q5\");\n   \"q6\" := \"d\";";

/// A changed argument reaches the reader of the ENO target and the reader of the value.
#[test]
fn a_changed_argument_reaches_the_eno_target() {
    let new = SEL_ENO.replace("IN1 := \"c\"", "IN1 := \"d\"");
    let r = impact(SEL_ENO, &new);
    for id in ["SF-01", "SF-05"] {
        assert_eq!(
            verdict(&r, id),
            Verdict::Affected,
            "{id}\n{}",
            r.render_text()
        );
    }
    assert_eq!(
        verdict(&r, "SF-06"),
        Verdict::NotAffected,
        "{}",
        r.render_text()
    );
    assert_eq!(r.unresolved_calls(), 0, "{}", r.render_text());
}

/// Moving the ENO write to a temporary changes what `"q5"` holds: never "not affected".
#[test]
fn a_changed_eno_target_is_a_changed_write() {
    let new = SEL_ENO.replace("ENO => \"q5\"", "ENO => #ok");
    let r = impact(SEL_ENO, &new);
    assert_ne!(
        verdict(&r, "SF-05"),
        Verdict::NotAffected,
        "{}",
        r.render_text()
    );
    assert_eq!(
        verdict(&r, "SF-06"),
        Verdict::NotAffected,
        "{}",
        r.render_text()
    );
}

/// A change elsewhere: the call with `ENO` is precise, so an unrelated function is not
/// affected (before catalogue 2026.12.5 the call was unresolved and this was unknown).
#[test]
fn a_change_elsewhere_leaves_the_eno_call_precise() {
    let new = SEL_ENO.replace("\"q6\" := \"d\"", "\"q6\" := NOT \"d\"");
    let r = impact(SEL_ENO, &new);
    for id in ["SF-01", "SF-05"] {
        assert_eq!(
            verdict(&r, id),
            Verdict::NotAffected,
            "{id}\n{}",
            r.render_text()
        );
    }
    assert_eq!(
        verdict(&r, "SF-06"),
        Verdict::Affected,
        "{}",
        r.render_text()
    );
}

/// `MUX` with an unsigned selector is a pure value; with a signed selector (the vendor note
/// says a negative `K` changes an input tag) it stays unresolved and the result is unknown.
#[test]
fn mux_selector_sign_decides_precision() {
    let body = |k: &str| {
        format!(
            "   {k} := 1;\n   \"q\" := MUX(K := {k}, IN0 := \"a\", IN1 := \"b\", INELSE := \"c\");\n   \"q6\" := \"d\";"
        )
    };
    for (k, precise) in [("#k", true), ("#s", false)] {
        let old = body(k);
        let new = old.replace("\"q6\" := \"d\"", "\"q6\" := NOT \"d\"");
        let r = impact(&old, &new);
        assert_eq!(
            verdict(&r, "SF-06"),
            Verdict::Affected,
            "{k}\n{}",
            r.render_text()
        );
        if precise {
            assert_eq!(r.unresolved_calls(), 0, "{k}\n{}", r.render_text());
            assert_eq!(
                verdict(&r, "SF-01"),
                Verdict::NotAffected,
                "{k}\n{}",
                r.render_text()
            );
        } else {
            assert!(r.unresolved_calls() > 0, "{k}\n{}", r.render_text());
            assert_eq!(
                verdict(&r, "SF-01"),
                Verdict::Unknown,
                "{k}\n{}",
                r.render_text()
            );
        }
        // A changed input of the MUX always reaches its reader (never "not affected").
        let new = old.replace("IN1 := \"b\"", "IN1 := \"d\"");
        let r = impact(&old, &new);
        assert_ne!(
            verdict(&r, "SF-01"),
            Verdict::NotAffected,
            "{k}\n{}",
            r.render_text()
        );
    }
}
