//! End-to-end tests of `logicproof report` and `logicproof render` on SYNTHETIC fixtures
//! (self-authored SCL and the hand-written SimaticML LAD fixture of lp-simaticml, not vendor
//! exports). Everything is written into the cargo target temp directory.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::many_single_char_names,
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

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("report-{name}"));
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

    fn read(&self, rel: &str) -> Vec<u8> {
        std::fs::read(self.0.join(rel)).unwrap()
    }

    /// Old and new project (SCL change plus an edited LAD network), register, key pair, the
    /// result document and a signed record.
    fn project(name: &str) -> Self {
        let d = Self::new(name);
        let lad = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../lp-simaticml/tests/fixtures/m2_lad.xml"),
        )
        .unwrap();
        let lad_new = lad.replacen(
            "<Part Name=\"Contact\" UId=\"28\" />",
            "<Part Name=\"Contact\" UId=\"28\"><Negated Name=\"operand\" /></Part>",
            1,
        );
        assert_ne!(lad, lad_new);
        d.write("old/main.scl", OLD);
        d.write("old/PLC tags/IO.xml", TAGS);
        d.write("old/lad.xml", &lad);
        d.write(
            "new/main.scl",
            &OLD.replace("\"a\" AND \"b\"", "\"a\" OR \"b\""),
        );
        d.write("new/PLC tags/IO.xml", TAGS);
        d.write("new/lad.xml", &lad_new);
        d.write("register.json", REGISTER);
        ok(&run(&["keygen", "--out", &d.p("k")]));
        let o = run(&[
            "impact",
            "--json",
            "--revalidation",
            "--register",
            &d.p("register.json"),
            &d.p("old"),
            &d.p("new"),
        ]);
        assert!(o.status.code().is_some_and(|c| c <= 1), "{}", stderr(&o));
        std::fs::write(d.0.join("result.json"), &o.stdout).unwrap();
        ok(&run(&[
            "record",
            "--register",
            &d.p("register.json"),
            "--reviewer",
            "person-7f3a",
            "--decision",
            "approved",
            "--reason",
            "SF-1 retest planned",
            "--at",
            "2026-12-16T09:30:00Z",
            "--key",
            &d.p("k.key"),
            "--out",
            &d.p("record.json"),
            "--report-out",
            &d.p("impact.json"),
            &d.p("old"),
            &d.p("new"),
        ]));
        d
    }
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_logicproof"))
        // Messages in English whatever the locale of the machine (ADR-0048).
        .env("LOGICPROOF_LANG", "en")
        .args(args)
        .output()
        .unwrap()
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn ok(o: &Output) {
    assert_eq!(o.status.code(), Some(0), "{}{}", stdout(o), stderr(o));
}

/// No script, no linking or embedding element, no reference out of the file (RP-03).
fn assert_self_contained(h: &str) {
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
            if matches!(name, "href" | "src" | "action" | "xlink:href") {
                let val = attr[name.len()..].trim_start_matches(['=', '"']);
                assert!(val.starts_with('#'), "reference out of the file in <{tag}>");
            }
        }
    }
}

fn report(d: &Dir, out: &str, extra: &[&str]) -> Output {
    let out = d.p(out);
    let input = d.p("result.json");
    let mut a: Vec<&str> = vec!["report", "--out", &out];
    a.extend_from_slice(extra);
    a.push(&input);
    run(&a)
}

#[test]
fn html_json_sarif_are_deterministic_and_self_contained() {
    let d = Dir::project("formats");
    let rec = d.p("record.json");
    let key = d.p("k.pub");
    let (old, new) = (d.p("old"), d.p("new"));
    let full = [
        "--record", &rec, "--pubkey", &key, "--old", &old, "--new", &new,
    ];
    for (fmt, lang) in [
        ("html", "en"),
        ("html", "de"),
        ("json", "en"),
        ("sarif", "de"),
    ] {
        let a = format!("a.{lang}.{fmt}");
        let b = format!("b.{lang}.{fmt}");
        let mut args = vec!["--format", fmt, "--lang", lang];
        args.extend_from_slice(&full);
        ok(&report(&d, &a, &args));
        ok(&report(&d, &b, &args));
        assert_eq!(d.read(&a), d.read(&b), "{a}: two runs differ");
    }
    let en = String::from_utf8(d.read("a.en.html")).unwrap();
    let de = String::from_utf8(d.read("a.de.html")).unwrap();
    for h in [&en, &de] {
        assert_self_contained(h);
        assert!(
            h.contains("id=\"diagram-1\""),
            "the changed LAD network is drawn"
        );
        assert!(h.contains("person-7f3a"));
    }
    // With the project exports read, the report says that text networks are line diffs, and
    // never asks for the exports it already has.
    assert!(en.contains("Changes in text networks (such as SCL) are not drawn"));
    assert!(!en.contains("Diagrams need the project exports"));
    assert!(de.contains("Änderungen in Textnetzwerken (etwa SCL) werden nicht gezeichnet"));
    assert!(en.contains("Decision support") && de.contains("Entscheidungsunterstützung"));
    assert!(en.contains("signature") || en.contains("Signature"));
    // Same report hash in every language: JSON is language-free.
    let json = d.read("a.en.json");
    let sha = sha256_hex(&json);
    assert!(en.contains(&sha) && de.contains(&sha));
    let s: serde_json::Value = serde_json::from_slice(&d.read("a.de.sarif")).unwrap();
    assert_eq!(s["version"], "2.1.0");
}

