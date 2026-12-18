//! M6 gate: "tamper test detects any modification". Every byte of a signed record, every
//! signed field, every input file and every audit-log entry is changed in turn; verification
//! must fail each time. Keys are throwaway keys generated in memory.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::many_single_char_names,
    clippy::too_many_lines,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use lp_canon::{Object, Sha256Digest, Value, sha256, to_canonical_bytes};
use lp_evidence::audit::{AuditEntry, EntryInput, sign_checkpoint, verify_chain, verify_log};
use lp_evidence::{
    AnalysisLimits, Approval, Binding, ChangeRecord, Decision, DecisionKind, Envelope, FileSigner,
    FunctionVerdict, InputVersion, Reviewer, RuleFindingBinding, RulesBinding, Signer, Statement,
    Status, VendorCompareBinding, check_files, snapshot_of, verify_approval, verify_record,
};
use proptest::prelude::*;

fn files(side: &str) -> Vec<(String, Sha256Digest)> {
    let mut v: Vec<(String, Sha256Digest)> = ["main.scl", "PLC tags/IO.xml", "safety/F_Main.scl"]
        .iter()
        .map(|p| ((*p).to_owned(), sha256(format!("{side}:{p}").as_bytes())))
        .collect();
    v.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    v
}

fn version(side: &str) -> InputVersion {
    let files = files(side);
    InputVersion {
        snapshot_id: snapshot_of(&files).unwrap(),
        files,
        project_sem: sha256(format!("sem:{side}").as_bytes()),
        blocking: false,
    }
}

fn record() -> ChangeRecord {
    ChangeRecord {
        binding: Binding {
            tool_version: "0.1.0".to_owned(),
            tool_versions: lp_ir::ToolVersions::current("2026.12.1", "attr/1"),
            catalogue_version: "2026.12.1".to_owned(),
            catalogue_hash: sha256(b"catalogue"),
            mode: "ci+refine".to_owned(),
            kills: true,
            old: version("old"),
            new: version("new"),
            register_sha256: sha256(b"register file"),
            register_hash: sha256(b"register sem"),
            hints_sha256: Some(sha256(b"hints file")),
            diff_hash: sha256(b"diff"),
            impact_schema: "logicproof.impact/1".to_owned(),
            impact_sha256: sha256(b"impact bytes"),
            impact_hash: sha256(b"impact analysis hash"),
            functions: vec![
                FunctionVerdict {
                    id: "SF-1".to_owned(),
                    verdict: "affected".to_owned(),
                },
                FunctionVerdict {
                    id: "SF-2".to_owned(),
                    verdict: "not affected".to_owned(),
                },
            ],
            unresolved_calls: 0,
            vendor_compare: None,
            rules: None,
            limits: None,
        },
        decision: Decision {
            reviewer: "person-7f3a".to_owned(),
            decision: DecisionKind::Approved,
            reason: "Impact analysis reviewed; SF-1 retest planned.".to_owned(),
            at: "2026-12-16T09:30:00Z".to_owned(),
        },
    }
}

fn key(n: u8) -> FileSigner {
    FileSigner::from_seed(&[n; 32])
}

fn passes(bytes: &[u8], signer: &FileSigner) -> bool {
    verify_record(bytes, &signer.public_key()).0.passed()
}

#[test]
fn untouched_record_verifies_and_round_trips() {
    let k = key(1);
    let r = record();
    let bytes = r.sign(&k).unwrap();
    let (v, back) = verify_record(&bytes, &k.public_key());
    assert!(v.passed(), "{}", v.render_text());
    assert_eq!(back.unwrap(), r);
    assert!(v.checks.iter().all(|c| c.status == Status::Ok));
}

#[test]
fn signing_is_deterministic() {
    let a = record().sign(&key(1)).unwrap();
    let b = record().sign(&key(1)).unwrap();
    assert_eq!(a, b);
    // A different key or a different decision gives different bytes.
    assert_ne!(a, record().sign(&key(2)).unwrap());
    let mut r = record();
    r.decision.at = "2026-12-16T09:30:01Z".to_owned();
    assert_ne!(a, r.sign(&key(1)).unwrap());
}

#[test]
fn record_hash_excludes_the_decision_and_covers_the_binding() {
    let r = record();
    let mut d = record();
    d.decision.decision = DecisionKind::Rejected;
    assert_eq!(r.binding.record_hash(), d.binding.record_hash());
    let mut b = record();
    b.binding.kills = false;
    assert_ne!(r.binding.record_hash(), b.binding.record_hash());
}

#[test]
fn wrong_key_is_detected() {
    let bytes = record().sign(&key(1)).unwrap();
    let (v, _) = verify_record(&bytes, &key(2).public_key());
    assert!(!v.passed());
    let sig = v.checks.iter().find(|c| c.name == "signature").unwrap();
    assert_eq!(sig.status, Status::Failed);
    assert!(
        sig.detail.contains("not with the trusted key"),
        "{}",
        sig.detail
    );
}

#[test]
fn every_single_byte_change_of_the_record_file_is_detected() {
    let k = key(1);
    let bytes = record().sign(&k).unwrap();
    for i in 0..bytes.len() {
        for mask in [0x01_u8, 0x20, 0x80] {
            let mut t = bytes.clone();
            t[i] ^= mask;
            assert!(!passes(&t, &k), "byte {i} ^ {mask:#04x} not detected");
        }
    }
    // Truncation, an appended byte or newline, and a duplicated record are detected too.
    for t in [
        bytes[..bytes.len() - 1].to_vec(),
        [bytes.as_slice(), b"\n"].concat(),
        [bytes.as_slice(), b" "].concat(),
        [bytes.as_slice(), bytes.as_slice()].concat(),
        Vec::new(),
    ] {
        assert!(!passes(&t, &k));
    }
}

