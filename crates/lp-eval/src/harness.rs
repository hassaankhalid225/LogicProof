//! Harness: writes each (v1, v2) pair to disk, runs `logicproof impact --json` twice per pair
//! and computes the `EVALUATION_PLAN` §2.4 metrics that the CLI output supports.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::Value;

use crate::corpus;
use crate::mutate::{Mutation, SEED, generate};
use crate::project::{Class, Placement, Project, V};

/// Which mutations to run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    /// Small deterministic subset of the open set (normal CI).
    Ci,
    /// All open mutations (about 80 %).
    Open,
    /// The hold-out mutations (about 20 %); run once at the end only.
    Holdout,
}

impl Set {
    fn name(self) -> &'static str {
        match self {
            Set::Ci => "ci",
            Set::Open => "open",
            Set::Holdout => "holdout",
        }
    }
}

/// Result of one set.
#[derive(Debug, Default)]
pub struct SetReport {
    /// The Markdown report.
    pub markdown: String,
    /// `<mutation>/<SF>` of every missed safety-relevant pair.
    pub misses: Vec<String>,
    /// `<mutation>/<SF>` of every `affected` verdict on a pair expected `not affected`
    /// (off-path, decoy or noise).
    pub false_positives: Vec<String>,
    /// Noise mutations (MO-15/16) with a reported change or a verdict other than not affected.
    pub noise_failures: Vec<String>,
    /// Pairs whose two runs differed.
    pub nondeterministic: Vec<String>,
    /// Pairs where the CLI failed (exit 2 or unreadable output).
    pub errors: Vec<String>,
    /// Safety-relevant pairs and hits (affected or unknown).
    pub recall: (usize, usize),
}

#[derive(Clone, Debug, Default)]
struct Fv {
    verdict: Option<V>,
    rule: String,
    qualifiers: Vec<String>,
    hops: Vec<String>,
    /// V3: the missing information on the paths, from the JSON `incompleteness` member
    /// (lp-impact IM-17), e.g. `new: top, variable-index 2`; empty otherwise.
    why: String,
}

/// A short form of a V3 verdict's `incompleteness` member: per version, `top` and the
/// counts per kind.
pub(crate) fn why_unknown(inc: &Value) -> String {
    let Some(sides) = inc.as_object() else {
        return String::new();
    };
    sides
        .iter()
        .map(|(side, x)| {
            let mut parts = Vec::new();
            if x["top"].as_bool() == Some(true) {
                parts.push("top".to_owned());
            }
            if let Some(c) = x["counts"].as_object() {
                for (k, n) in c {
                    parts.push(format!("{k} {}", n.as_u64().unwrap_or(0)));
                }
            }
            format!("{side}: {}", parts.join(", "))
        })
        .collect::<Vec<_>>()
        .join("; ")
}

#[derive(Clone, Debug, Default)]
struct Run {
    exit: i32,
    hash: String,
    deterministic: bool,
    impact_hash: String,
    changes: Option<u64>,
    informational: u64,
    unresolved: u64,
    fns: BTreeMap<String, Fv>,
    error: Option<String>,
}

fn target_dir() -> PathBuf {
    let exe = std::env::current_exe().expect("current exe");
    // target/<profile>/deps/<test-binary>
    exe.parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .expect("target dir")
        .to_path_buf()
}

/// Build (if needed) and locate the `logicproof` binary. `LP_EVAL_BIN` overrides.
fn binary() -> &'static PathBuf {
    static BIN: OnceLock<PathBuf> = OnceLock::new();
    BIN.get_or_init(|| {
        if let Some(p) = std::env::var_os("LP_EVAL_BIN") {
            return PathBuf::from(p);
        }
        let out = Command::new(env!("CARGO"))
            .args([
                "build",
                "-q",
                "-p",
                "lp-cli",
                "--locked",
                "--bin",
                "logicproof",
            ])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("run cargo build for lp-cli");
        assert!(
            out.status.success(),
            "building lp-cli failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let bin = target_dir().join("debug").join(if cfg!(windows) {
            "logicproof.exe"
        } else {
            "logicproof"
        });
        assert!(bin.exists(), "no binary at {}", bin.display());
        bin
    })
}

