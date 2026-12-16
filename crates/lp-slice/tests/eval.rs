//! Spike S-03 evaluation on generated projects (see `tests/synth/mod.rs`): seeded-path recall,
//! false-positive rate on neutral decoys per mode, and (ignored by default) time and memory at
//! 2,000 POUs. Numbers are printed to stderr; run with `--nocapture`. The membership proxy is
//! "the labelled statement has an op in the SF's slice": the full change-impact verdict (diff →
//! verdict) is a later milestone.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::print_stderr,
    clippy::cast_precision_loss,
    clippy::disallowed_methods,
    clippy::many_single_char_names,
    reason = "evaluation harness: prints measurements and reads the clock to time the run"
)]

mod common;
mod synth;

use std::collections::BTreeSet;
use std::time::Instant;

use lp_graph::{GraphOptions, Mode};
use lp_intake::{IngestOptions, Ingested};
use lp_model::ModelHints;
use lp_model::tasks::RuntimeGroupHint;
use lp_slice::{CriterionKind, SliceMode, SliceReport, Slicer, Tier, WitnessTree};
use synth::{Class, Params, Project, generate};

fn ingest(p: &Project) -> Ingested {
    let opts = IngestOptions {
        hints: ModelHints {
            runtime_groups: vec![RuntimeGroupHint {
                id: "RTG1".to_owned(),
                main_block: "F_Main".to_owned(),
                calling_task: Some("CycF".to_owned()),
            }],
            ..ModelHints::default()
        },
        ..IngestOptions::default()
    };
    let files: Vec<(&str, &str)> = p
        .files
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    common::ingest_files(&files, &opts)
}

/// `(file, line)` of every op source at or above `tier`.
fn lines(r: &SliceReport, tier: Tier) -> BTreeSet<(String, usize)> {
    let mut out = BTreeSet::new();
    for o in r.ops.iter().filter(|o| o.tier >= tier) {
        for s in &o.source {
            let mut it = s.split(':');
            if let (Some(f), Some(l)) = (it.next(), it.next())
                && let Ok(l) = l.parse()
            {
                out.insert((f.to_owned(), l));
            }
        }
    }
    out
}

#[derive(Debug, Default)]
struct Metrics {
    on_pairs: usize,
    hits: usize,
    neutral: usize,
    fp_affected: usize,
    fp_any: usize,
    widening: usize,
    widening_flagged: usize,
    refine_triggered: usize,
    refine_failed: usize,
}

/// What the evaluation keeps of one SF's slice (so a scale run does not hold every report).
struct Kept {
    all: BTreeSet<(String, usize)>,
    affected: BTreeSet<(String, usize)>,
    refine: Option<lp_slice::Refine>,
}

fn keep(r: &SliceReport) -> Kept {
    Kept {
        all: lines(r, Tier::All),
        affected: lines(r, Tier::Unwidened),
        refine: r.refine,
    }
}

fn evaluate(p: &Project, reports: &[SliceReport]) -> Metrics {
    let kept: Vec<Kept> = reports.iter().map(keep).collect();
    evaluate_kept(p, &kept)
}

fn evaluate_kept(p: &Project, kept: &[Kept]) -> Metrics {
    let all: Vec<&BTreeSet<(String, usize)>> = kept.iter().map(|k| &k.all).collect();
    let aff: Vec<&BTreeSet<(String, usize)>> = kept.iter().map(|k| &k.affected).collect();
    let mut m = Metrics::default();
    for k in kept {
        if let Some(rf) = k.refine {
            m.refine_triggered += usize::from(rf.triggered);
            m.refine_failed += usize::from(!rf.projection_ok);
        }
    }
    for e in &p.elements {
        let key = (e.file.clone(), e.line);
        match e.class {
            Class::OnPath => {
                for &i in &e.sfs {
                    m.on_pairs += 1;
                    if all[i].contains(&key) {
                        m.hits += 1;
                    } else {
                        eprintln!("MISS sf {i}: {} {}:{}", e.what, e.file, e.line);
                    }
                }
            }
            Class::Neutral => {
                m.neutral += 1;
                if aff.iter().any(|s| s.contains(&key)) {
                    m.fp_affected += 1;
                }
                if all.iter().any(|s| s.contains(&key)) {
                    m.fp_any += 1;
                }
            }
            Class::WideningInduced => {
                m.widening += 1;
                if all.iter().any(|s| s.contains(&key)) {
                    m.widening_flagged += 1;
                }
            }
        }
    }
    m
}

fn pct(a: usize, b: usize) -> f64 {
    if b == 0 {
        0.0
    } else {
        100.0 * a as f64 / b as f64
    }
}

