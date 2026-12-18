//! The graph size limit in the slicer (ADR-0059): `ci+refine` keeps the `ci` slice when the
//! `is` graph is over the limit and says so; `is` mode is refused. SYNTHETIC SCL.
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

mod common;

use common::{crit, ingest_scl, slice, slice_with};
use lp_graph::{GraphError, GraphOptions, Mode, ScanDg};
use lp_slice::{CriterionKind, SliceMode, Slicer, Tier};

/// Two instances of one FB (merged in `ci`, separate in `is`); `Q_SF1` reads only `Door1`.
const DOORS: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Door1"(closed := "a", locked := "b");
  "Door2"(closed := "c", locked := "dd");
  "Q_SF1" := "Door1".ok;
END_ORGANIZATION_BLOCK
FUNCTION_BLOCK "FB_Door"
VAR_INPUT closed : Bool; locked : Bool; END_VAR
VAR_OUTPUT ok : Bool; END_VAR
BEGIN
  #ok := #closed AND #locked;
END_FUNCTION_BLOCK
DATA_BLOCK "Door1"
"FB_Door"
BEGIN
END_DATA_BLOCK
DATA_BLOCK "Door2"
"FB_Door"
BEGIN
END_DATA_BLOCK
"#;

const IO: &[(&str, &str)] = &[
    ("a", "%I0.0"),
    ("b", "%I0.1"),
    ("c", "%I0.2"),
    ("dd", "%I0.3"),
    ("Q_SF1", "%Q0.0"),
];

#[test]
fn ci_refine_keeps_the_ci_slice_and_is_mode_is_refused() {
    let ing = ingest_scl(DOORS, IO);
    let c = crit(&ing, CriterionKind::SafetyOutput, &["\"Q_SF1\""]);
    let cat = lp_catalog::Catalogue::builtin().expect("catalogue");
    let fits = |mode: Mode, max_counted_nodes: u64| {
        let o = GraphOptions {
            mode,
            max_counted_nodes,
            ..GraphOptions::default()
        };
        ScanDg::build(&ing.model, cat, &o, &c.locations).is_ok()
    };
    let limit = (0..10_000_u64)
        .find(|&n| fits(Mode::Ci, n))
        .expect("a limit that fits the ci graph");
    assert!(!fits(Mode::Is, limit), "the is graph is larger here");
    let opts = GraphOptions {
        max_counted_nodes: limit,
        ..GraphOptions::default()
    };

    // Without a limit, refinement drops Door2 (the merged context).
    let refined = slice(&ing, &c, SliceMode::CiRefine);
    let ci = slice(&ing, &c, SliceMode::Ci);
    assert!(refined.ops_at(Tier::All).len() < ci.ops_at(Tier::All).len());

    let r = slice_with(&ing, &c, SliceMode::CiRefine, &opts);
    let info = r.refine.expect("refine info");
    assert!(info.triggered && info.is_refused, "{info:?}");
    assert_eq!(r.ops_at(Tier::All), ci.ops_at(Tier::All));
    let json = lp_canon::to_canonical_string(&r.to_value());
    assert!(json.contains("\"is_refused\":true"), "{json}");
    assert!(
        r.render_text(false)
            .contains("is graph over the size limit (analysis.max_counted_nodes), ci slice kept")
    );
    // Without a refusal the key is absent (outputs below the limit are unchanged).
    assert!(!lp_canon::to_canonical_string(&refined.to_value()).contains("is_refused"));

    let mut s = Slicer::new(
        &ing.model,
        cat,
        SliceMode::Is,
        &opts,
        std::slice::from_ref(&c),
    );
    match s.slice(&c) {
        Err(GraphError::TooLarge { mode, limit: l, .. }) => {
            assert_eq!((mode, l), (Mode::Is, limit));
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}
