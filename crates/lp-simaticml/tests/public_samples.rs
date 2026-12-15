//! Milestone M2 check on public, permissively licensed exports that are **not** in this
//! repository (`M2_VERIFICATION.md`).
//!
//! `tests/public_samples.json` lists, per source repository, the pinned commit, the licence,
//! every file's SHA-256 and the hand-checked expected lines per network:
//! - SimaticML: the op lines of `lp_lower::dump` without `@line:col` (as `logicproof ir --dump`);
//! - SIMATIC SD: the `GraphL2` node and wire lines of `lp_sd::dump` (SD effects are provisional,
//!   IR-39; only the graph structure is checked).
//!
//! `manifest_is_well_formed` always runs and needs no files. `public_samples_match_the_manifest`
//! is `#[ignore]`d and runs only when `LP_PUBLIC_SAMPLES_DIR` names a directory that holds one
//! checkout per source (`<dir>/<source id>/<path>`), for example made by
//! `python3 -I crates/lp-simaticml/tests/fetch_public_samples.py <dir>`. No network access here.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

fn manifest() -> Value {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/public_samples.json");
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("missing string field {key:?} in {v}"))
}

fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key).and_then(Value::as_array).map_or_else(
        || panic!("missing array field {key:?} in {v}"),
        Vec::as_slice,
    )
}

fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The op lines (equation and `uid[...]`, without `@line:col`) of network `n` of unit `unit`.
fn simaticml_ops(dump: &str, unit: &str, n: u64) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_unit = false;
    let mut inside = false;
    for line in dump.lines() {
        if let Some(rest) = line.strip_prefix("unit ") {
            in_unit = rest.split(' ').nth(1) == Some(unit);
            inside = false;
            continue;
        }
        if let Some(rest) = line.strip_prefix("  network ") {
            inside = in_unit && rest.split(' ').next() == Some(n.to_string().as_str());
            continue;
        }
        if !line.starts_with("    ") {
            inside = false;
        }
        if inside && (line.contains(": ") || line.starts_with("    order")) {
            let cleaned: Vec<&str> = line
                .trim()
                .split(' ')
                .filter(|w| !w.starts_with('@'))
                .collect();
            out.push(cleaned.join(" "));
        }
    }
    out
}

/// The node and wire lines of SD network `n` of unit `unit`.
fn sd_graph(dump: &str, unit: &str, n: u64) -> Vec<String> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in dump.lines() {
        if let Some(rest) = line.strip_prefix("sd-network ") {
            let mut w = rest.split(' ');
            let sik = w.next().unwrap_or_default();
            inside =
                sik.ends_with(&format!(":::{unit}")) && w.next() == Some(n.to_string().as_str());
            continue;
        }
        if inside && line.starts_with("  ") {
            out.push(line.trim().to_owned());
        } else {
            inside = false;
        }
    }
    out
}

#[test]
fn manifest_is_well_formed() {
    let m = manifest();
    assert_eq!(str_of(&m, "schema"), "lp-public-samples/1");
    let allowed = ["Apache-2.0", "MIT", "BSD-2-Clause", "BSD-3-Clause", "ISC"];
    let mut ids = BTreeSet::new();
    let mut simaticml = 0;
    let mut sd = 0;
    for s in list(&m, "sources") {
        assert!(ids.insert(str_of(s, "id")), "duplicate source id");
        assert!(str_of(s, "repository").starts_with("https://github.com/"));
        assert!(is_hex(str_of(s, "commit"), 40), "commit must be a full SHA");
        assert!(
            allowed.contains(&str_of(s, "license")),
            "licence not allowed"
        );
        assert!(!str_of(s, "license_file").is_empty());
        for f in list(s, "files") {
            let path = str_of(f, "path");
            assert!(!path.starts_with('/') && !path.contains(".."), "{path}");
            assert!(is_hex(str_of(f, "sha256"), 64), "{path}");
            let kind = str_of(f, "kind");
            for n in list(f, "networks") {
                assert!(n.get("network").and_then(Value::as_u64).is_some());
                assert!(!str_of(n, "unit").is_empty());
                assert!(!list(n, "expected").is_empty(), "{path}");
                match kind {
                    "simaticml" => simaticml += 1,
                    "sd" => sd += 1,
                    other => panic!("unknown kind {other}"),
                }
            }
        }
    }
    // M2 gate: >= 30 hand-verified networks in all (public + synthetic, M2_VERIFICATION.md).
    assert!(simaticml >= 30, "{simaticml} SimaticML networks");
    assert!(sd >= 2, "{sd} SD networks");
}

#[test]
#[ignore = "needs LP_PUBLIC_SAMPLES_DIR with the fetched public samples (not in the repository)"]
#[allow(
    clippy::disallowed_methods,
    reason = "test-only opt-in location of local files"
)]
fn public_samples_match_the_manifest() {
    let Some(dir) = std::env::var_os("LP_PUBLIC_SAMPLES_DIR").map(PathBuf::from) else {
        panic!("set LP_PUBLIC_SAMPLES_DIR to the directory made by tests/fetch_public_samples.py");
    };
    assert!(dir.is_dir(), "{} is not a directory", dir.display());
    let m = manifest();
    let mut failures = Vec::new();
    let mut checked = 0;
    for s in list(&m, "sources") {
        let id = str_of(s, "id");
        for f in list(s, "files") {
            let rel = str_of(f, "path");
            let path = dir.join(id).join(rel);
            let Ok(bytes) = std::fs::read(&path) else {
                failures.push(format!("{id}/{rel}: missing"));
                continue;
            };
            let sha = lp_canon::sha256(&bytes).to_hex();
            if sha != str_of(f, "sha256") {
                failures.push(format!(
                    "{id}/{rel}: sha256 {sha} differs from the manifest"
                ));
                continue;
            }
            let shown = format!("{id}/{rel}");
            let dump = match str_of(f, "kind") {
                "simaticml" => {
                    lp_lower::dump::file(&lp_simaticml::read_default(&bytes, &shown).lowered)
                }
                _ => lp_sd::dump::file(&lp_sd::read_s7dcl(
                    &bytes,
                    &shown,
                    &lp_sd::SdOptions::default(),
                )),
            };
            for n in list(f, "networks") {
                let unit = str_of(n, "unit");
                let ordinal = n.get("network").and_then(Value::as_u64).unwrap();
                let want: Vec<String> = list(n, "expected")
                    .iter()
                    .map(|l| l.as_str().unwrap().to_owned())
                    .collect();
                let got = if str_of(f, "kind") == "simaticml" {
                    simaticml_ops(&dump, unit, ordinal)
                } else {
                    sd_graph(&dump, unit, ordinal)
                };
                checked += 1;
                if got != want {
                    failures.push(format!(
                        "{shown} {unit} network {ordinal}:\n  want {want:#?}\n  got  {got:#?}"
                    ));
                }
            }
        }
    }
    assert!(checked > 0);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
