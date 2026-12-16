//! End-to-end tests of `logicproof pack` and `logicproof verify-pack` (FR-061..FR-063) on
//! SYNTHETIC fixtures (self-authored SCL and SimaticML-like XML, not vendor exports). Keys are
//! throwaway keys in the cargo target temp directory.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::many_single_char_names,
    clippy::type_complexity,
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
    {"id":"SF-1","name":"Interlock","outputs":[{"ref":"\"Q_SF1\""}],
     "tests":[{"id":"VT-01","text":"Open the guard; Q_SF1 drops."}],"status":"confirmed",
     "confirmed_by":"Test","confirmed_at":"2026-12-16"}]}"#;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_logicproof")
}

fn run(args: &[&str]) -> Output {
    // Messages in English whatever the locale of the machine (ADR-0048).
    Command::new(bin())
        .env("LOGICPROOF_LANG", "en")
        .args(args)
        .output()
        .unwrap()
}

fn out(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("pack-{name}"));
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

    /// Two versions, a key, a signed approved record, the result and a release spec. With
    /// `tests`, the test record is attached.
    fn release(name: &str, tests: bool) -> Self {
        let d = Self::new(name);
        d.write("old/main.scl", OLD);
        d.write("old/PLC tags/IO.xml", TAGS);
        d.write(
            "new/main.scl",
            &OLD.replace("\"a\" AND \"b\"", "\"a\" OR \"b\""),
        );
        d.write("new/PLC tags/IO.xml", TAGS);
        d.write("register.json", REGISTER);
        let o = run(&["keygen", "--out", &d.p("k")]);
        assert_eq!(o.status.code(), Some(0), "{}", out(&o));
        let rec = run(&[
            "record",
            "--register",
            &d.p("register.json"),
            "--reviewer",
            "p-rev-01",
            "--decision",
            "approved",
            "--reason",
            "Evidence path checked.",
            "--at",
            "2026-12-16T10:00:00Z",
            "--key",
            &d.p("k.key"),
            "--out",
            &d.p("c1.record.dsse.json"),
            &d.p("old"),
            &d.p("new"),
        ]);
        assert_eq!(rec.status.code(), Some(0), "{}", out(&rec));
        let o = run(&[
            "impact",
            "--json",
            "--revalidation",
            "--register",
            &d.p("register.json"),
            &d.p("old"),
            &d.p("new"),
        ]);
        std::fs::write(d.p("c1.result.json"), &o.stdout).unwrap();
        let text = out(&rec);
        let hash = text
            .lines()
            .find_map(|l| l.strip_prefix("record hash "))
            .unwrap()
            .trim()
            .to_owned();
        d.write(
            "c1.tests.json",
            &format!(
                r#"{{"schema":"logicproof.test-record/1","record_hash":"{hash}","recorded_at":"2026-12-16T14:00:00Z","recorded_by":{{"id":"p-test-03","role":"safety-reviewer"}},"acceptance_confirmed":true,"tests":[{{"test_id":"VT-01","outcome":"passed","reference":"TR-118 p. 4","note":""}}]}}"#
            ),
        );
        let tests_ref = if tests { "\"c1.tests.json\"" } else { "null" };
        d.write(
            "release.json",
            &format!(
                r#"{{"schema":"logicproof.release-spec/1",
"release":{{"release_id":"r-1","label":"2.3","project_id":"p","project_name":"Line 4","manufacturer":"Example GmbH","machine_type":"P-400","language":"de","released_at":"2026-12-16T15:00:00Z","released_by":{{"id":"p-rel-04","role":"release-manager"}},"export_method":"user-export","signatures":[{{"name":"collective F-signature","value":"0x3C4F9A21","source":"printout p. 3","confirmed_by":"p-rel-04","confirmed_at":"2026-12-16T14:30:00Z"}}],"identification":[{{"name":"Main","kind":"program","version":"2.3","file":"main.scl"}}],"components":[],"retention_years":10}},
"changes":[{{"id":"1","title":"Interlock OR","record":"c1.record.dsse.json","result":"c1.result.json","tests":{tests_ref}}}],
"register":"register.json",
"serials":[{{"spec":"P-0098..P-0100","date":"2026-12-17","at":"2026-12-16T15:05:00Z","by":{{"id":"p-rel-04","role":"release-manager"}}}}]}}"#
            ),
        );
        d
    }

    fn pack(&self, out_name: &str) -> Output {
        run(&[
            "pack",
            "--release",
            &self.p("release.json"),
            "--key",
            &self.p("k.key"),
            "--program",
            &self.p("new"),
            "--out",
            &self.p(out_name),
        ])
    }
}

#[test]
fn missing_test_record_refuses_with_the_list() {
    let d = Dir::release("refuse", false);
    let o = d.pack("pack");
    assert_eq!(o.status.code(), Some(1), "{}", out(&o));
    assert!(out(&o).contains("NOT generated"));
    assert!(out(&o).contains("change 1: no recorded tests"));
    assert!(!Path::new(&d.p("pack")).exists());
    let c = run(&[
        "pack",
        "--check",
        "--release",
        &d.p("release.json"),
        "--key",
        &d.p("k.key"),
    ]);
    assert_eq!(c.status.code(), Some(1), "{}", out(&c));
}