/// Every leaf of the signed statement (string, number, boolean) is changed and the envelope
/// re-encoded with the original signature: the signature check must fail.
fn leaves(v: &Value, path: &mut Vec<String>, out: &mut Vec<Vec<String>>) {
    match v {
        Value::Object(o) => {
            for (k, x) in o.iter() {
                path.push(k.to_owned());
                leaves(x, path, out);
                path.pop();
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                path.push(format!("#{i}"));
                leaves(x, path, out);
                path.pop();
            }
        }
        _ => out.push(path.clone()),
    }
}

fn alter(v: &Value, path: &[String]) -> Value {
    let Some((head, rest)) = path.split_first() else {
        return match v {
            Value::String(s) => Value::String(format!("{s}x")),
            Value::Bool(b) => Value::Bool(!b),
            Value::Int(i) => Value::Int(lp_canon::Int::new(i.get() + 1).unwrap()),
            Value::Null => Value::Bool(true),
            other => other.clone(),
        };
    };
    match v {
        Value::Object(o) => {
            let mut n = Object::new();
            for (k, x) in o.iter() {
                n.insert(k, if k == head { alter(x, rest) } else { x.clone() });
            }
            Value::Object(n)
        }
        Value::Array(a) => {
            let idx: usize = head[1..].parse().unwrap();
            Value::Array(
                a.iter()
                    .enumerate()
                    .map(|(i, x)| if i == idx { alter(x, rest) } else { x.clone() })
                    .collect(),
            )
        }
        other => other.clone(),
    }
}

#[test]
fn every_signed_field_change_is_detected() {
    let k = key(1);
    let bytes = record().sign(&k).unwrap();
    let env = Envelope::parse(&bytes).unwrap();
    let st = Statement::parse(&env.payload).unwrap();
    let doc = st.to_value();
    let mut paths = Vec::new();
    leaves(&doc, &mut Vec::new(), &mut paths);
    assert!(paths.len() > 40, "{}", paths.len());
    for p in &paths {
        let mut t = env.clone();
        t.payload = to_canonical_bytes(&alter(&doc, p));
        assert_ne!(t.payload, env.payload, "{p:?}");
        let (v, _) = verify_record(&t.to_bytes(), &k.public_key());
        assert!(!v.passed(), "change of {p:?} not detected");
        let sig = v.checks.iter().find(|c| c.name == "signature").unwrap();
        assert_eq!(sig.status, Status::Failed, "{p:?}");
    }
}

/// A key holder who signs an inconsistent statement (stated record hash, snapshot id or file
/// count that does not match) is caught by the consistency checks, not only by the signature.
#[test]
fn inconsistent_but_validly_signed_records_fail() {
    let k = key(1);
    let r = record();
    let resign = |st: &Statement| {
        Envelope::sign(lp_evidence::PAYLOAD_TYPE_IN_TOTO, st.to_bytes(), &k)
            .unwrap()
            .to_bytes()
    };
    // Wrong stated record hash.
    let mut st = r.statement();
    st.predicate = alter(&st.predicate, &["record_hash".to_owned()]);
    let (v, _) = verify_record(&resign(&st), &k.public_key());
    assert!(!v.passed());
    // A subject file removed: snapshot or file count no longer match.
    let mut st = r.statement();
    st.subjects.remove(0);
    assert!(!verify_record(&resign(&st), &k.public_key()).0.passed());
    // A subject file hash changed: the snapshot id no longer matches.
    let mut st = r.statement();
    st.subjects[1].sha256 = sha256(b"other");
    let (v, _) = verify_record(&resign(&st), &k.public_key());
    assert!(
        v.checks
            .iter()
            .any(|c| c.name == "inputs.old.snapshot" && c.status == Status::Failed),
        "{}",
        v.render_text()
    );
    // Subjects reordered.
    let mut st = r.statement();
    st.subjects.swap(0, 1);
    assert!(!verify_record(&resign(&st), &k.public_key()).0.passed());
    // An unknown predicate member.
    let mut st = r.statement();
    if let Value::Object(o) = &mut st.predicate {
        o.insert("extra", true);
    }
    assert!(!verify_record(&resign(&st), &k.public_key()).0.passed());
}

#[test]
fn invalid_records_are_not_signed() {
    let k = key(1);
    let mut r = record();
    r.decision.reviewer = " ".to_owned();
    r.decision.at = "yesterday".to_owned();
    let err = r.sign(&k).unwrap_err().to_string();
    assert!(err.contains("reviewer") && err.contains("at:"), "{err}");
    let mut r = record();
    r.binding.old.snapshot_id = sha256(b"x");
    assert!(r.sign(&k).is_err());
}

// ---------------------------------------------------------------- binding schema 2

/// A record whose analysis used a typed vendor-compare list (ADR-0026 condition 1).
fn record_v2() -> ChangeRecord {
    let mut r = record();
    r.binding.vendor_compare = Some(VendorCompareBinding {
        sha256: sha256(b"vendor compare file"),
        content_hash: sha256(b"vendor compare content"),
        typed_by: "person-2b1c".to_owned(),
    });
    r
}

