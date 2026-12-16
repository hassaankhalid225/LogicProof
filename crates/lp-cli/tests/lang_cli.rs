//! The message language never changes machine output (ADR-0048): every command that writes
//! JSON, SARIF, hashes, records, audit logs or signed manifests is run in English and in
//! German — chosen by `--lang`, by `LOGICPROOF_LANG` and by the locale — and its standard
//! output, exit code and written files are compared byte for byte. The text for people does
//! change (checked too, so the test cannot pass by never switching language). SYNTHETIC
//! fixtures only (self-authored SCL and tag table).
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

/// How the language of a run is chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum How {
    /// Nothing set: English.
    Default,
    /// `--lang en`, with a German locale around it.
    OptionEn,
    /// `--lang de` (not used for `report`/`render`, where it also sets the document language).
    OptionDe,
    /// `LOGICPROOF_LANG=de`.
    VariableDe,
    /// `LANG=de_DE.UTF-8`.
    LocaleDe,
}

const ALL: [How; 5] = [
    How::Default,
    How::OptionEn,
    How::OptionDe,
    How::VariableDe,
    How::LocaleDe,
];
/// The ways that leave a document option of `report` untouched.
const ENV_ONLY: [How; 3] = [How::Default, How::VariableDe, How::LocaleDe];

impl How {
    fn tag(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::OptionEn => "option-en",
            Self::OptionDe => "option-de",
            Self::VariableDe => "variable-de",
            Self::LocaleDe => "locale-de",
        }
    }
}

fn command(how: How, args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_logicproof"));
    for v in [
        "LOGICPROOF_LANG",
        "LC_ALL",
        "LC_MESSAGES",
        "LANG",
        "LOGICPROOF_CACHE",
    ] {
        c.env_remove(v);
    }
    match how {
        How::Default => {}
        How::OptionEn => {
            c.env("LANG", "de_DE.UTF-8").args(["--lang", "en"]);
        }
        How::OptionDe => {
            c.args(["--lang", "de"]);
        }
        How::VariableDe => {
            c.env("LOGICPROOF_LANG", "de");
        }
        How::LocaleDe => {
            c.env("LANG", "de_DE.UTF-8");
        }
    }
    c.args(args);
    c
}

fn run(how: How, args: &[&str]) -> Output {
    command(how, args).output().unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lang-{name}"));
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
        std::fs::read(self.0.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
    }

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
        let k = run(How::Default, &["keygen", "--out", &d.p("k")]);
        assert_eq!(k.status.code(), Some(0), "{}", text(&k.stderr));
        d
    }
}

/// Runs `args` in every way of `hows`; standard output and exit code must be identical.
fn same_machine_output(hows: &[How], args: &[&str]) -> Output {
    let first = run(hows[0], args);
    assert!(
        first.status.code().is_some_and(|c| c <= 1),
        "{args:?}: {}",
        text(&first.stderr)
    );
    assert!(!first.stdout.is_empty(), "{args:?}");
    for &how in &hows[1..] {
        let o = run(how, args);
        assert_eq!(o.status.code(), first.status.code(), "{how:?} {args:?}");
        assert!(
            o.stdout == first.stdout,
            "{how:?} {args:?}: standard output differs from {:?}",
            hows[0]
        );
    }
    first
}

#[test]
fn json_and_hash_output_is_the_same_in_every_language() {
    let d = Dir::project("json");
    let (old, new, reg) = (d.p("old"), d.p("new"), d.p("register.json"));
    let main = d.p("new/main.scl");
    for args in [
        vec!["ir", main.as_str()],
        vec!["ir", "--hashes", main.as_str()],
        vec!["ir", "--dump", main.as_str()],
        vec!["ir", "--hashes", new.as_str()],
        vec!["inventory", "--json", new.as_str()],
        vec!["diff", "--json", old.as_str(), new.as_str()],
        vec![
            "impact",
            "--json",
            "--revalidation",
            "--rules",
            "--register",
            reg.as_str(),
            old.as_str(),
            new.as_str(),
        ],
        vec!["rules", "list", "--json"],
        vec![
            "rules",
            "check",
            "--json",
            "--register",
            reg.as_str(),
            old.as_str(),
            new.as_str(),
        ],
        vec!["safety", "boundary", "--json", new.as_str()],
        vec![
            "safety",
            "check",
            "--json",
            "--register",
            reg.as_str(),
            new.as_str(),
        ],
        vec!["slice", "--json", "--register", reg.as_str(), new.as_str()],
    ] {
        same_machine_output(&ALL, &args);
    }
}

#[test]
fn analysis_text_and_verification_protocols_stay_english() {
    // ADR-0048: the analysis texts (they quote analysis results) and the check lists of the
    // verifiers (scripts search them) are the same in every language.
    let d = Dir::project("text");
    let (old, new, reg) = (d.p("old"), d.p("new"), d.p("register.json"));
    for args in [
        vec!["diff", old.as_str(), new.as_str()],
        vec![
            "impact",
            "--register",
            reg.as_str(),
            old.as_str(),
            new.as_str(),
        ],
    ] {
        same_machine_output(&ALL, &args);
    }
}

