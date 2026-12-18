#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::many_single_char_names,
    clippy::print_stderr,
    reason = "tests: helpers fail the test on unexpected input"
)]

use std::collections::BTreeMap;

use lp_canon::{Sha256Digest, sha256};
use lp_evidence::pack::{ELEMENTS, MANIFEST_DSSE, MANIFEST_JSON, PackManifest, verify_pack};
use lp_evidence::{
    Approval, Binding, ChangeRecord, Decision, DecisionKind, FileSigner, FunctionVerdict,
    InputVersion, Reviewer, Signer, snapshot_of,
};
use lp_report::{IMPACT_SCHEMA, ResultInput};

use super::*;

pub(crate) const RESULT: &[u8] = include_bytes!("../../lp-report/tests/fixtures/result.json");
pub(crate) const REGISTER: &[u8] = br#"{"schema":"logicproof.sf-register/1","safety_functions":[{"id":"SF-1","name":"Interlock","plr":"d","outputs":[{"ref":"\"Q_SF1\""}],"tests":[{"id":"VT-01","text":"Open the guard; Q_SF1 drops."}],"status":"confirmed","confirmed_by":"p-safety-01","confirmed_at":"2026-12-01"}]}"#;

pub(crate) fn pack_signer() -> FileSigner {
    FileSigner::from_seed(&[7; 32])
}

pub(crate) fn server_signer() -> FileSigner {
    FileSigner::from_seed(&[9; 32])
}

fn digest(hex: &str) -> Sha256Digest {
    hex.parse().unwrap()
}

fn text_of<'a>(v: &'a Value, k: &str) -> &'a str {
    text(v, k)
}

fn files(v: u8) -> Vec<(String, Sha256Digest)> {
    let mut f = vec![
        (
            "main.scl".to_owned(),
            sha256(format!("main v{v}").as_bytes()),
        ),
        ("lad.xml".to_owned(), sha256(format!("lad v{v}").as_bytes())),
    ];
    f.sort();
    f
}

fn version(r: &ResultInput, v: u8, sem_key: &str) -> InputVersion {
    let f = files(v);
    InputVersion {
        snapshot_id: snapshot_of(&f).unwrap(),
        files: f,
        project_sem: digest(text_of(&r.doc, sem_key)),
        blocking: false,
    }
}

fn binding(r: &ResultInput, from: u8) -> Binding {
    Binding {
        rules: None,
        limits: None,
        tool_version: "0.0.0-test".to_owned(),
        tool_versions: lp_ir::ToolVersions::current("2026.12.1", "attr/1"),
        catalogue_version: "2026.12.1".to_owned(),
        catalogue_hash: sha256(b"catalogue"),
        mode: "ci+refine".to_owned(),
        kills: false,
        old: version(r, from, "old_project_sem"),
        new: version(r, from + 1, "new_project_sem"),
        register_sha256: sha256(REGISTER),
        register_hash: digest(text_of(&r.doc, "register_hash")),
        hints_sha256: None,
        diff_hash: digest(text_of(r.impact(), "diff_hash")),
        impact_schema: IMPACT_SCHEMA.to_owned(),
        impact_sha256: r.impact_sha256,
        impact_hash: r.impact_hash,
        functions: vec![FunctionVerdict {
            id: "SF-1".to_owned(),
            verdict: "affected".to_owned(),
        }],
        unresolved_calls: 0,
        vendor_compare: None,
    }
}

pub(crate) fn record(from: u8, decision: DecisionKind, signer: &dyn Signer) -> Vec<u8> {
    let r = ResultInput::parse(RESULT).unwrap();
    ChangeRecord {
        binding: binding(&r, from),
        decision: Decision {
            reviewer: "p-reviewer-01".to_owned(),
            decision,
            reason: "Evidence path checked; VT-01 planned.".to_owned(),
            at: "2026-12-16T10:00:00Z".to_owned(),
        },
    }
    .sign(signer)
    .unwrap()
}

pub(crate) fn approval(record_bytes: &[u8], signer: &dyn Signer) -> Vec<u8> {
    let (_, rec) = verify_record(record_bytes, &signer.public_key());
    let rec = rec.unwrap();
    Approval {
        dispositions: None,
        record_sha256: sha256(record_bytes),
        record_hash: rec.binding.record_hash(),
        reviewer: Reviewer {
            id: rec.decision.reviewer.clone(),
            display_name: Some("Erika Muster".to_owned()),
            role: "safety-approver".to_owned(),
        },
        reauthentication: "password".to_owned(),
        policy_id: "lp.four-eyes.default".to_owned(),
        policy_version: 1,
        reason: rec.decision.reason.clone(),
        at: rec.decision.at.clone(),
        audit_anchor: None,
    }
    .sign(signer)
    .unwrap()
}

pub(crate) fn tests_for(record_bytes: &[u8], key: &PublicKey) -> TestRecord {
    let (_, rec) = verify_record(record_bytes, key);
    TestRecord {
        schema: model::TEST_RECORD_SCHEMA.to_owned(),
        record_hash: rec.unwrap().binding.record_hash().to_hex(),
        recorded_at: "2026-12-16T14:00:00Z".to_owned(),
        recorded_by: Person {
            id: "p-tester-03".to_owned(),
            role: "safety-reviewer".to_owned(),
            name: None,
        },
        acceptance_confirmed: true,
        tests: vec![TestEntry {
            test_id: "VT-01".to_owned(),
            outcome: TestOutcome::Passed,
            reference: "Test report TR-2026-118, page 4".to_owned(),
            note: String::new(),
        }],
    }
}

