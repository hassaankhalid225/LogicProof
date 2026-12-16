//! Pathological inputs: limits, deep nesting, broken structure, invalid encodings. The reader
//! must never panic, must report a stable code, and must never drop content silently.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::fmt::Write as _;

use lp_ir::{Body, NetworkContent, Severity};
use lp_sd::{NetworkKind, ResVariant, SdFile, SdLimits, SdOptions, read_s7dcl, read_s7res};

fn read(text: &str) -> SdFile {
    read_s7dcl(text.as_bytes(), "p.s7dcl", &SdOptions::default())
}

fn read_with(text: &str, limits: SdLimits) -> SdFile {
    let options = SdOptions {
        limits,
        ..SdOptions::default()
    };
    read_s7dcl(text.as_bytes(), "p.s7dcl", &options)
}

fn codes(f: &SdFile) -> Vec<String> {
    f.lowered
        .all_diagnostics()
        .map(|d| d.code.clone())
        .collect()
}

fn fb(networks: &str) -> String {
    format!(
        "FUNCTION_BLOCK \"P\"\n    VAR\n        a : Bool;\n        b : Bool;\n    END_VAR\n{networks}\nEND_FUNCTION_BLOCK\n"
    )
}

fn lad(rungs: &str) -> String {
    fb(&format!(
        "    {{ S7_Language := \"LAD\" }}\n    NETWORK\n{rungs}\n    END_NETWORK"
    ))
}

#[test]
fn deep_not_nesting_hits_the_depth_limit() {
    let nots = "NOT ".repeat(100_000);
    let f = read(&lad(&format!(
        "RUNG wire#powerrail Contact( {nots}#a ) END_RUNG"
    )));
    assert!(codes(&f).iter().any(|c| c == "sd.limit"), "{:?}", codes(&f));
    assert_eq!(f.networks[0].kind, NetworkKind::Opaque);
}

#[test]
fn deep_index_nesting_hits_the_depth_limit() {
    let open = "#a[".repeat(5_000);
    let close = "]".repeat(5_000);
    let f = read(&lad(&format!(
        "RUNG wire#powerrail Contact( {open}1{close} ) END_RUNG"
    )));
    assert!(codes(&f).iter().any(|c| c == "sd.limit"), "{:?}", codes(&f));
}

#[test]
fn tightened_limits_are_enforced() {
    let text = lad("RUNG wire#powerrail Contact( #a ) Coil( #b ) END_RUNG");
    let f = read_with(&text, SdLimits::default().with_max_input_bytes(10));
    assert_eq!(codes(&f), vec!["sd.too-large".to_owned()]);
    assert_eq!(f.lowered.unparsed.len(), 1);
    let f = read_with(&text, SdLimits::default().with_max_network_elements(2));
    assert!(codes(&f).iter().any(|c| c == "sd.limit"));
    let many = (0..5)
        .map(|_| "    NETWORK\n    END_NETWORK\n")
        .collect::<String>();
    let f = read_with(&fb(&many), SdLimits::default().with_max_networks(3));
    assert!(codes(&f).iter().any(|c| c == "sd.limit"));
    let args = (0..20).map(|i| format!("p{i} := #a")).collect::<Vec<_>>();
    let f = read_with(
        &lad(&format!("RUNG Move( {} ) END_RUNG", args.join(", "))),
        SdLimits::default().with_max_args(5),
    );
    assert!(codes(&f).iter().any(|c| c == "sd.limit"));
    let f = read_with(
        &fb(
            "    { S7_Language := \"LAD\"; X1 := \"1\"; X2 := \"2\" }\n    NETWORK\n    END_NETWORK",
        ),
        SdLimits::default().with_max_pragma_entries(2),
    );
    assert!(codes(&f).iter().any(|c| c == "sd.limit"), "{:?}", codes(&f));
    // Limits only tighten.
    assert_eq!(
        SdLimits::default().with_max_depth(usize::MAX),
        SdLimits::default()
    );
}

