//! Golden files of every help text in English and German (ADR-0048):
//! `tests/golden/help/<command>.<lang>.txt`. A changed help text fails here until the golden
//! files are written again on purpose: `LP_BLESS_HELP=1 cargo test -p lp-cli --test
//! help_golden`, then review the diff.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::path::Path;
use std::process::Command;

/// Golden name and the arguments that print the help.
const HELP: [(&str, &[&str]); 19] = [
    ("logicproof", &["--help"]),
    ("ir", &["ir", "--help"]),
    ("inventory", &["inventory", "--help"]),
    ("safety", &["safety", "--help"]),
    ("slice", &["slice", "--help"]),
    ("diff", &["diff", "--help"]),
    ("impact", &["impact", "--help"]),
    ("cache", &["cache", "--help"]),
    ("rules", &["rules", "--help"]),
    ("keygen", &["keygen", "--help"]),
    ("record", &["record", "--help"]),
    ("verify", &["verify", "--help"]),
    ("report", &["report", "--help"]),
    ("render", &["render", "--help"]),
    ("audit", &["audit", "--help"]),
    ("pack", &["pack", "--help"]),
    ("verify-pack", &["verify-pack", "--help"]),
    ("verify-bundle", &["verify-bundle", "--help"]),
    ("sign-bundle", &["sign-bundle", "--help"]),
];

#[test]
fn help_texts_match_the_golden_files() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/help");
    let bless = std::env::var_os("LP_BLESS_HELP").is_some();
    if bless {
        std::fs::create_dir_all(&dir).unwrap();
    }
    let mut failed = Vec::new();
    for (name, args) in HELP {
        for lang in ["en", "de"] {
            let o = Command::new(env!("CARGO_BIN_EXE_logicproof"))
                .env_remove("LOGICPROOF_LANG")
                .env_remove("LC_ALL")
                .env_remove("LC_MESSAGES")
                .env_remove("LANG")
                .args(["--lang", lang])
                .args(args)
                .output()
                .unwrap();
            assert_eq!(o.status.code(), Some(0), "{name} {lang}");
            assert!(o.stderr.is_empty(), "{name} {lang}");
            let got = String::from_utf8(o.stdout).unwrap();
            let path = dir.join(format!("{name}.{lang}.txt"));
            if bless {
                std::fs::write(&path, &got).unwrap();
                continue;
            }
            let want = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            if got != want {
                failed.push(format!("{name}.{lang}.txt"));
            }
        }
    }
    assert!(
        failed.is_empty(),
        "help texts differ from the golden files (LP_BLESS_HELP=1 to rewrite): {failed:?}"
    );
}

#[test]
fn every_help_text_has_a_golden_file_and_no_golden_file_is_stale() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/help");
    let mut on_disk: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    on_disk.sort();
    let mut want: Vec<String> = HELP
        .iter()
        .flat_map(|(n, _)| [format!("{n}.de.txt"), format!("{n}.en.txt")])
        .collect();
    want.sort();
    assert_eq!(on_disk, want);
}

#[test]
fn german_help_is_a_translation_not_a_copy() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/help");
    for (name, _) in HELP {
        let en = std::fs::read_to_string(dir.join(format!("{name}.en.txt"))).unwrap();
        let de = std::fs::read_to_string(dir.join(format!("{name}.de.txt"))).unwrap();
        assert_ne!(en, de, "{name}");
        // Command names and options are not translated.
        let options = |t: &str| {
            let mut o: Vec<String> = t
                .split(|c: char| {
                    c.is_whitespace()
                        || matches!(c, '[' | ']' | '(' | ')' | ',' | '`' | '|' | ';' | ':')
                })
                .filter(|w| w.starts_with("--") && w.len() > 2)
                .map(|w| w.trim_end_matches(['.', '=']).to_owned())
                .collect();
            o.sort();
            o.dedup();
            o
        };
        assert_eq!(options(&en), options(&de), "{name}: options");
    }
}

/// The audit help lists every action code the log accepts (`lp_evidence::audit::ACTIONS`), in
/// both languages, so the list cannot go stale when an action is added.
#[test]
fn audit_help_lists_every_action() {
    for lang in ["en", "de"] {
        let out = Command::new(env!("CARGO_BIN_EXE_logicproof"))
            .args(["--lang", lang, "audit", "--help"])
            .env_remove("LOGICPROOF_LANG")
            .output()
            .unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        let start = text
            .find("Actions:")
            .or_else(|| text.find("Aktionen:"))
            .unwrap_or_else(|| panic!("{lang}: no action list in the audit help"));
        let end = start + text[start..].find(".\n").unwrap();
        let listed: Vec<String> = text[start..end]
            .split_once(':')
            .unwrap()
            .1
            .split(',')
            .map(|a| a.split_whitespace().next().unwrap_or_default().to_owned())
            .collect();
        let want: Vec<String> = lp_evidence::audit::ACTIONS
            .iter()
            .map(|a| (*a).to_owned())
            .collect();
        assert_eq!(listed, want, "{lang}: audit help action list");
    }
}
