//! Property tests of the review workflow with dispositions (ADR-0034): random findings and
//! random sequences of actions by the author, a reviewer and an approver, applied with the
//! crate's rules only. Invariants:
//!
//! - P1: an approval is never possible while a blocking finding has no disposition (FR-052,
//!   AN-10); the same for submission.
//! - P2: a disposition recorded or changed on an approved analysis always invalidates the
//!   approval and returns the analysis to in review (FR-054); in every other status the
//!   status stays.
//! - P3: whenever the analysis is approved, the dispositions in force are exactly those the
//!   approval saw.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::many_single_char_names,
    reason = "tests"
)]

use std::collections::BTreeMap;

use lp_api_types::{Action, DispositionKind, Role, Status};
use lp_evidence::{Finding, FindingSource};
use lp_workflow::review::{
    after_disposition_change, allowed_kinds, check_disposition, disposition_availability,
    undispositioned,
};
use lp_workflow::{Actor, Attempt, Policy, Subject, evaluate, next_status};
use proptest::prelude::*;

const AUTHOR: &str = "p-author";
const REVIEWER: &str = "p-reviewer";
const APPROVER: &str = "p-approver";

#[derive(Debug, Clone)]
enum Op {
    Dispose { who: u8, finding: usize, kind: u8 },
    Submit,
    Approve,
    SendBack,
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => (0u8..3, 0usize..8, 0u8..3).prop_map(|(who, finding, kind)| Op::Dispose { who, finding, kind }),
        2 => Just(Op::Submit),
        2 => Just(Op::Approve),
        1 => Just(Op::SendBack),
    ]
}

fn findings() -> impl Strategy<Value = Vec<Finding>> {
    prop::collection::vec((0u8..6, any::<bool>()), 0..6).prop_map(|v| {
        v.into_iter()
            .enumerate()
            .map(|(i, (k, blocking))| {
                let (source, kind) = match k {
                    0 => (FindingSource::Reconciliation, "R1"),
                    1 => (FindingSource::Reconciliation, "R2"),
                    2 => (FindingSource::Reconciliation, "R4"),
                    3 => (FindingSource::Verdict, "affected"),
                    4 => (FindingSource::Verdict, "unknown"),
                    _ => (FindingSource::Rule, "RULE-1"),
                };
                Finding {
                    id: format!("f-{i:064x}"),
                    source,
                    kind: kind.to_owned(),
                    subject: format!("S{i}"),
                    text: "t".to_owned(),
                    candidates: Vec::new(),
                    // Reconciliation and verdict findings are always blocking; rule findings
                    // may not be (FR-041 informational rules).
                    blocking: source != FindingSource::Rule || blocking,
                }
            })
            .collect()
    })
}

struct Model {
    status: Status,
    findings: Vec<Finding>,
    dispositions: BTreeMap<String, (DispositionKind, String)>,
    approved_with: Option<BTreeMap<String, (DispositionKind, String)>>,
    reviewers: Vec<String>,
}

fn open(m: &Model) -> usize {
    undispositioned(&m.findings, |id| m.dispositions.contains_key(id)).len()
}