pub(crate) fn release() -> ReleaseDef {
    ReleaseDef {
        release_id: "r-2026-12".to_owned(),
        label: "Line 4 safety program 2.3".to_owned(),
        project_id: "1".to_owned(),
        project_name: "Line 4".to_owned(),
        manufacturer: "Example Maschinenbau GmbH".to_owned(),
        machine_type: "Press P-400".to_owned(),
        language: "en".to_owned(),
        released_at: "2026-12-16T15:00:00Z".to_owned(),
        released_by: Person {
            id: "p-release-04".to_owned(),
            role: "release-manager".to_owned(),
            name: Some("Max Beispiel".to_owned()),
        },
        export_method: "user-export".to_owned(),
        engineering_tool: Some("TIA Portal V21".to_owned()),
        signatures: vec![VendorSignature {
            name: "collective F-signature".to_owned(),
            value: "0x3C4F9A21".to_owned(),
            source: "safety printout 2026-12-16, page 3".to_owned(),
            confirmed_by: "p-release-04".to_owned(),
            confirmed_at: "2026-12-16T14:30:00Z".to_owned(),
        }],
        printout_sha256: Some(sha256(b"printout").to_hex()),
        identification: vec![IdentItem {
            name: "Main".to_owned(),
            kind: "program".to_owned(),
            version: "2.3".to_owned(),
            signature: Some("0x3C4F9A21".to_owned()),
            file: Some("main.scl".to_owned()),
        }],
        components: vec![Component {
            name: "CPU 1516F-3 PN/DP firmware".to_owned(),
            kind: "firmware".to_owned(),
            version: "V3.1".to_owned(),
            supplier: Some("Siemens".to_owned()),
            sha256: None,
        }],
        previous: None,
        audit_anchor: Some(AuditRef {
            seq: 42,
            entry_hash: sha256(b"audit entry").to_hex(),
        }),
        retention_years: 10,
    }
}

/// The server review history of change 2 (names as the server resolves them).
pub(crate) fn review_history() -> Workflow {
    Workflow {
        title: "Negated enable contact".to_owned(),
        status: "approved".to_owned(),
        author: "Anna Autor (p-author-02)".to_owned(),
        created_at: "2026-12-16T09:00:00Z".to_owned(),
        history: vec![
            lp_report::HistoryStep {
                at: "2026-12-16T09:00:00Z".to_owned(),
                actor: "Anna Autor (p-author-02)".to_owned(),
                action: "created".to_owned(),
                role: None,
                status: "draft".to_owned(),
                reason: None,
            },
            lp_report::HistoryStep {
                at: "2026-12-16T10:00:00Z".to_owned(),
                actor: "Erika Muster (p-reviewer-01)".to_owned(),
                action: "approve".to_owned(),
                role: Some("safety-approver".to_owned()),
                status: "approved".to_owned(),
                reason: Some("Evidence path checked; VT-01 planned.".to_owned()),
            },
        ],
        approval: None,
    }
}

/// Two changes: the first recorded with the CLI (record decision approved, pack key), the
/// second on a server (server key, signed approval).
pub(crate) fn input() -> PackInput {
    let pk = pack_signer();
    let sk = server_signer();
    let r1 = record(0, DecisionKind::Approved, &pk);
    let r2 = record(1, DecisionKind::Approved, &sk);
    let a2 = approval(&r2, &sk);
    let t1 = tests_for(&r1, &pk.public_key());
    let t2 = tests_for(&r2, &sk.public_key());
    PackInput {
        release: release(),
        changes: vec![
            ChangeInput {
                id: "1".to_owned(),
                title: "Guard interlock: OR instead of AND".to_owned(),
                record: r1,
                approval: None,
                result: RESULT.to_vec(),
                tests: Some(t1),
                workflow: None,
            },
            ChangeInput {
                id: "2".to_owned(),
                title: "Negated enable contact".to_owned(),
                record: r2,
                approval: Some(a2),
                result: RESULT.to_vec(),
                tests: Some(t2),
                workflow: Some(review_history()),
            },
        ],
        register: Some(REGISTER.to_vec()),
        serial_events: vec![SerialEvent {
            seq: 1,
            serials: vec!["P400-0098".to_owned(), "P400-0099".to_owned()],
            spec: "P400-0098..P400-0099".to_owned(),
            release_id: "r-2026-12".to_owned(),
            date: "2026-12-17".to_owned(),
            at: "2026-12-16T15:05:00Z".to_owned(),
            by: Person {
                id: "p-release-04".to_owned(),
                role: "release-manager".to_owned(),
                name: None,
            },
            reason: None,
        }],
        logic: vec![
            LogicFile {
                origin: "main.scl".to_owned(),
                kind: LogicKind::Source,
                bytes: b"FUNCTION_BLOCK \"Main\"\n// v2\nEND_FUNCTION_BLOCK\n".to_vec(),
            },
            LogicFile {
                origin: "M2_Lad network 2".to_owned(),
                kind: LogicKind::Svg,
                bytes: b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec(),
            },
        ],
        logic_source: LogicSource::CliRendered,
        record_keys: vec![sk.public_key()],
        tool: "0.0.0-test".to_owned(),
    }
}

pub(crate) fn built() -> Pack {
    build_pack(&input(), &pack_signer()).unwrap()
}

