//! Differential tests of the result cache (`crates/lp-incr/DESIGN_NOTES.md` §6; ADR-0042):
//! for every input, `logicproof diff|impact` with a cache (cold miss, then warm hit, with a
//! cache shared by every earlier step) must print exactly what the run with `--no-cache`
//! prints, with the same exit code. Zero differences are allowed.
//!
//! - `random_edit_sequences_on_synthetic_projects` (CI): seeded random edit sequences over
//!   SYNTHETIC projects (the lp-slice S-03 generator, small, and the lp-safety `press`
//!   fixture): logic, comment, whitespace, tag-address, file add/remove/move and revert edits,
//!   with randomly chosen options (`--json`, `--rules`, `--revalidation`, `--mode`,
//!   `--no-kills`, hints, two registers). Pairs (base, vN) and (vN-1, vN) at every step.
//! - `damaged_entries_are_recomputed` (CI): truncated, bit-flipped, swapped and emptied
//!   entries are refused and recomputed; `cache verify` reports them.
//! - `concurrent_processes_share_one_cache` (CI): eight processes on one cache at once.
//! - `lp_eval_corpora` (`#[ignore]`): every mutation pair the lp-eval harnesses wrote under
//!   `target/lp-eval/` (run `cargo test -p lp-eval --release -- --ignored` and the `ci`
//!   subset first), `impact --json` and `diff --json`.
//!
//! All fixtures are SYNTHETIC (self-authored); copies and edits go to the cargo target temp
//! directory.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::print_stderr,
    clippy::too_many_lines,
    clippy::disallowed_methods,
    clippy::many_single_char_names,
    clippy::case_sensitive_file_extension_comparisons,
    clippy::type_complexity,
    reason = "integration test: helpers fail the test on unexpected input; the lp-eval run \
              location is read from the environment"
)]

#[path = "../../lp-slice/tests/common/mod.rs"]
mod common;
#[path = "../../lp-slice/tests/synth/mod.rs"]
mod synth;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A small deterministic generator (`SplitMix64`).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(n).unwrap()).unwrap()
    }
    fn coin(&mut self) -> bool {
        self.next() & 1 == 1
    }
}

type Files = BTreeMap<String, String>;

