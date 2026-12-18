//! Golden tests of the SimaticML reader on the synthetic fixtures in `tests/fixtures`.
//!
//! Every fixture is read twice (two-pass: pass 1 collects the global names of all fixtures,
//! pass 2 reads with them), rendered with `lp_lower::dump` plus its `unit.sem` hashes and
//! compared with `tests/golden/<file>.lower`. Set `LP_SIMATICML_BLESS=1` to rewrite the golden
//! files (review the diff by hand).
//!
//! `s01_networks_fold_to_the_hand_derived_equations` is the spike S-01 check: the equations
//! below were derived by hand from the fixture networks (see `SPIKE_S01.md`), not copied from
//! the reader's output.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use lp_ir::{Body, NetworkContent, SafetyClass, Severity, UnitKind};
use lp_lower::dump;
use lp_lower::graph::LpCatalog;
use lp_model::scope::GlobalScope;
use lp_simaticml::{ReadOptions, SimaticFile, read};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn fixtures() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(fixture_dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "xml"))
        .collect();
    v.sort();
    v
}

fn name_of(p: &Path) -> String {
    p.file_name().unwrap().to_string_lossy().into_owned()
}

fn read_with(path: &Path, scope: &GlobalScope, options: &ReadOptions) -> SimaticFile {
    let bytes = std::fs::read(path).unwrap();
    let catalog = LpCatalog::builtin();
    read(&bytes, &name_of(path), options, scope, &catalog)
}

/// Pass 1: the global names (blocks, data blocks, types, tags) of every fixture.
fn global_scope() -> GlobalScope {
    let mut scope = GlobalScope::new();
    for p in fixtures() {
        let f = read_with(&p, &GlobalScope::new(), &ReadOptions::default());
        for u in &f.lowered.units {
            let _ = scope.add_unit(u);
        }
        for (sik, d) in &f.lowered.tags {
            let _ = scope.add_tag(sik.clone(), d);
        }
    }
    scope
}

fn read_fixture(name: &str) -> SimaticFile {
    read_with(
        &fixture_dir().join(name),
        &global_scope(),
        &ReadOptions::default(),
    )
}

fn render(f: &SimaticFile) -> String {
    let mut s = dump::file(&f.lowered);
    s.push_str("# unit.sem\n");
    for u in &f.lowered.units {
        let _ = writeln!(s, "{}  {}", u.sem_hash().unwrap().to_hex(), u.sik.as_str());
    }
    s
}

#[allow(clippy::disallowed_methods, reason = "test-only bless switch")]
fn bless() -> bool {
    std::env::var_os("LP_SIMATICML_BLESS").is_some()
}

#[test]
fn fixtures_match_golden() {
    let golden_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let scope = global_scope();
    let mut failures = Vec::new();
    let files = fixtures();
    assert!(files.len() >= 10);
    for path in &files {
        let first = read_with(path, &scope, &ReadOptions::default());
        let second = read_with(path, &scope, &ReadOptions::default());
        assert_eq!(
            first,
            second,
            "reading is not deterministic: {}",
            path.display()
        );
        let actual = render(&first);
        let golden = golden_dir.join(format!("{}.lower", name_of(path)));
        if bless() {
            std::fs::create_dir_all(&golden_dir).unwrap();
            std::fs::write(&golden, &actual).unwrap();
            continue;
        }
        match std::fs::read_to_string(&golden) {
            Ok(expected) if expected == actual => {}
            Ok(_) => failures.push(format!("{}: output differs", name_of(path))),
            Err(_) => failures.push(format!("{}: golden file missing", name_of(path))),
        }
    }
    assert!(
        failures.is_empty(),
        "golden mismatches (rerun with LP_SIMATICML_BLESS=1 after review):\n{}",
        failures.join("\n")
    );
}