#[test]
fn schema_2_binds_the_vendor_compare_list_and_who_typed_it() {
    let k = key(1);
    let r = record_v2();
    assert_eq!(r.binding.schema(), lp_evidence::BINDING_SCHEMA_V2);
    assert_eq!(record().binding.schema(), lp_evidence::BINDING_SCHEMA);
    let bytes = r.sign(&k).unwrap();
    let (v, back) = verify_record(&bytes, &k.public_key());
    assert!(v.passed(), "{}", v.render_text());
    assert_eq!(back.unwrap(), r);
    assert!(v.checks.iter().any(|c| c.name == "vendor-compare"));
    let st = r.statement();
    assert!(st.subjects.iter().any(|s| s.name == "vendor-compare"));
    // The record hash covers the list file, its content and the person who typed it.
    let h = r.binding.record_hash();
    assert_ne!(h, record().binding.record_hash());
    for f in [
        |b: &mut VendorCompareBinding| b.sha256 = sha256(b"x"),
        |b: &mut VendorCompareBinding| b.content_hash = sha256(b"x"),
        |b: &mut VendorCompareBinding| b.typed_by = "person-9999".to_owned(),
    ] {
        let mut o = record_v2();
        f(o.binding.vendor_compare.as_mut().unwrap());
        assert_ne!(o.binding.record_hash(), h);
    }
    // A blank typed_by is refused before signing.
    let mut o = record_v2();
    o.binding.vendor_compare.as_mut().unwrap().typed_by = " ".to_owned();
    assert!(o.sign(&k).is_err());
}

#[test]
fn every_byte_and_every_signed_field_of_a_schema_2_record_is_tamper_evident() {
    let k = key(1);
    let bytes = record_v2().sign(&k).unwrap();
    for i in 0..bytes.len() {
        let mut t = bytes.clone();
        t[i] ^= 0x01;
        assert!(!passes(&t, &k), "byte {i} not detected");
    }
    let env = Envelope::parse(&bytes).unwrap();
    let doc = Statement::parse(&env.payload).unwrap().to_value();
    let mut paths = Vec::new();
    leaves(&doc, &mut Vec::new(), &mut paths);
    assert!(
        paths
            .iter()
            .any(|p| p.iter().any(|x| x == "vendor_compare"))
    );
    for p in &paths {
        let mut t = env.clone();
        t.payload = to_canonical_bytes(&alter(&doc, p));
        assert!(
            !verify_record(&t.to_bytes(), &k.public_key()).0.passed(),
            "change of {p:?} not detected"
        );
    }
}

#[test]
fn schema_1_and_2_cannot_be_mixed_even_when_validly_signed() {
    let k = key(1);
    let resign = |st: &Statement| {
        Envelope::sign(lp_evidence::PAYLOAD_TYPE_IN_TOTO, st.to_bytes(), &k)
            .unwrap()
            .to_bytes()
    };
    // Schema 2 statement without its vendor-compare subject.
    let mut st = record_v2().statement();
    st.subjects.retain(|s| s.name != "vendor-compare");
    assert!(!verify_record(&resign(&st), &k.public_key()).0.passed());
    // Schema 1 statement that names a vendor-compare subject.
    let mut st = record().statement();
    st.subjects.insert(
        st.subjects.len() - 1,
        lp_evidence::Subject {
            name: "vendor-compare".to_owned(),
            sha256: sha256(b"v"),
        },
    );
    assert!(!verify_record(&resign(&st), &k.public_key()).0.passed());
    // Schema 2 relabelled as schema 1 (and the reverse).
    for (from, to) in [
        (record_v2(), lp_evidence::BINDING_SCHEMA),
        (record(), lp_evidence::BINDING_SCHEMA_V2),
    ] {
        let mut st = from.statement();
        if let Value::Object(p) = &mut st.predicate
            && let Some(Value::Object(b)) = p.get("binding").cloned().as_mut()
        {
            b.insert("schema", to);
            p.insert("binding", Value::Object(b.clone()));
        }
        assert!(!verify_record(&resign(&st), &k.public_key()).0.passed());
    }
}

// ---------------------------------------------------------------- binding schema 3 (EV-23)

/// A record whose analysis ran the safety rule checks, with or without a vendor-compare list.
fn record_v3(with_list: bool) -> ChangeRecord {
    let mut r = if with_list { record_v2() } else { record() };
    r.binding.rules = Some(RulesBinding {
        set_id: "logicproof.safety-rules".to_owned(),
        set_version: "2026.1".to_owned(),
        content_hash: sha256(b"rule set"),
        not_fully_checked: 2,
        findings: vec![
            RuleFindingBinding {
                id: "RF-0123456789abcdef".to_owned(),
                rule: "RC-01".to_owned(),
                blocking: true,
            },
            RuleFindingBinding {
                id: "RF-fedcba9876543210".to_owned(),
                rule: "RC-04".to_owned(),
                blocking: true,
            },
        ],
    });
    r
}

#[test]
fn schema_3_binds_the_rule_set_and_its_findings() {
    let k = key(1);
    for with_list in [false, true] {
        let r = record_v3(with_list);
        assert_eq!(r.binding.schema(), lp_evidence::BINDING_SCHEMA_V3);
        let bytes = r.sign(&k).unwrap();
        let (v, back) = verify_record(&bytes, &k.public_key());
        assert!(v.passed(), "{}", v.render_text());
        assert_eq!(back.unwrap(), r);
        let rules = v.checks.iter().find(|c| c.name == "rules").unwrap();
        assert!(rules.detail.contains("2 findings, 2 blocking"), "{rules:?}");
        assert!(rules.detail.contains("never a verdict"));
        assert_eq!(
            v.checks.iter().any(|c| c.name == "vendor-compare"),
            with_list
        );
        let h = r.binding.record_hash();
        for f in [
            |b: &mut RulesBinding| b.set_version = "2026.2".to_owned(),
            |b: &mut RulesBinding| b.content_hash = sha256(b"x"),
            |b: &mut RulesBinding| b.not_fully_checked = 0,
            |b: &mut RulesBinding| b.findings[0].blocking = false,
            |b: &mut RulesBinding| b.findings[1].id = "RF-x".to_owned(),
            |b: &mut RulesBinding| {
                b.findings.pop();
            },
        ] {
            let mut o = record_v3(with_list);
            f(o.binding.rules.as_mut().unwrap());
            assert_ne!(o.binding.record_hash(), h);
        }
        // Transfer form round-trips.
        let t = r.binding.to_transfer_value();
        assert_eq!(Binding::from_transfer_value(&t).unwrap(), r.binding);
    }
    // Duplicate finding ids are refused before signing.
    let mut o = record_v3(false);
    let rules = o.binding.rules.as_mut().unwrap();
    rules.findings[1].id = rules.findings[0].id.clone();
    assert!(o.sign(&k).is_err());
    // Records without rule checks keep schema 1 and 2, byte for byte.
    assert_eq!(record().binding.schema(), lp_evidence::BINDING_SCHEMA);
    assert_eq!(record_v2().binding.schema(), lp_evidence::BINDING_SCHEMA_V2);
}