fn sha256_hex(b: &[u8]) -> String {
    lp_canon::sha256(b).to_hex()
}

#[test]
fn refuses_inconsistent_or_unavailable() {
    let d = Dir::project("refuse");
    // PDF: documented as not available, nothing written.
    let o = report(&d, "r.pdf", &["--format", "pdf"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(stderr(&o).contains("ADR-0035"));
    assert!(!Path::new(&d.p("r.pdf")).exists());
    // Wrong key.
    ok(&run(&["keygen", "--out", &d.p("other")]));
    let o = report(
        &d,
        "r.html",
        &[
            "--record",
            &d.p("record.json"),
            "--pubkey",
            &d.p("other.pub"),
        ],
    );
    assert_eq!(o.status.code(), Some(2), "{}", stdout(&o));
    assert!(
        stderr(&o).contains("signature check failed"),
        "{}",
        stderr(&o)
    );
    // A record of another analysis.
    let o = run(&[
        "impact",
        "--json",
        "--mode",
        "ci",
        "--register",
        &d.p("register.json"),
        &d.p("old"),
        &d.p("new"),
    ]);
    std::fs::write(d.0.join("other.json"), &o.stdout).unwrap();
    let out = d.p("r2.html");
    let other = d.p("other.json");
    let rec = d.p("record.json");
    let o = run(&["report", "--out", &out, "--record", &rec, &other]);
    assert_eq!(o.status.code(), Some(2));
    assert!(
        stderr(&o).contains("do not belong together"),
        "{}",
        stderr(&o)
    );
    // Folders that are not the analysed versions.
    let (old, new) = (d.p("new"), d.p("old"));
    let o = report(&d, "r3.html", &["--old", &old, "--new", &new]);
    assert_eq!(o.status.code(), Some(2));
    assert!(stderr(&o).contains("project hash"), "{}", stderr(&o));
    // A tampered result is refused.
    let mut v: serde_json::Value = serde_json::from_slice(&d.read("result.json")).unwrap();
    v["impact"]["summary"]["affected"] = 0.into();
    d.write("tampered.json", &v.to_string());
    let (out, t) = (d.p("r4.html"), d.p("tampered.json"));
    let o = run(&["report", "--out", &out, &t]);
    assert_eq!(o.status.code(), Some(2));
    // Bad options.
    for bad in [
        vec!["report", "--format", "docx"],
        vec!["report", "--lang", "fr"],
        vec!["report", "--approval", "x"],
    ] {
        let mut a = bad.clone();
        let out = d.p("never.html");
        let r = d.p("result.json");
        a.extend_from_slice(&["--out", &out, &r]);
        assert_eq!(run(&a).status.code(), Some(2), "{a:?}");
    }
    // The bare impact report the record binds is accepted too.
    let (out, imp, rec) = (d.p("r5.json"), d.p("impact.json"), d.p("record.json"));
    ok(&run(&[
        "report", "--format", "json", "--out", &out, "--record", &rec, &imp,
    ]));
}

#[test]
fn render_network_and_diff() {
    let d = Dir::project("render");
    let (old, new) = (d.p("old"), d.p("new"));
    let o = run(&["render", &old, &new]);
    ok(&o);
    let list = stdout(&o);
    assert!(list.contains("--unit Main --network 1"), "{list}");
    let lad_line = list
        .lines()
        .find(|l| !l.contains("--unit Main ") && l.contains("--unit"))
        .unwrap();
    let parts: Vec<&str> = lad_line.split_whitespace().collect();
    let (unit, net) = (parts[1], parts[3]);
    let a = run(&["render", "--unit", unit, "--network", net, &old, &new]);
    ok(&a);
    let b = run(&["render", "--unit", unit, "--network", net, &old, &new]);
    assert_eq!(a.stdout, b.stdout);
    let svg = stdout(&a);
    assert!(svg.starts_with("<svg") && svg.contains("role=\"img\""));
    assert!(svg.contains("changed"));
    let t = run(&[
        "render",
        "--table",
        "--lang",
        "de",
        "--unit",
        unit,
        "--network",
        net,
        &old,
        &new,
    ]);
    ok(&t);
    assert!(stdout(&t).contains("geändert"));
    let one = run(&["render", "--unit", unit, "--network", net, &new]);
    ok(&one);
    assert!(stdout(&one).contains("<svg"));
    let bad = run(&["render", "--unit", "Nope", "--network", "1", &new]);
    assert_eq!(bad.status.code(), Some(2));
    let bad = run(&["render", "--unit", unit, "--network", "0", &new]);
    assert_eq!(bad.status.code(), Some(2));
}