#[test]
fn pack_has_every_element_and_verifies_offline() {
    let p = built();
    let (v, m) = verify_pack(&p.files, &pack_signer().public_key());
    assert!(v.passed(), "{}", v.render_text());
    let m = m.unwrap();
    for (id, _) in ELEMENTS {
        assert!(m.files.iter().any(|f| f.element == id), "{id}");
    }
    // Both signed records and the approval are verified inside the pack.
    let names: Vec<&str> = v.checks.iter().map(|c| c.name.as_str()).collect();
    assert!(names.contains(&"EP-05 changes/1.record.dsse.json (signed record)"));
    assert!(names.contains(&"EP-05 changes/2.record.dsse.json (signed record)"));
    assert!(names.contains(&"EP-10 changes/2.approval.dsse.json (signed approval)"));
    assert!(p.pack_id.starts_with("lp-pack-"));
    assert_eq!(p.release_id, "r-2026-12");
    // Every file the manifest lists is present, and nothing else.
    let listed: Vec<&str> = m.files.iter().map(|f| f.path.as_str()).collect();
    let present: Vec<&str> = p
        .files
        .keys()
        .map(String::as_str)
        .filter(|k| *k != MANIFEST_JSON && *k != MANIFEST_DSSE)
        .collect();
    assert_eq!(listed, present);
}

#[test]
fn pack_is_deterministic_and_the_archive_round_trips() {
    let a = built();
    let b = built();
    assert_eq!(a, b);
    let ta = a.to_tar().unwrap();
    assert_eq!(ta, b.to_tar().unwrap());
    let (top, files) = tar::read_tar(&ta).unwrap();
    assert_eq!(top, a.pack_id);
    assert_eq!(files, a.files);
    // The archive time is the release time, not the clock.
    assert_eq!(a.mtime, tar::epoch_seconds("2026-12-16T15:00:00Z"));
}

#[test]
fn every_input_change_changes_the_pack_id() {
    let base = built().pack_id;
    let mut i = input();
    i.release.label.push('x');
    assert_ne!(build_pack(&i, &pack_signer()).unwrap().pack_id, base);
    let mut i = input();
    i.logic[0].bytes.push(b'\n');
    assert_ne!(build_pack(&i, &pack_signer()).unwrap().pack_id, base);
    let mut i = input();
    i.serial_events[0].date = "2026-12-18".to_owned();
    assert_ne!(build_pack(&i, &pack_signer()).unwrap().pack_id, base);
}

/// The review history enters the pack id as the SHA-256 of its canonical JSON
/// (`logicproof.review-history/1`, PK-04), not of a Rust `Debug` form.
const REVIEW_HISTORY_CANONICAL: &str = concat!(
    r#"{"approval":null,"author":"Anna Autor (p-author-02)","created_at":"2026-12-16T09:00:00Z","#,
    r#""history":[{"action":"created","actor":"Anna Autor (p-author-02)","at":"2026-12-16T09:00:00Z","reason":null,"role":null,"status":"draft"},"#,
    r#"{"action":"approve","actor":"Erika Muster (p-reviewer-01)","at":"2026-12-16T10:00:00Z","reason":"Evidence path checked; VT-01 planned.","role":"safety-approver","status":"approved"}],"#,
    r#""schema":"logicproof.review-history/1","status":"approved","title":"Negated enable contact"}"#
);

#[test]
fn review_history_is_hashed_in_canonical_form() {
    let i = input();
    let events = serials::events_for_release(&i.serial_events, &i.release.release_id);
    let v: serde_json::Value =
        serde_json::from_slice(&to_canonical_bytes(&pack_input_value(&i, &events))).unwrap();
    assert_eq!(v["schema"], "logicproof.release-pack-input/2");
    assert_eq!(v["changes"][0]["workflow_sha256"], serde_json::Value::Null);
    assert_eq!(
        v["changes"][1]["workflow_sha256"],
        sha256(REVIEW_HISTORY_CANONICAL.as_bytes()).to_hex()
    );
    // The same form with an approval: every field, absent optional fields as null.
    let mut w = review_history();
    w.approval = Some(lp_report::ServerApproval {
        approver: "Erika Muster (p-reviewer-01)".to_owned(),
        role: "safety-approver".to_owned(),
        at: "2026-12-16T10:00:00Z".to_owned(),
        reason: "Evidence path checked; VT-01 planned.".to_owned(),
        record_hash: "ab".repeat(32),
        key_id: "k1".to_owned(),
        policy: "lp.four-eyes.default@1".to_owned(),
        approval_sha256: None,
    });
    let text = String::from_utf8(to_canonical_bytes(&review_history_value(&w))).unwrap();
    assert!(
        text.starts_with(&format!(
            r#"{{"approval":{{"approval_sha256":null,"approver":"Erika Muster (p-reviewer-01)","at":"2026-12-16T10:00:00Z","key_id":"k1","policy":"lp.four-eyes.default@1","reason":"Evidence path checked; VT-01 planned.","record_hash":"{}","role":"safety-approver"}},"author""#,
            "ab".repeat(32)
        )),
        "{text}"
    );
    // Any change of the history changes the pack id.
    let base = built().pack_id;
    let mut i = input();
    if let Some(w) = i.changes[1].workflow.as_mut() {
        w.history[1].reason = Some("Evidence path checked again.".to_owned());
    }
    assert_ne!(build_pack(&i, &pack_signer()).unwrap().pack_id, base);
}