#[test]
fn record_report_and_audit_files_are_the_same_in_every_language() {
    let d = Dir::project("files");
    let (old, new, reg, key, pubkey) = (
        d.p("old"),
        d.p("new"),
        d.p("register.json"),
        d.p("k.key"),
        d.p("k.pub"),
    );
    let mut human = Vec::new();
    for how in ALL {
        let t = how.tag();
        let (rec, imp) = (
            d.p(&format!("{t}/record.json")),
            d.p(&format!("{t}/impact.json")),
        );
        std::fs::create_dir_all(d.0.join(t)).unwrap();
        let o = run(
            how,
            &[
                "record",
                "--register",
                &reg,
                "--reviewer",
                "person-7f3a",
                "--decision",
                "approved",
                "--reason",
                "SF-1 retest planned",
                "--at",
                "2026-12-16T09:30:00Z",
                "--key",
                &key,
                "--out",
                &rec,
                "--report-out",
                &imp,
                &old,
                &new,
            ],
        );
        assert_eq!(o.status.code(), Some(0), "{how:?}: {}", text(&o.stderr));
        human.push((how, text(&o.stdout)));
        // The verifier's check list (English protocol) and exit code.
        let v = run(
            how,
            &[
                "verify",
                "--pubkey",
                &pubkey,
                "--old",
                &old,
                "--new",
                &new,
                "--register",
                &reg,
                &rec,
            ],
        );
        assert_eq!(v.status.code(), Some(0), "{how:?}: {}", text(&v.stdout));
        // Audit log: init, append, checkpoint.
        let log = d.p(&format!("{t}/audit.jsonl"));
        let a = run(
            how,
            &[
                "audit",
                "init",
                &log,
                "--pubkey",
                &pubkey,
                "--actor",
                "person-7f3a",
                "--at",
                "2026-12-16T09:00:00Z",
            ],
        );
        assert_eq!(a.status.code(), Some(0), "{how:?}: {}", text(&a.stderr));
        let a = run(
            how,
            &[
                "audit",
                "append",
                &log,
                "--actor",
                "person-7f3a",
                "--action",
                "record",
                "--object-type",
                "record",
                "--object-id",
                "rec-1",
                "--object-hash",
                &"ab".repeat(32),
                "--at",
                "2026-12-16T09:31:00Z",
            ],
        );
        assert_eq!(a.status.code(), Some(0), "{how:?}: {}", text(&a.stderr));
        let a = run(
            how,
            &[
                "audit",
                "checkpoint",
                &log,
                "--key",
                &key,
                "--at",
                "2026-12-16T09:32:00Z",
                "--out",
                &d.p(&format!("{t}/checkpoint.json")),
            ],
        );
        assert_eq!(a.status.code(), Some(0), "{how:?}: {}", text(&a.stderr));
    }
    for how in &ALL[1..] {
        for f in [
            "record.json",
            "impact.json",
            "audit.jsonl",
            "checkpoint.json",
        ] {
            assert!(
                d.read(&format!("{}/{f}", how.tag())) == d.read(&format!("default/{f}")),
                "{how:?}: {f} differs"
            );
        }
    }
    // The verifier's protocol is the same everywhere.
    let rec = d.p("default/record.json");
    same_machine_output(
        &ALL,
        &[
            "verify",
            "--pubkey",
            &pubkey,
            "--old",
            &old,
            "--new",
            &new,
            "--register",
            &reg,
            &rec,
        ],
    );
    same_machine_output(&ALL, &["audit", "verify", &d.p("default/audit.jsonl")]);
    // The confirmation for people is translated.
    let en = &human[0].1;
    let de = &human.iter().find(|(h, _)| *h == How::OptionDe).unwrap().1;
    assert!(en.contains("record hash"), "{en}");
    assert!(de.contains("Hash des Nachweises"), "{de}");
    assert!(de.contains("entscheiden müssen Menschen"), "{de}");

    // Reports: JSON, SARIF and HTML do not depend on the environment's language; only
    // `report --lang` (a document option) chooses the document language.
    let imp = d.p("default/impact.json");
    for how in ENV_ONLY {
        let t = how.tag();
        for format in ["json", "sarif", "html"] {
            let out = d.p(&format!("{t}/report.{format}"));
            let o = run(
                how,
                &[
                    "report", "--format", format, "--record", &rec, "--pubkey", &pubkey, "--out",
                    &out, &imp,
                ],
            );
            assert_eq!(o.status.code(), Some(0), "{how:?}: {}", text(&o.stderr));
        }
    }
    for how in &ENV_ONLY[1..] {
        for format in ["json", "sarif", "html"] {
            let f = format!("report.{format}");
            assert!(
                d.read(&format!("{}/{f}", how.tag())) == d.read(&format!("default/{f}")),
                "{how:?}: {f} differs"
            );
        }
    }
    // `--lang de` on the command line is the document language of `report`.
    let out = d.p("option-de/report.html");
    let o = run(
        How::OptionDe,
        &["report", "--format", "html", "--out", &out, &imp],
    );
    assert_eq!(o.status.code(), Some(0), "{}", text(&o.stderr));
    let html = text(&d.read("option-de/report.html"));
    assert!(html.contains("lang=\"de\""), "document language");
    assert!(
        text(&o.stdout).contains("geschrieben"),
        "{}",
        text(&o.stdout)
    );
}