#[test]
fn every_signed_field_of_a_schema_3_record_is_tamper_evident() {
    let k = key(1);
    let bytes = record_v3(true).sign(&k).unwrap();
    let env = Envelope::parse(&bytes).unwrap();
    let doc = Statement::parse(&env.payload).unwrap().to_value();
    let mut paths = Vec::new();
    leaves(&doc, &mut Vec::new(), &mut paths);
    assert!(paths.iter().any(|p| p.iter().any(|x| x == "rules")));
    for p in &paths {
        let mut t = env.clone();
        t.payload = to_canonical_bytes(&alter(&doc, p));
        assert!(
            !verify_record(&t.to_bytes(), &k.public_key()).0.passed(),
            "change of {p:?} not detected"
        );
    }
}

#[test]
fn schema_3_cannot_be_mixed_with_1_or_2_even_when_validly_signed() {
    let k = key(1);
    let resign = |st: &Statement| {
        Envelope::sign(lp_evidence::PAYLOAD_TYPE_IN_TOTO, st.to_bytes(), &k)
            .unwrap()
            .to_bytes()
    };
    for (from, to) in [
        (record_v3(false), lp_evidence::BINDING_SCHEMA),
        (record_v3(true), lp_evidence::BINDING_SCHEMA_V2),
        (record(), lp_evidence::BINDING_SCHEMA_V3),
        (record_v2(), lp_evidence::BINDING_SCHEMA_V3),
    ] {
        let mut st = from.statement();
        if let Value::Object(p) = &mut st.predicate
            && let Some(Value::Object(b)) = p.get("binding").cloned().as_mut()
        {
            b.insert("schema", to);
            p.insert("binding", Value::Object(b.clone()));
        }
        assert!(
            !verify_record(&resign(&st), &k.public_key()).0.passed(),
            "{to}"
        );
    }
    // A blocking count that does not match the findings is refused.
    let mut st = record_v3(false).statement();
    if let Value::Object(p) = &mut st.predicate
        && let Some(Value::Object(b)) = p.get("binding").cloned().as_mut()
        && let Some(Value::Object(r)) = b.get("rules").cloned().as_mut()
    {
        r.insert("blocking", 1_u32);
        b.insert("rules", Value::Object(r.clone()));
        p.insert("binding", Value::Object(b.clone()));
    }
    assert!(!verify_record(&resign(&st), &k.public_key()).0.passed());
}

// ---------------------------------------------------------------- binding schema 4 (EV-28)

/// A record whose analysis ran with graph size settings other than the defaults (ADR-0060),
/// with or without rule checks and a vendor-compare list.
fn record_v4(rules: bool, with_list: bool) -> ChangeRecord {
    let mut r = if rules {
        record_v3(with_list)
    } else if with_list {
        record_v2()
    } else {
        record()
    };
    r.binding.limits = Some(AnalysisLimits {
        max_counted_nodes: 6_000_000,
        is_clone_budget: 5_000_000,
    });
    r
}

#[test]
fn schema_4_binds_non_default_graph_limits() {
    let k = key(1);
    for (rules, with_list) in [(false, false), (false, true), (true, false), (true, true)] {
        let r = record_v4(rules, with_list);
        assert_eq!(r.binding.schema(), lp_evidence::BINDING_SCHEMA_V4);
        let bytes = r.sign(&k).unwrap();
        let (v, back) = verify_record(&bytes, &k.public_key());
        assert!(v.passed(), "{}", v.render_text());
        assert_eq!(back.unwrap(), r);
        let l = v.checks.iter().find(|c| c.name == "limits").unwrap();
        assert!(
            l.detail.contains("analysis.max_counted_nodes 6000000"),
            "{l:?}"
        );
        assert_eq!(v.checks.iter().any(|c| c.name == "rules"), rules);
        let h = r.binding.record_hash();
        let mut o = record_v4(rules, with_list);
        o.binding.limits = Some(AnalysisLimits {
            max_counted_nodes: 6_000_001,
            is_clone_budget: 5_000_000,
        });
        assert_ne!(o.binding.record_hash(), h);
        let mut o = record_v4(rules, with_list);
        o.binding.limits = Some(AnalysisLimits {
            max_counted_nodes: 6_000_000,
            is_clone_budget: 4_000_000,
        });
        assert_ne!(o.binding.record_hash(), h);
        let t = r.binding.to_transfer_value();
        assert_eq!(Binding::from_transfer_value(&t).unwrap(), r.binding);
    }
    // The defaults, or values out of range, are refused before signing: the defaults are
    // written as schemas 1 to 3 (their bytes do not change).
    for l in [
        AnalysisLimits::DEFAULT,
        AnalysisLimits {
            max_counted_nodes: 0,
            is_clone_budget: 5_000_000,
        },
        AnalysisLimits {
            max_counted_nodes: 5_000_000,
            is_clone_budget: AnalysisLimits::MAX + 1,
        },
    ] {
        let mut o = record();
        o.binding.limits = Some(l);
        assert!(o.sign(&k).is_err(), "{l:?}");
    }
    assert_eq!(record().binding.schema(), lp_evidence::BINDING_SCHEMA);
    assert_eq!(
        record_v3(true).binding.schema(),
        lp_evidence::BINDING_SCHEMA_V3
    );
}