#[test]
fn german_pack_uses_german_pages() {
    let mut i = input();
    i.release.language = "de".to_owned();
    let p = build_pack(&i, &pack_signer()).unwrap();
    let cover = String::from_utf8(p.files["elements/EP-01-cover.de.html"].clone()).unwrap();
    assert!(cover.contains("<html lang=\"de\">"));
    assert!(cover.contains("Nachweispaket"));
    assert!(cover.contains("PDF-Ausgabe ist in dieser Version nicht verfügbar"));
    assert!(p.files.contains_key("changes/1.report.de.html"));
}

#[test]
fn pages_are_self_contained_and_say_pdf_is_not_available() {
    let p = built();
    let mut pages = 0;
    for (path, b) in &p.files {
        if !std::path::Path::new(path)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("html"))
        {
            continue;
        }
        pages += 1;
        let h = String::from_utf8(b.clone()).unwrap();
        assert!(!h.contains("<script"), "{path}");
        assert!(
            !h.contains("http://") && !h.contains("https://")
                || path.contains("annex")
                || path.starts_with("changes/"),
            "{path}"
        );
        assert!(!h.contains("src=\"http"), "{path}");
        assert!(!h.contains("[pack-"), "{path}: message missing");
        for banned in ["certif", "guarantee", "compliant"] {
            assert!(
                !h.to_lowercase().contains(banned)
                    || path.contains("annex")
                    || path.starts_with("changes/"),
                "{path}: {banned}"
            );
        }
    }
    assert!(pages >= 12);
    let cover = String::from_utf8(p.files["elements/EP-01-cover.en.html"].clone()).unwrap();
    assert!(cover.contains("PDF output is not available in this version"));
    let header = &p.files[elements::HEADER_PATH];
    let h: serde_json::Value = serde_json::from_slice(header).unwrap();
    assert_eq!(h["pdf"]["available"], serde_json::Value::Bool(false));
}

#[test]
fn identification_and_sbom_carry_the_export_hash() {
    let p = built();
    let main_hash = sha256(b"main v2").to_hex();
    let ident: serde_json::Value =
        serde_json::from_slice(&p.files["elements/EP-11-identification.json"]).unwrap();
    assert_eq!(ident["items"][0]["sha256"], main_hash.as_str());
    assert_eq!(
        ident["items"][0]["signature_confirmation"],
        "human-confirmed"
    );
    let bom: serde_json::Value =
        serde_json::from_slice(&p.files["elements/EP-11-sbom.cdx.json"]).unwrap();
    assert_eq!(bom["specVersion"], "1.6");
    assert_eq!(
        bom["components"][0]["hashes"][0]["content"],
        main_hash.as_str()
    );
    assert!(bom.get("serialNumber").is_none());
    let txt = String::from_utf8(p.files["elements/EP-11-identification.en.txt"].clone()).unwrap();
    assert!(txt.contains(&main_hash));
    assert!(txt.contains("0x3C4F9A21"));
}

#[test]
fn verify_md_and_sums_cover_the_files() {
    let p = built();
    let sums = String::from_utf8(p.files["SHA256SUMS"].clone()).unwrap();
    for (path, b) in &p.files {
        if [MANIFEST_JSON, MANIFEST_DSSE, "SHA256SUMS"].contains(&path.as_str()) {
            continue;
        }
        assert!(sums.contains(&format!("{}  {path}\n", sha256(b))), "{path}");
    }
    let md = String::from_utf8(p.files["VERIFY.md"].clone()).unwrap();
    assert!(md.contains("logicproof verify-pack --pubkey"));
}

#[test]
fn previous_release_is_read_back_from_a_pack() {
    let p = built();
    let prev = previous_of(&p.files, &pack_signer().public_key()).unwrap();
    assert_eq!(prev.pack_id, p.pack_id);
    assert_eq!(prev.manifest_sha256, p.manifest_sha256().to_hex());
    let r = ResultInput::parse(RESULT).unwrap();
    assert_eq!(
        prev.final_snapshot,
        snapshot_of(&files(2)).unwrap().to_hex()
    );
    assert_eq!(prev.signatures.len(), 1);
    let _ = r;
    // A following release must start where this one ended.
    let pk = pack_signer();
    let mut next = input();
    next.release.release_id = "r-2027-01".to_owned();
    next.release.previous = Some(prev.clone());
    next.changes.truncate(1);
    match build_pack(&next, &pk) {
        Err(PackError::Preconditions(m)) => {
            assert!(
                m.iter()
                    .any(|x| x.contains("is not the final version of the previous release")),
                "{m:?}"
            );
        }
        other => panic!("{other:?}"),
    }
    let r3 = record(2, DecisionKind::Approved, &pk);
    next.changes[0].tests = Some(tests_for(&r3, &pk.public_key()));
    next.changes[0].record = r3;
    next.release.identification[0].file = Some("main.scl".to_owned());
    let p2 = build_pack(&next, &pk).unwrap();
    let base: serde_json::Value =
        serde_json::from_slice(&p2.files["elements/EP-03-baseline.json"]).unwrap();
    assert_eq!(base["previous_pack_id"], p.pack_id.as_str());
    // A tampered previous pack is refused.
    let mut bad = p.files.clone();
    bad.get_mut(elements::HEADER_PATH).unwrap().push(b' ');
    assert!(previous_of(&bad, &pk.public_key()).is_err());
}

fn missing(i: &PackInput) -> Vec<String> {
    match build_pack(i, &pack_signer()) {
        Err(PackError::Preconditions(m)) => {
            assert_eq!(m, preconditions(i, &pack_signer().public_key()));
            m
        }
        other => panic!("expected refused preconditions, got {other:?}"),
    }
}