#[test]
fn signed_bundle_manifests_are_the_same_in_every_language() {
    let d = Dir::project("bundle");
    let key = d.p("k.key");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    for how in ALL {
        let b = format!("{}/bundle", how.tag());
        d.write(&format!("{b}/bin/tool"), "binary\n");
        d.write(&format!("{b}/README.md"), "read me\n");
        let o = run(
            how,
            &[
                "sign-bundle",
                "--key",
                &key,
                "--target",
                "x86_64-unknown-linux-gnu",
                "--source-date-epoch",
                "1765000000",
                &d.p(&b),
            ],
        );
        assert_eq!(o.status.code(), Some(0), "{how:?}: {}", text(&o.stderr));
    }
    for how in &ALL[1..] {
        for f in ["SHA256SUMS", "MANIFEST.dsse.json"] {
            assert!(
                d.read(&format!("{}/bundle/{f}", how.tag()))
                    == d.read(&format!("default/bundle/{f}")),
                "{how:?}: {f} differs"
            );
        }
    }
}

#[test]
fn exit_codes_are_the_same_and_errors_are_translated() {
    let d = Dir::new("errors");
    let missing = d.p("missing");
    for (args, code) in [
        (
            vec!["diff", "--json", missing.as_str(), missing.as_str()],
            2,
        ),
        (vec!["inventory", "--bogus"], 2),
        (vec!["no-such-command"], 2),
        (vec!["cache", "verify", "--cache", missing.as_str()], 0),
        (vec!["--version"], 0),
    ] {
        let en = run(How::Default, &args);
        let de = run(How::OptionDe, &args);
        assert_eq!(
            en.status.code(),
            Some(code),
            "{args:?}: {}",
            text(&en.stderr)
        );
        assert_eq!(
            de.status.code(),
            Some(code),
            "{args:?}: {}",
            text(&de.stderr)
        );
        if code == 2 {
            assert_ne!(en.stderr, de.stderr, "{args:?}: the error is translated");
        }
    }
    let en = run(How::Default, &["inventory", "--bogus"]);
    let de = run(How::VariableDe, &["inventory", "--bogus"]);
    assert_eq!(
        text(&en.stderr).trim_end(),
        "logicproof inventory: unknown option: --bogus\nRun `logicproof inventory --help` for the usage."
    );
    assert_eq!(
        text(&de.stderr).trim_end(),
        "logicproof inventory: unbekannte Option: --bogus\nDie Aufrufsyntax zeigt `logicproof inventory --help`."
    );
}

#[test]
fn language_selection_errors() {
    // `--lang` anywhere, `--lang=de`, and the precedence of option, variable and locale.
    let help = |how: How, extra: &[&str]| {
        let mut args = vec!["inventory", "--help"];
        args.extend_from_slice(extra);
        text(&run(how, &args).stdout)
    };
    let en = help(How::Default, &[]);
    let de = help(How::VariableDe, &[]);
    assert!(en.starts_with("USAGE:"), "{en}");
    assert!(de.starts_with("AUFRUF:"), "{de}");
    assert_eq!(help(How::LocaleDe, &[]), de);
    assert_eq!(help(How::OptionDe, &[]), de);
    assert_eq!(help(How::OptionEn, &[]), en);
    assert_eq!(help(How::Default, &["--lang=de"]), de);
    assert_eq!(help(How::VariableDe, &["--lang", "en"]), en);
    let mut c = command(How::Default, &["inventory", "--help"]);
    c.env("LC_ALL", "C").env("LANG", "de_DE.UTF-8");
    assert_eq!(
        text(&c.output().unwrap().stdout),
        en,
        "LC_ALL decides first"
    );

    // Invalid or repeated choices are usage errors (exit 2), never ignored.
    for (how, args) in [
        (How::Default, vec!["--lang", "fr", "--help"]),
        (How::Default, vec!["--lang"]),
        (How::Default, vec!["--lang", "de", "--lang=en", "--help"]),
        (How::OptionDe, vec!["--lang", "de", "--help"]),
    ] {
        let o = run(how, &args);
        assert_eq!(o.status.code(), Some(2), "{args:?}");
        assert!(o.stdout.is_empty(), "{args:?}");
    }
    let mut c = command(How::LocaleDe, &["--help"]);
    c.env("LOGICPROOF_LANG", "fr");
    let o = c.output().unwrap();
    assert_eq!(o.status.code(), Some(2));
    // Reported in the language of the locale, naming the variable and what to do.
    let e = text(&o.stderr);
    assert!(e.contains("LOGICPROOF_LANG=\"fr\""), "{e}");
    assert!(e.contains("erwartet wird en oder de"), "{e}");
    // An empty variable counts as not set.
    let mut c = command(How::Default, &["inventory", "--help"]);
    c.env("LOGICPROOF_LANG", "").env("LANG", "de_DE.UTF-8");
    assert_eq!(text(&c.output().unwrap().stdout), de);
}
