//! End-to-end tests of `logicproof inventory | ir | safety boundary | safety check | slice |
//! impact` on an L5X folder (M3). The fixtures `crates/lp-l5x/tests/fixtures/cell/Cell.L5X` and
//! `.../isolation/Isolation.L5X` are SYNTHETIC (self-authored, not Studio 5000 exports); copies
//! and edits go to the cargo target temp directory.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const REGISTER: &str = r#"{"schema":"logicproof.sf-register/1","safety_functions":[
    {"id":"SF-1","name":"Door interlock","outputs":[{"ref":"\"SafeIO:SO\".Pt00Data"}],
     "status":"confirmed","confirmed_by":"Test","confirmed_at":"2026-12-16"},
    {"id":"SF-2","name":"Two-channel check","outputs":[{"ref":"\"SafeIO:SO\".Pt01Data"}],
     "status":"confirmed","confirmed_by":"Test","confirmed_at":"2026-12-16"}]}"#;

fn fixture() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../lp-l5x/tests/fixtures/cell/Cell.L5X"),
    )
    .unwrap()
}

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("l5x-{name}"));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Self(d)
    }

    fn p(&self, rel: &str) -> String {
        self.0.join(rel).to_string_lossy().into_owned()
    }

    fn write(&self, rel: &str, text: &str) {
        let p = self.0.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    /// `old/Cell.L5X` (the fixture), `new/Cell.L5X` (the fixture with `from` replaced by
    /// `to`) and the register.
    fn project(name: &str, from: &str, to: &str) -> Self {
        let d = Self::new(name);
        let old = fixture();
        assert!(old.contains(from), "edit target not in the fixture: {from}");
        d.write("old/Cell.L5X", &old);
        d.write("new/Cell.L5X", &old.replacen(from, to, 1));
        d.write("register.json", REGISTER);
        d
    }
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_logicproof"))
        // Messages in English whatever the locale of the machine (ADR-0048).
        .env("LOGICPROOF_LANG", "en")
        .args(args)
        .output()
        .unwrap()
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

/// The verdict line of one safety function in the text impact report.
fn verdict(report: &str, sf: &str) -> String {
    report
        .lines()
        .find(|l| l.starts_with(&format!("{sf} ")))
        .unwrap_or_else(|| panic!("no verdict for {sf} in\n{report}"))
        .to_owned()
}

#[test]
fn inventory_ir_boundary_and_slice_work_on_an_l5x_folder() {
    let d = Dir::project("read", "", "");
    let old = d.p("old");
    let inv = run(&["inventory", &old]);
    assert_eq!(inv.status.code(), Some(0), "{}", stdout(&inv));
    assert!(stdout(&inv).contains("read          l5x               Cell.L5X"));

    let ir = run(&["ir", &old]);
    assert_eq!(ir.status.code(), Some(0), "{}", stdout(&ir));
    let ir = stdout(&ir);
    assert!(ir.contains("dev:cpu0/task:safetytask"));

    let b = run(&["safety", "boundary", &old]);
    assert_eq!(b.status.code(), Some(0), "{}", stdout(&b));
    let b = stdout(&b);
    assert!(b.contains("f-unit PROGRAM dev:cpu0/prog:safetyprogram reason=program Class=Safety"));
    assert!(b.contains("f-io \"SafeIO:SI\" - dir=in status=export"));
    assert!(b.contains("f-io \"SafeIO:SO\" - dir=out status=export"));

    let s = run(&["slice", "--register", &d.p("register.json"), &old]);
    assert!(
        matches!(s.status.code(), Some(0 | 1)),
        "{}",
        String::from_utf8_lossy(&s.stderr)
    );
    let s = stdout(&s);
    assert!(s.contains("SF-1"), "{s}");
    assert!(s.contains("Interlock"), "{s}");
}

#[test]
fn a_rung_change_in_a_safety_routine_affects_the_safety_function() {
    // Add a standard tag as a third seal-in leg of the SF-1 interlock rung.
    let d = Dir::project(
        "safety-rung",
        "XIC(Ok_Local)[XIC(Reset_PB) ,XIC(SF1_Out) ]OTE(SF1_Out);",
        "XIC(Ok_Local)[XIC(Reset_PB) ,XIC(SF1_Out) ,XIC(Lamp) ]OTE(SF1_Out);",
    );
    let o = run(&[
        "impact",
        "--register",
        &d.p("register.json"),
        &d.p("old"),
        &d.p("new"),
    ]);
    let r = stdout(&o);
    assert_eq!(verdict(&r, "SF-1"), "SF-1 Door interlock: affected", "{r}");
    assert!(r.contains("\"Interlock\" network 1 op 0 (assign)"), "{r}");
}

#[test]
fn an_aoi_logic_change_reaches_the_output_through_the_instance_tag() {
    let d = Dir::project(
        "aoi",
        "<Text><![CDATA[XIC(Both)OTE(Out);]]></Text>",
        "<Text><![CDATA[XIO(Both)OTE(Out);]]></Text>",
    );
    let o = run(&[
        "impact",
        "--register",
        &d.p("register.json"),
        &d.p("old"),
        &d.p("new"),
    ]);
    let r = stdout(&o);
    assert_eq!(
        verdict(&r, "SF-2"),
        "SF-2 Two-channel check: affected",
        "{r}"
    );
    assert!(r.contains("\"TwoOfTwo_1\".Out"), "{r}");
}

#[test]
fn safety_check_flags_class_isolation_with_evidence() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../lp-l5x/tests/fixtures");
    let iso = fixtures.join("isolation").to_string_lossy().into_owned();
    let reg = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../lp-safety/tests/data/isolation-register.json")
        .to_string_lossy()
        .into_owned();

    // boundary lists the flags but exits 0 (no blocking diagnostic).
    let b = run(&["safety", "boundary", &iso]);
    assert_eq!(b.status.code(), Some(0), "{}", stdout(&b));
    let b = stdout(&b);
    assert!(
        b.contains("alias Door_Ch2 -> Door_Closed -> SafeIO:SI.Pt00Data resolved class=safety")
    );
    for id in [
        "CL-01", "CL-02", "CL-04", "CL-05", "CL-06", "CL-07", "CL-08", "CL-09",
    ] {
        assert!(b.lines().any(|l| l.starts_with(id)), "{id} missing in\n{b}");
    }

    // check carries them as findings (exit 1: something to review).
    let c = run(&["safety", "check", "--register", &reg, &iso]);
    assert_eq!(c.status.code(), Some(1), "{}", stdout(&c));
    let c = stdout(&c);
    assert!(
        c.contains(
            "warning boundary.standard-writes-safety-io \"SafeIO:SI\".Pt00Data CL-02 standard code \
         writes a connection tag of a safety I/O module (RC-03); GuardLogix is expected to \
         reject or not permit this (UNVERIFIED: check in Studio 5000) | at \
         dev:cpu0/prog:mainprogram/routine:mainroutine/n3/o0 (assign); rung 2; unit class \
         standard; tag class safety; alias chain Door_Ch2 -> Door_Closed -> SafeIO:SI.Pt00Data"
        ),
        "{c}"
    );
    // CL-10: the alias reference is rewritten to its base (a warning, not blocking).
    assert!(
        c.contains("warning register.ref-is-alias [SF-1] \"Door_Closed\" CL-10"),
        "{c}"
    );
    assert!(
        c.contains(
            "alias chain Door_Closed -> SafeIO:SI.Pt00Data; analysed as \"SafeIO:SI\".Pt00Data"
        ),
        "{c}"
    );
    assert!(!c.contains("blocking register.ref-is-alias"), "{c}");
    // CL-03 is one summary finding per project.
    assert_eq!(
        c.matches("boundary.standard-may-write-safety-tag").count(),
        1,
        "{c}"
    );

    let j = run(&["safety", "check", "--json", "--register", &reg, &iso]);
    let j = stdout(&j);
    assert!(j.contains("\"schema\":\"logicproof.sf-check/2\""), "{j}");
    assert!(j.contains("\"rule\":\"CL-06\""), "{j}");
    let bj = stdout(&run(&["safety", "boundary", "--json", &iso]));
    assert!(
        bj.contains("\"schema\":\"logicproof.safety-boundary/2\""),
        "{bj}"
    );
    assert!(bj.contains("\"class_isolation\":{\"aliases\":["), "{bj}");
}