#[test]
fn release_is_refused_with_the_list_of_missing_items() {
    // No tests recorded for change 1, a failed test on change 2, no vendor signature, no
    // identification, no logic: every item is listed at once.
    let mut i = input();
    i.changes[0].tests = None;
    i.changes[1].tests.as_mut().unwrap().tests[0].outcome = TestOutcome::Failed;
    i.release.signatures.clear();
    i.release.identification.clear();
    i.logic.clear();
    let m = missing(&i);
    assert!(
        m.iter()
            .any(|x| x.starts_with("change 1: no recorded tests")),
        "{m:?}"
    );
    assert!(
        m.iter()
            .any(|x| x.starts_with("change 2: test VT-01 is recorded as failed")),
        "{m:?}"
    );
    assert!(
        m.iter().any(|x| x.starts_with("no final vendor signature")),
        "{m:?}"
    );
    assert!(
        m.iter()
            .any(|x| x.contains("identification manifest lists no")),
        "{m:?}"
    );
    assert!(
        m.iter()
            .any(|x| x.contains("programming-logic archive is empty")),
        "{m:?}"
    );
}

#[test]
fn each_precondition_is_checked() {
    // A change without an approval whose record is not "approved".
    let mut i = input();
    let pk = pack_signer();
    let r = record(0, DecisionKind::NeedsAnalysis, &pk);
    i.changes[0].tests = Some(tests_for(&r, &pk.public_key()));
    i.changes[0].record = r;
    assert!(
        missing(&i)
            .iter()
            .any(|x| x.starts_with("change 1: no approved record"))
    );
    // A suggested test without an entry.
    let mut i = input();
    i.changes[0].tests.as_mut().unwrap().tests[0].test_id = "VT-99".to_owned();
    assert!(
        missing(&i)
            .iter()
            .any(|x| x.contains("suggested test VT-01 has no recorded result"))
    );
    // Not run without a reason.
    let mut i = input();
    i.changes[0].tests.as_mut().unwrap().tests[0].outcome = TestOutcome::NotRun;
    assert!(
        missing(&i)
            .iter()
            .any(|x| x.contains("not run needs a note"))
    );
    // Not run with a reason is accepted.
    let mut i = input();
    let t = &mut i.changes[0].tests.as_mut().unwrap().tests[0];
    t.outcome = TestOutcome::NotRun;
    t.note = "Covered by VT-01 of change 2 on the same machine.".to_owned();
    assert!(build_pack(&i, &pack_signer()).is_ok());
    // Acceptance steps not confirmed.
    let mut i = input();
    i.changes[0].tests.as_mut().unwrap().acceptance_confirmed = false;
    assert!(missing(&i).iter().any(|x| x.contains("acceptance steps")));
    // Tests recorded for another record.
    let mut i = input();
    i.changes[0].tests.as_mut().unwrap().record_hash = sha256(b"other").to_hex();
    assert!(
        missing(&i)
            .iter()
            .any(|x| x.contains("recorded tests belong to record"))
    );
    // A record signed with an untrusted key.
    let mut i = input();
    i.record_keys.clear();
    let m = missing(&i);
    assert!(
        m.iter()
            .any(|x| x.starts_with("change 2: the change record is not signed by a trusted key")),
        "{m:?}"
    );
    // A tampered approval.
    let mut i = input();
    let a = i.changes[1].approval.as_mut().unwrap();
    let n = a.len() / 2;
    a[n] ^= 1;
    assert!(
        missing(&i)
            .iter()
            .any(|x| x.starts_with("change 2: the approval"))
    );
    // A broken chain: change order swapped.
    let mut i = input();
    i.changes.swap(0, 1);
    assert!(
        missing(&i)
            .iter()
            .any(|x| x.contains("do not form one chain"))
    );
    // The register given is not the one analysed.
    let mut i = input();
    i.register = Some(b"{}".to_vec());
    assert!(
        missing(&i)
            .iter()
            .any(|x| x.contains("not the one the last change was analysed with"))
    );
    // An identification entry naming a file that is not in the final version.
    let mut i = input();
    i.release.identification[0].file = Some("other.scl".to_owned());
    assert!(
        missing(&i)
            .iter()
            .any(|x| x.contains("is not part of the final version"))
    );
    // A result that does not belong to the record.
    let mut i = input();
    i.changes[0].result = br#"{"impact":{}}"#.to_vec();
    assert!(
        missing(&i)
            .iter()
            .any(|x| x.starts_with("change 1: the analysis result"))
    );
    // No change at all.
    let mut i = input();
    i.changes.clear();
    assert!(missing(&i).iter().any(|x| x.starts_with("no change")));
}

