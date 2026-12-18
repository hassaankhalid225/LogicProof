#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;

use lp_canon::{HashKind, Value, hash_value, sha256, to_canonical_bytes};
use lp_evidence::{
    Approval, Binding, ChangeRecord, Decision, DecisionKind, FileSigner, FunctionVerdict,
    InputVersion, Reviewer, Signer, snapshot_of,
};
use lp_i18n::Lang;
use proptest::prelude::*;

use super::*;

const RESULT: &[u8] = include_bytes!("../tests/fixtures/result.json");

fn result() -> ResultInput {
    ResultInput::parse(RESULT).unwrap()
}

fn report() -> Report {
    Report::new("0.0.0-test", result())
}

fn set(v: &mut Value, path: &[&str], new: Value) {
    let Value::Object(o) = v else { panic!() };
    if path.len() == 1 {
        o.insert(path[0], new);
    } else {
        let mut inner = o.get(path[0]).unwrap().clone();
        set(&mut inner, &path[1..], new);
        o.insert(path[0], inner);
    }
}

/// Re-hashes a modified result document the way the pipeline does.
fn rehash(mut v: Value) -> Value {
    let imp = field(&v, "impact").unwrap().clone();
    let h = hash_value(HashKind::Analysis, &imp).to_hex();
    set(&mut v, &["impact_hash"], Value::from(h.clone()));
    if field(&v, "revalidation").is_some() {
        set(&mut v, &["revalidation", "impact_hash"], Value::from(h));
        let rv = field(&v, "revalidation").unwrap().clone();
        let rh = hash_value(HashKind::Analysis, &rv).to_hex();
        set(&mut v, &["revalidation_hash"], Value::from(rh));
    }
    v
}

fn signer() -> FileSigner {
    FileSigner::from_seed(&[7; 32])
}