#[test]
fn every_signed_field_of_a_schema_4_record_is_tamper_evident() {
    let k = key(1);
    for (rules, with_list) in [(false, false), (true, true)] {
        let bytes = record_v4(rules, with_list).sign(&k).unwrap();
        let env = Envelope::parse(&bytes).unwrap();
        let doc = Statement::parse(&env.payload).unwrap().to_value();
        let mut paths = Vec::new();
        leaves(&doc, &mut Vec::new(), &mut paths);
        assert!(
            paths
                .iter()
                .any(|p| p.iter().any(|x| x == "max_counted_nodes"))
        );
        for p in &paths {
            let mut t = env.clone();
            t.payload = to_canonical_bytes(&alter(&doc, p));
            assert!(
                !verify_record(&t.to_bytes(), &k.public_key()).0.passed(),
                "change of {p:?} not detected"
            );
        }
    }
}

#[test]
fn schema_4_cannot_be_mixed_with_1_to_3_even_when_validly_signed() {
    let k = key(1);
    let resign = |st: &Statement| {
        Envelope::sign(lp_evidence::PAYLOAD_TYPE_IN_TOTO, st.to_bytes(), &k)
            .unwrap()
            .to_bytes()
    };
    let set_schema = |from: &ChangeRecord, to: &str| {
        let mut st = from.statement();
        if let Value::Object(p) = &mut st.predicate
            && let Some(Value::Object(b)) = p.get("binding").cloned().as_mut()
        {
            b.insert("schema", to);
            p.insert("binding", Value::Object(b.clone()));
        }
        st
    };
    // Limits under an older schema, or schema 4 without limits.
    for (from, to) in [
        (record_v4(false, false), lp_evidence::BINDING_SCHEMA),
        (record_v4(false, true), lp_evidence::BINDING_SCHEMA_V2),
        (record_v4(true, false), lp_evidence::BINDING_SCHEMA_V3),
        (record(), lp_evidence::BINDING_SCHEMA_V4),
        (record_v3(true), lp_evidence::BINDING_SCHEMA_V4),
    ] {
        assert!(
            !verify_record(&resign(&set_schema(&from, to)), &k.public_key())
                .0
                .passed(),
            "{to}"
        );
    }
    // Schema 4 with only one of the two limits is refused.
    let mut st = record_v4(false, false).statement();
    if let Value::Object(p) = &mut st.predicate
        && let Some(Value::Object(b)) = p.get("binding").cloned().as_mut()
        && let Some(Value::Object(o)) = b.get("options").cloned().as_mut()
    {
        let mut kept = Object::new();
        for (name, v) in o.iter() {
            if name != "is_clone_budget" {
                kept.insert(name, v.clone());
            }
        }
        b.insert("options", Value::Object(kept));
        p.insert("binding", Value::Object(b.clone()));
    }
    assert!(!verify_record(&resign(&st), &k.public_key()).0.passed());
}

// ---------------------------------------------------------------- approval/v2 and v1

/// An approval of the record: `approval/v3` (with dispositions, what the server writes since
/// ADR-0034), `approval/v2` (no display name) or the M7 `approval/v1`; verifiers keep accepting
/// all three.
fn approval_for(record_file: &[u8], r: &ChangeRecord, version: u8) -> Approval {
    let v1 = version == 1;
    Approval {
        record_sha256: sha256(record_file),
        record_hash: r.binding.record_hash(),
        reviewer: Reviewer {
            id: r.decision.reviewer.clone(),
            display_name: v1.then(|| "Rita Reviewer".to_owned()),
            role: "safety-approver".to_owned(),
        },
        reauthentication: "password".to_owned(),
        policy_id: "lp.four-eyes.default".to_owned(),
        policy_version: 1,
        reason: r.decision.reason.clone(),
        at: r.decision.at.clone(),
        audit_anchor: None,
        dispositions: (version == 3).then(|| {
            vec![lp_evidence::DispositionEntry {
                finding_id: format!("f-{}", "ab".repeat(32)),
                source: "reconciliation".to_owned(),
                finding_kind: "R1".to_owned(),
                disposition: "not-relevant".to_owned(),
                justification: "The listed block has byte-identical exports in both versions."
                    .to_owned(),
                by: "person-author".to_owned(),
                role: "author".to_owned(),
                at: "2026-12-16T09:00:00Z".to_owned(),
            }]
        }),
    }
}

#[test]
fn approval_binds_the_record_file_and_record_hash() {
    for version in [1, 2, 3] {
        approval_binds(version);
    }
}