#[test]
fn malformed_input_is_invalid() {
    let mut i = input();
    i.release.retention_years = 3;
    i.changes[1].id = "1".to_owned();
    i.serial_events[0].serials.reverse();
    match build_pack(&i, &pack_signer()) {
        Err(PackError::Invalid(p)) => {
            assert!(p.iter().any(|x| x.contains("retention_years 3")), "{p:?}");
            assert!(p.iter().any(|x| x.contains("listed twice")), "{p:?}");
            assert!(p.iter().any(|x| x.contains("sorted and unique")), "{p:?}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn manifest_lists_kinds_and_change_ids() {
    let p = built();
    let m = PackManifest::parse(&p.files[MANIFEST_JSON]).unwrap();
    let by_path: BTreeMap<&str, &lp_evidence::pack::PackFile> =
        m.files.iter().map(|f| (f.path.as_str(), f)).collect();
    assert_eq!(by_path["changes/2.approval.dsse.json"].kind, "approval");
    assert_eq!(
        by_path["changes/2.approval.dsse.json"].change.as_deref(),
        Some("2")
    );
    assert_eq!(
        by_path["elements/EP-11-sbom.cdx.json"].media_type,
        "application/vnd.cyclonedx+json"
    );
    assert_eq!(by_path["logic/0001-main.scl"].kind, "source");
    assert_eq!(by_path["logic/0002-M2_Lad_network_2.svg"].kind, "svg");
    assert_eq!(by_path["VERIFY.md"].element, "pack");
    assert!(by_path.keys().any(|k| k.starts_with("keys/")));
}

const CDX_CHECK: &str = r#"
import json, sys
from jsonschema import Draft7Validator
from referencing import Registry, Resource
d = sys.argv[1]
def load(n):
    with open(d + "/" + n, encoding="utf-8") as f:
        return json.load(f)
reg = Registry().with_resources([
    ("http://cyclonedx.org/schema/" + n, Resource.from_contents(load(n)))
    for n in ("spdx.schema.json", "jsf-0.82.schema.json")
])
v = Draft7Validator(load("bom-1.6.schema.json"), registry=reg)
errs = sorted(v.iter_errors(json.load(sys.stdin)), key=lambda e: list(e.path))
for e in errs:
    print(list(e.path), e.message)
sys.exit(1 if errs else 0)
"#;

#[test]
fn sbom_validates_against_cyclonedx_1_6() {
    use std::io::Write as _;
    use std::process::{Command, Stdio};
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../schemas/cyclonedx/1.6");
    let probe = Command::new("python3")
        .args(["-I", "-c", "import jsonschema, referencing"])
        .output();
    if !probe.is_ok_and(|o| o.status.success()) {
        jsonschema_missing();
        return;
    }
    let mut i = input();
    // Exercise every component kind and optional field.
    i.release.components.push(Component {
        name: "Safety library".to_owned(),
        kind: "library".to_owned(),
        version: "1.0".to_owned(),
        supplier: None,
        sha256: Some(sha256(b"lib").to_hex()),
    });
    i.release.identification.push(IdentItem {
        name: "F_Main".to_owned(),
        kind: "block".to_owned(),
        version: "1".to_owned(),
        signature: None,
        file: None,
    });
    let p = build_pack(&i, &pack_signer()).unwrap();
    let bom = &p.files["elements/EP-11-sbom.cdx.json"];
    let mut child = Command::new("python3")
        .args(["-I", "-c", CDX_CHECK, dir])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(bom).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

/// Golden pack: the pack id and a hash over the files lp-pack writes itself (the change impact
/// records come from lp-report, which has its own golden tests; the manifest, its statement
/// and SHA256SUMS depend on them). A change here means the pack layout or content changed:
/// review the files, then update the values (and the schema of the element that changed).
#[test]
fn golden_pack() {
    let p = built();
    let own: Vec<String> = p
        .files
        .iter()
        .filter(|(k, _)| {
            !k.contains(".report.")
                && ![MANIFEST_JSON, MANIFEST_DSSE, "SHA256SUMS"].contains(&k.as_str())
        })
        .map(|(k, v)| format!("{}  {k}\n", sha256(v)))
        .collect();
    assert_eq!(
        (p.pack_id.as_str(), sha256(own.concat().as_bytes()).to_hex()),
        (GOLDEN_PACK_ID, GOLDEN_OWN_SHA256.to_owned()),
        "{}",
        own.concat()
    );
}

// Re-pinned for `lp-analysis/5` (ADR-0054), `lp-analysis/6` (ADR-0057), `lp-analysis/7`
// (ADR-0058) and `lp-analysis/8` (ADR-0061): the records bind the tool versions.
const GOLDEN_PACK_ID: &str = "lp-pack-e7760561d540b8fcc92f";
const GOLDEN_OWN_SHA256: &str = "45eb4ce5d0d31f8ff1f64cc3d5495b43ef20e891042dfb5d49cdb0a8803fc52c";

/// Packs that cover the variants of every element: the golden pack (first release, CLI
/// drawings, English); a following release (EP-03 names the previous pack); a German server
/// pack without optional entries (no serials, components, tool name, printout or log anchor;
/// a test not run, with its note); a server pack with drawings (ADR-0047).
pub(crate) fn variant_packs() -> Vec<(&'static str, Pack)> {
    let pk = pack_signer();
    let first = built();
    let mut next = input();
    next.release.release_id = "r-2027-01".to_owned();
    next.release.previous = Some(previous_of(&first.files, &pk.public_key()).unwrap());
    next.changes.truncate(1);
    let r3 = record(2, DecisionKind::Approved, &pk);
    next.changes[0].tests = Some(tests_for(&r3, &pk.public_key()));
    next.changes[0].record = r3;
    let second = build_pack(&next, &pk).unwrap();
    let mut de = input();
    de.release.language = "de".to_owned();
    de.release.engineering_tool = None;
    de.release.printout_sha256 = None;
    de.release.components.clear();
    de.release.audit_anchor = None;
    de.serial_events.clear();
    de.logic_source = LogicSource::ServerExports;
    de.logic.retain(|l| l.kind == LogicKind::Source);
    de.logic[0].kind = LogicKind::Export;
    de.changes[1].workflow = None;
    if let Some(t) = de.changes[0].tests.as_mut() {
        t.tests[0].outcome = TestOutcome::NotRun;
        t.tests[0].note = "Covered by the factory acceptance test on 2026-12-15.".to_owned();
    }
    let third = build_pack(&de, &pk).unwrap();
    let mut rendered = input();
    rendered.logic_source = LogicSource::ServerRendered;
    let fourth = build_pack(&rendered, &pk).unwrap();
    vec![
        ("golden", first),
        ("next", second),
        ("de-server", third),
        ("server-rendered", fourth),
    ]
}

/// A server pack with drawings says so (EP-09, EP-17 and its page, EN and DE) and gets
/// another pack id than the same archive made by `logicproof pack` (ADR-0047).
#[test]
fn server_rendered_packs_name_their_source() {
    let pk = pack_signer();
    let cli = built();
    for (lang, want) in [
        ("en", "drawn from them in the separate analyzer process"),
        ("de", "aus dem getrennten Analyseprozess"),
    ] {
        let mut i = input();
        i.release.language = lang.to_owned();
        i.logic_source = LogicSource::ServerRendered;
        let p = build_pack(&i, &pk).unwrap();
        assert_ne!(p.pack_id, cli.pack_id);
        let ep17: serde_json::Value =
            serde_json::from_slice(&p.files["elements/EP-17-logic-archive.json"]).unwrap();
        assert_eq!(ep17["source"], "server-rendered");
        assert!(
            ep17["files"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f["kind"] == "svg")
        );
        let ep09: serde_json::Value =
            serde_json::from_slice(&p.files["elements/EP-09-coverage.json"]).unwrap();
        assert_eq!(ep09["logic_source"], "server-rendered");
        let page =
            String::from_utf8_lossy(&p.files[&format!("elements/EP-17-logic-archive.{lang}.html")])
                .into_owned();
        assert!(page.contains(want), "{lang}");
        let (v, _) = verify_pack(&p.files, &pk.public_key());
        assert!(v.passed(), "{}", v.render_text());
    }
}

/// Validates JSON documents (stdin: a JSON object `{label: [schema file, document]}`) against
/// the draft 2020-12 schemas in the folder `argv[1]`; prints every error.
const ELEMENT_CHECK: &str = r#"
import json, sys
from jsonschema import Draft202012Validator
d = sys.argv[1]
docs = json.load(sys.stdin)
bad = 0
for label, (schema_file, doc) in sorted(docs.items()):
    with open(d + "/" + schema_file, encoding="utf-8") as f:
        schema = json.load(f)
    Draft202012Validator.check_schema(schema)
    for e in sorted(Draft202012Validator(schema).iter_errors(doc), key=lambda e: list(e.path)):
        bad += 1
        print(label, list(e.path), e.message[:300])
sys.exit(1 if bad else 0)
"#;

/// Without Python `jsonschema` the schema tests skip locally; CI sets
/// `LP_REQUIRE_JSONSCHEMA=1` (ADR-0037) so that a missing package fails instead of passing
/// silently.
#[allow(
    clippy::disallowed_methods,
    reason = "test-only switch set by CI; the crate itself reads no environment (ADR-0002)"
)]
fn jsonschema_missing() {
    assert!(
        std::env::var_os("LP_REQUIRE_JSONSCHEMA").is_none_or(|v| v != "1"),
        "LP_REQUIRE_JSONSCHEMA=1 but python3 cannot import jsonschema and referencing \
         (pip install -r tools/ci/requirements-jsonschema.txt)"
    );
    eprintln!("skipped: python3 with jsonschema is not installed");
}

fn python_jsonschema() -> bool {
    std::process::Command::new("python3")
        .args(["-I", "-c", "import jsonschema, referencing"])
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Runs [`ELEMENT_CHECK`]; `Err` with the printed errors.
fn check_elements(docs: &serde_json::Value) -> Result<(), String> {
    use std::io::Write as _;
    use std::process::{Command, Stdio};
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../schemas/evidence");
    let mut child = Command::new("python3")
        .args(["-I", "-c", ELEMENT_CHECK, dir])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(docs).unwrap())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stdout).into_owned())
    }
}