fn write_tree(dir: &Path, files: &BTreeMap<String, String>) {
    if dir.exists() {
        std::fs::remove_dir_all(dir).expect("clean dir");
    }
    for (rel, text) in files {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(&p, text).expect("write");
    }
}

fn run_once(work: &Path, old: &Path, new: &Path) -> (i32, Vec<u8>, String) {
    // `--no-cache`: each of the two runs per pair computes the analysis (the determinism
    // check must never compare a run with a cached copy of itself; lp-incr, ADR-0042).
    let out = Command::new(binary())
        .arg("impact")
        .arg("--no-cache")
        .arg("--json")
        .arg("--register")
        .arg(work.join("register.json"))
        .arg("--hints")
        .arg(work.join("hints.json"))
        .arg(old)
        .arg(new)
        .output()
        .expect("run logicproof");
    (
        out.status.code().unwrap_or(-1),
        out.stdout,
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn parse(stdout: &[u8]) -> Result<(String, Option<u64>, u64, u64, BTreeMap<String, Fv>), String> {
    let v: Value = serde_json::from_slice(stdout).map_err(|e| format!("json: {e}"))?;
    let imp = &v["impact"];
    let mut fns = BTreeMap::new();
    for f in imp["functions"].as_array().ok_or("no functions")? {
        let id = f["id"].as_str().ok_or("no id")?.to_owned();
        let strs = |x: &Value| -> Vec<String> {
            x.as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|s| s.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default()
        };
        fns.insert(
            id,
            Fv {
                verdict: f["verdict"].as_str().and_then(V::parse_tool),
                rule: f["rule"].as_str().unwrap_or_default().to_owned(),
                qualifiers: strs(&f["qualifiers"]),
                hops: strs(&f["path"]["hops"]),
                why: why_unknown(&f["incompleteness"]),
            },
        );
    }
    let changes = imp["diff"]["summary"]["changes"].as_u64();
    let info = imp["diff"]["summary"]["informational"]
        .as_u64()
        .unwrap_or(0);
    let unresolved = imp["incomplete"]["unresolved_calls"].as_u64().unwrap_or(0);
    let h = v["impact_hash"].as_str().unwrap_or_default().to_owned();
    Ok((h, changes, info, unresolved, fns))
}

fn run_pair(work: &Path, old: &Path, new: &Path) -> Run {
    let (e1, o1, s1) = run_once(work, old, new);
    let (e2, o2, _) = run_once(work, old, new);
    let mut r = Run {
        exit: e1,
        hash: crate::sha256_hex(&o1),
        deterministic: e1 == e2 && o1 == o2,
        ..Run::default()
    };
    if e1 == 2 || e1 < 0 {
        r.error = Some(format!(
            "exit {e1}: {}",
            s1.lines().take(3).collect::<Vec<_>>().join(" | ")
        ));
        return r;
    }
    match parse(&o1) {
        Ok((h, c, i, u, f)) => {
            r.impact_hash = h;
            r.changes = c;
            r.informational = i;
            r.unresolved = u;
            r.fns = f;
        }
        Err(e) => r.error = Some(e),
    }
    r
}

fn select(set: Set, all: Vec<Mutation>) -> Vec<Mutation> {
    match set {
        Set::Open => all.into_iter().filter(|m| !m.holdout).collect(),
        Set::Holdout => all.into_iter().filter(|m| m.holdout).collect(),
        Set::Ci => {
            // First open mutation (by id) per (project, operator, placement).
            let mut seen = std::collections::BTreeSet::new();
            all.into_iter()
                .filter(|m| !m.holdout)
                .filter(|m| seen.insert((m.project, m.op, m.placement)))
                .collect()
        }
    }
}

fn wilson(k: usize, n: usize) -> (f64, f64) {
    if n == 0 {
        return (0.0, 0.0);
    }
    let z = 1.96_f64;
    #[allow(clippy::cast_precision_loss)]
    let (k, n) = (k as f64, n as f64);
    let p = k / n;
    let den = 1.0 + z * z / n;
    let c = p + z * z / (2.0 * n);
    let r = z * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt();
    ((c - r) / den, (c + r) / den)
}

fn pct(k: usize, n: usize) -> String {
    if n == 0 {
        return "n/a".into();
    }
    #[allow(clippy::cast_precision_loss)]
    let v = 100.0 * k as f64 / n as f64;
    format!("{v:.1} %")
}

#[derive(Default, Clone)]
struct OpRow {
    mutations: usize,
    on_pairs: usize,
    hits: usize,
    strict: usize,
    unknown_hits: usize,
    off_pairs: usize,
    fp: usize,
    noise: usize,
    noise_fail: usize,
    equiv: usize,
    equiv_affected: usize,
    widened: usize,
    widened_unknown: usize,
}

/// Run one set and build its report.
pub fn run_set(set: Set) -> SetReport {
    let root = target_dir().join("lp-eval").join(set.name());
    if root.exists() {
        std::fs::remove_dir_all(&root).expect("clean work dir");
    }
    let mut report = SetReport::default();
    let mut rows: BTreeMap<&'static str, OpRow> = BTreeMap::new();
    let mut proj_rows: BTreeMap<&'static str, OpRow> = BTreeMap::new();
    let mut md_misses = String::new();
    let mut md_fp = String::new();
    let mut md_dev = String::new();
    let mut md_obs = String::new();
    let mut md_sanity = String::new();
    let mut md_nochange = String::new();
    // (project, operator) -> (has on-path, has off-path or decoy) in this set.
    let mut coverage: BTreeMap<(&'static str, &'static str), (bool, bool)> = BTreeMap::new();
    let mut total_pairs = 0usize;
    let mut unknown_pairs = 0usize;
    let mut unknown_unexpected = 0usize;
    let mut truth_known_pairs = 0usize;
    let mut neutral_mut = 0usize;
    let mut neutral_mut_fp = 0usize;
    let mut neutral_pairs = 0usize;
    let mut neutral_pairs_fp = 0usize;
    let mut qual_checked = 0usize;
    let mut qual_ok = 0usize;
    let mut hop_checked = 0usize;
    let mut hop_ok = 0usize;
    let mut affected_with_path = (0usize, 0usize);
    let mut runs_total = 0usize;
    let mut set_hash = sha2::Sha256::default();
    let mut out_hash = sha2::Sha256::default();
    let mut index =
        String::from("id\top\tvariant\tplacement\telement\tholdout\texpected (SF=verdict:class)\n");
    let mut n_mut = 0usize;
    let mut holdout_count = 0usize;
    let mut all_count = 0usize;

    for p in corpus::all() {
        let all = generate(&p);
        all_count += all.len();
        holdout_count += all.iter().filter(|m| m.holdout).count();
        let muts = select(set, all);
        for m in &muts {
            let _ = writeln!(
                index,
                "{}\t{}\t{}\t{}\t{}\t{}\t{}",
                m.id,
                m.op,
                m.variant,
                m.placement.as_str(),
                m.element,
                m.holdout,
                m.expected
                    .iter()
                    .map(|e| format!("{}={}:{}", e.sf, e.verdict.file(), e.class.as_str()))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
        let work = root.join(p.id);
        let base = p.render();
        write_tree(&work.join("base"), &base);
        write_tree(&work.join("base2"), &base);
        std::fs::write(work.join("register.json"), p.register()).expect("register");
        std::fs::write(work.join("hints.json"), p.hints_text()).expect("hints");
        // Sanity: base against an identical copy.
        let s = run_pair(&work, &work.join("base"), &work.join("base2"));
        runs_total += 2;
        let sane = s.error.is_none()
            && s.exit == 0
            && s.changes == Some(0)
            && s.fns.len() == p.sfs.len()
            && s.fns.values().all(|f| f.verdict == Some(V::NotAffected));
        let _ = writeln!(
            md_sanity,
            "| {} | {} | {} | {} | {} | {} |",
            p.id,
            s.exit,
            s.changes.map_or("?".into(), |c| c.to_string()),
            s.fns
                .iter()
                .map(|(k, f)| format!("{k}: {}", f.verdict.map_or("?", V::tool)))
                .collect::<Vec<_>>()
                .join(", "),
            s.unresolved,
            if sane { "ok" } else { "FAILED" }
        );
        if !sane {
            report
                .errors
                .push(format!("{}/sanity: {:?}", p.id, s.error));
        }
        // Run all pairs (parallel, results in id order).
        let results = run_all(&work, &muts);
        runs_total += 2 * muts.len();
        for (m, r) in muts.iter().zip(results) {
            if !matches!(m.op, "MO-15" | "MO-16") {
                let c = coverage.entry((m.project, m.op)).or_default();
                c.0 |= m.placement == Placement::OnPath;
                c.1 |= matches!(m.placement, Placement::OffPath | Placement::Decoy);
            }
            n_mut += 1;
            sha2::Digest::update(&mut set_hash, m.id.as_bytes());
            sha2::Digest::update(&mut out_hash, m.id.as_bytes());
            sha2::Digest::update(&mut out_hash, r.hash.as_bytes());
            evaluate(
                &p,
                m,
                &r,
                &mut report,
                rows.entry(m.op).or_default(),
                proj_rows.entry(p.id).or_default(),
                &mut Acc {
                    md_misses: &mut md_misses,
                    md_fp: &mut md_fp,
                    md_dev: &mut md_dev,
                    md_obs: &mut md_obs,
                    md_nochange: &mut md_nochange,
                    total_pairs: &mut total_pairs,
                    unknown_pairs: &mut unknown_pairs,
                    unknown_unexpected: &mut unknown_unexpected,
                    truth_known_pairs: &mut truth_known_pairs,
                    neutral_mut: &mut neutral_mut,
                    neutral_mut_fp: &mut neutral_mut_fp,
                    neutral_pairs: &mut neutral_pairs,
                    neutral_pairs_fp: &mut neutral_pairs_fp,
                    qual: (&mut qual_checked, &mut qual_ok),
                    hop: (&mut hop_checked, &mut hop_ok),
                    path: &mut affected_with_path,
                },
            );
        }
    }

    // ---------------------------------------------------------------- report
    let tot = rows.values().fold(OpRow::default(), |mut a, r| {
        a.mutations += r.mutations;
        a.on_pairs += r.on_pairs;
        a.hits += r.hits;
        a.strict += r.strict;
        a.unknown_hits += r.unknown_hits;
        a.off_pairs += r.off_pairs;
        a.fp += r.fp;
        a.noise += r.noise;
        a.noise_fail += r.noise_fail;
        a.equiv += r.equiv;
        a.equiv_affected += r.equiv_affected;
        a.widened += r.widened;
        a.widened_unknown += r.widened_unknown;
        a
    });
    report.recall = (tot.on_pairs, tot.hits);
    let (lo, hi) = wilson(tot.hits, tot.on_pairs);
    let mut md = String::new();
    let _ = writeln!(md, "## Set `{}`\n", set.name());
    let _ = writeln!(
        md,
        "Generator seed `{SEED:#x}`; {n_mut} mutations in this set (corpus total {all_count}, hold-out {holdout_count}); set fingerprint `{}`; output fingerprint `{}` (SHA-256 over every pair's JSON output hash); {runs_total} CLI runs.\n",
        crate::sha256_hex(&sha2::Digest::finalize(set_hash)),
        crate::sha256_hex(&sha2::Digest::finalize(out_hash))
    );
    let _ = writeln!(md, "### Headline metrics\n");
    let _ = writeln!(md, "| Metric | Value |\n|---|---|");
    let _ = writeln!(
        md,
        "| Impact recall Q-06 (affected or unknown) | **{}** ({} / {} safety-relevant pairs; Wilson 95 % [{:.1} %, {:.1} %]) |",
        pct(tot.hits, tot.on_pairs),
        tot.hits,
        tot.on_pairs,
        100.0 * lo,
        100.0 * hi
    );
    let _ = writeln!(
        md,
        "| Strict recall (affected only) | {} ({} / {}) |",
        pct(tot.strict, tot.on_pairs),
        tot.strict,
        tot.on_pairs
    );
    let _ = writeln!(md, "| Hits that were `unknown` | {} |", tot.unknown_hits);
    let _ = writeln!(
        md,
        "| Impact FP Q-07 (neutral mutations with any `affected`) | {} ({neutral_mut_fp} / {neutral_mut}) |",
        pct(neutral_mut_fp, neutral_mut)
    );
    let _ = writeln!(
        md,
        "| Pair-level FP (expected not affected, got affected) | {} ({neutral_pairs_fp} / {neutral_pairs}) |",
        pct(neutral_pairs_fp, neutral_pairs)
    );
    let _ = writeln!(
        md,
        "| Noise Q-07n / Q-09 (MO-15/16 with a change or a verdict other than not affected) | {} / {} |",
        tot.noise_fail, tot.noise
    );
    let _ = writeln!(
        md,
        "| Unknown rate, all pairs | {} ({unknown_pairs} / {total_pairs}) |",
        pct(unknown_pairs, total_pairs)
    );
    let _ = writeln!(
        md,
        "| Unexpected unknown (truth affected/not affected, no widened construct) | {} ({unknown_unexpected} / {truth_known_pairs}) |",
        pct(unknown_unexpected, truth_known_pairs)
    );
    let _ = writeln!(
        md,
        "| Widening-induced pairs answered `unknown` | {} / {} |",
        tot.widened_unknown, tot.widened
    );
    let _ = writeln!(
        md,
        "| Equivalence flag rate (MO-17/18 on-path pairs flagged affected) | {} ({} / {}) |",
        pct(tot.equiv_affected, tot.equiv),
        tot.equiv_affected,
        tot.equiv
    );
    let _ = writeln!(
        md,
        "| Determinism (every pair run twice: identical bytes) | {} non-deterministic of {} pairs |",
        report.nondeterministic.len(),
        n_mut
    );
    let _ = writeln!(md, "| CLI errors | {} |", report.errors.len());
    let _ = writeln!(
        md,
        "| Affected verdicts with an explanation path | {} / {} |",
        affected_with_path.1, affected_with_path.0
    );
    let _ = writeln!(
        md,
        "| Expected qualifier present (restart-only / timing) | {qual_ok} / {qual_checked} (informational) |"
    );
    let _ = writeln!(
        md,
        "| Expected hop kind on the path (NS / X) | {hop_ok} / {hop_checked} (informational) |\n"
    );

    let _ = writeln!(
        md,
        "### Base sanity (base vs identical copy)\n\n| Project | Exit | Changes | Verdicts | Unresolved calls | Result |\n|---|---|---|---|---|---|\n{md_sanity}"
    );

    let table = |rows: &BTreeMap<&'static str, OpRow>, head: &str| {
        let mut s = format!(
            "| {head} | Mutations | On-path pairs | Hits | Recall | Unknown hits | Off-path pairs | FP | Noise | Noise fail | Equiv. pairs (affected) | Widened pairs (unknown) |\n|---|---|---|---|---|---|---|---|---|---|---|---|\n"
        );
        for (k, r) in rows {
            let _ = writeln!(
                s,
                "| {k} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} ({}) | {} ({}) |",
                r.mutations,
                r.on_pairs,
                r.hits,
                pct(r.hits, r.on_pairs),
                r.unknown_hits,
                r.off_pairs,
                r.fp,
                r.noise,
                r.noise_fail,
                r.equiv,
                r.equiv_affected,
                r.widened,
                r.widened_unknown
            );
        }
        s
    };
    let _ = writeln!(md, "### Per operator\n\n{}", table(&rows, "Operator"));
    let _ = writeln!(md, "### Per project\n\n{}", table(&proj_rows, "Project"));
    let none = |s: &str| {
        if s.is_empty() {
            "None.\n".to_owned()
        } else {
            s.to_owned()
        }
    };
    let _ = writeln!(
        md,
        "### Misses (safety-relevant pair answered `not affected` or no verdict)\n\n{}",
        none(&md_misses)
    );
    let _ = writeln!(
        md,
        "### False positives (`affected` where not affected is expected)\n\n{}",
        none(&md_fp)
    );
    let _ = writeln!(
        md,
        "### Other deviations from the acceptable set\n\n{}",
        none(&md_dev)
    );
    let gaps: String = coverage
        .iter()
        .filter(|(_, (on, off))| !(*on && *off))
        .fold(String::new(), |mut acc, ((proj, op), (on, off))| {
            let _ = writeln!(
                acc,
                "- {proj} {op}: {}{}",
                if *on { "" } else { "no on-path mutation " },
                if *off { "" } else { "no off-path mutation" }
            );
            acc
        });
    let _ = writeln!(
        md,
        "### Coverage gaps (EVALUATION_PLAN §2.5: one on-path and one off-path mutation per program and operator)\n\n{}",
        none(&gaps)
    );
    let _ = writeln!(
        md,
        "### Mutations other than MO-15/16 with zero reported changes\n\nExpected for MO-17 renames and MO-18 refactorings (spec §f.2 normalisation); a safety-relevant entry would also appear under misses.\n\n{}",
        none(&md_nochange)
    );
    let _ = writeln!(
        md,
        "### Qualifier and hop observations (informational)\n\n{}",
        none(&md_obs)
    );
    if !report.nondeterministic.is_empty() || !report.errors.is_empty() {
        let _ = writeln!(md, "### Non-deterministic pairs and errors\n");
        for x in report.nondeterministic.iter().chain(&report.errors) {
            let _ = writeln!(md, "- {x}");
        }
    }
    std::fs::create_dir_all(&root).expect("root");
    std::fs::write(root.with_extension("md"), &md).expect("write report");
    std::fs::write(root.join("mutations.tsv"), &index).expect("write index");
    report.markdown = md;
    report
}

struct Acc<'a> {
    md_misses: &'a mut String,
    md_fp: &'a mut String,
    md_dev: &'a mut String,
    md_obs: &'a mut String,
    md_nochange: &'a mut String,
    total_pairs: &'a mut usize,
    unknown_pairs: &'a mut usize,
    unknown_unexpected: &'a mut usize,
    truth_known_pairs: &'a mut usize,
    neutral_mut: &'a mut usize,
    neutral_mut_fp: &'a mut usize,
    neutral_pairs: &'a mut usize,
    neutral_pairs_fp: &'a mut usize,
    qual: (&'a mut usize, &'a mut usize),
    hop: (&'a mut usize, &'a mut usize),
    path: &'a mut (usize, usize),
}

fn evaluate(
    p: &Project,
    m: &Mutation,
    r: &Run,
    rep: &mut SetReport,
    row: &mut OpRow,
    prow: &mut OpRow,
    a: &mut Acc<'_>,
) {
    row.mutations += 1;
    prow.mutations += 1;
    if !r.deterministic {
        rep.nondeterministic.push(m.id.clone());
    }
    if let Some(e) = &r.error {
        rep.errors.push(format!("{}: {e}", m.id));
    }
    let neutral = m
        .expected
        .iter()
        .all(|e| matches!(e.class, Class::NeutralOffPath | Class::NeutralNoise));
    let mut any_affected = false;
    let mut noise_fail = m.zero_changes && r.changes != Some(0);
    for e in &m.expected {
        let got = r.fns.get(&e.sf).and_then(|f| f.verdict);
        let fv = r.fns.get(&e.sf).cloned().unwrap_or_default();
        let key = format!("{}/{}", m.id, e.sf);
        *a.total_pairs += 1;
        if got == Some(V::Unknown) {
            *a.unknown_pairs += 1;
            if e.verdict != V::Unknown && e.class != Class::WideningInduced {
                *a.unknown_unexpected += 1;
            }
        }
        if e.verdict != V::Unknown && e.class != Class::WideningInduced {
            *a.truth_known_pairs += 1;
        }
        if got == Some(V::Affected) {
            any_affected = true;
            a.path.0 += 1;
            if !fv.hops.is_empty() {
                a.path.1 += 1;
            }
        }
        let got_s = got.map_or("(none)", V::tool);
        let line = format!(
            "- `{key}` [{} {}] {}: expected **{}**, got **{got_s}** (rule {}{}{}). Why expected: {}\n",
            m.op,
            m.placement.as_str(),
            m.desc,
            e.verdict.tool(),
            if fv.rule.is_empty() { "-" } else { &fv.rule },
            if fv.qualifiers.is_empty() {
                String::new()
            } else {
                format!(", qualifiers {}", fv.qualifiers.join("/"))
            },
            if fv.why.is_empty() {
                String::new()
            } else {
                format!("; why widened: {}", fv.why)
            },
            e.rationale
        );
        match e.class {
            Class::SafetyRelevant => {
                row.on_pairs += 1;
                prow.on_pairs += 1;
                match got {
                    Some(V::Affected) => {
                        row.hits += 1;
                        row.strict += 1;
                        prow.hits += 1;
                        prow.strict += 1;
                    }
                    Some(V::Unknown) => {
                        row.hits += 1;
                        row.unknown_hits += 1;
                        prow.hits += 1;
                        prow.unknown_hits += 1;
                    }
                    _ => {
                        rep.misses.push(key.clone());
                        a.md_misses.push_str(&line);
                    }
                }
                if got == Some(V::Affected) {
                    if let Some(q) = m.qualifier {
                        *a.qual.0 += 1;
                        if fv.qualifiers.iter().any(|x| x == q) {
                            *a.qual.1 += 1;
                        } else {
                            let _ = writeln!(
                                a.md_obs,
                                "- `{key}`: expected qualifier `{q}`, got [{}]",
                                fv.qualifiers.join(", ")
                            );
                        }
                    }
                    if let Some(h) = m.hop {
                        *a.hop.0 += 1;
                        let pat = format!("--{h}-->");
                        if fv.hops.iter().any(|x| x.contains(&pat)) {
                            *a.hop.1 += 1;
                        } else {
                            let _ = writeln!(
                                a.md_obs,
                                "- `{key}`: expected a `{h}` hop on the path; path: {}",
                                fv.hops.join(" ")
                            );
                        }
                    }
                }
            }
            Class::NeutralOffPath | Class::NeutralNoise => {
                *a.neutral_pairs += 1;
                if e.class == Class::NeutralNoise {
                    if got != Some(V::NotAffected) {
                        noise_fail = true;
                    }
                } else {
                    row.off_pairs += 1;
                    prow.off_pairs += 1;
                }
                if got == Some(V::Affected) {
                    *a.neutral_pairs_fp += 1;
                    if e.class == Class::NeutralOffPath {
                        row.fp += 1;
                        prow.fp += 1;
                    }
                    rep.false_positives.push(key.clone());
                    a.md_fp.push_str(&line);
                } else if got.is_none_or(|g| !e.acceptable.contains(&g)) {
                    a.md_dev.push_str(&line);
                }
            }
            Class::EquivalentOnPath => {
                row.equiv += 1;
                prow.equiv += 1;
                if got == Some(V::Affected) {
                    row.equiv_affected += 1;
                    prow.equiv_affected += 1;
                }
                if got.is_none_or(|g| !e.acceptable.contains(&g)) {
                    a.md_dev.push_str(&line);
                }
            }
            Class::WideningInduced => {
                row.widened += 1;
                prow.widened += 1;
                if got == Some(V::Unknown) {
                    row.widened_unknown += 1;
                    prow.widened_unknown += 1;
                }
                if got.is_none_or(|g| !e.acceptable.contains(&g)) {
                    a.md_dev.push_str(&line);
                }
            }
        }
    }
    if m.zero_changes {
        row.noise += 1;
        prow.noise += 1;
        if noise_fail {
            row.noise_fail += 1;
            prow.noise_fail += 1;
            rep.noise_failures.push(m.id.clone());
            let _ = writeln!(
                a.md_fp,
                "- `{}` [{} noise] {}: expected zero changes and not affected, got {} change(s), {} informational, verdicts {}",
                m.id,
                m.op,
                m.desc,
                r.changes.map_or("?".into(), |c| c.to_string()),
                r.informational,
                r.fns
                    .iter()
                    .map(|(k, f)| format!("{k}={}", f.verdict.map_or("?", V::tool)))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
    } else if r.changes == Some(0) && m.placement != Placement::None {
        let behaviour = m.expected.iter().any(|e| e.class == Class::SafetyRelevant);
        let _ = writeln!(
            a.md_nochange,
            "- `{}` [{}{}] {}",
            m.id,
            m.op,
            if behaviour { ", safety-relevant" } else { "" },
            m.desc
        );
    }
    if neutral && !m.zero_changes {
        *a.neutral_mut += 1;
        if any_affected {
            *a.neutral_mut_fp += 1;
        }
    }
    let _ = p;
}

fn run_all(work: &Path, muts: &[Mutation]) -> Vec<Run> {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().min(4));
    let mut slots: Vec<Option<Run>> = vec![None; muts.len()];
    let results: Vec<(usize, Run)> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut out = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::SeqCst);
                        if i >= muts.len() {
                            break;
                        }
                        let m = &muts[i];
                        let dir = work.join("m").join(&m.id);
                        write_tree(&dir, &m.files);
                        out.push((i, run_pair(work, &work.join("base"), &dir)));
                    }
                    out
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("worker"))
            .collect()
    });
    for (i, r) in results {
        slots[i] = Some(r);
    }
    slots.into_iter().map(|r| r.expect("result")).collect()
}
