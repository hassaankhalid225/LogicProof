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