fn schema_index() -> BTreeMap<String, String> {
    let t = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../schemas/evidence/index.json"
    ))
    .unwrap();
    let v: serde_json::Value = serde_json::from_str(&t).unwrap();
    v["files"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned()))
        .collect()
}

/// Every JSON element file lp-pack writes has a published schema (`schemas/evidence/`), and
/// the element files of the golden pack and its variants validate against them. A changed
/// element must change its schema too. Skipped (with a message) without Python `jsonschema`.
#[test]
fn element_files_validate_against_published_schemas() {
    let index = schema_index();
    // Covered elsewhere (schemas/evidence/index.json says where).
    let elsewhere = [
        "elements/EP-04-register.source.json",
        "elements/EP-11-sbom.cdx.json",
    ];
    let mut docs = serde_json::Map::new();
    for (name, p) in variant_packs() {
        for (path, bytes) in &p.files {
            if !path.starts_with("elements/")
                || !std::path::Path::new(path)
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("json"))
                || elsewhere.contains(&path.as_str())
            {
                continue;
            }
            let schema = index
                .get(path)
                .unwrap_or_else(|| panic!("{path}: no schema in schemas/evidence/index.json"));
            let doc: serde_json::Value = serde_json::from_slice(bytes).unwrap();
            docs.insert(format!("{name}:{path}"), serde_json::json!([schema, doc]));
        }
    }
    assert_eq!(docs.len(), 4 * index.len(), "{:?}", docs.keys());
    if !python_jsonschema() {
        jsonschema_missing();
        return;
    }
    check_elements(&serde_json::Value::Object(docs.clone())).unwrap();
    // The schemas bite: a malformed hash, an unknown field, a missing field and a wrong
    // constant are each reported.
    let golden = |path: &str| docs[&format!("golden:{path}")].clone();
    let mut bad = serde_json::Map::new();
    let mut x = golden("elements/EP-02-inputs.json");
    x[1]["changes"][0]["record_sha256"] = "not-a-hash".into();
    bad.insert("hash".to_owned(), x);
    let mut x = golden("elements/EP-10-approvals.json");
    x[1]["changes"][0]["extra"] = true.into();
    bad.insert("extra".to_owned(), x);
    let mut x = golden("elements/EP-17-logic-archive.json");
    x[1].as_object_mut().unwrap().remove("files");
    bad.insert("missing".to_owned(), x);
    let mut x = golden("elements/EP-01-header.json");
    x[1]["pdf"]["available"] = true.into();
    bad.insert("const".to_owned(), x);
    let mut x = golden("elements/EP-03-baseline.json");
    x[1]["previous_pack_id"] = "lp-pack-0".into();
    bad.insert("baseline".to_owned(), x);
    for (label, doc) in bad {
        let one = serde_json::json!({ label.clone(): doc });
        assert!(check_elements(&one).is_err(), "{label} was not refused");
    }
}

