//! `holdout2` runner: writes every (base, mutant) pair to disk, runs `logicproof impact --json`
//! twice per pair, and computes the `EVALUATION_PLAN` §2.4 metrics per operator, machine and
//! vendor. The process helpers follow `crate::harness` (copied, so that the first evaluation's
//! code stays untouched).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::Value;

use super::{C2, Machine, Mut, SEED2, base_files, generate, machines};
use crate::project::V;

/// A hold-out set run by this module.
pub(crate) struct SetDef {
    /// Set name (work folder `target/lp-eval/<name>`, report `target/lp-eval/<name>.md`).
    pub name: &'static str,
    /// Generator seed shown in the report.
    pub seed: u64,
    /// The machines of the set.
    pub machines: fn() -> Vec<Machine>,
    /// `holdout3`: run `impact --rules`, check RC-01 expectations, report critical answers
    /// (not affected where the acceptable set excludes it), may-path pairs and element groups.
    pub extended: bool,
}

/// `holdout2`.
pub(crate) const H2: SetDef = SetDef {
    name: "holdout2",
    seed: SEED2,
    machines,
    extended: false,
};

/// Result of the `holdout2` run.
#[derive(Debug, Default)]
pub struct H2Report {
    /// The Markdown report.
    pub markdown: String,
    /// `<mutation>/<SF>` of every missed safety-relevant pair.
    pub misses: Vec<String>,
    /// `<mutation>/<SF>` of every `affected` verdict where not affected is expected.
    pub false_positives: Vec<String>,
    /// Noise mutations with a change or a verdict other than not affected.
    pub noise_failures: Vec<String>,
    /// Pairs whose two runs differed.
    pub nondeterministic: Vec<String>,
    /// CLI errors.
    pub errors: Vec<String>,
    /// (safety-relevant pairs, hits).
    pub recall: (usize, usize),
    /// Base-vs-copy verdicts that differ from the expectation.
    pub sanity_deviations: Vec<String>,
    /// Number of mutations run.
    pub mutations: usize,
    /// `holdout3`: `<mutation>/<SF>` answered not affected although not affected is outside
    /// the acceptable set (safety-relevant misses and true may-path pairs).
    pub critical: Vec<String>,
    /// `holdout3`: RC-01 expectations that were not met.
    pub rc01_failures: Vec<String>,
    /// `holdout3`: (true may-path pairs, answered unknown or affected).
    pub may_path: (usize, usize),
}

/// Safety-rule results of one run (`impact --rules`).
#[derive(Clone, Debug, Default)]
struct Rules {
    /// Rule id → status.
    status: BTreeMap<String, String>,
    /// RC-01 findings: (function, location).
    rc01: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default)]
struct Fv {
    verdict: Option<V>,
    rule: String,
    reason: String,
    qualifiers: Vec<String>,
    hops: Vec<String>,
    notes: Vec<String>,
    /// V3: the missing information on the paths (`incompleteness`, lp-impact IM-17).
    why: String,
}

#[derive(Clone, Debug, Default)]
struct Run {
    exit: i32,
    hash: String,
    deterministic: bool,
    changes: Option<u64>,
    informational: u64,
    unresolved: u64,
    not_called: usize,
    fns: BTreeMap<String, Fv>,
    error: Option<String>,
    rules: Option<Rules>,
}

fn target_dir() -> PathBuf {
    let exe = std::env::current_exe().expect("current exe");
    exe.parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .expect("target dir")
        .to_path_buf()
}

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