/// The op lines (equation and `uid[...]` provenance, without the line:col) of network `n`.
fn ops_of(f: &SimaticFile, n: u32) -> Vec<String> {
    let text = dump::file(&f.lowered);
    let mut out = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("  network ") {
            inside = rest.split(' ').next() == Some(&n.to_string());
            continue;
        }
        if !line.starts_with("    ") {
            inside = false;
        }
        if inside && (line.contains(": ") || line.starts_with("    order")) {
            // Drop the `@line:col` field (positions are checked by `every_op_has_provenance`).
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

#[test]
#[allow(clippy::too_many_lines, reason = "one table of hand-derived equations")]
fn s01_networks_fold_to_the_hand_derived_equations() {
    let lad = read_fixture("s01_lad.xml");
    let safety = read_fixture("s01_ffbd.xml");
    let expected: [(&SimaticFile, u32, &[&str]); 12] = [
        // N1 self-holding: (start OR run) AND NOT stop.
        (
            &lad,
            1,
            &["op0: #run := and(or(#start, #run), not(#stop)) uid[29,21,22,23,24,25,26,27,28]"],
        ),
        // N2 FBD AND with negated output.
        (
            &lad,
            2,
            &["op0: #alarm := not(and(#a, #b)) uid[25,21,22,23,24]"],
        ),
        // N3 Sr flip-flop (reset dominant; vendor-documented since catalogue 2026.12.4, so no
        // longer catalogue-default, ADR-0054).
        (
            &lad,
            3,
            &[
                "op0: setreset #sr_mem s=#a r=#b uid[25,21,22,23]",
                "op1: #q1 := op0.q uid[26,21,22,24,25]",
                "order op0<op1",
            ],
        ),
        // N4 TON with a local multi-instance, IN from a contact.
        (
            &lad,
            4,
            &[
                "op0: stateful siemens.ton@1.0 inst=#t1 in($tpl:time_type := raw:Time, IN := #a, PT := TIME#5000000000ns) out(Q => _) uid[25,21,22,24]",
                "op1: #timer_done := op0.Q uid[27,21,22,23,24,25]",
                "order op0<op1",
            ],
        ),
        // N5 conditional jump.
        (&lad, 5, &["op0: jump L_skip if #c uid[24,21,22,23]"]),
        // N6 label + contact/coil.
        (
            &lad,
            6,
            &[
                "op0: label L_skip uid[21]",
                "op1: #q2 := #a uid[25,22,23,24]",
            ],
        ),
        // N7 comparison box on the rail.
        (
            &lad,
            7,
            &["op0: #high := lp.tpl:SrcType=Int[gt(#speed, Int#100)] uid[25,21,22,23,24]"],
        ),
        // N8 MOVE enabled by a contact.
        (
            &lad,
            8,
            &["op0: #count := #speed when #a uid[25,21,22,23,24]"],
        ),
        // N9 FB call with a global instance DB (the DB resolves through the instance DB fixture;
        // the FB "Motor" itself is not among the fixtures, so the callee stays unresolved).
        (
            &lad,
            9,
            &[
                "op0: call ?Motor inst=db[dev:cpu0/unit:::Motor_DB] in(start := #a) inout() out(on => #motor_on) {unresolved-symbol} uid[23,21,22]",
            ],
        ),
        // N10 unknown instruction: opaque, every output depends on every input (IR-36).
        (
            &lad,
            10,
            &[
                "op0: opaque unknown-instruction (visible) reads[] writes[] state=<state:instr:XYZ_VendorBox:6fedbc20f7becf89> when opaque:instruction-inputs(#a) {unknown-instruction} uid[24,21,23]",
                "op1: #vendor_out := op0.out uid[25,21,22,23,24]",
                "order op0<op1",
            ],
        ),
        // F1 (research/08 Excerpt A shape): edge boxes into R/S coils, AND into two coils.
        (
            &safety,
            1,
            &[
                "op0: edge falling tag[dev:cpu0/tag:ack_button] mem=#last_ack uid[31,21,22]",
                "op1: #fault_latch := BOOL#FALSE when op0.out uid[32,21,23,31]",
                "op2: edge rising tag[dev:cpu0/tag:reset_button] mem=#last_reset uid[33,24,25]",
                "op3: #fault_latch := BOOL#TRUE when op2.out uid[34,24,26,33]",
                "op4: db[dev:cpu0/unit:::SafeOut].enable := and(db[dev:cpu0/unit:::SafeIn].ok, #fault_latch) uid[36,27,28,29,35]",
                "op5: tag[dev:cpu0/tag:Lamp] := and(db[dev:cpu0/unit:::SafeIn].ok, #fault_latch) uid[37,27,28,30,35,36]",
                "order op0<op1 op2<op3 op4<op5",
            ],
        ),
        // F2 F-system block ESTOP1 (pin list not in the catalogue: catalogue-default).
        (
            &safety,
            2,
            &[
                "op0: stateful siemens.fsys.estop1@1.6 inst=#estop_inst in(ACK := tag[dev:cpu0/tag:ack_button], ACK_NEC := BOOL#TRUE, E_STOP := tag[dev:cpu0/tag:estop_ch]) out(Q => _) {catalogue-default} uid[25,21,22,23]",
                "op1: #estop_ok := op0.Q uid[27,21,22,23,24,25]",
                "order op0<op1",
            ],
        ),
    ];
    let mut failures = Vec::new();
    for (file, n, want) in expected {
        let got = ops_of(file, n);
        let want: Vec<String> = want.iter().map(|s| (*s).to_owned()).collect();
        if got != want {
            failures.push(format!(
                "network {n} of {}:\n  want {want:#?}\n  got  {got:#?}",
                file.lowered.units[0].name
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Milestone M2: self-authored networks for shapes no permissively licensed public export
/// has (`JmpList`, `F_LAD`, ENO chaining, FC call with EN/ENO, TIA V18/V20 labels). The
/// equations were written by hand from the fixture XML before the reader was run on it
/// (`M2_VERIFICATION.md`). Public exports are checked by `tests/public_samples.rs`.
#[test]
#[allow(clippy::too_many_lines, reason = "one table of hand-derived equations")]
fn m2_networks_fold_to_the_hand_derived_equations() {
    let lad = read_fixture("m2_lad.xml");
    let safety = read_fixture("m2_flad.xml");
    let expected: [(&SimaticFile, u32, &[&str]); 6] = [
        // S1 jump list: index `k`, labels on `dest0`/`dest1`, enabled by a contact.
        (
            &lad,
            1,
            &["op0: jumplist #k_sel [L_a, L_b] when #sel_on uid[26,21,22,23,24,25]"],
        ),
        // S2 label; compare on a contact drives MOVE.en; MOVE.eno drives a coil (G-06: ENO =
        // EN and an opaque "ENO ok" of the inputs; the coil is not ordered after the move).
        (
            &lad,
            2,
            &[
                "op0: label L_a uid[21]",
                "op1: #level_copy := #level when and(#enable, lp.tpl:SrcType=Int[ge(#level, Int#10)]) uid[30,22,23,24,25,26,28,29]",
                "op2: #moved := and(#enable, lp.tpl:SrcType=Int[ge(#level, Int#10)], opaque:eno-ok(#level)) uid[31,22,23,24,25,27,28,29,30]",
            ],
        ),
        // S3 label; FC call with EN from a contact, Ret_Val to an operand, ENO into a coil.
        (
            &lad,
            3,
            &[
                "op0: label L_b uid[21]",
                "op1: call ?M2_Helper en=#call_on in(x := #level) inout() out(Ret_Val => #fc_result) {unresolved-symbol} uid[27,22,23,24,26]",
                "op2: #fc_done := op1.eno uid[28,22,23,25,26,27]",
                "order op1<op2",
            ],
        ),
        // F1 (F_LAD, FlgNet/v4) parallel branch into a series contact and two chained coils.
        (
            &safety,
            1,
            &[
                "op0: #enable_out := and(or(#ch1_ok, #bypass_ok), #ch2_ok) uid[30,21,22,23,24,26,27,28,29]",
                "op1: #lamp := and(or(#ch1_ok, #bypass_ok), #ch2_ok) uid[31,21,22,23,25,26,27,28,29,30]",
                "order op0<op1",
            ],
        ),
        // F2 reset and set coil on one operand in parallel branches: no wire between them, so
        // no order (Q-S01-1, UNVERIFIED vendor order).
        (
            &safety,
            2,
            &[
                "op0: #latched := BOOL#FALSE when not(#estop_ok) uid[27,21,22,26]",
                "op1: #latched := BOOL#TRUE when and(#ack, #estop_ok) uid[30,23,24,25,28,29]",
            ],
        ),
        // F3 ACK_GL F-system box (pin list not in the catalogue: sinks are inputs, coarse).
        (
            &safety,
            3,
            &[
                "op0: stateful siemens.fsys.ack_gl@1.0 inst=#ack_gl_inst in(ACK_GLOB := #ack) out() {catalogue-default} uid[23,21,22]",
            ],
        ),
    ];
    let mut failures = Vec::new();
    for (file, n, want) in expected {
        let got = ops_of(file, n);
        let want: Vec<String> = want.iter().map(|s| (*s).to_owned()).collect();
        if got != want {
            failures.push(format!(
                "network {n} of {}:\n  want {want:#?}\n  got  {got:#?}",
                file.lowered.units[0].name
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(lad.engineering_version.as_deref(), Some("V20"));
    assert_eq!(safety.engineering_version.as_deref(), Some("V18"));
    assert_eq!(safety.lowered.units[0].safety.class, SafetyClass::Safety);
}

/// The same instruction has the same catalogue id in SCL and in LAD/FBD (spike question
/// Q-S01-8): the SCL call of a `TON_TIME` instance and the LAD `TON` part both lower to a
/// stateful op `siemens.ton`, and the instance types carry that id too.
#[test]
fn scl_and_lad_timers_share_the_catalogue_id() {
    fn stateful_ids(f: &SimaticFile) -> Vec<String> {
        let mut out = Vec::new();
        for u in &f.lowered.units {
            let Some(Body::Networks(nets)) = &u.body else {
                continue;
            };
            for n in nets {
                for op in &n.ops.ops {
                    if let lp_ir::OpKind::Stateful { catalogue_id, .. } = &op.kind {
                        out.push(catalogue_id.clone());
                    }
                }
            }
        }
        out
    }
    let scl = read_fixture("scl_block.xml");
    let lad = read_fixture("s01_lad.xml");
    assert_eq!(stateful_ids(&scl), ["siemens.ton"]);
    assert!(stateful_ids(&lad).contains(&"siemens.ton".to_owned()));
    for f in [&scl, &lad] {
        let t1 = f.lowered.units[0]
            .interface
            .iter()
            .find(|d| d.name == "t1")
            .unwrap();
        // The type keeps the declared name next to the entry id (ADR-0057); the entry is the
        // one the graph op names.
        assert!(
            matches!(&t1.ty, lp_ir::Type::SysInstance { catalogue_id, .. }
                if catalogue_id == "siemens.ton:TON_TIME"
                    && lp_ir::sys_entry_id(catalogue_id) == "siemens.ton"),
            "{:?}",
            t1.ty
        );
    }
    assert_eq!(
        lp_lower::builtins::catalogue_version(),
        lp_lower::graph::InstructionCatalog::version(&LpCatalog::builtin())
    );
}

#[test]
fn every_graph_op_has_artefact_line_and_uid_provenance() {
    let scope = global_scope();
    for path in fixtures() {
        let f = read_with(&path, &scope, &ReadOptions::default());
        for u in &f.lowered.units {
            let Some(Body::Networks(nets)) = &u.body else {
                continue;
            };
            for n in nets {
                assert!(!n.provenance.is_empty(), "network without provenance");
                for op in &n.ops.ops {
                    let p = op.provenance.first().expect("op provenance");
                    assert!(
                        p.span.is_some(),
                        "op without line:col in {}",
                        path.display()
                    );
                    assert_eq!(
                        p.artefact_sha256,
                        lp_canon::sha256(&std::fs::read(&path).unwrap())
                    );
                    if matches!(n.content, NetworkContent::Graph(_)) {
                        assert!(matches!(p.vendor_key, lp_ir::VendorKey::Uid(_)));
                    }
                }
            }
        }
    }
}

#[test]
fn block_facts() {
    let safety = read_fixture("s01_ffbd.xml");
    let u = &safety.lowered.units[0];
    assert_eq!(u.kind, UnitKind::Fb);
    assert_eq!(u.safety.class, SafetyClass::Safety);
    let lad = read_fixture("s01_lad.xml");
    assert_ne!(lad.lowered.units[0].safety.class, SafetyClass::Safety);
    assert_eq!(lad.engineering_version.as_deref(), Some("V19"));
    // Interface: retentive member, start value, multi-instance type.
    let decls = &lad.lowered.units[0].interface;
    let sr = decls.iter().find(|d| d.name == "sr_mem").unwrap();
    assert!(sr.retentive.value().copied().unwrap_or(false));
    let count = decls.iter().find(|d| d.name == "count").unwrap();
    assert!(count.start_value.is_some());

    let khp = read_fixture("khp_block.xml");
    let u = &khp.lowered.units[0];
    assert_eq!(
        u.protection.value(),
        Some(&lp_ir::Protection::KnowHowProtected)
    );
    assert!(matches!(u.body, Some(Body::Opaque(_))));
    // The interface of a protected block is still read (it is exported in clear).
    assert_eq!(u.interface.len(), 2);

    let stl = read_fixture("stl_block.xml");
    assert!(
        stl.lowered
            .all_diagnostics()
            .any(|d| d.code == "simaticml.opaque-language")
    );

    let tags = read_fixture("tags.xml");
    assert_eq!(tags.lowered.tags.len(), 5);
    let udt = read_fixture("udt.xml");
    assert_eq!(udt.lowered.units[0].kind, UnitKind::Udt);
    assert_eq!(udt.lowered.units[0].interface.len(), 2);
    let db = read_fixture("global_db.xml");
    assert_eq!(db.lowered.units[0].kind, UnitKind::GlobalDb);
    let idb = read_fixture("instance_db.xml");
    assert_eq!(idb.lowered.units[0].kind, UnitKind::InstanceDb);
}

#[test]
fn unsupported_namespace_version_is_opaque_unless_nearest_is_asked() {
    let f = read_fixture("unsupported_ns.xml");
    assert!(
        f.lowered
            .all_diagnostics()
            .any(|d| d.code == "simaticml.unsupported-version" && d.severity == Severity::Blocking)
    );
    assert!(matches!(f.lowered.units[0].body, Some(Body::Opaque(_))));

    let options = ReadOptions {
        try_nearest_version: true,
        ..ReadOptions::default()
    };
    let f = read_with(
        &fixture_dir().join("unsupported_ns.xml"),
        &global_scope(),
        &options,
    );
    let Some(Body::Networks(nets)) = &f.lowered.units[0].body else {
        panic!("expected networks with try_nearest_version");
    };
    let op = &nets[0].ops.ops[0];
    assert!(op.widening.contains(&lp_ir::Widening::ProvisionalVersion));
}

#[test]
fn compile_unit_fragment_is_read_with_a_warning() {
    let full = std::fs::read_to_string(fixture_dir().join("s01_lad.xml")).unwrap();
    let start = full.find("<SW.Blocks.CompileUnit").unwrap();
    let end = full.find("</SW.Blocks.CompileUnit>").unwrap() + "</SW.Blocks.CompileUnit>".len();
    let fragment = &full[start..end];
    let f = read(
        fragment.as_bytes(),
        "fragment.xml",
        &ReadOptions::default(),
        &GlobalScope::new(),
        &LpCatalog::builtin(),
    );
    assert!(f.lowered.lossless);
    assert_eq!(f.lowered.units.len(), 1);
    assert!(
        f.lowered
            .all_diagnostics()
            .any(|d| d.severity == Severity::Warning)
    );
}
