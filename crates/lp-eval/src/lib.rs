//! Independent M5 evaluation of LogicProof's semantic diff and impact analysis
//! (`EVALUATION_PLAN.md` §2–§6; M5 gate: "mutation testing: ≥95% recall on seeded
//! safety-path changes; results deterministic").
//!
//! Test-only crate, never shipped. It holds
//! - a SYNTHETIC safety corpus written from PLC semantics (three machines, three input-format
//!   mixes) with hand-written ground truth per safety function ([`corpus`]),
//! - a seeded mutation generator for operators MO-01..MO-20 ([`mutate`]),
//! - a harness that runs the `logicproof` CLI on every (v1, v2) pair twice and computes
//!   recall, false-positive rate, unknown rate and determinism ([`harness`]).
//!
//! Independence: the corpus, the labels and the expected verdicts were written without
//! reading the source code or design notes of `lp-diff`, `lp-impact`, `lp-slice` or
//! `lp-graph`; the harness only uses the CLI's `--json` output.

// Test-only harness (never shipped, never fed customer input): failing loudly on a broken
// corpus or tool invocation is the intended behaviour, and short names keep the corpus tables
// readable.
#![allow(
    clippy::too_many_lines,
    clippy::expect_used,
    clippy::panic,
    clippy::missing_panics_doc,
    clippy::many_single_char_names,
    // Paths are generator-controlled and lower-case; the program model mirrors PLC terms
    // (a `Coil::Coil`), and a few report structs carry many flags.
    clippy::case_sensitive_file_extension_comparisons,
    clippy::enum_variant_names,
    clippy::struct_excessive_bools,
    clippy::type_complexity
)]

mod corpus;
mod h2;
mod h3;
mod harness;
mod model;
mod mutate;
mod project;
mod rng;

pub use h2::run::{H2Report, parse_check as holdout2_parse_check, run_holdout2};

/// Run `holdout3` once (report `target/lp-eval/holdout3.md`, pairs TSV
/// `target/lp-eval/holdout3/pairs.tsv`).
pub fn run_holdout3() -> H2Report {
    h2::run::run_def(&h3::H3)
}

/// `holdout3` input check before freezing (parse/link diagnostics only).
pub fn holdout3_parse_check() -> Vec<String> {
    h2::run::parse_check_def(&h3::H3)
}
pub use harness::{Set, SetReport, run_set};

use sha2::{Digest, Sha256};

/// Lower-case hex SHA-256.
pub(crate) fn sha256_hex(b: &[u8]) -> String {
    let d = Sha256::digest(b);
    let mut s = String::with_capacity(64);
    for x in d {
        s.push(char::from(b"0123456789abcdef"[usize::from(x >> 4)]));
        s.push(char::from(b"0123456789abcdef"[usize::from(x & 15)]));
    }
    s
}

/// The corpus files as committed under `crates/lp-eval/corpus/<project>/`: every base
/// artefact, the register, the hints and the ground-truth manifest (path → content).
pub fn corpus_files() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for p in corpus::all() {
        p.check();
        let files = p.render();
        let manifest = p.manifest(&files);
        for (path, text) in &files {
            out.push((format!("{}/base/{path}", p.id), text.clone()));
        }
        out.push((format!("{}/register.json", p.id), p.register()));
        out.push((format!("{}/hints.json", p.id), p.hints_text()));
        out.push((
            format!("{}/ground-truth.json", p.id),
            serde_json::to_string_pretty(&manifest).expect("json") + "\n",
        ));
    }
    out
}

/// Fingerprint of the whole generated mutation set (ids, expectations and file contents),
/// for the generator determinism test.
pub fn generation_fingerprint() -> (usize, String) {
    let mut h = Sha256::new();
    let mut n = 0;
    for p in corpus::all() {
        for m in mutate::generate(&p) {
            n += 1;
            h.update(m.id.as_bytes());
            h.update([u8::from(m.holdout)]);
            for e in &m.expected {
                h.update(e.sf.as_bytes());
                h.update(e.verdict.file().as_bytes());
            }
            for (k, v) in &m.files {
                h.update(k.as_bytes());
                h.update(v.as_bytes());
            }
        }
    }
    let d = h.finalize();
    (n, sha256_hex(&d))
}

/// `holdout2` corpus files as committed under `crates/lp-eval/corpus-holdout2/<machine>/`:
/// every base artefact, the register, the hints and the ground-truth manifest (with every
/// mutation, its expected verdicts and the SHA-256 of its changed files).
pub fn holdout2_files() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for m in h2::machines() {
        let muts = h2::generate(&m);
        for (path, text) in h2::base_files(&m) {
            out.push((format!("{}/base/{path}", m.id), text));
        }
        out.push((format!("{}/register.json", m.id), m.register()));
        out.push((format!("{}/hints.json", m.id), m.hints.clone()));
        out.push((
            format!("{}/ground-truth.json", m.id),
            serde_json::to_string_pretty(&h2::manifest(&m, &muts)).expect("json") + "\n",
        ));
    }
    out
}

/// (mutation count, fingerprint) of the `holdout2` generator, per machine and in total.
pub fn holdout2_fingerprint() -> (Vec<(String, usize)>, String) {
    let mut h = Sha256::new();
    let mut per = Vec::new();
    for m in h2::machines() {
        let muts = h2::generate(&m);
        per.push((m.id.to_owned(), muts.len()));
        for x in &muts {
            h.update(x.id.as_bytes());
            for e in &x.expected {
                h.update(e.sf.as_bytes());
                h.update(e.verdict.file().as_bytes());
            }
            for (k, v) in &x.files {
                h.update(k.as_bytes());
                h.update(v.as_bytes());
            }
        }
    }
    (per, sha256_hex(&h.finalize()))
}

/// `holdout3` corpus files as committed under `crates/lp-eval/corpus-holdout3/<machine>/`:
/// every base artefact, the register, the hints and the ground-truth manifest (with every
/// mutation, its expected verdicts, RC-01 expectations and the SHA-256 of its changed files).
pub fn holdout3_files() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for m in h3::machines() {
        let muts = h2::generate(&m);
        for (path, text) in h2::base_files(&m) {
            out.push((format!("{}/base/{path}", m.id), text));
        }
        out.push((format!("{}/register.json", m.id), m.register()));
        out.push((format!("{}/hints.json", m.id), m.hints.clone()));
        out.push((
            format!("{}/ground-truth.json", m.id),
            serde_json::to_string_pretty(&h2::manifest_with(&m, &muts, &h3::META3)).expect("json")
                + "\n",
        ));
    }
    out
}

/// (mutation count, fingerprint) of the `holdout3` generator, per machine and in total.
pub fn holdout3_fingerprint() -> (Vec<(String, usize)>, String) {
    let mut h = Sha256::new();
    let mut per = Vec::new();
    for m in h3::machines() {
        let muts = h2::generate(&m);
        per.push((m.id.to_owned(), muts.len()));
        for x in &muts {
            h.update(x.id.as_bytes());
            for e in &x.expected {
                h.update(e.sf.as_bytes());
                h.update(e.verdict.file().as_bytes());
            }
            for (k, v) in &x.files {
                h.update(k.as_bytes());
                h.update(v.as_bytes());
            }
        }
    }
    (per, sha256_hex(&h.finalize()))
}