#[test]
fn invalid_utf8_and_empty_input() {
    let f = read_s7dcl(
        b"FUNCTION_BLOCK \"P\"\xff",
        "p.s7dcl",
        &SdOptions::default(),
    );
    assert_eq!(codes(&f), vec!["sd.invalid-utf8".to_owned()]);
    assert_eq!(f.lowered.unparsed.len(), 1);
    let f = read("");
    assert!(f.lowered.units.is_empty());
    assert!(!f.has_blocking());
}

#[test]
fn unterminated_structures_are_reported() {
    let f = read(&fb(
        "    { S7_Language := \"LAD\"\n    NETWORK\n    END_NETWORK",
    ));
    assert!(f.has_blocking(), "{:?}", codes(&f));
    let f = read(
        "{ S7_Optimized := \"TRUE\" }\nFUNCTION_BLOCK \"P\"\n    NETWORK\n        RUNG wire#powerrail Coil( #a ) END_RUNG\n",
    );
    assert!(f.has_blocking());
    // Nothing is dropped: the network region is in a unit body or listed as unparsed.
    let in_body = f
        .lowered
        .units
        .iter()
        .any(|u| matches!(&u.body, Some(Body::Networks(n)) if !n.is_empty()));
    assert!(in_body || !f.lowered.unparsed.is_empty(), "{f:?}");
}

#[test]
fn junction_problems_are_blocking_and_kept_opaque() {
    let f = read(&lad("RUNG wire#w1 Coil( #a ) END_RUNG"));
    assert!(codes(&f).iter().any(|c| c == "sd.wire-undefined"));
    let f = read(&lad(
        "RUNG wire#x Contact( #a ) END_RUNG wire#y\nRUNG wire#y Contact( #b ) END_RUNG wire#x",
    ));
    assert!(codes(&f).iter().any(|c| c == "sd.wire-cycle"));
    let f = read(&lad("RUNG Contact( #a ) END_RUNG wire#powerrail"));
    assert!(
        codes(&f).iter().any(|c| c == "sd.wire-powerrail"),
        "{:?}",
        codes(&f)
    );
    let u = &f.lowered.units[0];
    let Some(Body::Networks(n)) = &u.body else {
        panic!("networks expected")
    };
    assert!(matches!(n[0].content, NetworkContent::Opaque { .. }));
    assert!(
        u.diagnostics
            .iter()
            .any(|d| d.severity == Severity::Blocking)
    );
}

#[test]
fn many_networks_and_junctions_stay_fast_and_deterministic() {
    let mut rungs = String::new();
    for i in 0..2_000 {
        let start = if i == 0 {
            "wire#powerrail".to_owned()
        } else {
            format!("wire#w{}", i - 1)
        };
        let _ = writeln!(rungs, "RUNG {start} Contact( #a ) END_RUNG wire#w{i}");
    }
    let text = lad(&rungs);
    let a = read(&text);
    let b = read(&text);
    assert!(!a.has_blocking(), "{:?}", codes(&a));
    assert_eq!(
        a.lowered.units[0].sem_hash().unwrap(),
        b.lowered.units[0].sem_hash().unwrap()
    );
}

#[test]
fn res_limits_and_garbage() {
    let long = format!(
        "MultiLingualTexts:\n  - id: a\n    en-US: {}\n",
        "x".repeat(100)
    );
    let r = read_s7res(
        long.as_bytes(),
        "r.s7res",
        SdLimits::default().with_max_res_line_bytes(50),
    );
    assert_eq!(r.variant, ResVariant::Rejected);
    let mut many = String::new();
    for i in 0..10 {
        let _ = writeln!(many, "  - id: t{i}\n    en-US: x");
    }
    let r = read_s7res(
        format!("MultiLingualTexts:\n{many}").as_bytes(),
        "r.s7res",
        SdLimits::default().with_max_res_entries(5),
    );
    assert_eq!(r.variant, ResVariant::Rejected);
    assert!(r.diagnostics.iter().any(|d| d.code == "sdres.limit"));
    let r = read_s7res(b"<a><b/></a>", "r.s7res", SdLimits::default());
    assert_eq!(r.variant, ResVariant::Rejected);
    let r = read_s7res(b"<a>", "r.s7res", SdLimits::default());
    assert!(r.diagnostics.iter().any(|d| d.code == "sdres.xml-error"));
}