/// `old/Isolation.L5X` and `new/Isolation.L5X` from the SYNTHETIC isolation fixture with
/// `extra_tags` added to the controller tags and `from` replaced by `to` in the new version,
/// and `register.json`.
fn isolation_project(name: &str, extra_tags: &str, from: &str, to: &str, register: &str) -> Dir {
    let d = Dir::new(name);
    let base = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../lp-l5x/tests/fixtures/isolation/Isolation.L5X"),
    )
    .unwrap()
    .replacen("<Tags>\n", &format!("<Tags>\n{extra_tags}"), 1);
    assert!(
        base.contains(from),
        "edit target not in the fixture: {from}"
    );
    d.write("old/Isolation.L5X", &base);
    d.write("new/Isolation.L5X", &base.replacen(from, to, 1));
    d.write("register.json", register);
    d
}

fn impact(d: &Dir) -> String {
    stdout(&run(&[
        "impact",
        "--register",
        &d.p("register.json"),
        &d.p("old"),
        &d.p("new"),
    ]))
}

fn one_sf(output: &str) -> String {
    format!(
        r#"{{"schema":"logicproof.sf-register/1","safety_functions":[
    {{"id":"SF-A","name":"Alias output","outputs":[{{"ref":"{output}"}}],
     "status":"confirmed","confirmed_by":"Test","confirmed_at":"2026-12-16"}}]}}"#
    )
}

