//! Writes the S-03 synthetic benchmark project (lp-slice generator) to disk for the
//! incremental-analysis measurements (`crates/lp-incr/DESIGN_NOTES.md` §Measurements):
//! `old/`, `new/` (one module file changed on a safety chain), `register.json` (50 confirmed
//! functions) and `hints.json` (the F-runtime group).
//!
//! Run: `LP_BENCH_DIR=<dir> LP_BENCH_REPS=10 cargo test -p lp-pipeline --release --test bench_gen
//! -- --ignored --nocapture` (`LP_BENCH_REPS=4`: 65k ops; `10`: 159k ops; `LP_BENCH_MODULES`
//! default 1954).
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::print_stderr,
    clippy::disallowed_methods,
    reason = "benchmark generator: reads its parameters from the environment"
)]

#[path = "../../lp-slice/tests/common/mod.rs"]
mod common;
#[path = "../../lp-slice/tests/synth/mod.rs"]
mod synth;

use std::fmt::Write as _;
use std::path::Path;

fn write_tree(root: &Path, files: &[(String, String)]) {
    for (p, t) in files {
        let f = root.join(p);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, t).unwrap();
    }
}

#[test]
#[ignore = "benchmark generator: LP_BENCH_DIR=<dir> cargo test -p lp-pipeline --release --test bench_gen -- --ignored"]
fn write_benchmark_project() {
    let dir = std::env::var("LP_BENCH_DIR").expect("LP_BENCH_DIR");
    let reps: usize = std::env::var("LP_BENCH_REPS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(10);
    let modules: usize = std::env::var("LP_BENCH_MODULES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1_954);
    let sfs = 50;
    let p = synth::generate(synth::Params {
        modules,
        fb_types: 40,
        sfs,
        reps,
        opaque_every: 97,
        varidx_every: 50,
    });
    let root = Path::new(&dir);
    write_tree(&root.join("old"), &p.files);
    // One file changed on chain 0: its input statement (module `a` of chain 0) gets an extra
    // operand.
    let mut changed = 0;
    let new: Vec<(String, String)> = p
        .files
        .iter()
        .map(|(path, text)| {
            let from = "\"CH\".c0_0 := \"sfin_0\" AND NOT \"rst_0\";";
            if text.contains(from) {
                changed += 1;
                (
                    path.clone(),
                    text.replace(
                        from,
                        "\"CH\".c0_0 := \"sfin_0\" AND NOT \"rst_0\" AND \"din_1\";",
                    ),
                )
            } else {
                (path.clone(), text.clone())
            }
        })
        .collect();
    assert_eq!(changed, 1);
    write_tree(&root.join("new"), &new);
    let mut reg = String::from("{\"schema\":\"logicproof.sf-register/1\",\"safety_functions\":[");
    for i in 0..sfs {
        if i > 0 {
            reg.push(',');
        }
        let _ = write!(
            reg,
            "{{\"id\":\"SF-{i:02}\",\"name\":\"Synthetic chain {i}\",\"outputs\":[{{\"ref\":\"\\\"Q_SF_{i}\\\"\"}}],\"status\":\"confirmed\",\"confirmed_by\":\"bench\",\"confirmed_at\":\"2026-12-16\"}}"
        );
    }
    reg.push_str("]}\n");
    std::fs::write(root.join("register.json"), reg).unwrap();
    std::fs::write(
        root.join("hints.json"),
        "{\"schema\":\"logicproof.model-hints/1\",\"runtime_groups\":[{\"id\":\"RTG1\",\"main_block\":\"F_Main\",\"calling_ob\":\"CycF\"}]}\n",
    )
    .unwrap();
    eprintln!(
        "bench: {} POUs, {} files written to {dir}",
        p.params.pous(),
        p.files.len()
    );
}