fn scratch(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("incr-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn write_tree(dir: &Path, files: &Files) {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    for (rel, text) in files {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
}

fn read_tree(dir: &Path, rel: &str, out: &mut Files) {
    for e in std::fs::read_dir(dir.join(rel)).unwrap() {
        let e = e.unwrap();
        let name = e.file_name().into_string().unwrap();
        let r = if rel.is_empty() {
            name
        } else {
            format!("{rel}/{name}")
        };
        if e.file_type().unwrap().is_dir() {
            read_tree(dir, &r, out);
        } else if !r.ends_with(".md") {
            out.insert(r, std::fs::read_to_string(e.path()).unwrap());
        }
    }
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// (exit code, stdout, stderr).
fn run(args: &[&str]) -> (i32, Vec<u8>, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_logicproof"))
        // Messages in English whatever the locale of the machine (ADR-0048).
        .env("LOGICPROOF_LANG", "en")
        .args(args)
        .output()
        .unwrap();
    (
        o.status.code().unwrap_or(-1),
        o.stdout,
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

/// Runs `cmd` cold (`--no-cache`), then twice with `cache`; all three must be identical.
/// Returns the number of comparisons.
fn compare(cmd: &[&str], cache: &Path, what: &str) -> usize {
    let mut cold = vec![cmd[0], "--no-cache"];
    cold.extend_from_slice(&cmd[1..]);
    let c = cache.to_str().unwrap();
    let mut cached = vec![cmd[0], "--cache", c];
    cached.extend_from_slice(&cmd[1..]);
    let a = run(&cold);
    assert!(a.0 == 0 || a.0 == 1, "{what}: cold run failed: {}", a.2);
    let b = run(&cached);
    let w = run(&cached);
    for (name, x) in [("first cached run", &b), ("warm run", &w)] {
        assert_eq!(
            (x.0, &x.1),
            (a.0, &a.1),
            "{what}: {name} differs from the cold run ({})",
            cmd.join(" ")
        );
        assert!(x.2.is_empty(), "{what}: {name} wrote to stderr: {}", x.2);
    }
    2
}

// ------------------------------------------------------------------ synthetic projects

const HINTS_SYNTH: &str = "{\"schema\":\"logicproof.model-hints/1\",\"runtime_groups\":[{\"id\":\"RTG1\",\"main_block\":\"F_Main\",\"calling_ob\":\"CycF\"}]}\n";

fn synth_register(sfs: usize, confirmed: usize) -> String {
    let mut s = String::from("{\"schema\":\"logicproof.sf-register/1\",\"safety_functions\":[");
    for i in 0..sfs {
        if i > 0 {
            s.push(',');
        }
        let status = if i < confirmed {
            "\"status\":\"confirmed\",\"confirmed_by\":\"t\",\"confirmed_at\":\"2026-12-16\""
        } else {
            "\"status\":\"draft\""
        };
        let _ = write!(
            s,
            "{{\"id\":\"SF-{i:02}\",\"name\":\"Chain {i}\",\"outputs\":[{{\"ref\":\"\\\"Q_SF_{i}\\\"\"}}],\"tests\":[{{\"id\":\"VT-{i}\",\"text\":\"Trip chain {i}.\"}}],{status}}}"
        );
    }
    s.push_str("]}\n");
    s
}

fn synth_base(seed: u64) -> Files {
    let p = synth::generate(synth::Params {
        modules: 9,
        fb_types: 3,
        sfs: 3,
        reps: 1 + usize::try_from(seed % 2).unwrap(),
        opaque_every: 5,
        varidx_every: 4,
    });
    p.files.into_iter().collect()
}

fn press_base() -> Files {
    let mut f = Files::new();
    read_tree(
        &repo().join("crates/lp-safety/tests/projects/press"),
        "",
        &mut f,
    );
    f
}

/// One random edit; returns a short description.
fn edit(files: &mut Files, rng: &mut Rng, history: &[Files], extra: &mut usize) -> String {
    let paths: Vec<String> = files.keys().cloned().collect();
    let path = paths[rng.below(paths.len())].clone();
    let text = files[&path].clone();
    let lines: Vec<&str> = text.lines().collect();
    let pick = |rng: &mut Rng, pred: &dyn Fn(&str) -> bool| -> Option<usize> {
        let c: Vec<usize> = (0..lines.len()).filter(|i| pred(lines[*i])).collect();
        (!c.is_empty()).then(|| c[rng.below(c.len())])
    };
    let set_line = |i: usize, new: String| -> String {
        let mut v: Vec<String> = lines.iter().map(|s| (*s).to_owned()).collect();
        v[i] = new;
        let mut t = v.join("\n");
        if text.ends_with('\n') {
            t.push('\n');
        }
        t
    };
    match rng.below(11) {
        0 => {
            if let Some(i) = pick(rng, &|l| l.contains(" AND ")) {
                files.insert(
                    path.clone(),
                    set_line(i, lines[i].replacen(" AND ", " OR ", 1)),
                );
                return format!("AND->OR {path}:{}", i + 1);
            }
        }
        1 => {
            if let Some(i) = pick(rng, &|l| l.contains(":= ") && l.trim_end().ends_with(';')) {
                files.insert(
                    path.clone(),
                    set_line(i, lines[i].replacen(":= ", ":= NOT ", 1)),
                );
                return format!("NOT {path}:{}", i + 1);
            }
        }
        2 => {
            if let Some(i) = pick(rng, &|l| l.trim_end().ends_with(';') && !l.contains('<')) {
                files.insert(
                    path.clone(),
                    set_line(i, format!("{}  // reviewed", lines[i])),
                );
                return format!("comment {path}:{}", i + 1);
            }
        }
        3 => {
            files.insert(path.clone(), format!("{text}\n"));
            return format!("blank line {path}");
        }
        4 => {
            if let Some(i) = pick(rng, &|l| l.contains(":= ") && l.trim_end().ends_with(';')) {
                let mut v: Vec<String> = lines.iter().map(|s| (*s).to_owned()).collect();
                v.remove(i);
                let mut t = v.join("\n");
                t.push('\n');
                files.insert(path.clone(), t);
                return format!("delete {path}:{}", i + 1);
            }
        }
        5 => {
            if let Some(i) = pick(rng, &|l| l.contains("%Q") || l.contains("%I")) {
                let l = lines[i].replacen("%Q", "%M", 1).replacen("%I", "%Q", 1);
                files.insert(path.clone(), set_line(i, l));
                return format!("address {path}:{}", i + 1);
            }
        }
        6 => {
            *extra += 1;
            let p = format!("src/Extra_{extra}.scl");
            files.insert(
                p.clone(),
                format!(
                    "FUNCTION \"Extra_{extra}\" : Void\nVAR_TEMP t : Bool; END_VAR\nBEGIN\n  #t := TRUE;\nEND_FUNCTION\n"
                ),
            );
            return format!("add {p}");
        }
        7 => {
            if let Some(p) = paths.iter().find(|p| p.contains("Extra_")).cloned() {
                files.remove(&p);
                return format!("remove {p}");
            }
        }
        8 => {
            if !path.contains('/') || path.starts_with("moved/") {
                return "no move".to_owned();
            }
            let t = files.remove(&path).unwrap();
            let to = format!("moved/{path}");
            files.insert(to.clone(), t);
            return format!("move {path} -> {to}");
        }
        9 => {
            if !history.is_empty() {
                let k = rng.below(history.len());
                *files = history[k].clone();
                return format!("revert to v{k}");
            }
        }
        _ => {
            if let Some(i) = pick(rng, &|l| l.contains("din_") || l.contains("TRUE")) {
                let l = if lines[i].contains("TRUE") {
                    lines[i].replacen("TRUE", "FALSE", 1)
                } else {
                    lines[i].replacen("din_", "din_1", 1)
                };
                files.insert(path.clone(), set_line(i, l));
                return format!("operand {path}:{}", i + 1);
            }
        }
    }
    "no edit".to_owned()
}

struct Case {
    name: &'static str,
    base: Files,
    registers: [String; 2],
    hints: String,
}

fn sequence(case: &Case, seed: u64, steps: usize, dir: &Path, cache: &Path) -> usize {
    let mut rng = Rng(seed);
    std::fs::create_dir_all(dir).unwrap();
    for (i, r) in case.registers.iter().enumerate() {
        std::fs::write(dir.join(format!("reg{i}.json")), r).unwrap();
    }
    std::fs::write(dir.join("hints.json"), &case.hints).unwrap();
    let mut history = vec![case.base.clone()];
    write_tree(&dir.join("v0"), &case.base);
    let mut extra = 0;
    let mut n = 0;
    for step in 1..=steps {
        let mut files = history[step - 1].clone();
        let mut what = Vec::new();
        for _ in 0..=rng.below(2) {
            what.push(edit(&mut files, &mut rng, &history, &mut extra));
        }
        write_tree(&dir.join(format!("v{step}")), &files);
        history.push(files);
        let label = format!(
            "{} seed {seed} step {step} ({})",
            case.name,
            what.join("; ")
        );
        for (old, new) in [(0, step), (step - 1, step)] {
            let (o, nn) = (
                dir.join(format!("v{old}")).to_string_lossy().into_owned(),
                dir.join(format!("v{new}")).to_string_lossy().into_owned(),
            );
            let reg = dir
                .join(format!("reg{}.json", rng.below(2)))
                .to_string_lossy()
                .into_owned();
            let hints = dir.join("hints.json").to_string_lossy().into_owned();
            let mut args: Vec<String> = vec!["impact".into(), "--register".into(), reg];
            let with_hints = rng.below(4) != 0;
            if with_hints {
                args.extend(["--hints".into(), hints.clone()]);
            }
            for flag in ["--json", "--rules", "--revalidation", "--no-kills"] {
                if rng.coin() {
                    args.push(flag.into());
                }
            }
            match rng.below(4) {
                0 => args.extend(["--mode".into(), "ci".into()]),
                1 => args.extend(["--mode".into(), "is".into()]),
                _ => {}
            }
            args.extend([o.clone(), nn.clone()]);
            let a: Vec<&str> = args.iter().map(String::as_str).collect();
            n += compare(&a, cache, &label);
            let mut d: Vec<String> = vec!["diff".into()];
            if with_hints {
                d.extend(["--hints".into(), hints]);
            }
            if rng.coin() {
                d.push("--json".into());
            }
            d.extend([o, nn]);
            let a: Vec<&str> = d.iter().map(String::as_str).collect();
            n += compare(&a, cache, &label);
        }
    }
    n
}

#[test]
fn random_edit_sequences_on_synthetic_projects() {
    let d = scratch("sequences");
    let cache = d.join("cache");
    let press = Case {
        name: "press",
        base: press_base(),
        registers: [
            std::fs::read_to_string(repo().join("crates/lp-safety/tests/data/press-register.json"))
                .unwrap(),
            std::fs::read_to_string(repo().join("crates/lp-safety/tests/data/press-register.json"))
                .unwrap()
                .replacen("Press the E-stop", "Press E-stop", 1),
        ],
        hints: std::fs::read_to_string(repo().join("crates/lp-safety/tests/data/press-hints.json"))
            .unwrap(),
    };
    assert!(
        lp_safety::Register::parse(&press.registers[1]).is_ok(),
        "second press register"
    );
    let mut n = 0;
    for seed in [1_u64, 2] {
        let case = Case {
            name: "synthetic",
            base: synth_base(seed),
            registers: [synth_register(3, 3), synth_register(3, 2)],
            hints: HINTS_SYNTH.to_owned(),
        };
        n += sequence(&case, seed, 4, &d.join(format!("s{seed}")), &cache);
    }
    n += sequence(&press, 7, 5, &d.join("press"), &cache);
    eprintln!("random edit sequences: {n} cached runs compared with cold runs, 0 differences");
    let v = run(&["cache", "verify", "--cache", cache.to_str().unwrap()]);
    assert_eq!(v.0, 0, "{}", String::from_utf8_lossy(&v.1));
    let _ = std::fs::remove_dir_all(&d);
}

// ------------------------------------------------------------------ damage and concurrency

fn press_pair(d: &Path) -> (String, String, String, String) {
    let base = press_base();
    write_tree(&d.join("old"), &base);
    let mut new = base;
    let f = new.get_mut("safety/SafetyMain.s7dcl").unwrap();
    let edited = f.replace(
        "\"SafeData\".out := #Enable AND \"SafeData\".release;",
        "\"SafeData\".out := #Enable OR \"SafeData\".release;",
    );
    assert_ne!(*f, edited);
    *f = edited;
    write_tree(&d.join("new"), &new);
    let s = |p: PathBuf| p.to_string_lossy().into_owned();
    (
        s(d.join("old")),
        s(d.join("new")),
        s(repo().join("crates/lp-safety/tests/data/press-register.json")),
        s(repo().join("crates/lp-safety/tests/data/press-hints.json")),
    )
}

fn entries(cache: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(cache.join("lp-incr-1/objects"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| !p.file_name().unwrap().to_string_lossy().starts_with('.'))
        .collect();
    v.sort();
    v
}

#[cfg(unix)]
fn inode(p: &Path) -> u64 {
    use std::os::unix::fs::MetadataExt as _;
    std::fs::metadata(p).unwrap().ino()
}

#[test]
fn damaged_entries_are_recomputed() {
    let d = scratch("damage");
    let cache = d.join("cache");
    let c = cache.to_str().unwrap();
    let (old, new, reg, hints) = press_pair(&d);
    let imp = |extra: &str| {
        let mut a = vec![
            "impact",
            "--cache",
            c,
            "--register",
            &reg,
            "--hints",
            &hints,
        ];
        if !extra.is_empty() {
            a.push(extra);
        }
        a.extend([old.as_str(), new.as_str()]);
        run(&a)
    };
    let cold = run(&[
        "impact",
        "--no-cache",
        "--register",
        &reg,
        "--hints",
        &hints,
        &old,
        &new,
    ]);
    let cold_json = run(&[
        "impact",
        "--no-cache",
        "--json",
        "--register",
        &reg,
        "--hints",
        &hints,
        &old,
        &new,
    ]);
    assert_eq!(cold.0, 1, "SF-03 is affected: {}", cold.2);
    assert_eq!(imp(""), cold);
    assert_eq!(imp("--json"), cold_json);
    let e = entries(&cache);
    assert_eq!(e.len(), 2, "one entry per option set");
    // A warm run is answered from the entry (Unix: same inode, time touched).
    #[cfg(unix)]
    {
        let before: Vec<u64> = e.iter().map(|p| inode(p)).collect();
        for p in &e {
            std::fs::OpenOptions::new()
                .write(true)
                .open(p)
                .unwrap()
                .set_modified(std::time::SystemTime::UNIX_EPOCH)
                .unwrap();
        }
        assert_eq!(imp(""), cold);
        assert_eq!(imp("--json"), cold_json);
        let after: Vec<u64> = e.iter().map(|p| inode(p)).collect();
        assert_eq!(before, after, "a hit does not rewrite the entry");
        for p in &e {
            assert!(
                std::fs::metadata(p).unwrap().modified().unwrap()
                    > std::time::SystemTime::UNIX_EPOCH,
                "a hit marks the entry as used"
            );
        }
    }
    let original: Vec<Vec<u8>> = e.iter().map(|p| std::fs::read(p).unwrap()).collect();
    let damage: [(&str, &dyn Fn(&[u8], &[u8]) -> Vec<u8>); 5] = [
        ("truncated", &|b, _| b[..b.len() - 1].to_vec()),
        ("half", &|b, _| b[..b.len() / 2].to_vec()),
        ("bit flip", &|b, _| {
            let mut v = b.to_vec();
            let i = v.len() / 3;
            v[i] ^= 4;
            v
        }),
        ("other entry", &|_, other| other.to_vec()),
        ("empty", &|_, _| Vec::new()),
    ];
    for (what, f) in damage {
        std::fs::write(&e[0], f(&original[0], &original[1])).unwrap();
        std::fs::write(&e[1], f(&original[1], &original[0])).unwrap();
        let v = run(&["cache", "verify", "--cache", c]);
        assert_eq!(v.0, 1, "{what}: verify must report damage");
        assert!(
            String::from_utf8_lossy(&v.1).contains("damaged entries 2"),
            "{what}: {}",
            String::from_utf8_lossy(&v.1)
        );
        assert_eq!(imp(""), cold, "{what}");
        assert_eq!(imp("--json"), cold_json, "{what}");
        assert_eq!(
            run(&["cache", "verify", "--cache", c]).0,
            0,
            "{what}: replaced"
        );
        assert_eq!(
            e.iter()
                .map(|p| std::fs::read(p).unwrap())
                .collect::<Vec<_>>(),
            original,
            "{what}: the recomputed entries are the same bytes"
        );
    }
    let s = run(&["cache", "stats", "--cache", c]);
    assert!(String::from_utf8_lossy(&s.1).contains("entries 2"));
    let cl = run(&["cache", "clear", "--cache", c]);
    assert_eq!(cl.0, 0);
    assert!(entries(&cache).is_empty());
    // --cache with --no-cache is a usage error.
    assert_eq!(
        run(&[
            "impact",
            "--cache",
            c,
            "--no-cache",
            "--register",
            &reg,
            &old,
            &new
        ])
        .0,
        2
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn concurrent_processes_share_one_cache() {
    let d = scratch("concurrent");
    let cache = d.join("cache");
    let c = cache.to_str().unwrap().to_owned();
    let (old, new, reg, hints) = press_pair(&d);
    let variants: Vec<Vec<String>> = vec![
        vec![],
        vec!["--json".into()],
        vec!["--rules".into(), "--revalidation".into()],
        vec!["--mode".into(), "ci".into()],
    ];
    let args = |v: &[String], cache: Option<&str>| -> Vec<String> {
        let mut a: Vec<String> = vec!["impact".into()];
        match cache {
            Some(c) => a.extend(["--cache".into(), c.to_owned()]),
            None => a.push("--no-cache".into()),
        }
        a.extend([
            "--register".into(),
            reg.clone(),
            "--hints".into(),
            hints.clone(),
        ]);
        a.extend(v.iter().cloned());
        a.extend([old.clone(), new.clone()]);
        a
    };
    let cold: Vec<(i32, Vec<u8>, String)> = variants
        .iter()
        .map(|v| {
            let a = args(v, None);
            run(&a.iter().map(String::as_str).collect::<Vec<_>>())
        })
        .collect();
    for round in 0..2 {
        let children: Vec<(usize, std::process::Child)> = (0..8)
            .map(|i| {
                let k = i % variants.len();
                let a = args(&variants[k], Some(&c));
                let child = Command::new(env!("CARGO_BIN_EXE_logicproof"))
                    .env("LOGICPROOF_LANG", "en")
                    .args(&a)
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .spawn()
                    .unwrap();
                (k, child)
            })
            .collect();
        for (k, child) in children {
            let o = child.wait_with_output().unwrap();
            assert_eq!(
                (o.status.code().unwrap_or(-1), &o.stdout),
                (cold[k].0, &cold[k].1),
                "round {round}, variant {k}"
            );
        }
    }
    let v = run(&["cache", "verify", "--cache", &c]);
    assert_eq!(v.0, 0, "{}", String::from_utf8_lossy(&v.1));
    assert_eq!(entries(&cache).len(), variants.len());
    let _ = std::fs::remove_dir_all(&d);
}

// ------------------------------------------------------------------ lp-eval corpora

/// Pair folders the lp-eval harnesses left on disk: (work folder with register.json and
/// hints.json, base folder, mutant folder).
fn eval_pairs(root: &Path) -> Vec<(PathBuf, PathBuf, PathBuf)> {
    let mut out = Vec::new();
    let Ok(sets) = std::fs::read_dir(root) else {
        return out;
    };
    let mut sets: Vec<PathBuf> = sets
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    sets.sort();
    for set in sets {
        let mut projects: Vec<PathBuf> = std::fs::read_dir(&set)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.join("register.json").is_file() && p.join("base").is_dir())
            .collect();
        projects.sort();
        for work in projects {
            // Folders only: holdout2 keeps its runs' outputs next to them (`<id>.impact.json`).
            let mut muts: Vec<PathBuf> = std::fs::read_dir(work.join("m"))
                .map(|r| {
                    r.map(|e| e.unwrap().path())
                        .filter(|p| p.is_dir())
                        .collect()
                })
                .unwrap_or_default();
            muts.sort();
            for m in muts {
                out.push((work.clone(), work.join("base"), m));
            }
        }
    }
    out
}

#[test]
#[ignore = "needs the lp-eval runs (target/lp-eval/{ci,open,holdout,holdout2}); see the file header"]
fn lp_eval_corpora() {
    let root = std::env::var_os("LP_EVAL_DIR")
        .map_or_else(|| repo().join("target/lp-eval"), PathBuf::from);
    let pairs = eval_pairs(&root);
    assert!(
        !pairs.is_empty(),
        "no lp-eval pairs under {}",
        root.display()
    );
    let d = scratch("lp-eval");
    let cache = d.join("cache");
    let mut n = 0;
    let mut per_set: BTreeMap<String, usize> = BTreeMap::new();
    for (work, base, m) in &pairs {
        let (reg, hints) = (work.join("register.json"), work.join("hints.json"));
        let s = |p: &Path| p.to_string_lossy().into_owned();
        let (reg, hints, base_s, m_s) = (s(&reg), s(&hints), s(base), s(m));
        let label = s(m);
        n += compare(
            &[
                "impact",
                "--json",
                "--register",
                &reg,
                "--hints",
                &hints,
                &base_s,
                &m_s,
            ],
            &cache,
            &label,
        );
        n += compare(
            &["diff", "--json", "--hints", &hints, &base_s, &m_s],
            &cache,
            &label,
        );
        let set = m
            .strip_prefix(&root)
            .ok()
            .and_then(|r| r.iter().next())
            .map(|x| x.to_string_lossy().into_owned())
            .unwrap_or_default();
        *per_set.entry(set).or_default() += 1;
    }
    eprintln!(
        "lp-eval corpora: {} pairs {per_set:?}, {n} cached runs compared with cold runs, 0 differences",
        pairs.len()
    );
    let _ = std::fs::remove_dir_all(&d);
}