fn criteria(ing: &Ingested, n: usize) -> Vec<lp_slice::Criterion> {
    (0..n)
        .map(|i| {
            let mut c = common::crit(
                ing,
                CriterionKind::SafetyOutput,
                &[&format!("\"Q_SF_{i}\"")],
            );
            c.id = format!("SF-{i:02}");
            c
        })
        .collect()
}

fn run_mode(ing: &Ingested, cs: &[lp_slice::Criterion], mode: SliceMode) -> Vec<SliceReport> {
    let cat = lp_catalog::Catalogue::builtin().expect("catalogue");
    let mut s = Slicer::new(&ing.model, cat, mode, &GraphOptions::default(), cs);
    cs.iter().map(|c| s.slice(c).expect("slice")).collect()
}

fn report(label: &str, m: &Metrics) {
    eprintln!(
        "{label}: recall {}/{} = {:.1}% | neutral flagged affected {}/{} = {:.1}% | neutral flagged any (incl. unknown) {}/{} = {:.1}% | widening-induced flagged {}/{} | refine triggered {} failed {}",
        m.hits,
        m.on_pairs,
        pct(m.hits, m.on_pairs),
        m.fp_affected,
        m.neutral,
        pct(m.fp_affected, m.neutral),
        m.fp_any,
        m.neutral,
        pct(m.fp_any, m.neutral),
        m.widening_flagged,
        m.widening,
        m.refine_triggered,
        m.refine_failed
    );
}

fn small(opaque_every: usize, varidx_every: usize) -> Params {
    Params {
        modules: 60,
        fb_types: 4,
        sfs: 12,
        reps: 1,
        opaque_every,
        varidx_every,
    }
}

/// Recall and FP per mode, with and without the two widening sources.
#[test]
fn seeded_paths_recall_and_false_positives_small() {
    for (variant, params) in [
        ("no widening", small(0, 0)),
        ("variable index", small(0, 15)),
        ("missing blocks", small(20, 0)),
        ("both", small(20, 15)),
    ] {
        let p = generate(params);
        let ing = ingest(&p);
        let cs = criteria(&ing, p.params.sfs);
        let ci_reports = run_mode(&ing, &cs, SliceMode::Ci);
        let is_reports = run_mode(&ing, &cs, SliceMode::Is);
        for (c, i) in ci_reports.iter().zip(&is_reports) {
            assert!(
                c.ops_at(Tier::Fine).is_subset(&i.ops_at(Tier::All)),
                "unflagged merge in ci ({variant})"
            );
        }
        let mut results = Vec::new();
        for (label, mode) in [
            ("ci", SliceMode::Ci),
            ("is", SliceMode::Is),
            ("ci+refine", SliceMode::CiRefine),
        ] {
            let rs = run_mode(&ing, &cs, mode);
            let m = evaluate(&p, &rs);
            report(
                &format!("small {} POUs, {variant}, {label}", p.params.pous()),
                &m,
            );
            results.push(m);
        }
        for m in &results {
            assert_eq!(m.hits, m.on_pairs, "recall must be 100% on seeded paths");
        }
        let refine = &results[2];
        assert_eq!(refine.refine_failed, 0);
        assert!(pct(refine.fp_affected, refine.neutral) <= 20.0);
        // Instance-sensitive slicing is never less precise than ci.
        assert!(results[1].fp_any <= results[0].fp_any);
        assert!(results[1].fp_affected <= results[0].fp_affected);
        if variant == "no widening" {
            assert_eq!(
                results[1].fp_any, 0,
                "no widening: is has no false positives"
            );
        }
    }
}

/// Decoy blocks per module in the scale runs: about 150,000 ops at 2,000 POUs, the reference
/// size of `ANALYSIS_SPEC.md` §k.
const REPS: usize = 4;

fn vm_hwm_kib() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    let l = s.lines().find(|l| l.starts_with("VmHWM:"))?;
    l.split_whitespace().nth(1)?.parse().ok()
}