fn run_once(work: &Path, old: &Path, new: &Path, rules: bool) -> (i32, Vec<u8>, String) {
    // `--no-cache`: each of the two runs per pair computes the analysis (the determinism
    // check must never compare a run with a cached copy of itself; lp-incr, ADR-0042).
    let mut cmd = Command::new(binary());
    cmd.arg("impact").arg("--no-cache").arg("--json");
    if rules {
        cmd.arg("--rules");
    }
    let out = cmd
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

fn strs(x: &Value) -> Vec<String> {
    x.as_array()
        .map(|a| {
            a.iter()
                .map(|s| s.as_str().map_or_else(|| s.to_string(), str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn parse(stdout: &[u8], r: &mut Run) -> Result<(), String> {
    let v: Value = serde_json::from_slice(stdout).map_err(|e| format!("json: {e}"))?;
    let imp = &v["impact"];
    for f in imp["functions"].as_array().ok_or("no functions")? {
        let id = f["id"].as_str().ok_or("no id")?.to_owned();
        r.fns.insert(
            id,
            Fv {
                verdict: f["verdict"].as_str().and_then(V::parse_tool),
                rule: f["rule"].as_str().unwrap_or_default().to_owned(),
                reason: f["reason"].as_str().unwrap_or_default().to_owned(),
                qualifiers: strs(&f["qualifiers"]),
                hops: strs(&f["path"]["hops"]),
                notes: strs(&f["notes"]),
                why: crate::harness::why_unknown(&f["incompleteness"]),
            },
        );
    }
    r.changes = imp["diff"]["summary"]["changes"].as_u64();
    r.informational = imp["diff"]["summary"]["informational"]
        .as_u64()
        .unwrap_or(0);
    r.unresolved = imp["incomplete"]["unresolved_calls"].as_u64().unwrap_or(0);
    r.not_called = imp["not_called"].as_array().map_or(0, Vec::len);
    if imp["rules"].is_object() {
        let mut ru = Rules::default();
        for x in imp["rules"]["rules"].as_array().into_iter().flatten() {
            ru.status.insert(
                x["id"].as_str().unwrap_or_default().to_owned(),
                x["status"].as_str().unwrap_or_default().to_owned(),
            );
        }
        for f in imp["rules"]["findings"].as_array().into_iter().flatten() {
            if f["rule"] == "RC-01" {
                ru.rc01.push((
                    f["function"].as_str().unwrap_or_default().to_owned(),
                    f["location"].as_str().unwrap_or_default().to_owned(),
                ));
            }
        }
        ru.rc01.sort();
        r.rules = Some(ru);
    }
    Ok(())
}

fn run_pair(work: &Path, old: &Path, new: &Path, rules: bool) -> Run {
    let (e1, o1, s1) = run_once(work, old, new, rules);
    let (e2, o2, _) = run_once(work, old, new, rules);
    let mut r = Run {
        exit: e1,
        hash: crate::sha256_hex(&o1),
        deterministic: e1 == e2 && o1 == o2,
        ..Run::default()
    };
    // Keep the output next to the pair for reproduction.
    let _ = std::fs::write(new.with_extension("impact.json"), &o1);
    if e1 == 2 || e1 < 0 {
        r.error = Some(format!(
            "exit {e1}: {}",
            s1.lines().take(3).collect::<Vec<_>>().join(" | ")
        ));
        return r;
    }
    if let Err(e) = parse(&o1, &mut r) {
        r.error = Some(e);
    }
    r
}

fn run_all(work: &Path, muts: &[Mut], rules: bool) -> Vec<Run> {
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
                        out.push((i, run_pair(work, &work.join("base"), &dir, rules)));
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
struct Row {
    mutations: usize,
    on_pairs: usize,
    hits: usize,
    strict: usize,
    unknown_hits: usize,
    off_pairs: usize,
    fp: usize,
    neutral_mut: usize,
    neutral_mut_fp: usize,
    noise: usize,
    noise_fail: usize,
    equiv: usize,
    equiv_affected: usize,
    widened: usize,
    widened_ok: usize,
    limit: usize,
    pairs: usize,
    unknown: usize,
    unexpected_unknown: usize,
    truth_known: usize,
}

impl Row {
    fn add(&mut self, o: &Row) {
        self.mutations += o.mutations;
        self.on_pairs += o.on_pairs;
        self.hits += o.hits;
        self.strict += o.strict;
        self.unknown_hits += o.unknown_hits;
        self.off_pairs += o.off_pairs;
        self.fp += o.fp;
        self.neutral_mut += o.neutral_mut;
        self.neutral_mut_fp += o.neutral_mut_fp;
        self.noise += o.noise;
        self.noise_fail += o.noise_fail;
        self.equiv += o.equiv;
        self.equiv_affected += o.equiv_affected;
        self.widened += o.widened;
        self.widened_ok += o.widened_ok;
        self.limit += o.limit;
        self.pairs += o.pairs;
        self.unknown += o.unknown;
        self.unexpected_unknown += o.unexpected_unknown;
        self.truth_known += o.truth_known;
    }
}

fn table(rows: &BTreeMap<String, Row>, head: &str) -> String {
    let mut s = format!(
        "| {head} | Mutations | Safety-relevant pairs | Hits | Recall Q-06 | Strict (affected) | Unknown hits | Neutral mutations (FP) | Q-07 | Off-path pairs (FP) | Noise (fail) | Equiv. pairs (affected) | Widened pairs (in acceptable set) | Known-limit pairs | Unexpected unknown |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n"
    );
    let mut tot = Row::default();
    for (k, r) in rows {
        tot.add(r);
        let _ = writeln!(s, "{}", line(k, r));
    }
    let _ = writeln!(s, "{}", line("**total**", &tot));
    s
}

fn line(k: &str, r: &Row) -> String {
    format!(
        "| {k} | {} | {} | {} | {} | {} | {} | {} ({}) | {} | {} ({}) | {} ({}) | {} ({}) | {} ({}) | {} | {} ({}/{}) |",
        r.mutations,
        r.on_pairs,
        r.hits,
        pct(r.hits, r.on_pairs),
        pct(r.strict, r.on_pairs),
        r.unknown_hits,
        r.neutral_mut,
        r.neutral_mut_fp,
        pct(r.neutral_mut_fp, r.neutral_mut),
        r.off_pairs,
        r.fp,
        r.noise,
        r.noise_fail,
        r.equiv,
        r.equiv_affected,
        r.widened,
        r.widened_ok,
        r.limit,
        pct(r.unexpected_unknown, r.truth_known),
        r.unexpected_unknown,
        r.truth_known
    )
}

fn fmt_fv(f: &Fv) -> String {
    let mut s = format!(
        "{} (rule {}{})",
        f.verdict.map_or("(none)", V::tool),
        if f.rule.is_empty() { "-" } else { &f.rule },
        if f.qualifiers.is_empty() {
            String::new()
        } else {
            format!(", qualifiers {}", f.qualifiers.join("/"))
        }
    );
    if !f.reason.is_empty() {
        let _ = write!(s, ": {}", f.reason);
    }
    if !f.why.is_empty() {
        let _ = write!(s, "; why widened: {}", f.why);
    }
    s
}

/// Run `holdout2` once.
pub fn run_holdout2() -> H2Report {
    run_def(&H2)
}

/// Normalised RC-01 location (quotes and spaces removed) for comparisons.
fn loc_key(s: &str) -> String {
    s.chars()
        .filter(|c| *c != '"' && !c.is_whitespace())
        .collect()
}

/// RC-01 expectations `(SF, location, must)` checked against one run; returns the failures.
fn rc01_check(exp: &[(&str, &str, bool)], got: Option<&Rules>) -> Vec<String> {
    let mut out = Vec::new();
    let Some(r) = got else {
        if !exp.is_empty() {
            out.push("no rule results in the output".to_owned());
        }
        return out;
    };
    for (sf, loc, must) in exp {
        let hit = r
            .rc01
            .iter()
            .any(|(f, l)| f == sf && loc_key(l) == loc_key(loc));
        if *must && !hit {
            out.push(format!("missing RC-01 {sf} {loc}"));
        } else if !*must && hit {
            out.push(format!("unexpected RC-01 {sf} {loc}"));
        }
    }
    out
}

/// Element group of a seed element: its id up to the first `-` (`XP-FOR` → `XP`).
fn group(m: &Mut) -> String {
    let g = m.element.split('-').next().unwrap_or_default();
    format!("{}/{g}", m.machine)
}

/// Run a hold-out set once.
#[allow(clippy::too_many_lines, clippy::cognitive_complexity)]
pub(crate) fn run_def(def: &SetDef) -> H2Report {
    let ext = def.extended;
    let root = target_dir().join("lp-eval").join(def.name);
    if root.exists() {
        std::fs::remove_dir_all(&root).expect("clean work dir");
    }
    let mut rep = H2Report::default();
    let mut by_op: BTreeMap<String, Row> = BTreeMap::new();
    let mut by_machine: BTreeMap<String, Row> = BTreeMap::new();
    let mut by_vendor: BTreeMap<String, Row> = BTreeMap::new();
    let mut by_class: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut md_miss = String::new();
    let mut md_fp = String::new();
    let mut md_dev = String::new();
    let mut md_uu = String::new();
    let mut md_obs = String::new();
    let mut md_zero = String::new();
    let mut md_limit = String::new();
    let mut md_sanity = String::new();
    let mut md_crit = String::new();
    let mut md_rules = String::new();
    let mut by_group: BTreeMap<String, Row> = BTreeMap::new();
    let mut rc01_mut = (0usize, 0usize);
    let mut tsv = String::from(
        "id\tmachine\tvendor\top\tvariant\tplacement\telement\tsf\tclass\texpected\tacceptable\tgot\trule\tqualifiers\tchanges\tin_acceptable\tdescription",
    );
    tsv.push_str(if ext { "\trc01\n" } else { "\n" });
    let mut out_hash = sha2::Sha256::default();
    let mut gen_hash = sha2::Sha256::default();
    let mut qual = (0usize, 0usize);
    let mut hop = (0usize, 0usize);
    let mut path_ok = (0usize, 0usize);
    let mut runs = 0usize;

    for m in (def.machines)() {
        let muts = generate(&m);
        let work = root.join(m.id);
        let base = base_files(&m);
        write_tree(&work.join("base"), &base);
        write_tree(&work.join("base2"), &base);
        std::fs::write(work.join("register.json"), m.register()).expect("register");
        std::fs::write(work.join("hints.json"), &m.hints).expect("hints");
        let s = run_pair(&work, &work.join("base"), &work.join("base2"), ext);
        runs += 2;
        sanity(&m, &s, &mut rep, &mut md_sanity);
        if ext {
            rules_sanity(&m, &s, &mut rep, &mut md_rules);
        }
        let results = run_all(&work, &muts, ext);
        runs += 2 * muts.len();
        for (x, r) in muts.iter().zip(results) {
            rep.mutations += 1;
            sha2::Digest::update(&mut out_hash, x.id.as_bytes());
            sha2::Digest::update(&mut out_hash, r.hash.as_bytes());
            sha2::Digest::update(&mut gen_hash, x.id.as_bytes());
            for (p, t) in &x.files {
                if x.changed.contains(p) {
                    sha2::Digest::update(&mut gen_hash, p.as_bytes());
                    sha2::Digest::update(&mut gen_hash, t.as_bytes());
                }
            }
            let mut row = Row {
                mutations: 1,
                ..Row::default()
            };
            if !r.deterministic {
                rep.nondeterministic.push(x.id.clone());
            }
            if let Some(e) = &r.error {
                rep.errors.push(format!("{}: {e}", x.id));
            }
            let neutral = x
                .expected
                .iter()
                .all(|e| matches!(e.class, C2::NeutralOffPath | C2::NeutralNoise));
            let mut any_affected = false;
            let mut noise_fail = x.zero && r.changes != Some(0);
            for e in &x.expected {
                let fv = r.fns.get(&e.sf).cloned().unwrap_or_default();
                let got = fv.verdict;
                let key = format!("{}/{}", x.id, e.sf);
                let ok = got.is_some_and(|g| e.acceptable.contains(&g));
                let _ = write!(
                    tsv,
                    "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    x.id,
                    x.machine,
                    x.vendor,
                    x.op,
                    x.variant,
                    x.placement.as_str(),
                    x.element,
                    e.sf,
                    e.class.as_str(),
                    e.verdict.file(),
                    e.acceptable
                        .iter()
                        .map(|v| v.file())
                        .collect::<Vec<_>>()
                        .join(","),
                    got.map_or("none", V::file),
                    fv.rule,
                    fv.qualifiers.join(","),
                    r.changes.map_or("?".into(), |c| c.to_string()),
                    ok,
                    x.desc
                );
                if ext {
                    let locs: Vec<String> = r
                        .rules
                        .as_ref()
                        .map(|ru| {
                            ru.rc01
                                .iter()
                                .filter(|(f, _)| *f == e.sf)
                                .map(|(_, l)| l.clone())
                                .collect()
                        })
                        .unwrap_or_default();
                    let _ = write!(tsv, "\t{}", locs.join(","));
                }
                tsv.push('\n');
                let cl = by_class.entry(e.class.as_str().to_owned()).or_default();
                cl.0 += 1;
                cl.1 += usize::from(ok);
                row.pairs += 1;
                if got == Some(V::Unknown) {
                    row.unknown += 1;
                }
                let truth_known = e.verdict != V::Unknown
                    && !matches!(e.class, C2::WideningInduced | C2::KnownLimit);
                if truth_known {
                    row.truth_known += 1;
                    if got == Some(V::Unknown) {
                        row.unexpected_unknown += 1;
                        let _ = writeln!(
                            md_uu,
                            "- `{key}` [{} {} {}] {}: expected **{}**, got {}",
                            x.op,
                            x.placement.as_str(),
                            e.class.as_str(),
                            x.desc,
                            e.verdict.tool(),
                            fmt_fv(&fv)
                        );
                    }
                }
                if got == Some(V::Affected) {
                    any_affected = true;
                    path_ok.0 += 1;
                    if !fv.hops.is_empty() {
                        path_ok.1 += 1;
                    }
                }
                let line = format!(
                    "- `{key}` [{} {} {}] element {}: {}. Expected **{}**, got {}. Why expected: {}\n",
                    x.op,
                    x.variant,
                    x.placement.as_str(),
                    x.element,
                    x.desc,
                    e.verdict.tool(),
                    fmt_fv(&fv),
                    e.why
                );
                if ext && got == Some(V::NotAffected) && !e.acceptable.contains(&V::NotAffected) {
                    rep.critical.push(key.clone());
                    md_crit.push_str(&line);
                    if !fv.notes.is_empty() {
                        let _ = writeln!(md_crit, "  - tool notes: {}", fv.notes.join(" | "));
                    }
                }
                if ext && e.class == C2::WideningInduced && !e.acceptable.contains(&V::NotAffected)
                {
                    rep.may_path.0 += 1;
                    if matches!(got, Some(V::Unknown | V::Affected)) {
                        rep.may_path.1 += 1;
                    }
                }
                match e.class {
                    C2::SafetyRelevant => {
                        row.on_pairs += 1;
                        match got {
                            Some(V::Affected) => {
                                row.hits += 1;
                                row.strict += 1;
                            }
                            Some(V::Unknown) => {
                                row.hits += 1;
                                row.unknown_hits += 1;
                            }
                            _ => {
                                rep.misses.push(key.clone());
                                md_miss.push_str(&line);
                                if !fv.notes.is_empty() {
                                    let _ = writeln!(
                                        md_miss,
                                        "  - tool notes: {}",
                                        fv.notes.join(" | ")
                                    );
                                }
                            }
                        }
                        if got == Some(V::Affected) {
                            if let Some(q) = x.qual {
                                qual.0 += 1;
                                if fv.qualifiers.iter().any(|y| y == q) {
                                    qual.1 += 1;
                                } else {
                                    let _ = writeln!(
                                        md_obs,
                                        "- `{key}`: expected qualifier `{q}`, got [{}]",
                                        fv.qualifiers.join(", ")
                                    );
                                }
                            }
                            if let Some(h) = x.hop {
                                hop.0 += 1;
                                let pat = format!("--{h}");
                                if fv.hops.iter().any(|y| y.contains(&pat)) {
                                    hop.1 += 1;
                                } else {
                                    let _ = writeln!(
                                        md_obs,
                                        "- `{key}`: expected a `{h}` hop on the path; path: {}",
                                        fv.hops.join(" ")
                                    );
                                }
                            }
                        }
                    }
                    C2::NeutralOffPath | C2::NeutralNoise => {
                        if e.class == C2::NeutralNoise {
                            if got != Some(V::NotAffected) {
                                noise_fail = true;
                            }
                        } else {
                            row.off_pairs += 1;
                        }
                        if got == Some(V::Affected) {
                            if e.class == C2::NeutralOffPath {
                                row.fp += 1;
                            }
                            rep.false_positives.push(key.clone());
                            md_fp.push_str(&line);
                            if !fv.hops.is_empty() {
                                let _ = writeln!(md_fp, "  - path: {}", fv.hops.join(" "));
                            }
                        } else if !ok {
                            md_dev.push_str(&line);
                        }
                    }
                    C2::EquivalentOnPath => {
                        row.equiv += 1;
                        if got == Some(V::Affected) {
                            row.equiv_affected += 1;
                        }
                        if !ok {
                            md_dev.push_str(&line);
                        }
                    }
                    C2::WideningInduced => {
                        row.widened += 1;
                        if ok {
                            row.widened_ok += 1;
                        } else {
                            md_dev.push_str(&line);
                        }
                    }
                    C2::KnownLimit => {
                        row.limit += 1;
                        md_limit.push_str(&line);
                    }
                }
            }
            if x.zero {
                row.noise += 1;
                if noise_fail {
                    row.noise_fail += 1;
                    rep.noise_failures.push(x.id.clone());
                    let _ = writeln!(
                        md_fp,
                        "- `{}` [{} noise] {}: expected zero changes and not affected, got {} change(s), {} informational, verdicts {}",
                        x.id,
                        x.op,
                        x.desc,
                        r.changes.map_or("?".into(), |c| c.to_string()),
                        r.informational,
                        r.fns
                            .iter()
                            .map(|(k, f)| format!("{k}={}", f.verdict.map_or("?", V::tool)))
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                }
            } else if r.changes == Some(0) {
                let beh = x.expected.iter().any(|e| e.class == C2::SafetyRelevant);
                let _ = writeln!(
                    md_zero,
                    "- `{}` [{} {}{}] {}",
                    x.id,
                    x.op,
                    x.placement.as_str(),
                    if beh { ", safety-relevant" } else { "" },
                    x.desc
                );
            }
            if neutral && !x.zero {
                row.neutral_mut += 1;
                if any_affected {
                    row.neutral_mut_fp += 1;
                }
            }
            if ext {
                let mut exp: Vec<(&str, &str, bool)> = x.rc01.clone();
                if x.op == "MO-08"
                    && let Some(ru) = &m.rules
                    && ru.bypass_writable
                {
                    for e in &x.expected {
                        if e.class == C2::SafetyRelevant {
                            exp.push((e.sf.as_str(), m.bypass, true));
                        }
                    }
                }
                if !exp.is_empty() {
                    let fails = rc01_check(&exp, r.rules.as_ref());
                    rc01_mut.0 += exp.len();
                    rc01_mut.1 += exp.len() - fails.len();
                    for f in fails {
                        rep.rc01_failures.push(format!("{}: {f}", x.id));
                        let _ = writeln!(md_rules, "- `{}` [{}] {}: {f}", x.id, x.op, x.desc);
                    }
                }
                by_group.entry(group(x)).or_default().add(&row);
            }
            by_op.entry(x.op.to_owned()).or_default().add(&row);
            by_machine
                .entry(x.machine.to_owned())
                .or_default()
                .add(&row);
            by_vendor.entry(x.vendor.to_owned()).or_default().add(&row);
        }
    }

    let mut tot = Row::default();
    for r in by_op.values() {
        tot.add(r);
    }
    rep.recall = (tot.on_pairs, tot.hits);
    let (lo, hi) = wilson(tot.hits, tot.on_pairs);
    let mut md = String::new();
    let _ = writeln!(md, "## Set `{}`\n", def.name);
    let _ = writeln!(
        md,
        "Generator seed `{:#x}`; {} mutations; generation fingerprint `{}`; output fingerprint `{}` (SHA-256 over every pair's JSON output hash); {runs} CLI runs (every pair twice, plus base-vs-copy per machine).\n",
        def.seed,
        rep.mutations,
        crate::sha256_hex(&sha2::Digest::finalize(gen_hash)),
        crate::sha256_hex(&sha2::Digest::finalize(out_hash))
    );
    let _ = writeln!(
        md,
        "### Headline metrics\n\n| Metric | Value | Target |\n|---|---|---|"
    );
    let _ = writeln!(
        md,
        "| Impact recall Q-06 (affected or unknown) | **{}** ({} / {}; Wilson 95 % [{:.1} %, {:.1} %]) | ≥ 95 % |",
        pct(tot.hits, tot.on_pairs),
        tot.hits,
        tot.on_pairs,
        100.0 * lo,
        100.0 * hi
    );
    if ext {
        let _ = writeln!(
            md,
            "| **Critical: not affected where it is wrong** (safety-relevant or true may-path pairs answered not affected) | **{}** | 0 |",
            rep.critical.len()
        );
        let _ = writeln!(
            md,
            "| True may-path pairs (unprovable index, widened true path) answered unknown or affected | {} / {} | all |",
            rep.may_path.1, rep.may_path.0
        );
        let _ = writeln!(
            md,
            "| RC-01 expectations on mutants met (MO-08 bypass from a declared writable tag; hand-written) | {} / {} | all |",
            rc01_mut.1, rc01_mut.0
        );
    }
    let _ = writeln!(
        md,
        "| Strict recall (affected only) | {} ({} / {}) | reported |",
        pct(tot.strict, tot.on_pairs),
        tot.strict,
        tot.on_pairs
    );
    let _ = writeln!(
        md,
        "| Impact FP Q-07 (neutral non-noise mutations with any `affected`) | **{}** ({} / {}) | ≤ 20 % |",
        pct(tot.neutral_mut_fp, tot.neutral_mut),
        tot.neutral_mut_fp,
        tot.neutral_mut
    );
    let _ = writeln!(
        md,
        "| Pair-level FP (off-path pairs answered affected) | {} ({} / {}) | reported |",
        pct(tot.fp, tot.off_pairs),
        tot.fp,
        tot.off_pairs
    );
    let _ = writeln!(
        md,
        "| Noise failures Q-07n / Q-09 (MO-15/16 with a change or a verdict other than not affected) | **{} / {}** | 0 |",
        tot.noise_fail, tot.noise
    );
    let _ = writeln!(
        md,
        "| Unknown rate, all pairs (Q-08 U_all) | {} ({} / {}) | reported |",
        pct(tot.unknown, tot.pairs),
        tot.unknown,
        tot.pairs
    );
    let _ = writeln!(
        md,
        "| Unexpected unknown (truth affected / not affected, not widened, not known-limit) | {} ({} / {}) | ≤ 5 % |",
        pct(tot.unexpected_unknown, tot.truth_known),
        tot.unexpected_unknown,
        tot.truth_known
    );
    let _ = writeln!(
        md,
        "| Widening-induced pairs answered within the acceptable set | {} / {} | reported |",
        tot.widened_ok, tot.widened
    );
    let _ = writeln!(
        md,
        "| Equivalence flag rate (MO-17/18 on-path pairs answered affected) | {} ({} / {}) | reported |",
        pct(tot.equiv_affected, tot.equiv),
        tot.equiv_affected,
        tot.equiv
    );
    let _ = writeln!(
        md,
        "| Known-limit pairs (excluded from recall) | {} | reported |",
        tot.limit
    );
    let _ = writeln!(
        md,
        "| Determinism (each pair twice, identical bytes) | {} non-deterministic of {} | 0 |",
        rep.nondeterministic.len(),
        rep.mutations
    );
    let _ = writeln!(md, "| CLI errors | {} | 0 |", rep.errors.len());
    let _ = writeln!(
        md,
        "| Affected verdicts with an explanation path | {} / {} | 100 % |",
        path_ok.1, path_ok.0
    );
    let _ = writeln!(
        md,
        "| Expected qualifier present (restart-only) | {} / {} | informational |",
        qual.1, qual.0
    );
    let _ = writeln!(
        md,
        "| Expected hop kind on the path (NS / X) | {} / {} | informational |\n",
        hop.1, hop.0
    );
    let _ = writeln!(
        md,
        "### Base sanity (base vs identical copy)\n\n| Machine | Exit | Changes | Verdicts | Unresolved calls | Result |\n|---|---|---|---|---|---|\n{md_sanity}"
    );
    if ext {
        let _ = writeln!(
            md,
            "### Critical answers (not affected where it is wrong)\n\n{}",
            if md_crit.is_empty() {
                "None.\n".to_owned()
            } else {
                md_crit.clone()
            }
        );
        let _ = writeln!(
            md,
            "### Safety rule RC-01 (base vs copy, and expectations on mutants)\n\n{}",
            if md_rules.is_empty() {
                "No deviations.\n".to_owned()
            } else {
                md_rules.clone()
            }
        );
        let _ = writeln!(
            md,
            "### Per element group (seed element id prefix)\n\n{}",
            table(&by_group, "Group")
        );
    }
    let _ = writeln!(md, "### Per vendor\n\n{}", table(&by_vendor, "Vendor"));
    let _ = writeln!(md, "### Per machine\n\n{}", table(&by_machine, "Machine"));
    let _ = writeln!(md, "### Per operator\n\n{}", table(&by_op, "Operator"));
    let _ = writeln!(
        md,
        "### Pairs in the acceptable set, per class\n\n| Class | Pairs | In acceptable set |\n|---|---|---|"
    );
    for (k, (n, ok)) in &by_class {
        let _ = writeln!(md, "| {k} | {n} | {ok} ({}) |", pct(*ok, *n));
    }
    let none = |s: &str| {
        if s.is_empty() {
            "None.\n".to_owned()
        } else {
            s.to_owned()
        }
    };
    let _ = writeln!(
        md,
        "\n### Misses (safety-relevant pair answered not affected)\n\n{}",
        none(&md_miss)
    );
    let _ = writeln!(
        md,
        "### False positives (affected where not affected is expected) and noise failures\n\n{}",
        none(&md_fp)
    );
    let _ = writeln!(md, "### Unexpected unknowns\n\n{}", none(&md_uu));
    let _ = writeln!(
        md,
        "### Other answers outside the acceptable set (equivalence, widening, off-path unknown)\n\n{}",
        none(&md_dev)
    );
    let _ = writeln!(
        md,
        "### Known-limit pairs (excluded from recall; tool answer recorded)\n\n{}",
        none(&md_limit)
    );
    let _ = writeln!(
        md,
        "### Non-noise mutations with zero reported changes\n\n{}",
        none(&md_zero)
    );
    let _ = writeln!(
        md,
        "### Qualifier and hop observations (informational)\n\n{}",
        none(&md_obs)
    );
    if !rep.nondeterministic.is_empty() || !rep.errors.is_empty() {
        let _ = writeln!(md, "### Non-deterministic pairs and errors\n");
        for x in rep.nondeterministic.iter().chain(&rep.errors) {
            let _ = writeln!(md, "- {x}");
        }
    }
    std::fs::create_dir_all(&root).expect("root");
    std::fs::write(root.with_extension("md"), &md).expect("report");
    std::fs::write(root.join("pairs.tsv"), &tsv).expect("tsv");
    rep.markdown = md;
    rep
}

/// `holdout3`: RC-01 status and findings on base vs identical copy.
fn rules_sanity(m: &Machine, s: &Run, rep: &mut H2Report, md: &mut String) {
    let Some(ru) = &m.rules else {
        return;
    };
    let got = s.rules.as_ref();
    let status = got
        .and_then(|g| g.status.get("RC-01").cloned())
        .unwrap_or_else(|| "(none)".to_owned());
    let _ = writeln!(
        md,
        "- {} base vs copy: RC-01 status `{status}` (expected `{}`); findings: {}",
        m.id,
        ru.rc01_status,
        got.map_or_else(
            || "(none)".to_owned(),
            |g| g
                .rc01
                .iter()
                .map(|(f, l)| format!("{f} {l}"))
                .collect::<Vec<_>>()
                .join("; ")
        )
    );
    if status != ru.rc01_status {
        rep.rc01_failures.push(format!(
            "{}/sanity: RC-01 status {status}, expected {}",
            m.id, ru.rc01_status
        ));
        let _ = writeln!(md, "  - DEVIATION: RC-01 status");
    }
    let exp: Vec<(&str, &str, bool)> = ru.rc01.iter().map(|(a, b, c, _)| (*a, *b, *c)).collect();
    for f in rc01_check(&exp, got) {
        let why = ru
            .rc01
            .iter()
            .find(|(a, b, _, _)| f.ends_with(&format!("{a} {b}")))
            .map_or("", |x| x.3);
        rep.rc01_failures.push(format!("{}/sanity: {f}", m.id));
        let _ = writeln!(md, "  - DEVIATION: {f} (expected because: {why})");
    }
}

fn sanity(m: &Machine, s: &Run, rep: &mut H2Report, md: &mut String) {
    let mut ok = s.error.is_none() && s.changes == Some(0) && s.fns.len() == m.sfs.len();
    for (sf, v, _) in &m.sanity {
        let got = s.fns.get(*sf).and_then(|f| f.verdict);
        if got != Some(*v) {
            ok = false;
            rep.sanity_deviations.push(format!(
                "{}/{sf}: expected {}, got {}",
                m.id,
                v.tool(),
                s.fns.get(*sf).map_or_else(|| "(none)".to_owned(), fmt_fv)
            ));
        }
    }
    if let Some(e) = &s.error {
        rep.errors.push(format!("{}/sanity: {e}", m.id));
    }
    let _ = writeln!(
        md,
        "| {} | {} | {} | {} | {} | {} |",
        m.id,
        s.exit,
        s.changes.map_or("?".into(), |c| c.to_string()),
        s.fns
            .iter()
            .map(|(k, f)| format!("{k}: {}", f.verdict.map_or("?", V::tool)))
            .collect::<Vec<_>>()
            .join(", "),
        s.unresolved,
        if ok {
            "as expected".to_owned()
        } else {
            format!(
                "DEVIATION ({})",
                rep.sanity_deviations
                    .iter()
                    .filter(|d| d.starts_with(m.id))
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("; ")
            )
        }
    );
    if !s.deterministic {
        rep.nondeterministic.push(format!("{}/sanity", m.id));
    }
}

/// Input check before freezing: every base and mutant folder lowers without blocking
/// diagnostics (`logicproof ir <folder>`), and the register resolves (`safety check`).
/// Looks only at parse/link diagnostics, never at diff or impact results.
pub fn parse_check() -> Vec<String> {
    parse_check_def(&H2)
}

/// Input check of a set (see [`parse_check`]).
#[allow(clippy::too_many_lines)]
pub(crate) fn parse_check_def(def: &SetDef) -> Vec<String> {
    let root = target_dir()
        .join("lp-eval")
        .join(format!("{}-parse", def.name));
    if root.exists() {
        std::fs::remove_dir_all(&root).expect("clean");
    }
    let mut problems = Vec::new();
    for m in (def.machines)() {
        let muts = generate(&m);
        let work = root.join(m.id);
        write_tree(&work.join("base"), &base_files(&m));
        std::fs::write(work.join("register.json"), m.register()).expect("register");
        std::fs::write(work.join("hints.json"), &m.hints).expect("hints");
        let chk = Command::new(binary())
            .args(["safety", "check", "--json", "--hints"])
            .arg(work.join("hints.json"))
            .arg("--register")
            .arg(work.join("register.json"))
            .arg(work.join("base"))
            .output()
            .expect("run");
        let out = String::from_utf8_lossy(&chk.stdout).into_owned();
        if chk.status.code() == Some(2)
            || out.contains("\"blocking\"") && out.contains("register.ref")
        {
            problems.push(format!(
                "{}: register check: {}",
                m.id,
                out.chars().take(600).collect::<String>()
            ));
        }
        let mut dirs = vec![("base".to_owned(), work.join("base"))];
        for x in &muts {
            let d = work.join("m").join(&x.id);
            write_tree(&d, &x.files);
            dirs.push((x.id.clone(), d));
        }
        let next = AtomicUsize::new(0);
        let mut found: Vec<(usize, String, bool, Vec<String>)> = std::thread::scope(|s| {
            let hs: Vec<_> = (0..4)
                .map(|_| {
                    s.spawn(|| {
                        let mut out = Vec::new();
                        loop {
                            let i = next.fetch_add(1, Ordering::SeqCst);
                            if i >= dirs.len() {
                                break;
                            }
                            let (id, d) = &dirs[i];
                            let o = Command::new(binary())
                                .arg("ir")
                                .arg(d)
                                .output()
                                .expect("run ir");
                            let v: Value = serde_json::from_slice(&o.stdout).unwrap_or(Value::Null);
                            let mut diags = Vec::new();
                            for f in v["files"].as_array().into_iter().flatten() {
                                for dg in f["diagnostics"].as_array().into_iter().flatten() {
                                    if dg["severity"] != "info" {
                                        diags.push(format!("{}: {}", dg["code"], dg["message"]));
                                    }
                                }
                            }
                            for k in ["intake", "link", "model"] {
                                for dg in v["diagnostics"][k].as_array().into_iter().flatten() {
                                    if dg["severity"] != "info" {
                                        diags.push(format!("{}: {}", dg["code"], dg["message"]));
                                    }
                                }
                            }
                            for u in v["units"].as_array().into_iter().flatten() {
                                for dg in u["diagnostics"].as_array().into_iter().flatten() {
                                    if dg["severity"] != "info" {
                                        diags.push(format!(
                                            "{} {}: {}",
                                            u["name"], dg["code"], dg["message"]
                                        ));
                                    }
                                }
                            }
                            diags.sort();
                            out.push((i, id.clone(), v["blocking"] == Value::Bool(true), diags));
                        }
                        out
                    })
                })
                .collect();
            hs.into_iter()
                .flat_map(|h| h.join().expect("worker"))
                .collect()
        });
        found.sort_by_key(|f| f.0);
        let base_diags = found[0].3.clone();
        if found[0].2 || !base_diags.is_empty() {
            problems.push(format!(
                "{} base: blocking={} {}",
                m.id,
                found[0].2,
                base_diags.join(" || ")
            ));
        }
        for (_, id, blocking, diags) in &found[1..] {
            let new: Vec<&String> = diags.iter().filter(|d| !base_diags.contains(d)).collect();
            if *blocking || !new.is_empty() {
                problems.push(format!(
                    "{}/{id}: blocking={blocking} new: {}",
                    m.id,
                    new.iter()
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(" || ")
                ));
            }
        }
    }
    problems
}
