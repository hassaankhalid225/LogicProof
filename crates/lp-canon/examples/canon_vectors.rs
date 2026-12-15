//! Prints canonical-JSON and hash vectors for the determinism check (ADR-0014, FR-042).
//!
//! Each line is `name<TAB>canonical JSON<TAB>sha256=<hex><TAB><kind>=<hex>...`. CI runs this
//! twice per OS and compares the outputs with each other and with the committed golden file
//! `tests/determinism/canon-vectors.txt`, so any change in canonical form or hashing (or any
//! platform difference) fails the build.
//!
//! Usage: `cargo run -p lp-canon --example canon_vectors [-- --out <file>]`
#![allow(
    clippy::disallowed_methods,
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "example binary: reads its arguments and writes a file or stdout"
)]

use std::fmt::Write as _;
use std::process::ExitCode;

use lp_canon::{HashKind, Int, Object, Value, hash_value, sha256, to_canonical_bytes};

fn obj<const N: usize>(members: [(&str, Value); N]) -> Value {
    Value::Object(members.into_iter().collect())
}

fn int(v: i64) -> Value {
    Value::Int(Int::new(v).unwrap_or_else(|_| unreachable!("vector integers are in range")))
}

fn vectors() -> Vec<(&'static str, Value)> {
    let source_loc = obj([
        (
            "file_sha256",
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".into(),
        ),
        ("format", "simaticml".into()),
        ("unit", "\"Main_Safety_RTG1\"".into()),
        ("network_ordinal", int(3)),
        ("vendor_key", "UId:21".into()),
        ("line", int(42)),
        ("col", int(7)),
    ]);
    let result_a = obj([
        ("schema", "lp-result/1.0".into()),
        (
            "findings",
            Value::Array(vec![
                obj([("code", "IMPACT_AFFECTED".into()), ("sf", "SF-01".into())]),
                obj([("code", "IMPACT_UNKNOWN".into()), ("sf", "SF-02".into())]),
            ]),
        ),
        ("coverage_bp", int(9_750)),
        ("loc", source_loc.clone()),
    ]);
    // Same members inserted in a different order: must give identical bytes and hashes.
    let result_b = obj([
        ("loc", source_loc),
        ("coverage_bp", int(9_750)),
        (
            "findings",
            Value::Array(vec![
                obj([("sf", "SF-01".into()), ("code", "IMPACT_AFFECTED".into())]),
                obj([("sf", "SF-02".into()), ("code", "IMPACT_UNKNOWN".into())]),
            ]),
        ),
        ("schema", "lp-result/1.0".into()),
    ]);
    let controls: String = (0_u8..0x20).map(char::from).collect();
    vec![
        ("empty-object", Value::Object(Object::new())),
        ("empty-array", Value::Array(vec![])),
        (
            "literals",
            Value::Array(vec![Value::Null, true.into(), false.into()]),
        ),
        (
            "integer-bounds",
            Value::Array(vec![int(Int::MIN), int(-1), int(0), int(1), int(Int::MAX)]),
        ),
        (
            "real-as-bit-pattern",
            obj([("type", "REAL".into()), ("bits", "0x3f000000".into())]),
        ),
        (
            "time-as-ns-string",
            obj([("type", "TIME".into()), ("ns", "500000000".into())]),
        ),
        (
            "rfc8785-sort",
            obj([
                ("\u{20ac}", "Euro Sign".into()),
                ("\r", "Carriage Return".into()),
                ("\u{fb33}", "Hebrew Letter Dalet With Dagesh".into()),
                ("1", "One".into()),
                ("\u{1f600}", "Emoji: Grinning Face".into()),
                ("\u{80}", "Control".into()),
                ("\u{f6}", "Latin Small Letter O With Diaeresis".into()),
            ]),
        ),
        ("control-escapes", Value::String(controls)),
        ("quote-backslash-slash", "\"\\/".into()),
        (
            "german-glossary",
            obj([("de", "Rückwirkungsfreiheit Auswirkungsanalyse Größe".into())]),
        ),
        ("result-a", result_a),
        ("result-b-reordered", result_b),
    ]
}

fn render() -> String {
    let mut out = String::new();
    for (name, value) in vectors() {
        let bytes = to_canonical_bytes(&value);
        let json = String::from_utf8_lossy(&bytes);
        let _ = write!(out, "{name}\t{json}\tsha256={}", sha256(&bytes));
        for kind in HashKind::ALL {
            let _ = write!(out, "\t{kind}={}", hash_value(kind, &value));
        }
        out.push('\n');
    }
    out
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let text = render();
    match args.as_slice() {
        [] => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        [flag, path] if flag == "--out" => match std::fs::write(path, text) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("canon_vectors: cannot write {path}: {e}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("usage: canon_vectors [--out <file>]");
            ExitCode::from(2)
        }
    }
}