fn scale(params: Params) {
    let t0 = Instant::now();
    let p = generate(params);
    let t_gen = t0.elapsed();
    let src_bytes: usize = p.files.iter().map(|(_, t)| t.len()).sum();
    let t1 = Instant::now();
    let ing = ingest(&p);
    let t_ingest = t1.elapsed();
    let cs = criteria(&ing, params.sfs);
    let cat = lp_catalog::Catalogue::builtin().expect("catalogue");
    let mut s = Slicer::new(
        &ing.model,
        cat,
        SliceMode::CiRefine,
        &GraphOptions::default(),
        &cs,
    );
    let t2 = Instant::now();
    let (n_ci, e_ci, ops) = {
        let g = s.graph(Mode::Ci).expect("ci graph");
        let ops: BTreeSet<lp_graph::OpRef> = (0..g.node_count())
            .filter_map(|n| g.op_ref(u32::try_from(n).unwrap()))
            .collect();
        (g.node_count(), g.edge_count(), ops.len())
    };
    let t_ci = t2.elapsed();
    eprintln!(
        "scale: ingest {:.2}s, ci graph {:.2}s ({ops} ops, {n_ci} nodes, {e_ci} edges), VmHWM {:?} KiB",
        t_ingest.as_secs_f64(),
        t_ci.as_secs_f64(),
        vm_hwm_kib()
    );
    let t3 = Instant::now();
    let kept: Vec<Kept> = cs
        .iter()
        .map(|c| keep(&s.slice(c).expect("slice")))
        .collect();
    let t_slices = t3.elapsed();
    let is_size = s
        .graph(Mode::Is)
        .map(|g| (g.node_count(), g.edge_count()))
        .ok();
    // Witness: one multi-source Dijkstra per SF plus one path per reached op node bounds the
    // cost of any single finding's shortest evidence path.
    let g = s.graph(Mode::Ci).expect("ci graph");
    let mut worst = 0.0_f64;
    let mut worst_tree = 0.0_f64;
    let mut worst_path = 0.0_f64;
    let mut paths = 0_usize;
    let t4 = Instant::now();
    for c in &cs {
        let t = Instant::now();
        let seeds = lp_slice::seeds(g, c);
        let tree = WitnessTree::new(g, &seeds.seeds, lp_slice::direction(c.kind));
        worst_tree = worst_tree.max(t.elapsed().as_secs_f64());
        for n in 0..g.node_count() {
            let n = u32::try_from(n).unwrap();
            if g.op_ref(n).is_some() && tree.cost(n).is_some() {
                let tp = Instant::now();
                let _ = tree.path(g, n);
                worst_path = worst_path.max(tp.elapsed().as_secs_f64());
                paths += 1;
            }
        }
        worst = worst.max(t.elapsed().as_secs_f64());
    }
    let t_wit = t4.elapsed();
    let total = t_ingest + t_ci + t_slices;
    let m = evaluate_kept(&p, &kept);
    eprintln!(
        "scale: {} POUs ({} modules, {} FB types, {} SFs), {} files, {:.1} MiB source",
        params.pous(),
        params.modules,
        params.fb_types,
        params.sfs,
        p.files.len(),
        src_bytes as f64 / 1_048_576.0
    );
    eprintln!(
        "scale: generate {:.2}s | ingest (parse+lower+link) {:.2}s | ci graph {:.2}s ({} nodes, {} edges) | {} slices ci+refine {:.2}s (is graph {:?}) | parse→slices total {:.2}s",
        t_gen.as_secs_f64(),
        t_ingest.as_secs_f64(),
        t_ci.as_secs_f64(),
        n_ci,
        e_ci,
        cs.len(),
        t_slices.as_secs_f64(),
        is_size,
        total.as_secs_f64()
    );
    eprintln!(
        "scale: witness trees for {} SFs + {} op paths {:.2}s; worst single SF (tree + all its paths) {:.3}s; worst tree {:.3}s; worst single path {:.6}s",
        cs.len(),
        paths,
        t_wit.as_secs_f64(),
        worst,
        worst_tree,
        worst_path
    );
    eprintln!("scale: peak RSS (VmHWM) {:?} KiB", vm_hwm_kib());
    report(&format!("scale {} POUs ci+refine", params.pous()), &m);
    assert_eq!(m.hits, m.on_pairs);
}

#[test]
#[ignore = "S-03 scale run (~2,000 POUs): cargo test -p lp-slice --release --test eval -- --ignored --nocapture"]
fn scale_2000_pous_50_sfs() {
    scale(Params {
        modules: 1_954,
        fb_types: 40,
        sfs: 50,
        reps: REPS,
        opaque_every: 97,
        varidx_every: 50,
    });
}

#[test]
#[ignore = "S-03 scale run at about 150,000 ops (ANALYSIS_SPEC §k reference size)"]
fn scale_2000_pous_50_sfs_150k_ops() {
    scale(Params {
        modules: 1_954,
        fb_types: 40,
        sfs: 50,
        reps: 10,
        opaque_every: 97,
        varidx_every: 50,
    });
}

#[test]
#[ignore = "S-03 scale run without missing-block calls (no Top flood)"]
fn scale_2000_pous_50_sfs_without_missing_blocks() {
    scale(Params {
        modules: 1_954,
        fb_types: 40,
        sfs: 50,
        reps: REPS,
        opaque_every: 0,
        varidx_every: 50,
    });
}

#[test]
#[ignore = "S-03 scale run (~200 POUs)"]
fn scale_0200_pous_50_sfs() {
    scale(Params {
        modules: 180,
        fb_types: 14,
        sfs: 50,
        reps: REPS,
        opaque_every: 97,
        varidx_every: 50,
    });
}
