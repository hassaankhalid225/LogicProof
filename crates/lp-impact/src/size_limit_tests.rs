//! The graph size limit (`analysis.max_counted_nodes`, ADR-0059): in `ci+refine` an `is` graph
//! over the limit keeps the `ci` results with a note; in `is` mode the analysis is refused
//! with [`GraphError::TooLarge`]; below the limit nothing changes. Every call also runs the
//! analysis oracle (`analyse_oracle.rs`), which mirrors the fallback.
//!
//! Inputs are SYNTHETIC SCL (self-authored, not vendor exports).
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "tests: helpers fail the test on bad input"
)]

use lp_graph::{GraphError, GraphOptions, Mode, ScanDg};
use lp_slice::SliceMode;

use crate::common::{changes, expect, ingest_scl, register};
use crate::{ImpactError, ImpactOptions, ImpactReport, Qualifier, Verdict, impact};

const IO: &[(&str, &str)] = &[
    ("a", "%I0.0"),
    ("b", "%I0.1"),
    ("c", "%I0.2"),
    ("dd", "%I0.3"),
    ("x", "%I0.4"),
    ("Q_SF1", "%Q0.0"),
];

/// Two instances of one FB: merged in `ci`, separate in `is` (so the `is` graph is larger).
/// A change on `Door2` reaches `Q_SF1` only through the merged context.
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

fn run(mode: SliceMode, max_counted_nodes: u64) -> Result<ImpactReport, ImpactError> {
    let old = ingest_scl(DOORS, IO);
    let new = ingest_scl(&DOORS.replacen("closed := \"c\"", "closed := \"x\"", 1), IO);
    let cat = lp_catalog::Catalogue::builtin().expect("catalogue");
    let opts = ImpactOptions {
        mode,
        graph: GraphOptions {
            max_counted_nodes,
            ..GraphOptions::default()
        },
        ..ImpactOptions::default()
    };
    let reg = register(&[("SF-1", &["\"Q_SF1\""])]);
    impact(
        &old.model,
        &new.model,
        &changes(&old, &new),
        &reg,
        cat,
        &opts,
    )
}

/// The smallest limit under which the `ci` graph of the old version is built.
fn ci_fits() -> u64 {
    let old = ingest_scl(DOORS, IO);
    let cat = lp_catalog::Catalogue::builtin().expect("catalogue");
    (0..10_000_u64)
        .find(|&max_counted_nodes| {
            let o = GraphOptions {
                mode: Mode::Ci,
                max_counted_nodes,
                ..GraphOptions::default()
            };
            ScanDg::build(&old.model, cat, &o, &[]).is_ok()
        })
        .expect("a limit that fits the ci graph")
}

#[test]
fn below_the_limit_nothing_changes() {
    let default = run(SliceMode::CiRefine, lp_graph::DEFAULT_MAX_COUNTED_NODES).expect("impact");
    expect(&default, "SF-1", Verdict::NotAffected, &[]);
    assert!(default.function("SF-1").expect("SF-1").notes.is_empty());
}

#[test]
fn ci_refine_keeps_the_ci_results_when_the_is_graph_is_too_large() {
    let limit = ci_fits();
    let r = run(SliceMode::CiRefine, limit).expect("ci+refine is not refused");
    // The ci verdict (merged context), not the refined `not affected`.
    expect(&r, "SF-1", Verdict::Affected, &[Qualifier::ContextMerged]);
    let notes = &r.function("SF-1").expect("SF-1").notes;
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].starts_with("old version: instance-sensitive refinement not done: the is graph")
            && notes[0].ends_with("the ci results are kept"),
        "{notes:?}"
    );
    // Same answer as plain ci mode, apart from the note.
    let ci = run(SliceMode::Ci, limit).expect("ci");
    expect(&ci, "SF-1", Verdict::Affected, &[Qualifier::ContextMerged]);
}

#[test]
fn is_mode_is_refused_when_the_is_graph_is_too_large() {
    match run(SliceMode::Is, ci_fits()) {
        Err(ImpactError::Graph {
            error: GraphError::TooLarge { mode, limit, .. },
            ..
        }) => {
            assert_eq!(mode, Mode::Is);
            assert_eq!(limit, ci_fits());
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn a_ci_graph_over_the_limit_is_refused_in_every_mode() {
    for mode in [SliceMode::Ci, SliceMode::CiRefine, SliceMode::Is] {
        assert!(
            matches!(
                run(mode, 0),
                Err(ImpactError::Graph {
                    error: GraphError::TooLarge { mode: Mode::Ci, .. },
                    ..
                })
            ),
            "{mode:?}"
        );
    }
}

/// ADR-0060: the report names graph size settings other than the defaults (member `limits`,
/// text line); with the defaults it has neither, so its bytes are those of earlier builds.
#[test]
fn only_settings_other_than_the_defaults_are_named_in_the_report() {
    let default = run(SliceMode::CiRefine, lp_graph::DEFAULT_MAX_COUNTED_NODES).expect("impact");
    assert_eq!(default.limits, None);
    let json = lp_canon::to_canonical_string(&default.to_value());
    assert!(!json.contains("\"limits\""), "{json}");
    assert!(!default.render_text().contains("Graph size settings"));
    let raised = run(SliceMode::CiRefine, 7_000_000).expect("impact");
    assert_eq!(
        raised.limits,
        Some(lp_graph::GraphLimits {
            max_counted_nodes: 7_000_000,
            is_clone_budget: lp_graph::DEFAULT_IS_CLONE_BUDGET,
        })
    );
    let json = lp_canon::to_canonical_string(&raised.to_value());
    assert!(
        json.contains("\"limits\":{\"is_clone_budget\":5000000,\"max_counted_nodes\":7000000}"),
        "{json}"
    );
    assert!(
        raised.render_text().contains(
            "Graph size settings (not the defaults): analysis.max_counted_nodes 7000000, \
             analysis.is_clone_budget 5000000."
        ),
        "{}",
        raised.render_text()
    );
    // The verdicts do not depend on the recorded settings.
    assert_eq!(default.functions, raised.functions);
}