/// The OpenSSL commands in the pack's `VERIFY.md` check the signature of the golden pack as
/// written, and refuse a changed byte, an added file and a wrong key. The commands are taken
/// from the generated `VERIFY.md` itself. Skipped (with the reason) when `sh`, `openssl` 3,
/// `jq`, `base64` or `sha256sum` is missing.
#[test]
fn verify_md_openssl_commands_check_the_signature() {
    use std::process::Command;
    if cfg!(windows) {
        // jq for Windows writes CR LF, so the last step (subject list against the files)
        // reports every file; the user guide sends Windows users to WSL.
        eprintln!("skipped: on Windows the VERIFY.md commands are run in WSL (release-pack.md)");
        return;
    }
    for (tool, arg) in [
        ("openssl", "version"),
        ("jq", "--version"),
        ("base64", "--version"),
        ("sha256sum", "--version"),
        ("sh", "-c true"),
    ] {
        let mut c = Command::new(tool);
        c.args(arg.split(' '));
        if !c.output().is_ok_and(|o| o.status.success()) {
            eprintln!("skipped: {tool} is not available");
            return;
        }
    }
    let v = Command::new("openssl").arg("version").output().unwrap();
    if String::from_utf8_lossy(&v.stdout).starts_with("OpenSSL 1.") {
        eprintln!("skipped: OpenSSL 1.x has no pkeyutl -rawin for Ed25519");
        return;
    }
    let p = built();
    let md = String::from_utf8(p.files["VERIFY.md"].clone()).unwrap();
    let start = md.find("```sh\n").expect("VERIFY.md has the OpenSSL block") + 6;
    let block = &md[start..start + md[start..].find("```").unwrap()];
    assert_eq!(block, elements::OPENSSL_CHECK);
    let root = std::env::temp_dir().join(format!(
        "lp-pack-openssl-{}-{}",
        std::process::id(),
        p.pack_id
    ));
    let _ = std::fs::remove_dir_all(&root);
    let write_pack = |files: &BTreeMap<String, Vec<u8>>| {
        let dir = root.join(&p.pack_id);
        let _ = std::fs::remove_dir_all(&dir);
        for (k, v) in files {
            let f = dir.join(k);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, v).unwrap();
        }
        dir
    };
    let good_key = root.join("pack.pub.pem");
    let other_key = root.join("other.pub.pem");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(&good_key, pack_signer().public_key().to_pem()).unwrap();
    std::fs::write(&other_key, server_signer().public_key().to_pem()).unwrap();
    let run = |dir: &std::path::Path, key: &std::path::Path| {
        let script = block.replacen(
            "KEY=/path/to/pack-public-key.pem",
            &format!("KEY='{}'", key.display()),
            1,
        );
        // The block's `mktemp -d` work folder goes under `root`, which is removed below.
        let out = Command::new("sh")
            .args(["-c", &format!("set -e\n{script}")])
            .current_dir(dir)
            .env("TMPDIR", &root)
            .output()
            .unwrap();
        (
            out.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
        )
    };
    let dir = write_pack(&p.files);
    let (ok, out) = run(&dir, &good_key);
    assert!(ok, "{out}");
    assert!(out.contains("Signature Verified Successfully"), "{out}");
    assert!(out.contains("manifest.json: OK"), "{out}");
    // A wrong key, a changed byte and an added file are each refused.
    let (ok, out) = run(&dir, &other_key);
    assert!(!ok, "wrong key accepted: {out}");
    let mut changed = p.files.clone();
    changed.get_mut("elements/EP-02-inputs.json").unwrap()[3] ^= 1;
    let (ok, out) = run(&write_pack(&changed), &good_key);
    assert!(
        !ok && out.contains("FAILED"),
        "changed byte accepted: {out}"
    );
    let mut added = p.files.clone();
    added.insert("extra.txt".to_owned(), b"not signed".to_vec());
    let (ok, out) = run(&write_pack(&added), &good_key);
    assert!(
        !ok && out.contains("extra.txt"),
        "added file accepted: {out}"
    );
    let _ = std::fs::remove_dir_all(&root);
}
