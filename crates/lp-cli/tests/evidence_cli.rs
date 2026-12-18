//! End-to-end tests of `logicproof keygen | record | verify | audit` on SYNTHETIC fixtures
//! (self-authored SCL and SimaticML-like XML, not vendor exports). Keys are throwaway keys
//! generated into the cargo target temp directory; nothing is written into the source tree.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::many_single_char_names,
    clippy::too_many_lines,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const OLD: &str = "ORGANIZATION_BLOCK \"Main\"\nBEGIN\n  \"Q_SF1\" := \"a\" AND \"b\"; // interlock\n  \"lamp\" := \"c\";\nEND_ORGANIZATION_BLOCK\n";

const TAGS: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- SYNTHETIC LogicProof test fixture (lp-cli). Not a TIA Portal export. -->\n<Document><Engineering version=\"V19\" /><SW.Tags.PlcTagTable ID=\"0\"><AttributeList><Name>IO</Name></AttributeList><ObjectList>\
<SW.Tags.PlcTag ID=\"1\" CompositionName=\"Tags\"><AttributeList><DataTypeName>Bool</DataTypeName><LogicalAddress>%I0.0</LogicalAddress><Name>a</Name></AttributeList></SW.Tags.PlcTag>\
<SW.Tags.PlcTag ID=\"2\" CompositionName=\"Tags\"><AttributeList><DataTypeName>Bool</DataTypeName><LogicalAddress>%I0.1</LogicalAddress><Name>b</Name></AttributeList></SW.Tags.PlcTag>\
<SW.Tags.PlcTag ID=\"3\" CompositionName=\"Tags\"><AttributeList><DataTypeName>Bool</DataTypeName><LogicalAddress>%I0.2</LogicalAddress><Name>c</Name></AttributeList></SW.Tags.PlcTag>\
<SW.Tags.PlcTag ID=\"5\" CompositionName=\"Tags\"><AttributeList><DataTypeName>Bool</DataTypeName><LogicalAddress>%Q0.0</LogicalAddress><Name>Q_SF1</Name></AttributeList></SW.Tags.PlcTag>\
<SW.Tags.PlcTag ID=\"6\" CompositionName=\"Tags\"><AttributeList><DataTypeName>Bool</DataTypeName><LogicalAddress>%Q0.1</LogicalAddress><Name>lamp</Name></AttributeList></SW.Tags.PlcTag>\
</ObjectList></SW.Tags.PlcTagTable></Document>\n";

const REGISTER: &str = r#"{"schema":"logicproof.sf-register/1","safety_functions":[
    {"id":"SF-1","name":"Interlock","outputs":[{"ref":"\"Q_SF1\""}],"status":"confirmed",
     "confirmed_by":"Test","confirmed_at":"2026-12-16"}]}"#;

const HINTS: &str = r#"{"schema":"logicproof.model-hints/1","standard_io":["lamp"]}"#;

const AT: &str = "2026-12-16T09:30:00Z";

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("evidence-{name}"));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Self(d)
    }

    fn p(&self, rel: &str) -> String {
        self.0.join(rel).to_string_lossy().into_owned()
    }

    fn write(&self, rel: &str, text: &str) {
        let p = self.0.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    /// Old and new project folders, register, hints and a key pair.
    fn project(name: &str) -> Self {
        let d = Self::new(name);
        d.write("old/main.scl", OLD);
        d.write("old/PLC tags/IO.xml", TAGS);
        d.write(
            "new/main.scl",
            &OLD.replace("\"a\" AND \"b\"", "\"a\" OR \"b\""),
        );
        d.write("new/PLC tags/IO.xml", TAGS);
        d.write("register.json", REGISTER);
        d.write("hints.json", HINTS);
        let o = run(&["keygen", "--out", &d.p("k")]);
        assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
        d
    }

    fn record(&self, out: &str, extra: &[&str]) -> Output {
        let mut a = vec![
            "record".to_owned(),
            "--register".to_owned(),
            self.p("register.json"),
            "--hints".to_owned(),
            self.p("hints.json"),
            "--reviewer".to_owned(),
            "person-7f3a".to_owned(),
            "--decision".to_owned(),
            "approved".to_owned(),
            "--reason".to_owned(),
            "SF-1 retest planned".to_owned(),
            "--at".to_owned(),
            AT.to_owned(),
            "--key".to_owned(),
            self.p("k.key"),
            "--out".to_owned(),
            self.p(out),
        ];
        a.extend(extra.iter().map(|s| (*s).to_owned()));
        a.push(self.p("old"));
        a.push(self.p("new"));
        run_owned(&a)
    }

    fn verify_full(&self, record: &str, pubkey: &str) -> Output {
        run(&[
            "verify",
            "--pubkey",
            &self.p(pubkey),
            "--old",
            &self.p("old"),
            "--new",
            &self.p("new"),
            "--register",
            &self.p("register.json"),
            "--hints",
            &self.p("hints.json"),
            "--report",
            &self.p("impact.json"),
            &self.p(record),
        ])
    }
}