fn step(m: &mut Model, p: &Policy, o: &Op, round: usize) -> Result<(), TestCaseError> {
    let author_roles = [Role::Author];
    let reviewer_roles = [Role::SafetyReviewer];
    let approver_roles = [Role::SafetyApprover];
    let reviewers = m.reviewers.clone();
    let subject = |m: &Model| Subject {
        status: m.status,
        author_id: AUTHOR,
        reviewer_ids: &[],
        undispositioned: open(m),
    };
    match o {
        Op::Dispose { who, finding, kind } => {
            let Some(f) = m.findings.get(*finding).cloned() else {
                return Ok(());
            };
            let (id, roles): (&str, &[Role]) = match who {
                0 => (AUTHOR, &author_roles),
                1 => (REVIEWER, &reviewer_roles),
                _ => (APPROVER, &approver_roles),
            };
            let actor = Actor {
                actor_id: id,
                admin: false,
                roles,
            };
            let k = DispositionKind::ALL[usize::from(*kind) % 3];
            let text = format!("Justification number {round} for this finding.");
            if !disposition_availability(p, actor, subject(m)).is_empty()
                || !check_disposition(p, &f, k, Some(&text)).is_empty()
            {
                prop_assert!(
                    m.status == Status::Rejected || !allowed_kinds(&f).contains(&k),
                    "a valid disposition by a project member was refused"
                );
                return Ok(());
            }
            let before = m.status;
            let new = (k, text);
            if m.dispositions.get(&f.id) == Some(&new) {
                return Ok(()); // no change, no effect (as the server does)
            }
            m.dispositions.insert(f.id.clone(), new);
            let (next, invalidates) = after_disposition_change(before);
            // P2
            prop_assert_eq!(invalidates, before == Status::Approved);
            if before == Status::Approved {
                prop_assert_eq!(next, Status::InReview);
            } else {
                prop_assert_eq!(next, before);
            }
            if invalidates {
                m.approved_with = None;
            }
            m.status = next;
        }
        Op::Submit | Op::Approve | Op::SendBack => {
            let (action, id, roles): (Action, &str, &[Role]) = match o {
                Op::Submit => (Action::Submit, AUTHOR, &author_roles),
                Op::Approve => (Action::Approve, APPROVER, &approver_roles),
                _ => (Action::NeedsAnalysis, REVIEWER, &reviewer_roles),
            };
            let s = Subject {
                reviewer_ids: &reviewers,
                ..subject(m)
            };
            let v = evaluate(
                p,
                Actor {
                    actor_id: id,
                    admin: false,
                    roles,
                },
                s,
                action,
                Attempt {
                    reason: Some("A reason that is long enough."),
                    reauthenticated: true,
                    statement_confirmed: true,
                },
            );
            if v.is_empty() {
                // P1
                if matches!(action, Action::Submit | Action::Approve) {
                    prop_assert_eq!(open(m), 0, "{:?} with undispositioned findings", action);
                }
                m.status = next_status(m.status, action).unwrap();
                if action == Action::Approve {
                    m.approved_with = Some(m.dispositions.clone());
                }
                if action == Action::NeedsAnalysis {
                    m.reviewers.push(REVIEWER.to_owned());
                }
            } else if matches!(action, Action::Submit | Action::Approve) && open(m) > 0 {
                prop_assert!(v.contains(&lp_workflow::Violation::Dispositions));
            }
        }
    }
    // P3
    if m.status == Status::Approved {
        prop_assert_eq!(open(m), 0);
        prop_assert_eq!(m.approved_with.as_ref(), Some(&m.dispositions));
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, ..ProptestConfig::default() })]

    #[test]
    fn dispositions_gate_approval_and_changes_invalidate(
        fs in findings(),
        ops in prop::collection::vec(op(), 0..40),
    ) {
        let p = Policy::default_policy();
        let mut m = Model {
            status: Status::Draft,
            findings: fs,
            dispositions: BTreeMap::new(),
            approved_with: None,
            reviewers: Vec::new(),
        };
        for (i, o) in ops.iter().enumerate() {
            step(&mut m, &p, o, i)?;
        }
    }

    /// P2 directly: from any status, a disposition change invalidates exactly when approved.
    #[test]
    fn change_after_approval_always_invalidates(s in prop::sample::select(vec![
        Status::Draft, Status::InReview, Status::Approved, Status::Rejected, Status::NeedsAnalysis,
    ])) {
        let (next, inv) = after_disposition_change(s);
        prop_assert_eq!(inv, s == Status::Approved);
        prop_assert!(next != Status::Approved);
    }
}

/// The finding ids the server derives are stable: the same result gives the same ids.
#[test]
fn ids_from_a_result_are_stable() {
    let json = serde_json::json!({
        "impact": {"functions": [
            {"id": "SF-03", "name": "Press", "verdict": "affected", "rule": "V2", "reason": "r"}
        ]},
        "vendor_compare": {"findings": [
            {"kind": "R1", "subject": "Ghost", "text": "t", "candidates": [], "blocking": true}
        ]}
    });
    let v = lp_canon::Value::from_json(&json).unwrap();
    let a = lp_evidence::findings_of_result(&v).unwrap();
    let b = lp_evidence::findings_of_result(&v).unwrap();
    assert_eq!(a, b);
    assert_eq!(a.len(), 2);
    assert!(a.iter().all(|f| lp_evidence::finding_id_ok(&f.id)));
}

/// The model reaches approval and invalidation (so the properties above are not vacuous).
#[test]
fn model_scenario_reaches_approval_and_invalidation() {
    let p = Policy::default_policy();
    let mut m = Model {
        status: Status::Draft,
        findings: vec![
            Finding {
                id: format!("f-{:064x}", 1),
                source: FindingSource::Reconciliation,
                kind: "R1".to_owned(),
                subject: "Ghost".to_owned(),
                text: "t".to_owned(),
                candidates: Vec::new(),
                blocking: true,
            },
            Finding {
                id: format!("f-{:064x}", 2),
                source: FindingSource::Verdict,
                kind: "affected".to_owned(),
                subject: "SF-03".to_owned(),
                text: "t".to_owned(),
                candidates: Vec::new(),
                blocking: true,
            },
        ],
        dispositions: BTreeMap::new(),
        approved_with: None,
        reviewers: Vec::new(),
    };
    let run = |m: &mut Model, o: Op, i| step(m, &p, &o, i).unwrap();
    run(&mut m, Op::Submit, 0);
    assert_eq!(m.status, Status::Draft, "submit refused: two open findings");
    run(
        &mut m,
        Op::Dispose {
            who: 0,
            finding: 0,
            kind: 2,
        },
        1,
    );
    run(&mut m, Op::Submit, 2);
    assert_eq!(m.status, Status::Draft, "submit refused: one open finding");
    run(
        &mut m,
        Op::Dispose {
            who: 0,
            finding: 1,
            kind: 0,
        },
        3,
    );
    run(&mut m, Op::Submit, 4);
    assert_eq!(m.status, Status::InReview);
    run(&mut m, Op::Approve, 5);
    assert_eq!(m.status, Status::Approved);
    run(
        &mut m,
        Op::Dispose {
            who: 1,
            finding: 1,
            kind: 1,
        },
        6,
    );
    assert_eq!(
        m.status,
        Status::InReview,
        "change after approval invalidates"
    );
    assert!(m.approved_with.is_none());
    run(&mut m, Op::Approve, 7);
    assert_eq!(m.status, Status::Approved);
}