/// lp-safety SB-15 (open question 8): a register output that names an alias is rewritten to
/// the alias's base, so a rung that changes the base affects the function. Before
/// `lp-analysis/4` the criterion was the alias declaration, which no op accesses, and the
/// verdict was "not affected".
#[test]
fn a_register_alias_is_analysed_on_its_base() {
    let d = isolation_project(
        "alias-register",
        "<Tag Name=\"Valve_Out\" TagType=\"Alias\" AliasFor=\"SafeIO:SO.Pt00Data\" \
         Class=\"Safety\" ExternalAccess=\"Read Only\"/>\n",
        "XIC(SF_Enable)OTE(SafeIO:SO.Pt00Data);",
        "XIO(SF_Enable)OTE(SafeIO:SO.Pt00Data);",
        &one_sf("\\\"Valve_Out\\\""),
    );
    let r = impact(&d);
    assert_eq!(verdict(&r, "SF-A"), "SF-A Alias output: affected", "{r}");
    // The check says so (CL-10, a warning).
    let c = stdout(&run(&[
        "safety",
        "check",
        "--register",
        &d.p("register.json"),
        &d.p("new"),
    ]));
    assert!(
        c.contains("warning register.ref-is-alias [SF-A] \"Valve_Out\" CL-10"),
        "{c}"
    );
}

/// An alias whose base cannot be resolved gives unknown (V1), never not affected, and blocks
/// the check of a confirmed function (CL-10).
#[test]
fn a_register_alias_without_a_base_is_unknown() {
    for (alias, chain) in [
        ("Ghost", "Ghost -> Missing_Tag"),
        ("Loop_A", "Loop_A -> Loop_B -> Loop_A"),
    ] {
        let d = isolation_project(
            &format!("alias-unresolved-{alias}"),
            "",
            "XIC(SF_Enable)OTE(Std_Out);",
            "XIO(SF_Enable)OTE(Std_Out);",
            &one_sf(&format!("\\\"{alias}\\\"")),
        );
        let r = impact(&d);
        let v = verdict(&r, "SF-A");
        assert!(v.starts_with("SF-A Alias output: unknown"), "{r}");
        assert!(r.contains("V1"), "{r}");
        assert!(r.contains(chain), "{r}");
        let c = run(&[
            "safety",
            "check",
            "--register",
            &d.p("register.json"),
            &d.p("new"),
        ]);
        let c = stdout(&c);
        assert!(
            c.contains(&format!(
                "blocking register.ref-is-alias [SF-A] \"{alias}\" CL-10"
            )),
            "{c}"
        );
        assert!(c.contains("criteria.unresolved-ref"), "{c}");
    }
}

/// lp-l5x L5-14/L5-21: a write through an alias whose base is not declared is widened, so a
/// change of that rung makes the safety function unknown. Before `lp-analysis/4` the base
/// name was read as an enumeration constant, the write was dropped and the verdict was
/// "not affected".
#[test]
fn a_write_through_an_alias_without_a_base_is_widened() {
    let d = isolation_project(
        "alias-write",
        "",
        "XIC(Mode)OTE(Ghost);",
        "XIO(Mode)OTE(Ghost);",
        &one_sf("\\\"SafeIO:SO\\\".Pt00Data"),
    );
    let r = impact(&d);
    let v = verdict(&r, "SF-A");
    assert!(v.starts_with("SF-A Alias output: unknown"), "{r}");
    assert!(r.contains("V3"), "{r}");
}