fn approval_binds(v1: u8) {
    let k = key(1);
    let r = record();
    let rec = r.sign(&k).unwrap();
    let ap = approval_for(&rec, &r, v1);
    let bytes = ap.sign(&k).unwrap();
    assert_eq!(bytes, ap.sign(&k).unwrap());
    let (v, back) = verify_approval(&bytes, &k.public_key(), &rec, Some(&r));
    assert!(v.passed(), "{}", v.render_text());
    assert_eq!(back.unwrap(), ap);
    // Another record (one bit of the decision changed and re-signed) is not this approval's.
    let mut other = record();
    other.decision.reason.push('.');
    let other_file = other.sign(&k).unwrap();
    let (v, _) = verify_approval(&bytes, &k.public_key(), &other_file, Some(&other));
    assert!(!v.passed());
    // Same file bytes claimed, but a record whose binding differs: record hash check fails.
    let mut changed = record();
    changed.binding.kills = false;
    let (v, _) = verify_approval(&bytes, &k.public_key(), &rec, Some(&changed));
    let c = v
        .checks
        .iter()
        .find(|c| c.name == "approval.record-hash")
        .unwrap();
    assert_eq!(c.status, Status::Failed);
    // A record whose decision is not this approval (other reviewer, or rejected).
    for f in [
        |d: &mut Decision| "person-0000".clone_into(&mut d.reviewer),
        |d: &mut Decision| d.decision = DecisionKind::Rejected,
        |d: &mut Decision| "2026-12-16T09:31:00Z".clone_into(&mut d.at),
    ] {
        let mut x = record();
        f(&mut x.decision);
        let (v, _) = verify_approval(&bytes, &k.public_key(), &rec, Some(&x));
        assert!(
            v.checks
                .iter()
                .any(|c| c.name == "approval.decision" && c.status == Status::Failed)
        );
    }
    // Wrong key.
    assert!(
        !verify_approval(&bytes, &key(2).public_key(), &rec, Some(&r))
            .0
            .passed()
    );
}

#[test]
fn every_byte_and_every_signed_field_of_an_approval_is_tamper_evident() {
    for version in [1, 2, 3] {
        approval_tamper(version);
    }
}

#[test]
fn approval_v2_carries_no_name_and_versions_cannot_be_swapped() {
    let k = key(1);
    let r = record();
    let rec = r.sign(&k).unwrap();
    let v2 = approval_for(&rec, &r, 2).sign(&k).unwrap();
    let payload = Envelope::parse(&v2).unwrap().payload;
    let text = String::from_utf8(payload).unwrap();
    assert!(text.contains(lp_evidence::APPROVAL_SCHEMA_V2));
    assert!(!text.contains("display_name"));
    assert!(!text.contains("Rita"));
    // Re-labelling a validly signed v1 predicate as v2 (or the reverse), re-signed: refused.
    for (v1, other_type) in [
        (1, lp_evidence::approval_type_v2()),
        (2, lp_evidence::approval_type()),
        (3, lp_evidence::approval_type_v2()),
        (2, lp_evidence::approval_type_v3()),
        (1, lp_evidence::approval_type_v3()),
    ] {
        let mut st = approval_for(&rec, &r, v1).statement();
        st.predicate_type = other_type;
        let forged = Envelope::sign(lp_evidence::PAYLOAD_TYPE_IN_TOTO, st.to_bytes(), &k)
            .unwrap()
            .to_bytes();
        assert!(
            !verify_approval(&forged, &k.public_key(), &rec, Some(&r))
                .0
                .passed()
        );
    }
    // A display name added to a v2 predicate, re-signed: refused (unknown member).
    let mut st = approval_for(&rec, &r, 2).statement();
    if let Value::Object(p) = &mut st.predicate
        && let Some(Value::Object(mut rv)) = p.get("reviewer").cloned()
    {
        rv.insert("display_name", "Rita Reviewer");
        p.insert("reviewer", Value::Object(rv));
    }
    let forged = Envelope::sign(lp_evidence::PAYLOAD_TYPE_IN_TOTO, st.to_bytes(), &k)
        .unwrap()
        .to_bytes();
    assert!(
        !verify_approval(&forged, &k.public_key(), &rec, Some(&r))
            .0
            .passed()
    );
}