fn binding_for(r: &ResultInput) -> Binding {
    let files = vec![("main.scl".to_owned(), sha256(b"x"))];
    let iv = |sem: &str| InputVersion {
        snapshot_id: snapshot_of(&files).unwrap(),
        files: files.clone(),
        project_sem: digest(sem),
        blocking: false,
    };
    Binding {
        rules: None,
        limits: None,
        tool_version: "0.0.0-test".to_owned(),
        tool_versions: lp_ir::ToolVersions::current("2026.12.1", "attr/1"),
        catalogue_version: "2026.12.1".to_owned(),
        catalogue_hash: sha256(b"catalogue"),
        mode: "ci+refine".to_owned(),
        kills: false,
        old: iv(text(&r.doc, "old_project_sem")),
        new: iv(text(&r.doc, "new_project_sem")),
        register_sha256: sha256(b"register"),
        register_hash: digest(text(&r.doc, "register_hash")),
        hints_sha256: None,
        diff_hash: digest(text(r.impact(), "diff_hash")),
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

fn digest(hex: &str) -> Sha256Digest {
    let mut b = [0_u8; 32];
    for (i, byte) in b.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap();
    }
    Sha256Digest::from_bytes(b)
}

fn record_bytes(r: &ResultInput) -> Vec<u8> {
    let rec = ChangeRecord {
        binding: binding_for(r),
        decision: Decision {
            reviewer: "p-reviewer-01".to_owned(),
            decision: DecisionKind::Approved,
            reason: "Evidence path checked; VT-01 planned.".to_owned(),
            at: "2026-12-16T10:00:00Z".to_owned(),
        },
    };
    rec.sign(&signer()).unwrap()
}

fn approval_bytes(rec: &RecordInput) -> Vec<u8> {
    Approval {
        dispositions: None,
        record_sha256: rec.file_sha256,
        record_hash: rec.record_hash,
        reviewer: Reviewer {
            id: "p-reviewer-01".to_owned(),
            display_name: None,
            role: "safety-approver".to_owned(),
        },
        reauthentication: "password".to_owned(),
        policy_id: "lp.four-eyes.default".to_owned(),
        policy_version: 1,
        reason: "Evidence path checked; VT-01 planned.".to_owned(),
        at: "2026-12-16T10:00:00Z".to_owned(),
        audit_anchor: None,
    }
    .sign(&signer())
    .unwrap()
}

fn full_report() -> Report {
    let r = result();
    let rb = record_bytes(&r);
    let key = signer().public_key();
    let rec = RecordInput::read(&rb, Some(&key)).unwrap();
    let ab = approval_bytes(&rec);
    let mut rep = Report::new("0.0.0-test", r).with_record(rec).unwrap();
    rep.add_approval(&ab, Some(&key)).unwrap();
    rep
}

fn html(r: &Report, lang: Lang) -> String {
    String::from_utf8(r.render(Format::Html, lang).unwrap()).unwrap()
}

/// The HTML loads nothing and runs nothing (RP-03): no script, no embedding or linking
/// element, no event-handler attribute, no reference out of the file. Citations are plain
/// text. Text content is escaped, so every `<` starts markup the report itself wrote.
pub(crate) fn assert_self_contained(h: &str) {
    let lower = h.to_lowercase();
    for bad in [
        "<script",
        "<link",
        "<iframe",
        "<object",
        "<embed",
        "<img",
        "<base",
        "<form",
        "@import",
        "url(",
        "javascript:",
        "xmlns",
    ] {
        assert!(!lower.contains(bad), "found {bad}");
    }
    for tag in lower.split('<').skip(1) {
        let tag = tag.split('>').next().unwrap_or("");
        for attr in tag.split_whitespace().skip(1) {
            let name = attr.split('=').next().unwrap_or("");
            assert!(!name.starts_with("on"), "event handler in <{tag}>");
            if matches!(name, "href" | "src" | "action" | "xlink:href" | "poster") {
                let val = attr[name.len()..].trim_start_matches(['=', '"']);
                assert!(val.starts_with('#'), "reference out of the file in <{tag}>");
            }
        }
    }
}

#[test]
fn reads_result_and_bare_impact() {
    let r = result();
    assert_eq!(r.kind, SourceKind::Result);
    assert_eq!(
        r.impact_hash.to_hex(),
        "3fa346e0a6323bba767d7a267817925c03d625d7d81eb66624f290d36c1db089"
    );
    let bare = to_canonical_bytes(r.impact());
    let b = ResultInput::parse(&bare).unwrap();
    assert_eq!(b.kind, SourceKind::Impact);
    assert_eq!(b.impact_hash, r.impact_hash);
    assert_eq!(b.impact_sha256, r.impact_sha256);
    assert_eq!(b.impact_sha256, sha256(&bare));
}

#[test]
fn refuses_inconsistent_or_unknown_input() {
    assert!(matches!(
        ResultInput::parse(b"[1"),
        Err(ReportError::Input(_))
    ));
    assert!(matches!(
        ResultInput::parse(b"{\"a\":1.5}"),
        Err(ReportError::Input(_))
    ));
    assert!(matches!(
        ResultInput::parse(b"{\"x\":1}"),
        Err(ReportError::Input(_))
    ));
    // A changed verdict without a new hash is refused, never shown.
    let mut v = result().doc;
    set(
        &mut v,
        &["impact", "summary", "affected"],
        Value::Int(lp_canon::Int::from(0_u8)),
    );
    let e = ResultInput::from_value(v, sha256(b"")).unwrap_err();
    assert!(matches!(e, ReportError::Inconsistent(_)), "{e}");
    // Unknown impact schema.
    let mut v = result().doc;
    set(
        &mut v,
        &["impact", "schema"],
        Value::from("logicproof.impact/9"),
    );
    assert!(ResultInput::from_value(v, sha256(b"")).is_err());
    // Revalidation scope of another impact report.
    let mut v = result().doc;
    set(&mut v, &["revalidation", "impact_hash"], Value::from("00"));
    let rv = field(&v, "revalidation").unwrap().clone();
    set(
        &mut v,
        &["revalidation_hash"],
        Value::from(hash_value(HashKind::Analysis, &rv).to_hex()),
    );
    assert!(matches!(
        ResultInput::from_value(v, sha256(b"")),
        Err(ReportError::Inconsistent(_))
    ));
}

#[test]
fn record_and_approval_are_checked_against_the_result() {
    let rep = full_report();
    let rec = rep.record.as_ref().unwrap();
    assert!(matches!(rec.signature, SigCheck::Verified(_)));
    assert_eq!(rep.approvals.len(), 1);
    // Without a key: read, marked as not checked.
    let rb = record_bytes(&rep.result);
    let r2 = RecordInput::read(&rb, None).unwrap();
    assert_eq!(r2.signature, SigCheck::NotChecked);
    // Wrong key: refused.
    let other = FileSigner::from_seed(&[9; 32]).public_key();
    assert!(matches!(
        RecordInput::read(&rb, Some(&other)),
        Err(ReportError::Signature(_))
    ));
    // Tampered record: refused even without a key.
    let mut bad = rb.clone();
    let i = bad.len() / 2;
    bad[i] ^= 1;
    assert!(RecordInput::read(&bad, None).is_err());
    // A record of a different result is refused.
    let mut v = result().doc;
    set(&mut v, &["impact", "mode"], Value::from("ci"));
    let other_result = ResultInput::from_value(rehash(v), sha256(b"")).unwrap();
    let e = Report::new("t", other_result)
        .with_record(r2.clone())
        .unwrap_err();
    assert!(matches!(e, ReportError::Inconsistent(_)), "{e}");
    // An approval of another record is refused; an approval without record too.
    let mut other_rec = r2;
    other_rec.file_sha256 = sha256(b"another file");
    let ab = approval_bytes(&other_rec);
    let mut rep2 = Report::new("t", result())
        .with_record(RecordInput::read(&rb, None).unwrap())
        .unwrap();
    assert!(matches!(
        rep2.add_approval(&ab, None),
        Err(ReportError::Inconsistent(_))
    ));
    let mut rep3 = report();
    assert!(rep3.add_approval(&ab, None).is_err());
}

#[test]
fn json_is_language_free_and_canonical() {
    let rep = full_report();
    let j = rep.render(Format::Json, Lang::En).unwrap();
    assert_eq!(j, rep.render(Format::Json, Lang::De).unwrap());
    assert!(lp_canon::is_canonical(&j).unwrap());
    let v = Value::from_json(&serde_json::from_slice(&j).unwrap()).unwrap();
    assert_eq!(text(&v, "schema"), REPORT_SCHEMA);
    assert_eq!(field(&v, "result"), Some(&rep.result.doc));
    assert_eq!(text(&v, "notice"), DISCLAIMER);
    // Optional sections are absent until present (no schema break when they arrive).
    assert!(field(&v, "rule_checks").is_none());
    assert!(field(&v, "dispositions").is_none());
    let rec = field(&v, "record").unwrap();
    assert_eq!(text(field(rec, "signature").unwrap(), "status"), "verified");
    assert_eq!(
        text(field(rec, "decision").unwrap(), "decision"),
        "approved"
    );
}

#[test]
fn language_never_changes_an_analysis_hash() {
    // RP-04: the analysis hashes and the report hash are computed before rendering and are
    // identical in every language; only the presentation differs.
    let rep = full_report();
    let en = html(&rep, Lang::En);
    let de = html(&rep, Lang::De);
    assert_ne!(en, de);
    let hashes = [
        rep.result.impact_hash.to_hex(),
        rep.result.impact_sha256.to_hex(),
        rep.report_sha256().to_hex(),
        text(rep.result.impact(), "diff_hash").to_owned(),
        text(&rep.result.doc, "revalidation_hash").to_owned(),
        rep.record.as_ref().unwrap().record_hash.to_hex(),
    ];
    for h in &hashes {
        assert!(en.contains(h.as_str()), "en lacks {h}");
        assert!(de.contains(h.as_str()), "de lacks {h}");
    }
    let impact_before = hash_value(HashKind::Analysis, rep.result.impact());
    for lang in Lang::ALL {
        let _ = rep.render(Format::Html, lang).unwrap();
        let _ = rep.views(lang).unwrap();
        assert_eq!(
            hash_value(HashKind::Analysis, rep.result.impact()),
            impact_before
        );
        assert_eq!(rep.report_sha256(), sha256(&rep.json_bytes()));
    }
    // SARIF has no language either.
    assert_eq!(
        rep.render(Format::Sarif, Lang::En).unwrap(),
        rep.render(Format::Sarif, Lang::De).unwrap()
    );
}

#[test]
fn html_is_self_contained_and_states_decision_support() {
    let rep = full_report();
    for lang in Lang::ALL {
        let h = html(&rep, lang);
        assert_self_contained(&h);
        assert!(h.starts_with("<!DOCTYPE html>\n<html lang=\""));
        assert!(h.contains(&format!("<html lang=\"{}\"", lang.as_str())));
        assert!(h.contains("Content-Security-Policy"));
        assert!(h.contains("@media print"));
        let c = lp_i18n::catalog().unwrap();
        for id in [
            "report-notice",
            "report-h-text",
            "report-sec-a",
            "report-sec-h",
        ] {
            assert!(
                h.contains(&lp_render::svg::escape(&c.text(lang, id))),
                "{id}"
            );
        }
        // Verdict as glyph and text (FR-051), quotes verbatim, versions and hashes.
        assert!(h.contains("\u{25b2}"));
        assert!(h.contains(&c.text(lang, "report-verdict-affected")));
        assert!(h.contains(regulation::SIEMENS_STEP_2));
        assert!(h.contains("lp-analysis/4"));
        assert!(h.contains(TEMPLATE_VERSION));
        assert!(h.contains("p-reviewer-01"));
        // The text diff marks without colour.
        assert!(h.contains("[-</span>AND<span class=\"mk\">-]"));
        assert!(h.contains("{+</span>OR<span class=\"mk\">+}"));
    }
}

#[test]
fn rendering_is_deterministic() {
    let a = full_report();
    let b = full_report();
    for f in [Format::Html, Format::Json, Format::Sarif] {
        for lang in Lang::ALL {
            assert_eq!(a.render(f, lang).unwrap(), b.render(f, lang).unwrap());
        }
    }
    assert_eq!(a.views(Lang::De).unwrap(), b.views(Lang::De).unwrap());
}

#[test]
fn pdf_is_reported_unavailable() {
    let e = report().render(Format::Pdf, Lang::En).unwrap_err();
    assert_eq!(e, ReportError::PdfUnavailable);
    let m = e.to_string();
    assert!(m.contains("ADR-0035") && m.contains("--format html"), "{m}");
    assert_eq!(Format::parse("pdf"), Some(Format::Pdf));
    assert_eq!(Format::parse("PDF"), None);
}

#[test]
fn sarif_uses_review_open_pass() {
    let mut v = result().doc;
    // Add an unknown and a not-affected function to the fixture.
    let f0 = list(field(&v, "impact").unwrap(), "functions")[0].clone();
    let mut fu = f0.clone();
    set(&mut fu, &["id"], Value::from("SF-2"));
    set(&mut fu, &["verdict"], Value::from("unknown"));
    let mut fn_ = f0.clone();
    set(&mut fn_, &["id"], Value::from("SF-3"));
    set(&mut fn_, &["verdict"], Value::from("not affected"));
    set(
        &mut v,
        &["impact", "functions"],
        Value::Array(vec![f0, fu, fn_]),
    );
    let r = Report::new(
        "t",
        ResultInput::from_value(rehash(v), sha256(b"")).unwrap(),
    );
    let s = r.render(Format::Sarif, Lang::En).unwrap();
    let j: serde_json::Value = serde_json::from_slice(&s).unwrap();
    assert_eq!(j["version"], "2.1.0");
    let run = &j["runs"][0];
    assert_eq!(run["tool"]["driver"]["name"], "LogicProof");
    let res = run["results"].as_array().unwrap();
    let kinds: Vec<&str> = res.iter().map(|r| r["kind"].as_str().unwrap()).collect();
    assert_eq!(&kinds[..3], ["review", "open", "pass"]);
    assert!(res.iter().all(|r| r.get("level").is_none()));
    assert!(res.iter().all(|r| r["kind"] != "fail"));
    assert_eq!(
        res[0]["locations"][0]["physicalLocation"]["artifactLocation"]["uri"],
        "main.scl"
    );
    assert_eq!(
        res[0]["locations"][0]["physicalLocation"]["region"]["startLine"],
        3
    );
    // Every result has a message text (§3.27.11).
    assert!(res.iter().all(|r| r["message"]["text"].is_string()));
}

#[test]
fn source_locations_and_uris() {
    assert_eq!(sarif::split_source("main.scl:3:3"), ("main.scl", Some(3)));
    assert_eq!(sarif::split_source("a/b.st:12"), ("a/b.st", Some(12)));
    assert_eq!(sarif::split_source("x.xml#UId28"), ("x.xml#UId28", None));
    assert_eq!(sarif::split_source("c:0"), ("c:0", None));
    assert_eq!(
        sarif::uri_path("Program blocks/Main ü.scl"),
        "Program%20blocks/Main%20%C3%BC.scl"
    );
}

#[test]
fn optional_sections_render_when_present() {
    let mut rep = report();
    rep.rule_checks = Some(vec![RuleCheck {
        rule: "R-01".into(),
        result: "fail".into(),
        subject: "SF-1".into(),
        text: "example".into(),
        version: 1,
        not_checked: Vec::new(),
        findings: Vec::new(),
    }]);
    rep.dispositions = Some(vec![Disposition {
        finding: "SF-1".into(),
        disposition: "agree".into(),
        by: "p-1".into(),
        at: "2026-12-16T10:00:00Z".into(),
        reason: "checked".into(),
        source: "verdict".into(),
        finding_kind: "affected".into(),
        role: "safety-reviewer".into(),
        subject: None,
        rule_finding: None,
    }]);
    rep.workflow = Some(Workflow {
        title: "Change <1>".into(),
        status: "approved".into(),
        author: "A (p-a)".into(),
        created_at: "2026-12-16T09:00:00Z".into(),
        history: vec![HistoryStep {
            at: "2026-12-16T09:00:00Z".into(),
            actor: "A (p-a)".into(),
            action: "created".into(),
            role: None,
            status: "draft".into(),
            reason: None,
        }],
        approval: None,
    });
    let h = html(&rep, Lang::En);
    assert!(h.contains("id=\"sec-rules\"") && h.contains("id=\"sec-disp\""));
    assert!(h.contains("Change &lt;1&gt;"));
    // An unknown status is shown as recorded, never as checked; an unknown rule keeps its id.
    assert!(h.contains("<code>fail</code>") && !h.contains("\u{2713} Checked"));
    assert!(h.contains("Rule R-01 (not known to this version of LogicProof)"));
    assert_self_contained(&h);
    let v = rep.to_value();
    assert!(field(&v, "rule_checks").is_some() && field(&v, "dispositions").is_some());
    assert!(field(&v, "workflow").is_some());
    assert!(!html(&report(), Lang::En).contains("id=\"sec-rules\""));
}

/// A rule report as `lp-rules` writes it (`logicproof.rules/1`): RC-01 not checked, RC-02
/// checked, RC-03 checked with one finding, RC-04 partly checked with one finding on a path.
fn rules_section() -> Value {
    let j = serde_json::json!({
        "schema": "logicproof.rules/1",
        "rule_set": {
            "id": "logicproof.safety-rules",
            "version": "2026.1",
            "content_hash": "a9d3febc910547bcb573793fec6d969e9188b781b85bc6afa58bdafe7c70613a"
        },
        "rules": [
            {"id": "RC-01", "version": 1, "name": "external-write-on-safety-path",
             "status": "not-checked",
             "reason": "no writability facts: give external_access in the hints file",
             "not_checked": ["\"HMI\".bypass", "\"HMI\".reset"]},
            {"id": "RC-02", "version": 1, "name": "bypass-written-in-standard-code",
             "status": "checked", "reason": "", "not_checked": []},
            {"id": "RC-03", "version": 1, "name": "safety-data-written-by-standard-code",
             "status": "checked", "reason": "", "not_checked": []},
            {"id": "RC-04", "version": 1, "name": "timer-preset-change-on-safety-path",
             "status": "partial", "reason": "a timer change has no node in the graph",
             "not_checked": ["T_Guard.PT"]}
        ],
        "findings": [
            {"id": "RF-7c851d3e81238956", "source": "rule", "rule": "RC-03", "rule_version": 1,
             "severity": "high", "blocking": true, "location": "\"SafeData\".release",
             "op": {"unit": "dev:cpu0/unit:::Main", "unit_name": "Main", "network": 1, "op": 0},
             "source_refs": ["main.scl:3:3"],
             "evidence": {"written": "F-DB member (ProgrammingLanguage F_DB)"},
             "message": "\"SafeData\".release is written by standard code (Main), outside the safety program"},
            {"id": "RF-0123456789abcdef", "source": "rule", "rule": "RC-04", "rule_version": 1,
             "severity": "medium", "blocking": true, "function": "SF-1", "location": "T_Delay.PT",
             "change": "52bb505458c598bf507e7d45fa01b484a493d80746911c8597e7015a1c1a3507",
             "path": {"hops": ["Op Main n1/op0", "Tag Q_SF1"], "widened": true},
             "source_refs": [],
             "evidence": {"new": "T#800MS", "old": "T#500MS"},
             "message": "a timer preset changed (T_Delay.PT) on a path to an output of SF-1; timing is outside the analysis model (ANALYSIS_SPEC a.9): check the response time"}
        ],
        "summary": {"blocking": 2, "findings": 2, "rules_not_fully_checked": 2}
    });
    Value::from_json(&j).unwrap()
}

fn rules_result() -> ResultInput {
    let mut v = result().doc;
    set(&mut v, &["impact", "rules"], rules_section());
    ResultInput::from_value(rehash(v), sha256(b"rules")).unwrap()
}

fn rule_finding_value(i: usize) -> Value {
    list(&rules_section(), "findings")[i].clone()
}

/// The rules fixture with a signed record (binding 3) and an approval/3 that binds an
/// accepted deviation on the RC-03 finding and a disposition of the SF-1 verdict.
fn rules_report() -> Report {
    let r = rules_result();
    let mut b = binding_for(&r);
    b.rules = Some(lp_evidence::RulesBinding {
        set_id: "logicproof.safety-rules".to_owned(),
        set_version: "2026.1".to_owned(),
        content_hash: digest("a9d3febc910547bcb573793fec6d969e9188b781b85bc6afa58bdafe7c70613a"),
        not_fully_checked: 2,
        findings: vec![
            lp_evidence::RuleFindingBinding {
                id: "RF-7c851d3e81238956".to_owned(),
                rule: "RC-03".to_owned(),
                blocking: true,
            },
            lp_evidence::RuleFindingBinding {
                id: "RF-0123456789abcdef".to_owned(),
                rule: "RC-04".to_owned(),
                blocking: true,
            },
        ],
    });
    let rb = ChangeRecord {
        binding: b,
        decision: Decision {
            reviewer: "p-reviewer-01".to_owned(),
            decision: DecisionKind::Approved,
            reason: "Evidence path checked; VT-01 planned.".to_owned(),
            at: "2026-12-16T10:00:00Z".to_owned(),
        },
    }
    .sign(&signer())
    .unwrap();
    let key = signer().public_key();
    let rec = RecordInput::read(&rb, Some(&key)).unwrap();
    let functions = list(r.impact(), "functions");
    let entry = |source: lp_evidence::FindingSource, v: &Value, kind: &str, disp: &str, j: &str| {
        lp_evidence::DispositionEntry {
            finding_id: lp_evidence::finding_id(source, v),
            source: source.as_str().to_owned(),
            finding_kind: kind.to_owned(),
            disposition: disp.to_owned(),
            justification: j.to_owned(),
            by: "p-author-01".to_owned(),
            role: "engineer".to_owned(),
            at: "2026-12-16T09:30:00Z".to_owned(),
        }
    };
    let mut ds = vec![
        entry(
            lp_evidence::FindingSource::Verdict,
            &functions[0],
            "affected",
            "confirmed",
            "",
        ),
        entry(
            lp_evidence::FindingSource::Rule,
            &rule_finding_value(0),
            "RC-03",
            "confirmed",
            "The release bit is set by the standard sequence by design; the F-program checks it.",
        ),
        entry(
            lp_evidence::FindingSource::Rule,
            &rule_finding_value(1),
            "RC-04",
            "not-relevant",
            "The delay only affects the indicator lamp, which is outside the safety function.",
        ),
    ];
    ds.sort();
    let ab = Approval {
        dispositions: Some(ds),
        record_sha256: rec.file_sha256,
        record_hash: rec.record_hash,
        reviewer: Reviewer {
            id: "p-reviewer-01".to_owned(),
            display_name: None,
            role: "safety-approver".to_owned(),
        },
        reauthentication: "password".to_owned(),
        policy_id: "lp.four-eyes.default".to_owned(),
        policy_version: 2,
        reason: "Evidence path checked; VT-01 planned.".to_owned(),
        at: "2026-12-16T10:00:00Z".to_owned(),
        audit_anchor: None,
    }
    .sign(&signer())
    .unwrap();
    let mut rep = Report::new("0.0.0-test", r).with_record(rec).unwrap();
    rep.add_approval(&ab, Some(&key)).unwrap();
    rep
}

#[test]
fn rule_checks_and_dispositions_come_from_the_result_and_the_approval() {
    let rep = rules_report();
    let rs = rep.rule_set.as_ref().unwrap();
    assert_eq!(
        (rs.id.as_str(), rs.version.as_str()),
        ("logicproof.safety-rules", "2026.1")
    );
    let rc = rep.rule_checks.as_ref().unwrap();
    assert_eq!(
        rc.iter()
            .map(|c| (c.rule.as_str(), c.result.as_str(), c.findings.len()))
            .collect::<Vec<_>>(),
        [
            ("RC-01", "not-checked", 0),
            ("RC-02", "checked", 0),
            ("RC-03", "checked", 1),
            ("RC-04", "partial", 1)
        ]
    );
    let f = &rc[2].findings[0];
    assert_eq!(
        f.finding_id,
        lp_evidence::finding_id(lp_evidence::FindingSource::Rule, &rule_finding_value(0))
    );
    assert_eq!(f.unit.as_deref(), Some("Main"));
    let ds = rep.dispositions.as_ref().unwrap();
    assert_eq!(ds.len(), 3);
    let rc03 = ds.iter().find(|d| d.finding_kind == "RC-03").unwrap();
    assert_eq!(rc03.rule_finding.as_deref(), Some("RF-7c851d3e81238956"));
    assert_eq!(rc03.subject.as_deref(), Some("\"SafeData\".release"));
    let verdict = ds.iter().find(|d| d.source == "verdict").unwrap();
    assert_eq!(
        (verdict.subject.as_deref(), verdict.rule_finding.as_deref()),
        (Some("SF-1"), None)
    );

    // JSON: the rule set, per-rule results referencing findings by id, the dispositions.
    let v = rep.to_value();
    assert_eq!(text(field(&v, "rule_set").unwrap(), "version"), "2026.1");
    let checks = list(&v, "rule_checks");
    assert_eq!(strings(&checks[2], "findings"), ["RF-7c851d3e81238956"]);
    assert_eq!(strings(&checks[0], "not_checked").len(), 2);
    assert_eq!(list(&v, "dispositions").len(), 3);

    for lang in Lang::ALL {
        let h = html(&rep, lang);
        assert_self_contained(&h);
        assert!(h.contains("id=\"rule-finding-1\"") && h.contains("id=\"rule-finding-2\""));
        assert!(h.contains("RF-7c851d3e81238956") && h.contains("<ol class=\"path\">"));
        // The engine's English message stays next to the localized one.
        assert!(h.contains("lang=\"en\">&quot;SafeData&quot;.release is written by standard code"));
    }
    let en = html(&rep, Lang::En);
    assert!(en.contains("\u{2717}</span> Not checked"));
    assert!(en.contains("\u{25d0}</span> Partly checked"));
    assert!(en.contains("2 rules were not fully checked"));
    assert!(en.contains("<strong>Accepted deviation</strong>"));
    assert!(en.contains("&quot;SafeData&quot;.release is written by standard code (Main), outside the safety program."));
    assert!(en.contains("\u{25b2}</span> High"));
    let de = html(&rep, Lang::De);
    assert!(de.contains("\u{2717}</span> Nicht geprüft"));
    assert!(de.contains("<strong>Akzeptierte Abweichung</strong>"));
    assert!(
        de.contains("&quot;SafeData&quot;.release wird vom Standardprogramm (Main) geschrieben")
    );
    // The JSON is the same for every language: the localized text is rendered after hashing.
    assert_eq!(
        rep.render(Format::Json, Lang::En).unwrap(),
        rep.render(Format::Json, Lang::De).unwrap()
    );

    // SARIF: one review result per finding (with its disposition), one open result per rule
    // that was not fully checked.
    let s: serde_json::Value =
        serde_json::from_slice(&rep.render(Format::Sarif, Lang::En).unwrap()).unwrap();
    let results = s["runs"][0]["results"].as_array().unwrap();
    let rule_results: Vec<_> = results
        .iter()
        .filter(|r| r["ruleId"].as_str().unwrap().starts_with("rule/"))
        .map(|r| (r["ruleId"].as_str().unwrap(), r["kind"].as_str().unwrap()))
        .collect();
    assert_eq!(
        rule_results,
        [
            ("rule/RC-01", "open"),
            ("rule/RC-03", "review"),
            ("rule/RC-04", "open"),
            ("rule/RC-04", "review")
        ]
    );
    let rc03 = results
        .iter()
        .find(|r| r["ruleId"] == "rule/RC-03")
        .unwrap();
    assert_eq!(rc03["properties"]["disposition"], "confirmed");
    assert_eq!(
        rc03["locations"][0]["physicalLocation"]["region"]["startLine"],
        3
    );
}

#[test]
fn an_unreadable_rule_section_is_shown_not_dropped() {
    // A finding whose blocking flag is not a boolean is shown as blocking (fail closed), and
    // a finding of a rule the rule list does not name is still listed.
    let mut sec = rules_section();
    let mut f = rule_finding_value(0);
    set(&mut f, &["blocking"], Value::from("yes"));
    set(&mut f, &["rule"], Value::from("RC-99"));
    set(&mut sec, &["findings"], Value::Array(vec![f]));
    let mut v = result().doc;
    set(&mut v, &["impact", "rules"], sec);
    let rep = Report::new(
        "t",
        ResultInput::from_value(rehash(v), sha256(b"")).unwrap(),
    );
    let rc = rep.rule_checks.as_ref().unwrap();
    let last = rc.last().unwrap();
    assert_eq!((last.rule.as_str(), last.findings.len()), ("RC-99", 1));
    assert!(last.findings[0].blocking);
    let h = html(&rep, Lang::En);
    assert!(h.contains("Rule RC-99 (not known to this version of LogicProof)"));
}

#[test]
fn diagram_text_names_text_networks_when_the_projects_were_read() {
    let mut rep = report();
    assert!(html(&rep, Lang::En).contains("Diagrams need the project exports"));
    rep.projects_read = true;
    let h = html(&rep, Lang::En);
    assert!(!h.contains("Diagrams need the project exports"));
    assert!(h.contains("None of the changed networks is a LAD or FBD network"));
    assert!(
        html(&rep, Lang::De).contains("Textnetzwerken (etwa SCL) stehen oben als Zeilenvergleich")
    );
    assert_eq!(
        field(&rep.to_value(), "projects_read"),
        Some(&Value::Bool(true))
    );
    rep.diagrams.push(diagram());
    assert!(html(&rep, Lang::En).contains("Changes in text networks (such as SCL) are not drawn"));
}

#[test]
fn views_carry_text_diff_and_table() {
    let rep = report();
    let v = rep.views(Lang::De).unwrap();
    let j: serde_json::Value = serde_json::from_slice(&v).unwrap();
    assert_eq!(j["schema"], VIEWS_SCHEMA);
    assert_eq!(j["lang"], "de");
    let view = &j["changes"][0]["view"];
    assert!(view["svg"].as_str().unwrap().starts_with("<svg"));
    let rows = view["rows"].as_array().unwrap();
    assert!(
        rows.iter()
            .any(|r| r["mark"] == "changed" || r["mark"] == "removed")
    );
    assert_eq!(j["changes"][0]["element"], "Main n1/op0");
}

#[test]
fn every_report_message_exists_in_both_languages() {
    let c = lp_i18n::catalog().unwrap();
    let ids = c.ids(Lang::En);
    assert_eq!(ids, c.ids(Lang::De));
    for l in LIMITATIONS {
        assert!(c.has(Lang::De, &format!("report-lim-{l}")));
    }
    for q in regulation::QUOTES {
        assert!(c.has(Lang::En, q.role_id) && c.has(Lang::De, q.still_id));
    }
    let mut seen = BTreeSet::new();
    for q in regulation::QUOTES {
        assert!(seen.insert(q.id), "duplicate quote id");
    }
}

fn arb_text() -> impl Strategy<Value = String> {
    proptest::string::string_regex("[a-zA-Z0-9 <>&\"'#:=();{}\\[\\]\\-+\n]{0,40}").unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Rendering is a pure function of the report: arbitrary change texts and names render
    /// the same twice, stay self-contained and keep the hashes.
    #[test]
    fn html_pure_and_escaped(old in arb_text(), new in arb_text(), name in arb_text()) {
        let mut v = result().doc;
        let ch = list(field(field(&v, "impact").unwrap(), "diff").unwrap(), "changes")[0].clone();
        let mut ch2 = ch;
        set(&mut ch2, &["value_old"], Value::from(old));
        set(&mut ch2, &["value_new"], Value::from(new));
        set(&mut ch2, &["element_new", "name"], Value::from(name.clone()));
        set(&mut v, &["impact", "diff", "changes"], Value::Array(vec![ch2]));
        let r = Report::new("t", ResultInput::from_value(rehash(v), sha256(b"")).unwrap());
        for lang in Lang::ALL {
            let a = html(&r, lang);
            prop_assert_eq!(&a, &html(&r, lang));
            assert_self_contained(&a);
            prop_assert!(a.contains(&r.result.impact_hash.to_hex()));
        }
        prop_assert_eq!(r.views(Lang::En).unwrap(), r.views(Lang::En).unwrap());
    }
}

fn diagram() -> Diagram {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../lp-simaticml/tests/fixtures/m2_lad.xml");
    let xml = String::from_utf8(std::fs::read(path).unwrap()).unwrap();
    let edited = xml
        .replacen(
            "<Part Name=\"Contact\" UId=\"28\" />",
            "<Part Name=\"Contact\" UId=\"28\"><Negated Name=\"operand\" /></Part>",
            1,
        )
        .replacen(
            "<ConstantValue>10</ConstantValue>",
            "<ConstantValue>20</ConstantValue>",
            1,
        );
    let net = |x: &str| {
        let units = lp_simaticml::read_default(x.as_bytes(), "fixture.xml")
            .lowered
            .units;
        units
            .iter()
            .find_map(|u| match &u.body {
                Some(lp_ir::Body::Networks(ns)) => ns
                    .iter()
                    .filter(|n| matches!(n.content, lp_ir::NetworkContent::Graph(_)))
                    .nth(1)
                    .map(|n| (u.name.clone(), n.clone())),
                _ => None,
            })
            .unwrap()
    };
    let (unit, old) = net(&xml);
    let (_, new) = net(&edited);
    Diagram {
        unit,
        network: old.ordinal,
        old: Some(old),
        new: Some(new),
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "test-only switch to rewrite golden files"
)]
fn bless() -> bool {
    std::env::var_os("LP_BLESS").is_some()
}

/// Golden outputs (byte-identical) of the SYNTHETIC fixture with a signed record, an approval
/// and one diagram, and of the same fixture with rule checks and an approval/3 that binds
/// dispositions (`report-rules.*`). To accept intended changes run `LP_BLESS=1 cargo test -p lp-report golden`,
/// review the diffs and bump `TEMPLATE_VERSION` when the layout or mapping changed.
#[test]
fn golden_outputs() {
    let mut rep = full_report();
    rep.diagrams.push(diagram());
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let outs = [
        (
            "report.en.html",
            rep.render(Format::Html, Lang::En).unwrap(),
        ),
        (
            "report.de.html",
            rep.render(Format::Html, Lang::De).unwrap(),
        ),
        ("report.json", rep.render(Format::Json, Lang::En).unwrap()),
        ("report.sarif", rep.render(Format::Sarif, Lang::En).unwrap()),
        ("views.de.json", rep.views(Lang::De).unwrap()),
    ];
    let rules = rules_report();
    let outs = outs.into_iter().chain([
        (
            "report-rules.en.html",
            rules.render(Format::Html, Lang::En).unwrap(),
        ),
        (
            "report-rules.de.html",
            rules.render(Format::Html, Lang::De).unwrap(),
        ),
        (
            "report-rules.json",
            rules.render(Format::Json, Lang::En).unwrap(),
        ),
        (
            "report-rules.sarif",
            rules.render(Format::Sarif, Lang::En).unwrap(),
        ),
    ]);
    for (name, bytes) in outs {
        let path = dir.join(name);
        if bless() {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&path, &bytes).unwrap();
        }
        let want = std::fs::read(&path).unwrap();
        assert!(
            want == bytes,
            "{name}: differs from the golden file (run with LP_BLESS=1 to accept)"
        );
    }
    assert_self_contained(&String::from_utf8(rep.render(Format::Html, Lang::En).unwrap()).unwrap());
}

