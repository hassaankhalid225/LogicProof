//! Golden tests: byte-identical SVG for networks of the SYNTHETIC fixtures of lp-simaticml,
//! lp-sd and lp-l5x (hand-written, not vendor exports), and for a side-by-side diff of an
//! edited copy. To accept intended drawing changes run
//! `LP_BLESS=1 cargo test -p lp-render --test golden` and review the SVG diffs; bump
//! `RENDER_VERSION` when the drawing changes.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::path::{Path, PathBuf};

use lp_i18n::Lang;
use lp_ir::{Body, Network, NetworkContent, Unit};
use lp_render::{Mark, View, render_network, render_network_diff};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn read(rel: &str) -> Vec<u8> {
    std::fs::read(root().join(rel)).unwrap()
}

#[allow(
    clippy::disallowed_methods,
    reason = "test-only switch to rewrite golden files"
)]
fn bless() -> bool {
    std::env::var_os("LP_BLESS").is_some()
}

fn check(name: &str, v: &View) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if bless() || !path.exists() {
        std::fs::write(&path, &v.svg).unwrap();
    }
    let want = std::fs::read_to_string(&path).unwrap();
    assert!(
        want == v.svg,
        "{name}: SVG differs from the golden file (run with LP_BLESS=1 to accept)"
    );
}

fn graph_networks(units: &[Unit]) -> Vec<(String, Network)> {
    let mut out = Vec::new();
    for u in units {
        if let Some(Body::Networks(ns)) = &u.body {
            for n in ns {
                if matches!(n.content, NetworkContent::Graph(_)) {
                    out.push((u.name.clone(), n.clone()));
                }
            }
        }
    }
    out
}

fn simatic(bytes: &[u8]) -> Vec<(String, Network)> {
    graph_networks(
        &lp_simaticml::read_default(bytes, "fixture.xml")
            .lowered
            .units,
    )
}

#[test]
fn simaticml_lad_and_fbd_networks() {
    let lad = simatic(&read("lp-simaticml/tests/fixtures/m2_lad.xml"));
    assert!(lad.len() >= 3, "{}", lad.len());
    for (i, (unit, n)) in lad.iter().enumerate().take(3) {
        let v = render_network(n, unit, Lang::En, &format!("lad{i}")).unwrap();
        check(&format!("simaticml-m2-lad-{}.svg", i + 1), &v);
    }
    let fbd = simatic(&read("lp-simaticml/tests/fixtures/s01_ffbd.xml"));
    let (unit, n) = fbd.first().unwrap();
    check(
        "simaticml-s01-ffbd-1.de.svg",
        &render_network(n, unit, Lang::De, "fbd").unwrap(),
    );
}

#[test]
fn simatic_sd_and_l5x_rungs() {
    let sd = lp_sd::read_s7dcl(
        &read("lp-sd/tests/fixtures/lad_fb.s7dcl"),
        "lad_fb.s7dcl",
        &lp_sd::SdOptions::default(),
    );
    let nets = graph_networks(&sd.lowered.units);
    let (unit, n) = nets.first().unwrap();
    check(
        "sd-lad-fb-1.svg",
        &render_network(n, unit, Lang::En, "sd").unwrap(),
    );
    let l5x = lp_l5x::read_default(&read("lp-l5x/tests/fixtures/cell/Cell.L5X"), "Cell.L5X");
    let nets = graph_networks(&l5x.lowered.units);
    let (unit, n) = nets.first().unwrap();
    check(
        "l5x-cell-1.svg",
        &render_network(n, unit, Lang::En, "rll").unwrap(),
    );
}

#[test]
fn side_by_side_diff_of_an_edited_network() {
    let xml = String::from_utf8(read("lp-simaticml/tests/fixtures/m2_lad.xml")).unwrap();
    let edited = xml
        .replacen(
            "<Part Name=\"Contact\" UId=\"28\" />",
            "<Part Name=\"Contact\" UId=\"28\"><Negated Name=\"operand\" /></Part>",
            1,
        )
        .replacen(
            "<ConstantValue>10</ConstantValue>",
            "<ConstantValue>20</ConstantValue>",
            1,
        );
    assert_ne!(xml, edited);
    let old = simatic(xml.as_bytes());
    let new = simatic(edited.as_bytes());
    let (unit, o) = &old[1];
    let (_, n) = &new[1];
    let v = render_network_diff(Some(o), Some(n), unit, o.ordinal, Lang::En, "diff").unwrap();
    let marked: Vec<_> = v.rows.iter().filter(|r| r.mark == Mark::Changed).collect();
    assert_eq!(marked.len(), 4, "{:?}", v.rows);
    check("simaticml-m2-lad-2.diff.svg", &v);
    let de = render_network_diff(Some(o), Some(n), unit, o.ordinal, Lang::De, "diff").unwrap();
    check("simaticml-m2-lad-2.diff.de.svg", &de);
    // Run twice: byte-identical.
    let again = render_network_diff(Some(o), Some(n), unit, o.ordinal, Lang::En, "diff").unwrap();
    assert_eq!(v.svg, again.svg);
}