fn run_owned(args: &[String]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_logicproof"))
        // Messages in English whatever the locale of the machine (ADR-0048).
        .env("LOGICPROOF_LANG", "en")
        .args(args)
        .output()
        .unwrap()
}

fn run(args: &[&str]) -> Output {
    run_owned(&args.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn failed_checks(o: &Output) -> Vec<String> {
    stdout(o)
        .lines()
        .filter(|l| l.starts_with("FAILED"))
        .map(str::to_owned)
        .collect()
}

#[test]
fn keygen_writes_private_key_0600_and_never_prints_it() {
    let d = Dir::new("keygen");
    let o = run(&["keygen", "--out", &d.p("k")]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    let key = std::fs::read_to_string(d.p("k.key")).unwrap();
    assert!(key.starts_with("-----BEGIN PRIVATE KEY-----"));
    let b64 = key.lines().nth(1).unwrap();
    assert!(!stdout(&o).contains(b64));
    assert!(!stderr(&o).contains(b64));
    assert!(
        std::fs::read_to_string(d.p("k.pub"))
            .unwrap()
            .starts_with("-----BEGIN PUBLIC KEY-----")
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(d.p("k.key"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }
    // Never overwritten.
    let again = run(&["keygen", "--out", &d.p("k")]);
    assert_eq!(again.status.code(), Some(2));
    assert_eq!(std::fs::read_to_string(d.p("k.key")).unwrap(), key);
}

#[cfg(unix)]
#[test]
fn record_refuses_a_key_readable_by_others() {
    use std::os::unix::fs::PermissionsExt as _;
    let d = Dir::project("perm");
    std::fs::set_permissions(d.p("k.key"), std::fs::Permissions::from_mode(0o644)).unwrap();
    let o = d.record("r.dsse.json", &[]);
    assert_eq!(o.status.code(), Some(2));
    assert!(stderr(&o).contains("chmod 600"), "{}", stderr(&o));
    assert!(!Path::new(&d.p("r.dsse.json")).exists());
}

#[test]
fn record_then_verify_passes_and_is_deterministic() {
    let d = Dir::project("roundtrip");
    let o = d.record("r.dsse.json", &["--report-out", &d.p("impact.json")]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert!(stdout(&o).contains("SF-1: affected"), "{}", stdout(&o));
    let v = d.verify_full("r.dsse.json", "k.pub");
    assert_eq!(v.status.code(), Some(0), "{}", stdout(&v));
    let text = stdout(&v);
    for check in [
        "signature",
        "record.hash",
        "inputs.old.files",
        "inputs.new.files",
        "register.content",
        "report.analysis-hash",
        "analysis.rerun",
        "analysis.impact-hash",
        "analysis.diff-hash",
    ] {
        assert!(
            text.lines()
                .any(|l| l.starts_with("ok") && l.contains(check)),
            "{check} not ok:\n{text}"
        );
    }
    assert!(text.contains("does not show that the analysis is correct"));
    // Same inputs, decision and key: byte-identical record.
    let o2 = d.record("r2.dsse.json", &[]);
    assert_eq!(o2.status.code(), Some(0), "{}", stderr(&o2));
    assert_eq!(
        std::fs::read(d.p("r.dsse.json")).unwrap(),
        std::fs::read(d.p("r2.dsse.json")).unwrap()
    );
    // The record file is never overwritten.
    let o3 = d.record("r.dsse.json", &[]);
    assert_eq!(o3.status.code(), Some(2));
    // Signature-only verification (no input files) passes with skipped checks.
    let v = run(&["verify", "--pubkey", &d.p("k.pub"), &d.p("r.dsse.json")]);
    assert_eq!(v.status.code(), Some(0), "{}", stdout(&v));
    assert!(stdout(&v).contains("skipped"));
}

#[test]
fn verify_detects_every_kind_of_tampering() {
    let d = Dir::project("tamper");
    let o = d.record("r.dsse.json", &["--report-out", &d.p("impact.json")]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    let rec = std::fs::read(d.p("r.dsse.json")).unwrap();

    // Wrong key.
    let o = run(&["keygen", "--out", &d.p("other")]);
    assert_eq!(o.status.code(), Some(0));
    let v = d.verify_full("r.dsse.json", "other.pub");
    assert_eq!(v.status.code(), Some(1));
    assert!(
        failed_checks(&v).iter().any(|l| l.contains("signature")),
        "{}",
        stdout(&v)
    );

    // Any byte of the record (sampled: every 7th byte, plus first and last).
    let mut positions: Vec<usize> = (0..rec.len()).step_by(7).collect();
    positions.push(rec.len() - 1);
    for i in positions {
        let mut t = rec.clone();
        t[i] ^= 0x01;
        std::fs::write(d.p("t.dsse.json"), &t).unwrap();
        let v = run(&["verify", "--pubkey", &d.p("k.pub"), &d.p("t.dsse.json")]);
        assert_eq!(v.status.code(), Some(1), "byte {i}: {}", stdout(&v));
    }

    // Each input file, the register, the hints and the report, one byte changed in turn.
    for rel in [
        "old/main.scl",
        "old/PLC tags/IO.xml",
        "new/main.scl",
        "new/PLC tags/IO.xml",
        "register.json",
        "hints.json",
        "impact.json",
    ] {
        let orig = std::fs::read(d.p(rel)).unwrap();
        for i in [0, orig.len() / 2, orig.len() - 1] {
            let mut t = orig.clone();
            t[i] ^= 0x20;
            std::fs::write(d.p(rel), &t).unwrap();
            let v = d.verify_full("r.dsse.json", "k.pub");
            assert_eq!(v.status.code(), Some(1), "{rel} byte {i}: {}", stdout(&v));
            assert!(!failed_checks(&v).is_empty());
        }
        std::fs::write(d.p(rel), &orig).unwrap();
    }

    // An extra file and a deleted file are named.
    d.write("new/extra.scl", "// x\n");
    let v = d.verify_full("r.dsse.json", "k.pub");
    assert_eq!(v.status.code(), Some(1));
    assert!(stdout(&v).contains("extra: extra.scl"), "{}", stdout(&v));
    std::fs::remove_file(d.p("new/extra.scl")).unwrap();
    std::fs::remove_file(d.p("old/main.scl")).unwrap();
    let v = d.verify_full("r.dsse.json", "k.pub");
    assert_eq!(v.status.code(), Some(1));
    assert!(stdout(&v).contains("missing: main.scl"), "{}", stdout(&v));
    d.write("old/main.scl", OLD);

    // Untouched again: passes.
    let v = d.verify_full("r.dsse.json", "k.pub");
    assert_eq!(v.status.code(), Some(0), "{}", stdout(&v));
}

#[test]
fn audit_log_append_verify_checkpoint_and_tampering() {
    let d = Dir::project("audit");
    let log = d.p("audit.log");
    let o = run(&[
        "audit",
        "init",
        &log,
        "--pubkey",
        &d.p("k.pub"),
        "--actor",
        "admin-1",
        "--at",
        AT,
    ]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    let h = "a".repeat(64);
    for i in 1..=4 {
        let o = run(&[
            "audit",
            "append",
            &log,
            "--actor",
            &format!("person-{i}"),
            "--action",
            "record",
            "--object-type",
            "change-record",
            "--object-id",
            &format!("CR-{i}"),
            "--object-hash",
            &h,
            "--at",
            AT,
        ]);
        assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    }
    let o = run(&[
        "audit",
        "checkpoint",
        &log,
        "--key",
        &d.p("k.key"),
        "--at",
        AT,
        "--out",
        &d.p("cp.json"),
    ]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    let ok = run(&[
        "audit",
        "verify",
        &log,
        "--checkpoint",
        &d.p("cp.json"),
        "--pubkey",
        &d.p("k.pub"),
    ]);
    assert_eq!(ok.status.code(), Some(0), "{}", stdout(&ok));

    let orig = std::fs::read(&log).unwrap();
    let lines: Vec<&[u8]> = orig.split_inclusive(|c| *c == b'\n').collect();
    let variants: Vec<(&str, Vec<u8>)> = vec![
        ("delete", [lines[0], lines[1], lines[3], lines[4]].concat()),
        (
            "duplicate",
            [lines[0], lines[1], lines[2], lines[2], lines[3], lines[4]].concat(),
        ),
        (
            "reorder",
            [lines[0], lines[2], lines[1], lines[3], lines[4]].concat(),
        ),
        (
            "modify",
            String::from_utf8(orig.clone())
                .unwrap()
                .replacen("person-2", "person-9", 1)
                .into_bytes(),
        ),
        ("truncate-tail", [lines[0], lines[1], lines[2]].concat()),
        ("partial-line", orig[..orig.len() - 5].to_vec()),
    ];
    for (what, bytes) in variants {
        std::fs::write(&log, &bytes).unwrap();
        let v = run(&[
            "audit",
            "verify",
            &log,
            "--checkpoint",
            &d.p("cp.json"),
            "--pubkey",
            &d.p("k.pub"),
        ]);
        assert_eq!(v.status.code(), Some(1), "{what}: {}", stdout(&v));
        // Append refuses to extend a broken log (the cut-off tail is only visible with the
        // checkpoint, so append accepts it).
        if what != "truncate-tail" {
            let a = run(&[
                "audit",
                "append",
                &log,
                "--actor",
                "p",
                "--action",
                "record",
                "--object-type",
                "change-record",
                "--object-id",
                "X",
                "--object-hash",
                &h,
                "--at",
                AT,
            ]);
            assert_eq!(a.status.code(), Some(1), "{what}");
            assert_eq!(std::fs::read(&log).unwrap(), bytes, "{what}: log changed");
        }
    }
    std::fs::write(&log, &orig).unwrap();
    let bad = run(&[
        "audit",
        "append",
        &log,
        "--actor",
        "p",
        "--action",
        "rewrite-history",
        "--object-type",
        "change-record",
        "--object-id",
        "X",
        "--object-hash",
        &h,
        "--at",
        AT,
    ]);
    assert_eq!(bad.status.code(), Some(2));
}

/// `--expect-head <seq>:<entry_hash>` (M8 re-check N-05): a head recorded outside the data
/// folder detects a log that was cut back or swapped for another consistent copy, which a
/// checkpoint kept next to the log cannot.
#[test]
fn audit_verify_checks_an_expected_head() {
    let d = Dir::project("expect-head");
    let log = d.p("audit.log");
    let init = |p: &str| {
        let o = run(&[
            "audit",
            "init",
            p,
            "--pubkey",
            &d.p("k.pub"),
            "--actor",
            "admin-1",
            "--at",
            AT,
        ]);
        assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    };
    let append = |p: &str, who: &str| {
        let o = run(&[
            "audit",
            "append",
            p,
            "--actor",
            who,
            "--action",
            "record",
            "--object-type",
            "change-record",
            "--object-id",
            "CR-1",
            "--object-hash",
            &"a".repeat(64),
            "--at",
            AT,
        ]);
        assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    };
    init(&log);
    append(&log, "person-1");
    append(&log, "person-2");
    let text = std::fs::read_to_string(&log).unwrap();
    let hash_of = |line: &str| {
        let at = line.find("\"entry_hash\":\"").unwrap() + "\"entry_hash\":\"".len();
        line[at..at + 64].to_owned()
    };
    let lines: Vec<&str> = text.lines().collect();
    let head = format!("2:{}", hash_of(lines[2]));
    let verify = |p: &str, expect: &str| run(&["audit", "verify", p, "--expect-head", expect]);

    let ok = verify(&log, &head);
    assert_eq!(ok.status.code(), Some(0), "{}", stdout(&ok));
    assert!(
        stdout(&ok).contains("audit.expected-head"),
        "{}",
        stdout(&ok)
    );
    // An older head is still in the log: fine (the log only grew).
    let ok = verify(&log, &format!("1:{}", hash_of(lines[1])));
    assert_eq!(ok.status.code(), Some(0), "{}", stdout(&ok));

    // Cut back to an earlier, internally consistent state: refused.
    std::fs::write(&log, format!("{}\n{}\n", lines[0], lines[1])).unwrap();
    let cut = verify(&log, &head);
    assert_eq!(cut.status.code(), Some(1), "{}", stdout(&cut));
    assert!(
        stdout(&cut).contains("before the expected head"),
        "{}",
        stdout(&cut)
    );

    // Swapped for another consistent log of the same length: refused.
    let other = d.p("other.log");
    init(&other);
    append(&other, "person-1");
    append(&other, "person-3");
    let swap = verify(&other, &head);
    assert_eq!(swap.status.code(), Some(1), "{}", stdout(&swap));
    assert!(stdout(&swap).contains("differs"), "{}", stdout(&swap));

    // A malformed value is a usage error.
    for bad in ["2", "x:00", &format!("2:{}", "z".repeat(64))] {
        assert_eq!(verify(&other, bad).status.code(), Some(2), "{bad}");
    }
}

/// A `logicproof.vendor-compare/1` list for the fixture (the person states that `Main` was
/// shown as changed by the vendor compare, filter `all`).
const VENDOR: &str = r#"{"schema":"logicproof.vendor-compare/1","filter":"all","source":"typed from the compare editor (test)","changed":[{"name":"Main"}]}"#;

fn verify_vendor(d: &Dir, record: &str, vendor: Option<&str>) -> Output {
    let mut a = vec![
        "verify".to_owned(),
        "--pubkey".to_owned(),
        d.p("k.pub"),
        "--old".to_owned(),
        d.p("old"),
        "--new".to_owned(),
        d.p("new"),
        "--register".to_owned(),
        d.p("register.json"),
        "--hints".to_owned(),
        d.p("hints.json"),
    ];
    if let Some(v) = vendor {
        a.extend(["--vendor-compare".to_owned(), d.p(v)]);
    }
    a.push(d.p(record));
    run_owned(&a)
}

fn check_line<'a>(text: &'a str, name: &str) -> &'a str {
    text.lines()
        .find(|l| l.split_whitespace().nth(1) == Some(name))
        .unwrap_or_else(|| panic!("no check {name}:\n{text}"))
}

#[test]
fn record_binds_the_vendor_compare_list_and_verify_recomputes_it() {
    let d = Dir::project("vendor");
    d.write("vc.json", VENDOR);
    // Both options or neither.
    let o = d.record("x.dsse.json", &["--vendor-compare", &d.p("vc.json")]);
    assert_eq!(o.status.code(), Some(2), "{}", stderr(&o));
    let o = d.record("x.dsse.json", &["--vendor-compare-typed-by", "person-7f3a"]);
    assert_eq!(o.status.code(), Some(2), "{}", stderr(&o));
    assert!(!Path::new(&d.p("x.dsse.json")).exists());

    let o = d.record(
        "r.dsse.json",
        &[
            "--vendor-compare",
            &d.p("vc.json"),
            "--vendor-compare-typed-by",
            "person-7f3a",
        ],
    );
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert!(
        stdout(&o).contains("logicproof.record-binding/2"),
        "{}",
        stdout(&o)
    );
    let rec = std::fs::read_to_string(d.p("r.dsse.json")).unwrap();
    // Without a list the record stays schema 1 (unchanged format).
    let o = d.record("plain.dsse.json", &[]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert_ne!(
        rec.as_bytes(),
        std::fs::read(d.p("plain.dsse.json")).unwrap()
    );

    // Full verification with the list: every check passes, including the re-run.
    let v = verify_vendor(&d, "r.dsse.json", Some("vc.json"));
    assert_eq!(v.status.code(), Some(0), "{}", stdout(&v));
    let text = stdout(&v);
    for name in [
        "vendor-compare",
        "vendor-compare.file",
        "vendor-compare.content",
        "analysis.rerun",
        "analysis.impact-hash",
    ] {
        assert!(check_line(&text, name).starts_with("ok"), "{name}:\n{text}");
    }
    assert!(
        check_line(&text, "vendor-compare").contains("person-7f3a"),
        "{text}"
    );

    // Without the list: the binding checks are skipped, nothing fails.
    let v = verify_vendor(&d, "r.dsse.json", None);
    assert_eq!(v.status.code(), Some(0), "{}", stdout(&v));
    assert!(check_line(&stdout(&v), "vendor-compare.file").starts_with("skipped"));

    // A changed list (other bytes, same content) fails the file check only; other content
    // fails both.
    d.write("vc2.json", &format!("{VENDOR}\n"));
    let v = verify_vendor(&d, "r.dsse.json", Some("vc2.json"));
    assert_eq!(v.status.code(), Some(1), "{}", stdout(&v));
    let text = stdout(&v);
    assert!(check_line(&text, "vendor-compare.file").starts_with("FAILED"));
    assert!(check_line(&text, "vendor-compare.content").starts_with("ok"));
    d.write("vc3.json", &VENDOR.replace("\"Main\"", "\"Other\""));
    let v = verify_vendor(&d, "r.dsse.json", Some("vc3.json"));
    assert_eq!(v.status.code(), Some(1), "{}", stdout(&v));
    assert!(check_line(&stdout(&v), "vendor-compare.content").starts_with("FAILED"));

    // A schema-1 record given a list: the list is not part of that record.
    let v = verify_vendor(&d, "plain.dsse.json", Some("vc.json"));
    assert_eq!(v.status.code(), Some(1), "{}", stdout(&v));

    // Who typed the list is signed: changing it in the payload breaks the signature.
    let mut env = lp_evidence::Envelope::parse(rec.as_bytes()).unwrap();
    let payload = String::from_utf8(env.payload.clone()).unwrap();
    assert_eq!(payload.matches(r#""typed_by":"person-7f3a""#).count(), 1);
    env.payload = payload
        .replace(r#""typed_by":"person-7f3a""#, r#""typed_by":"person-0000""#)
        .into_bytes();
    std::fs::write(d.p("t.dsse.json"), env.to_bytes()).unwrap();
    let v = verify_vendor(&d, "t.dsse.json", Some("vc.json"));
    assert_eq!(v.status.code(), Some(1), "{}", stdout(&v));
}

#[test]
fn impact_with_a_vendor_list_says_it_is_not_bound_as_evidence() {
    let d = Dir::project("vendor-impact");
    d.write("vc.json", VENDOR);
    let o = run(&[
        "impact",
        "--register",
        &d.p("register.json"),
        "--hints",
        &d.p("hints.json"),
        "--vendor-compare",
        &d.p("vc.json"),
        &d.p("old"),
        &d.p("new"),
    ]);
    assert!(matches!(o.status.code(), Some(0 | 1)), "{}", stderr(&o));
    assert!(
        stdout(&o).contains("This reconciliation is not bound as evidence"),
        "{}",
        stdout(&o)
    );
}

#[test]
fn verify_checks_an_approval_statement_against_the_record() {
    use lp_evidence::{Approval, FileSigner, Reviewer, Signer as _, verify_record};
    let d = Dir::project("approval");
    let o = d.record("r.dsse.json", &[]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    let rec_bytes = std::fs::read(d.p("r.dsse.json")).unwrap();
    let signer = FileSigner::from_pem(&std::fs::read_to_string(d.p("k.key")).unwrap()).unwrap();
    let (_, rec) = verify_record(&rec_bytes, &signer.public_key());
    let rec = rec.unwrap();
    // approval/v2 (what lp-server writes: no name) and, with `v1`, the M7 approval/v1.
    let approval_v = |rec_file: &[u8], v1: bool| Approval {
        record_sha256: lp_canon::sha256(rec_file),
        record_hash: rec.binding.record_hash(),
        reviewer: Reviewer {
            id: rec.decision.reviewer.clone(),
            display_name: v1.then(|| "Rita Reviewer".to_owned()),
            role: "safety-approver".to_owned(),
        },
        reauthentication: "password".to_owned(),
        policy_id: "lp.four-eyes.default".to_owned(),
        policy_version: 1,
        reason: rec.decision.reason.clone(),
        at: rec.decision.at.clone(),
        audit_anchor: None,
        dispositions: None,
    };
    let approval = |rec_file: &[u8]| approval_v(rec_file, false);
    let ap = approval(&rec_bytes).sign(&signer).unwrap();
    std::fs::write(d.p("a.json"), &ap).unwrap();
    let ap1 = approval_v(&rec_bytes, true).sign(&signer).unwrap();
    std::fs::write(d.p("a1.json"), &ap1).unwrap();
    let verify = |record: &str, approval: &str| {
        run(&[
            "verify",
            "--pubkey",
            &d.p("k.pub"),
            "--approval",
            &d.p(approval),
            &d.p(record),
        ])
    };
    let v = verify("r.dsse.json", "a.json");
    assert_eq!(v.status.code(), Some(0), "{}", stdout(&v));
    let text = stdout(&v);
    for name in [
        "approval.signature",
        "approval.reviewer",
        "approval.record-file",
        "approval.record-hash",
        "approval.decision",
    ] {
        assert!(check_line(&text, name).starts_with("ok"), "{name}:\n{text}");
    }
    assert!(text.contains("logicproof.approval/2"), "{text}");
    assert!(!text.contains("Rita Reviewer"), "{text}");
    // approval/v1 statements made before v2 still verify, and name the person.
    let v = verify("r.dsse.json", "a1.json");
    assert_eq!(v.status.code(), Some(0), "{}", stdout(&v));
    let text = stdout(&v);
    assert!(text.contains("logicproof.approval/1"), "{text}");
    assert!(text.contains("Rita Reviewer"), "{text}");

    // Any byte of the approval (sampled).
    let mut positions: Vec<usize> = (0..ap.len()).step_by(11).collect();
    positions.push(ap.len() - 1);
    for i in positions {
        let mut t = ap.clone();
        t[i] ^= 0x01;
        std::fs::write(d.p("t.json"), &t).unwrap();
        let v = verify("r.dsse.json", "t.json");
        assert_eq!(v.status.code(), Some(1), "byte {i}: {}", stdout(&v));
    }
    // Another record (same inputs, other reason): the approval is not for it.
    let o = run_owned(
        &[
            "record",
            "--register",
            &d.p("register.json"),
            "--hints",
            &d.p("hints.json"),
            "--reviewer",
            "person-7f3a",
            "--decision",
            "approved",
            "--reason",
            "SF-1 retest planned and done",
            "--at",
            AT,
            "--key",
            &d.p("k.key"),
            "--out",
            &d.p("other.dsse.json"),
            &d.p("old"),
            &d.p("new"),
        ]
        .map(str::to_owned),
    );
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    let v = verify("other.dsse.json", "a.json");
    assert_eq!(v.status.code(), Some(1), "{}", stdout(&v));
    let text = stdout(&v);
    assert!(check_line(&text, "approval.record-file").starts_with("FAILED"));
    assert!(check_line(&text, "approval.decision").starts_with("FAILED"));
    // Signed by another key.
    let other = FileSigner::from_seed(&[9; 32]);
    std::fs::write(d.p("o.json"), approval(&rec_bytes).sign(&other).unwrap()).unwrap();
    let v = verify("r.dsse.json", "o.json");
    assert_eq!(v.status.code(), Some(1), "{}", stdout(&v));
    assert!(check_line(&stdout(&v), "approval.signature").starts_with("FAILED"));
    // A missing approval file is a usage/I-O error.
    let v = verify("r.dsse.json", "missing.json");
    assert_eq!(v.status.code(), Some(2), "{}", stdout(&v));
}

#[test]
fn record_with_rules_binds_schema_3_and_verify_re_runs_the_rules() {
    let d = Dir::project("rules");
    // Without --rules: schema 1, byte-identical to a record made before rules existed.
    let o = d.record("plain.dsse.json", &[]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert!(!stdout(&o).contains("rules "), "{}", stdout(&o));
    let o = d.record(
        "r.dsse.json",
        &["--rules", "--report-out", &d.p("impact.json")],
    );
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    let out = stdout(&o);
    assert!(out.contains("logicproof.record-binding/3"), "{out}");
    assert!(
        out.contains("rules       logicproof.safety-rules 2026.1:"),
        "{out}"
    );
    // The bound report carries the rule section; the verdicts are those of the plain record.
    let report = std::fs::read_to_string(d.p("impact.json")).unwrap();
    assert!(report.contains("\"rules\":{"), "{report}");
    let plain = std::fs::read_to_string(d.p("plain.dsse.json")).unwrap();
    let with = std::fs::read_to_string(d.p("r.dsse.json")).unwrap();
    let verdicts = |rec: &str| {
        let env = lp_evidence::Envelope::parse(rec.as_bytes()).unwrap();
        let p = String::from_utf8(env.payload).unwrap();
        let i = p.find("\"functions\":").unwrap();
        p[i..i + p[i..].find(']').unwrap()].to_owned()
    };
    assert_eq!(verdicts(&plain), verdicts(&with));
    // Full verification re-runs the analysis with the rules: every check passes.
    let v = d.verify_full("r.dsse.json", "k.pub");
    assert_eq!(v.status.code(), Some(0), "{}", stdout(&v));
    let text = stdout(&v);
    for name in [
        "rules",
        "analysis.rerun",
        "analysis.impact-hash",
        "report.file",
    ] {
        assert!(check_line(&text, name).starts_with("ok"), "{name}:\n{text}");
    }
    assert!(
        check_line(&text, "rules").contains("never a verdict"),
        "{text}"
    );
    // The binding names the rule set: relabelling the schema breaks the signature.
    let mut env = lp_evidence::Envelope::parse(with.as_bytes()).unwrap();
    let payload = String::from_utf8(env.payload.clone()).unwrap();
    env.payload = payload
        .replace("record-binding/3", "record-binding/1")
        .into_bytes();
    std::fs::write(d.p("t.dsse.json"), env.to_bytes()).unwrap();
    let v = d.verify_full("t.dsse.json", "k.pub");
    assert_eq!(v.status.code(), Some(1), "{}", stdout(&v));
}

/// A SYNTHETIC uncalled FC with `n` assignments: enough op nodes to pass a low
/// `--max-graph-nodes` (ADR-0060). Self-authored SCL, not a vendor export.
fn bulk_fc(n: usize) -> String {
    use std::fmt::Write as _;
    let mut t = String::from("FUNCTION \"Bulk\" : Void\nVAR_TEMP\n");
    for i in 0..8 {
        writeln!(t, "  t{i} : Bool;").unwrap();
    }
    t.push_str("END_VAR\nBEGIN\n");
    for i in 0..n {
        writeln!(
            t,
            "  #t{} := #t{} AND #t{};",
            i % 8,
            (i + 1) % 8,
            (i + 3) % 8
        )
        .unwrap();
    }
    t.push_str("END_FUNCTION\n");
    t
}

/// ADR-0060: `--max-graph-nodes` and `--is-clone-budget` are validated, a graph over the
/// limit is refused with a message naming the option, a non-default value is bound into the
/// record (schema 4) and the impact report, `verify` re-runs with the recorded values, and the
/// default values give the bytes of a run without the options.
#[test]
fn graph_size_settings_are_bound_and_a_too_large_graph_is_refused() {
    let d = Dir::project("limits");
    d.write("new/Bulk.scl", &bulk_fc(1_500));
    // Refused at a low limit: a usage-class refusal naming the setting, not an internal error.
    let o = d.record("low.dsse.json", &["--max-graph-nodes", "1000"]);
    assert_eq!(o.status.code(), Some(2), "{}", stdout(&o));
    let err = stderr(&o);
    assert!(err.contains("more than 1000"), "{err}");
    assert!(err.contains("--max-graph-nodes"), "{err}");
    assert!(!err.contains("internal"), "{err}");
    assert!(!Path::new(&d.p("low.dsse.json")).exists());
    // Zero and absurd values are refused before anything is read.
    for bad in ["0", "999", "100000001", "1e6", "-5", "1_000"] {
        let o = d.record("bad.dsse.json", &["--is-clone-budget", bad]);
        assert_eq!(o.status.code(), Some(2), "{bad}: {}", stdout(&o));
        assert!(
            stderr(&o).contains("--is-clone-budget needs a whole number from 1000 to 100000000"),
            "{bad}: {}",
            stderr(&o)
        );
    }
    // The defaults, given or not, give the same bytes (schema 1, no limits member).
    let o = d.record("plain.dsse.json", &["--report-out", &d.p("plain.json")]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert!(!stdout(&o).contains("graph limits"), "{}", stdout(&o));
    let o = d.record(
        "dflt.dsse.json",
        &[
            "--max-graph-nodes",
            "5000000",
            "--is-clone-budget",
            "5000000",
            "--report-out",
            &d.p("dflt.json"),
        ],
    );
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    let read = |p: &str| std::fs::read(d.p(p)).unwrap();
    assert_eq!(read("plain.dsse.json"), read("dflt.dsse.json"));
    assert_eq!(read("plain.json"), read("dflt.json"));
    assert!(
        !String::from_utf8(read("plain.json"))
            .unwrap()
            .contains("\"limits\"")
    );
    // Passing at a higher limit: schema 4, the values in the binding and the report.
    let o = d.record(
        "big.dsse.json",
        &[
            "--max-graph-nodes",
            "6000000",
            "--is-clone-budget",
            "4000000",
            "--report-out",
            &d.p("impact.json"),
        ],
    );
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert!(
        stdout(&o).contains("logicproof.record-binding/4"),
        "{}",
        stdout(&o)
    );
    let report = String::from_utf8(read("impact.json")).unwrap();
    assert!(
        report.contains("\"limits\":{\"is_clone_budget\":4000000,\"max_counted_nodes\":6000000}"),
        "{report}"
    );
    let env = lp_evidence::Envelope::parse(&read("big.dsse.json")).unwrap();
    let payload = String::from_utf8(env.payload).unwrap();
    assert!(payload.contains("\"is_clone_budget\":4000000"), "{payload}");
    assert!(
        payload.contains("\"max_counted_nodes\":6000000"),
        "{payload}"
    );
    // The verdicts are those of the default run: only the settings differ.
    let plain = String::from_utf8(read("plain.json")).unwrap();
    let functions = |r: &str| r[r.find("\"functions\":").unwrap()..].to_owned();
    assert_eq!(
        functions(&plain),
        functions(&report).replace(
            "\"limits\":{\"is_clone_budget\":4000000,\"max_counted_nodes\":6000000},",
            ""
        )
    );
    // verify re-runs with the recorded settings and names them.
    let v = d.verify_full("big.dsse.json", "k.pub");
    assert_eq!(v.status.code(), Some(0), "{}", stdout(&v));
    let text = stdout(&v);
    assert!(
        check_line(&text, "limits").contains("analysis.max_counted_nodes 6000000"),
        "{text}"
    );
    assert!(
        check_line(&text, "analysis.rerun")
            .contains("analysis.max_counted_nodes 6000000 and analysis.is_clone_budget 4000000"),
        "{text}"
    );
    // impact: the same rule for the report on stdout.
    let impact = |extra: &[&str]| {
        let mut a = vec!["impact", "--json", "--register"];
        let reg = d.p("register.json");
        let (old, new) = (d.p("old"), d.p("new"));
        a.push(&reg);
        a.extend_from_slice(extra);
        a.push(&old);
        a.push(&new);
        let o = run(&a);
        assert!(matches!(o.status.code(), Some(0 | 1)), "{}", stderr(&o));
        stdout(&o)
    };
    let base = impact(&[]);
    assert!(!base.contains("\"limits\""), "{base}");
    assert_eq!(base, impact(&["--max-graph-nodes", "5000000"]));
    assert!(impact(&["--max-graph-nodes", "2000"]).contains("\"max_counted_nodes\":2000}"));
    // slice and rules check: refused at the low limit, the value named at a higher one.
    let (reg, new) = (d.p("register.json"), d.p("new"));
    for cmd in [
        &["slice", "--json", "--register", &reg][..],
        &["rules", "check", "--json", "--register", &reg][..],
    ] {
        let with = |extra: &[&str]| {
            let mut a = cmd.to_vec();
            a.extend_from_slice(extra);
            a.push(&new);
            run(&a)
        };
        let o = with(&["--max-graph-nodes", "1000"]);
        assert_eq!(o.status.code(), Some(2), "{cmd:?}: {}", stdout(&o));
        assert!(
            stderr(&o).contains("more than 1000"),
            "{cmd:?}: {}",
            stderr(&o)
        );
        let base = with(&[]);
        assert!(
            matches!(base.status.code(), Some(0 | 1)),
            "{}",
            stderr(&base)
        );
        assert!(!stdout(&base).contains("\"limits\""), "{cmd:?}");
        assert_eq!(
            stdout(&base),
            stdout(&with(&["--is-clone-budget", "5000000"]))
        );
        let o = with(&["--max-graph-nodes", "3000"]);
        assert!(matches!(o.status.code(), Some(0 | 1)), "{}", stderr(&o));
        assert!(
            stdout(&o)
                .contains("\"limits\":{\"is_clone_budget\":5000000,\"max_counted_nodes\":3000}"),
            "{cmd:?}: {}",
            stdout(&o)
        );
    }
}