fn approval_tamper(v1: u8) {
    let k = key(1);
    let r = record();
    let rec = r.sign(&k).unwrap();
    let bytes = approval_for(&rec, &r, v1).sign(&k).unwrap();
    for i in 0..bytes.len() {
        for mask in [0x01_u8, 0x80] {
            let mut t = bytes.clone();
            t[i] ^= mask;
            assert!(
                !verify_approval(&t, &k.public_key(), &rec, Some(&r))
                    .0
                    .passed(),
                "byte {i} ^ {mask:#04x} not detected"
            );
        }
    }
    let env = Envelope::parse(&bytes).unwrap();
    let doc = Statement::parse(&env.payload).unwrap().to_value();
    let mut paths = Vec::new();
    leaves(&doc, &mut Vec::new(), &mut paths);
    assert!(paths.len() > 12, "{}", paths.len());
    for p in &paths {
        let mut t = env.clone();
        t.payload = to_canonical_bytes(&alter(&doc, p));
        let (v, _) = verify_approval(&t.to_bytes(), &k.public_key(), &rec, Some(&r));
        assert!(!v.passed(), "change of {p:?} not detected");
    }
    // Validly signed but claiming an unauthenticated reviewer: refused.
    let mut st = approval_for(&rec, &r, v1).statement();
    st.predicate = alter(&st.predicate, &["reviewer_authenticated".to_owned()]);
    let forged = Envelope::sign(lp_evidence::PAYLOAD_TYPE_IN_TOTO, st.to_bytes(), &k)
        .unwrap()
        .to_bytes();
    assert!(
        !verify_approval(&forged, &k.public_key(), &rec, Some(&r))
            .0
            .passed()
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Any change to the input files (content, deletion, addition, rename) is named.
    #[test]
    fn any_input_file_change_is_detected(
        which in 0_usize..3,
        op in 0_u8..4,
        byte in any::<u8>(),
    ) {
        let r = record();
        let rec = &r.binding.old;
        let mut actual = rec.files.clone();
        match op {
            0 => {
                let (p, _) = actual[which].clone();
                actual[which] = (p.clone(), sha256(format!("old:{p}{byte}").as_bytes()));
            }
            1 => { actual.remove(which); }
            2 => actual.push((format!("extra{byte}.scl"), sha256(&[byte]))),
            _ => {
                let (p, h) = actual.remove(which);
                actual.push((format!("{p}.renamed"), h));
            }
        }
        actual.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
        let mut v = lp_evidence::Verification::default();
        check_files(&mut v, "old", rec, &actual);
        prop_assert!(!v.passed());
        let mut ok = lp_evidence::Verification::default();
        check_files(&mut ok, "old", rec, &rec.files);
        prop_assert!(ok.passed());
    }

    /// Random record content: any random byte change of the signed file fails verification.
    #[test]
    fn random_records_random_byte_changes(
        reviewer in "[a-z][a-z0-9-]{0,30}",
        reason in "[ -~]{1,80}",
        kind in 0_usize..3,
        pos in any::<prop::sample::Index>(),
        mask in 1_u8..=255,
    ) {
        prop_assume!(!reason.trim().is_empty());
        let k = key(3);
        let mut r = record();
        r.decision.reviewer = reviewer;
        r.decision.reason = reason;
        r.decision.decision = DecisionKind::ALL[kind];
        let bytes = r.sign(&k).unwrap();
        prop_assert!(passes(&bytes, &k));
        let mut t = bytes.clone();
        let i = pos.index(t.len());
        t[i] ^= mask;
        prop_assert!(!passes(&t, &k));
    }
}

// ---- audit log ----

fn entry_input(i: u64) -> EntryInput {
    let mut details = Object::new();
    details.insert(
        "n",
        Value::Int(lp_canon::Int::new(i64::try_from(i).unwrap()).unwrap()),
    );
    EntryInput {
        ts: format!("2026-12-16T10:{:02}:00Z", i % 60),
        actor_id: format!("person-{i}"),
        action: "record".to_owned(),
        object_type: "change-record".to_owned(),
        object_id: format!("CR-{i}"),
        object_hash: sha256(&i.to_le_bytes()),
        details,
    }
}

fn log(n: u64) -> Vec<u8> {
    let k = key(5);
    let mut e =
        AuditEntry::genesis(&k.public_key(), "0.1.0", "admin-1", "2026-12-16T08:00:00Z").unwrap();
    let mut out = e.line();
    for i in 1..=n {
        e = AuditEntry::new(Some(&e), entry_input(i)).unwrap();
        out.extend(e.line());
    }
    out
}

fn lines(b: &[u8]) -> Vec<Vec<u8>> {
    b.split_inclusive(|c| *c == b'\n')
        .map(<[u8]>::to_vec)
        .collect()
}

#[test]
fn audit_chain_verifies_and_names_the_first_broken_entry() {
    let l = log(5);
    assert_eq!(verify_chain(&l).unwrap().len(), 6);
    let mut ls = lines(&l);
    let changed = String::from_utf8(ls[3].clone())
        .unwrap()
        .replace("person-3", "person-9");
    ls[3] = changed.into_bytes();
    let err = verify_chain(&ls.concat()).unwrap_err();
    assert_eq!(err.line, 4, "{err}");
    assert!(err.to_string().contains("seq 3"), "{err}");
}

#[test]
fn audit_genesis_rules() {
    let k = key(5);
    let g =
        AuditEntry::genesis(&k.public_key(), "0.1.0", "admin-1", "2026-12-16T08:00:00Z").unwrap();
    assert_eq!(g.input.object_id, k.public_key().key_id());
    let mut bad = entry_input(1);
    bad.action = "genesis".to_owned();
    assert!(AuditEntry::new(Some(&g), bad).is_err());
    assert!(AuditEntry::new(None, entry_input(1)).is_err());
    let mut bad = entry_input(1);
    bad.action = "delete-everything".to_owned();
    assert!(AuditEntry::new(Some(&g), bad).is_err());
}

#[test]
fn audit_truncation_is_detected_only_with_a_checkpoint() {
    let k = key(5);
    let l = log(6);
    let cp = sign_checkpoint(&l, "2026-12-16T12:00:00Z", &k).unwrap();
    assert!(verify_log(&l, Some((&cp, &k.public_key()))).passed());
    let ls = lines(&l);
    let cut = ls[..5].concat();
    // Without an anchor the shorter chain is internally consistent ...
    let v = verify_log(&cut, None);
    assert!(v.passed());
    assert!(v.checks.iter().any(|c| c.status == Status::Skipped));
    // ... with the checkpoint the cut is detected.
    let v = verify_log(&cut, Some((&cp, &k.public_key())));
    assert!(!v.passed(), "{}", v.render_text());
    assert!(v.render_text().contains("cut off the end"));
    // A checkpoint by another key is refused.
    assert!(!verify_log(&l, Some((&cp, &key(6).public_key()))).passed());
    // Appending after a checkpoint keeps it valid.
    let entries = verify_chain(&l).unwrap();
    let next = AuditEntry::new(entries.last(), entry_input(7)).unwrap();
    let longer = [l.clone(), next.line()].concat();
    assert!(verify_log(&longer, Some((&cp, &k.public_key()))).passed());
    // A full rewrite (same length, recomputed chain) is detected by the checkpoint.
    let k2 = key(5);
    let mut e =
        AuditEntry::genesis(&k2.public_key(), "0.1.0", "admin-2", "2026-12-16T08:00:00Z").unwrap();
    let mut rewritten = e.line();
    for i in 1..=6 {
        e = AuditEntry::new(Some(&e), entry_input(i)).unwrap();
        rewritten.extend(e.line());
    }
    assert!(verify_chain(&rewritten).is_ok());
    assert!(!verify_log(&rewritten, Some((&cp, &k.public_key()))).passed());
}

/// M8 review F-07: an approval that carries the log head detects a log cut back below it.
#[test]
fn audit_anchor_in_an_approval_detects_a_cut_log() {
    let k = key(5);
    let l = log(6);
    let entries = verify_chain(&l).unwrap();
    let r = record();
    let mut ap = approval_for(b"record file", &r, 2);
    ap.audit_anchor = Some(lp_evidence::AuditAnchor {
        seq: 4,
        entry_hash: entries[4].entry_hash,
    });
    let signed = ap.sign(&k).unwrap();
    let mut v = lp_evidence::Verification::default();
    lp_evidence::audit::verify_anchor_from_approval(&l, &signed, &k.public_key(), &mut v);
    assert!(v.passed(), "{}", v.render_text());
    let cut = lines(&l)[..4].concat();
    let mut v = lp_evidence::Verification::default();
    lp_evidence::audit::verify_anchor_from_approval(&cut, &signed, &k.public_key(), &mut v);
    assert!(!v.passed());
    assert!(
        v.render_text().contains("cut off the end"),
        "{}",
        v.render_text()
    );
    // Another key's approval is not trusted.
    let mut v = lp_evidence::Verification::default();
    lp_evidence::audit::verify_anchor_from_approval(&l, &signed, &key(6).public_key(), &mut v);
    assert!(!v.passed());
}

#[test]
fn audit_checkpoint_bytes_are_tamper_evident() {
    let k = key(5);
    let l = log(3);
    let cp = sign_checkpoint(&l, "2026-12-16T12:00:00Z", &k).unwrap();
    for i in 0..cp.len() {
        let mut t = cp.clone();
        t[i] ^= 0x01;
        assert!(
            !verify_log(&l, Some((&t, &k.public_key()))).passed(),
            "byte {i}"
        );
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Deletion, insertion (duplicate), reordering and modification of entries, and partial
    /// last lines, are all detected by the chain alone.
    #[test]
    fn audit_any_modification_is_detected(
        n in 2_u64..12,
        op in 0_u8..6,
        a in any::<prop::sample::Index>(),
        b in any::<prop::sample::Index>(),
        mask in 1_u8..=255,
    ) {
        let l = log(n);
        prop_assert!(verify_chain(&l).is_ok());
        let mut ls = lines(&l);
        let len = ls.len();
        let i = a.index(len);
        let j = b.index(len);
        let tampered: Vec<u8> = match op {
            0 => {
                // delete one entry that is not the last (the last is the truncation case)
                let i = a.index(len - 1);
                ls.remove(i);
                ls.concat()
            }
            1 => {
                // duplicate an entry somewhere
                let dup = ls[i].clone();
                ls.insert(j, dup);
                ls.concat()
            }
            2 => {
                prop_assume!(i != j);
                ls.swap(i, j);
                ls.concat()
            }
            3 => {
                // flip any byte of any line (including the line end)
                let line = &mut ls[i];
                let k = b.index(line.len());
                line[k] ^= mask;
                ls.concat()
            }
            4 => {
                // cut inside the last line
                let mut c = l.clone();
                let k = 1 + b.index(ls[len - 1].len() - 1);
                c.truncate(c.len() - k);
                c
            }
            _ => {
                // insert a well-formed entry that chains to its predecessor but breaks the next
                let entries = verify_chain(&l).unwrap();
                prop_assume!(i + 1 < len);
                let fake = AuditEntry::new(Some(&entries[i]), entry_input(99)).unwrap();
                ls.insert(i + 1, fake.line());
                ls.concat()
            }
        };
        prop_assert!(verify_chain(&tampered).is_err());
    }
}

// ---------------------------------------------------------------- binding transfer (EV-21)

#[test]
fn binding_transfer_round_trips_and_refuses_any_change() {
    for with_list in [false, true] {
        let mut b = record().binding;
        if !with_list {
            b.vendor_compare = None;
        }
        let v = b.to_transfer_value();
        assert_eq!(Binding::from_transfer_value(&v).unwrap(), b);
        let mut paths = Vec::new();
        leaves(&v, &mut Vec::new(), &mut paths);
        assert!(paths.len() > 20, "{}", paths.len());
        for p in &paths {
            let t = alter(&v, p);
            match Binding::from_transfer_value(&t) {
                Err(_) => {}
                // A change the parser accepts must change the binding (and so the record hash).
                Ok(x) => assert_ne!(x.record_hash(), b.record_hash(), "{p:?}"),
            }
        }
        // A subject dropped, added or reordered: refused.
        if let Value::Object(o) = &v
            && let Some(Value::Array(subs)) = o.get("subjects")
        {
            let mut fewer = o.clone();
            fewer.insert("subjects", Value::Array(subs[1..].to_vec()));
            assert!(Binding::from_transfer_value(&Value::Object(fewer)).is_err());
            let mut more = subs.clone();
            more.push(subs[0].clone());
            let mut o2 = o.clone();
            o2.insert("subjects", Value::Array(more));
            assert!(Binding::from_transfer_value(&Value::Object(o2)).is_err());
            let mut rev = subs.clone();
            rev.reverse();
            let mut o3 = o.clone();
            o3.insert("subjects", Value::Array(rev));
            assert!(Binding::from_transfer_value(&Value::Object(o3)).is_err());
        }
    }
}