#[test]
fn every_op_has_provenance_when_the_block_end_is_missing() {
    // Regression (fuzz `sd_reader`): an unterminated network and block made lp-lower return an
    // opaque body, which became an opaque network whose op had no provenance.
    let text = "{ S7_Optimized := \"TRUE\" }\nFUNCTION_BLOCK \"P\"\n    VAR\n        a : Bool;\n    END_VAR\n    { S7_Language := \"FBD\" }\n    NETWORK\n        RUNG\n            Coil( #a )\n        END_RUNG\n    END_NEool;\n        b : BoOCK\n";
    let f = read(text);
    assert!(f.has_blocking());
    for u in &f.lowered.units {
        if let Some(Body::Networks(nets)) = &u.body {
            for n in nets {
                for op in &n.ops.ops {
                    assert!(!op.provenance.is_empty(), "op without provenance: {f:?}");
                }
            }
        }
    }
}

#[test]
fn broken_namespace_blocks_are_never_lowered_with_a_guessed_namespace() {
    let block = lad("RUNG wire#powerrail Coil( #a ) END_RUNG");
    for (text, what) in [
        (
            format!("NAMESPACE A\nNAMESPACE B\n{block}END_NAMESPACE\nEND_NAMESPACE\n"),
            "nested",
        ),
        (
            format!("NAMESPACE A.\n{block}END_NAMESPACE\n"),
            "malformed path",
        ),
        (format!("NAMESPACE\n{block}END_NAMESPACE\n"), "missing path"),
    ] {
        let f = read(&text);
        assert!(f.lowered.has_blocking(), "{what}");
        assert!(f.lowered.units.is_empty(), "{what}: {:?}", f.lowered.units);
        // The networks are an unparsed region: of the block (`sd.block-not-lowered`) or of the
        // whole namespace (`lower.unparsed`; after `A.` the keyword reads as a member name).
        assert!(
            codes(&f)
                .iter()
                .any(|c| c == "sd.block-not-lowered" || c == "lower.unparsed"),
            "{what}: {:?}",
            codes(&f)
        );
        assert!(!f.lowered.unparsed.is_empty(), "{what}");
    }
    // Unterminated: the block is lowered in its namespace, the file is blocking.
    let f = read(&format!("NAMESPACE A\n{block}"));
    assert!(f.lowered.has_blocking());
    assert_eq!(f.lowered.units[0].namespace.as_deref(), Some("A"));
}

#[test]
fn a_block_matches_only_the_unit_of_its_namespace() {
    let block = lad("RUNG wire#powerrail Coil( #a ) END_RUNG");
    let f = read(&format!(
        "NAMESPACE A\n{block}END_NAMESPACE\nNAMESPACE B\n{block}END_NAMESPACE\n{block}"
    ));
    assert!(!f.lowered.has_blocking(), "{:?}", codes(&f));
    let keys: Vec<_> = f.lowered.units.iter().map(|u| u.sik.as_str()).collect();
    assert_eq!(
        keys,
        [
            "dev:cpu0/unit:A::P",
            "dev:cpu0/unit:B::P",
            "dev:cpu0/unit:::P"
        ]
    );
    assert_eq!(f.networks.len(), 3);
    let owners: Vec<_> = f.networks.iter().map(|n| n.unit.as_str()).collect();
    assert_eq!(owners, keys);
}