/// The published schema (`schemas/report/report-1.schema.json`) names every top-level member
/// the report writes, and every member it requires is always written.
#[test]
fn published_schema_matches_the_document() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../schemas/report/report-1.schema.json");
    let s: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(s["properties"]["schema"]["const"], REPORT_SCHEMA);
    let props = s["properties"].as_object().unwrap();
    let mut rep = full_report();
    rep.rule_checks = Some(Vec::new());
    rep.dispositions = Some(Vec::new());
    rep.projects_read = true;
    for r in [report(), rep, rules_report()] {
        let Value::Object(o) = r.to_value() else {
            panic!()
        };
        for (k, _) in o.iter() {
            assert!(props.contains_key(k), "schema lacks {k}");
        }
        for k in s["required"].as_array().unwrap() {
            assert!(o.get(k.as_str().unwrap()).is_some(), "document lacks {k}");
        }
    }
}

/// Graph size settings other than the defaults (ADR-0060) are shown in section A and in the
/// record summary; with the defaults neither has them (the golden outputs above).
#[test]
fn non_default_graph_limits_are_shown() {
    let plain = html(&report(), Lang::En);
    assert!(!plain.contains("Graph size settings"), "{plain}");
    let mut v = result().doc;
    let mut l = Object::new();
    l.insert("max_counted_nodes", 6_000_000_u32);
    l.insert("is_clone_budget", 5_000_000_u32);
    set(&mut v, &["impact", "limits"], Value::Object(l));
    let r = ResultInput::from_value(rehash(v), sha256(b"")).unwrap();
    let rep = Report::new("0.0.0-test", r.clone());
    for (lang, label) in [
        (Lang::En, "Graph size settings (not the defaults)"),
        (
            Lang::De,
            "Graph-Größeneinstellungen (nicht die Standardwerte)",
        ),
    ] {
        let h = html(&rep, lang);
        assert!(h.contains(label), "{h}");
        assert!(
            h.contains("analysis.max_counted_nodes 6000000, analysis.is_clone_budget 5000000"),
            "{h}"
        );
    }
    // The record summary of a schema-4 binding names the limits.
    let mut b = binding_for(&r);
    b.limits = Some(lp_evidence::AnalysisLimits {
        max_counted_nodes: 6_000_000,
        is_clone_budget: 5_000_000,
    });
    let rec = ChangeRecord {
        binding: b,
        decision: Decision {
            reviewer: "p-1".to_owned(),
            decision: DecisionKind::Approved,
            reason: "ok".to_owned(),
            at: "2026-12-18T09:00:00Z".to_owned(),
        },
    };
    let rb = rec.sign(&signer()).unwrap();
    let rep = Report::new("0.0.0-test", r)
        .with_record(RecordInput::read(&rb, None).unwrap())
        .unwrap();
    let j = String::from_utf8(rep.render(Format::Json, Lang::En).unwrap()).unwrap();
    assert!(
        j.contains("\"limits\":{\"is_clone_budget\":5000000,\"max_counted_nodes\":6000000}"),
        "{j}"
    );
}