#[test]
fn pack_verifies_offline_and_any_change_is_named() {
    let d = Dir::release("ok", true);
    let c = run(&[
        "pack",
        "--check",
        "--release",
        &d.p("release.json"),
        "--key",
        &d.p("k.key"),
    ]);
    assert_eq!(c.status.code(), Some(0), "{}", out(&c));
    let o = d.pack("pack");
    assert_eq!(o.status.code(), Some(0), "{}", out(&o));
    let o = d.pack("pack.tar");
    assert_eq!(o.status.code(), Some(0), "{}", out(&o));
    let o = d.pack("pack2.tar");
    assert_eq!(o.status.code(), Some(0), "{}", out(&o));
    assert_eq!(
        std::fs::read(d.p("pack.tar")).unwrap(),
        std::fs::read(d.p("pack2.tar")).unwrap(),
        "the same inputs give a byte-identical archive"
    );
    for p in ["pack", "pack.tar"] {
        let v = run(&["verify-pack", "--pubkey", &d.p("k.pub"), &d.p(p)]);
        assert_eq!(v.status.code(), Some(0), "{}", out(&v));
        assert!(out(&v).contains("all 16 elements present"));
    }
    // Pages are German (release language), drawings and sources are in the logic archive.
    assert!(Path::new(&d.p("pack/elements/EP-01-cover.de.html")).exists());
    assert!(
        Path::new(&d.p("pack/logic/0002-main.scl")).exists(),
        "{:?}",
        std::fs::read_dir(d.p("pack/logic"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect::<Vec<_>>()
    );
    // Change one byte of an element, of the manifest, remove a file, add a file.
    let cases: [(&str, fn(&Path)); 4] = [
        ("EP-06 elements/EP-06-impact.json", |root| {
            let p = root.join("elements/EP-06-impact.json");
            let mut b = std::fs::read(&p).unwrap();
            b[10] ^= 1;
            std::fs::write(p, b).unwrap();
        }),
        ("pack.manifest manifest.json", |root| {
            let p = root.join("manifest.json");
            let mut b = std::fs::read(&p).unwrap();
            let n = b.len() / 2;
            b[n] ^= 1;
            std::fs::write(p, b).unwrap();
        }),
        ("EP-17 logic/0002-main.scl", |root| {
            std::fs::remove_file(root.join("logic/0002-main.scl")).unwrap();
        }),
        ("pack.extra", |root| {
            std::fs::write(root.join("elements/notes.txt"), "x").unwrap();
        }),
    ];
    for (i, (name, change)) in cases.iter().enumerate() {
        let copy = d.p(&format!("copy{i}"));
        let o = d.pack(&format!("copy{i}"));
        assert_eq!(o.status.code(), Some(0));
        change(Path::new(&copy));
        let v = run(&["verify-pack", "--pubkey", &d.p("k.pub"), &copy]);
        assert_eq!(v.status.code(), Some(1), "{}", out(&v));
        let text = out(&v);
        assert!(
            text.lines()
                .any(|l| l.starts_with("FAILED") && l.contains(name)),
            "{name}: {text}"
        );
    }
    // A link inside a pack folder is refused, never followed.
    #[cfg(unix)]
    {
        let o = d.pack("linked");
        assert_eq!(o.status.code(), Some(0));
        std::os::unix::fs::symlink(d.p("k.key"), d.p("linked/elements/link")).unwrap();
        let v = run(&["verify-pack", "--pubkey", &d.p("k.pub"), &d.p("linked")]);
        assert_eq!(v.status.code(), Some(1), "{}", out(&v));
        assert!(out(&v).contains("links are not allowed"));
    }
    // The wrong key fails.
    let o = run(&["keygen", "--out", &d.p("other")]);
    assert_eq!(o.status.code(), Some(0));
    let v = run(&[
        "verify-pack",
        "--pubkey",
        &d.p("other.pub"),
        &d.p("pack.tar"),
    ]);
    assert_eq!(v.status.code(), Some(1), "{}", out(&v));
}

#[test]
fn the_final_folder_must_match_the_last_record() {
    let d = Dir::release("final", true);
    let o = run(&[
        "pack",
        "--release",
        &d.p("release.json"),
        "--key",
        &d.p("k.key"),
        "--program",
        &d.p("old"),
        "--out",
        &d.p("pack"),
    ]);
    assert_eq!(o.status.code(), Some(2), "{}", out(&o));
    assert!(out(&o).contains("is not the final version"));
}

#[test]
fn usage_errors() {
    for args in [
        vec!["pack"],
        vec!["pack", "--release"],
        vec!["verify-pack"],
        vec!["verify-pack", "--pubkey", "x"],
        vec!["pack", "--bogus"],
    ] {
        let o = run(&args);
        assert_eq!(o.status.code(), Some(2), "{args:?}: {}", out(&o));
    }
    let o = run(&["pack", "--help"]);
    assert_eq!(o.status.code(), Some(0));
    assert!(out(&o).contains("release evidence pack"));
}
