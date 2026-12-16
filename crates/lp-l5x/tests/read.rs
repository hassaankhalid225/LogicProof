//! Reading the SYNTHETIC fixture `tests/fixtures/cell/Cell.L5X` and hostile or broken inputs.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::path::Path;

use lp_ir::{
    Body, ContentStatus, Fact, Language, OpaqueReason, Protection, SafetyClass, Severity, Sik,
    TaskClass, TaskKind, UnitKind,
};
use lp_l5x::{L5xFile, read_default};

fn fixture() -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cell/Cell.L5X"))
        .unwrap()
}

fn cell() -> L5xFile {
    read_default(&fixture(), "Cell.L5X")
}

fn tag<'a>(f: &'a L5xFile, s: &str) -> &'a lp_ir::Declaration {
    f.lowered
        .tags
        .iter()
        .find(|(k, _)| k.as_str() == s)
        .map_or_else(|| panic!("no tag {s}"), |(_, d)| d)
}

fn task<'a>(f: &'a L5xFile, s: &str) -> &'a lp_ir::Task {
    f.tasks
        .iter()
        .find(|(k, _)| k.as_str() == s)
        .map_or_else(|| panic!("no task {s}"), |(_, t)| t)
}

/// The op lines of one unit's dump without `@line:col`.
fn ops(f: &L5xFile, unit: &str) -> Vec<String> {
    let u = f
        .lowered
        .units
        .iter()
        .find(|u| u.sik.as_str() == unit)
        .unwrap_or_else(|| panic!("no unit {unit}"));
    lp_lower::dump::unit(u)
        .lines()
        .filter(|l| l.trim_start().starts_with("op"))
        .map(|l| {
            let l = l.trim();
            l.rsplit_once(" @").map_or(l, |(a, _)| a).to_owned()
        })
        .collect()
}

fn codes(f: &L5xFile) -> Vec<(String, Severity)> {
    f.lowered
        .all_diagnostics()
        .map(|d| (d.code.clone(), d.severity))
        .collect()
}

#[test]
fn fixture_reads_without_blocking_diagnostics() {
    let f = cell();
    assert!(f.lowered.lossless);
    assert!(
        !codes(&f).iter().any(|(_, s)| *s == Severity::Blocking),
        "{:?}",
        codes(&f)
    );
    assert_eq!(f.target_type.as_deref(), Some("Controller"));
    assert_eq!(f.software_revision.as_deref(), Some("33.01"));
    let kinds: Vec<(String, UnitKind)> = f
        .lowered
        .units
        .iter()
        .map(|u| (u.sik.as_str().to_owned(), u.kind))
        .collect();
    assert_eq!(
        kinds,
        [
            ("dev:cpu0/udt:motor", UnitKind::Udt),
            ("dev:cpu0/aoi:twooftwo", UnitKind::Aoi),
            ("dev:cpu0/aoi:vendorblock", UnitKind::Aoi),
            ("dev:cpu0/prog:safetyprogram", UnitKind::Program),
            (
                "dev:cpu0/prog:safetyprogram/routine:main",
                UnitKind::Routine
            ),
            (
                "dev:cpu0/prog:safetyprogram/routine:interlock",
                UnitKind::Routine
            ),
            ("dev:cpu0/prog:mainprogram", UnitKind::Program),
            (
                "dev:cpu0/prog:mainprogram/routine:mainroutine",
                UnitKind::Routine
            ),
            ("dev:cpu0/prog:mainprogram/routine:calc", UnitKind::Routine),
            ("dev:cpu0/prog:mainprogram/routine:seq", UnitKind::Routine),
            (
                "dev:cpu0/prog:mainprogram/routine:secret",
                UnitKind::Routine
            ),
        ]
        .map(|(s, k)| (s.to_owned(), k))
    );
    assert_eq!(f.stats.rungs, 13);
    assert_eq!(f.stats.rungs_opaque, 0);
}

#[test]
fn safety_classes_come_from_the_export() {
    let f = cell();
    let class = |s: &str| {
        f.lowered
            .units
            .iter()
            .find(|u| u.sik.as_str() == s)
            .unwrap()
            .safety
            .class
    };
    assert_eq!(class("dev:cpu0/prog:safetyprogram"), SafetyClass::Safety);
    assert_eq!(
        class("dev:cpu0/prog:safetyprogram/routine:interlock"),
        SafetyClass::Safety
    );
    assert_eq!(class("dev:cpu0/aoi:twooftwo"), SafetyClass::Safety);
    assert_eq!(class("dev:cpu0/prog:mainprogram"), SafetyClass::Standard);
    let tag = |s: &str| tag(&f, s);
    assert_eq!(
        tag("dev:cpu0/tag:sf1_out").safety.class,
        SafetyClass::Safety
    );
    assert_eq!(tag("dev:cpu0/tag:lamp").safety.class, SafetyClass::Standard);
    // Program tags inherit the program's class.
    assert_eq!(
        tag("dev:cpu0/prog:safetyprogram/var:ok_local").safety.class,
        SafetyClass::Safety
    );
    // Module connection tags: derived name, class from the connection's tag element.
    let si = tag("dev:cpu0/tag:safeio%3Asi");
    assert_eq!(si.safety.class, SafetyClass::Safety);
    let b = si.io_binding.as_ref().and_then(Fact::value).unwrap();
    assert_eq!(b.is_f_io.value(), Some(&true));
    let di = tag("dev:cpu0/tag:local%3A1%3Ai");
    assert_eq!(di.safety.class, SafetyClass::Unknown);
    assert!(tag("dev:cpu0/tag:limit").constant);
}

#[test]
fn tasks_are_declared() {
    let f = cell();
    let t = task(&f, "dev:cpu0/task:safetytask");
    assert_eq!(t.kind.value(), Some(&TaskKind::Periodic));
    assert_eq!(t.class.value(), Some(&TaskClass::Safety));
    assert_eq!(t.period_ns.value(), Some(&20_000_000));
    assert_eq!(
        t.roots
            .value()
            .unwrap()
            .iter()
            .map(Sik::as_str)
            .collect::<Vec<_>>(),
        ["dev:cpu0/prog:safetyprogram"]
    );
    let m = task(&f, "dev:cpu0/task:maintask");
    assert_eq!(m.kind.value(), Some(&TaskKind::Continuous));
    assert_eq!(m.class.value(), Some(&TaskClass::Standard));
}

#[test]
fn rungs_fold_into_guarded_equations() {
    let f = cell();
    assert_eq!(
        ops(&f, "dev:cpu0/prog:safetyprogram/routine:interlock"),
        [
            "op0: tag[dev:cpu0/tag:sf1_out] := or(and(tag[dev:cpu0/prog:safetyprogram/var:ok_local], tag[dev:cpu0/tag:reset_pb]), and(tag[dev:cpu0/prog:safetyprogram/var:ok_local], tag[dev:cpu0/tag:sf1_out]))",
            "op0: tag[dev:cpu0/tag:safeio%3Aso].Pt00Data := tag[dev:cpu0/tag:sf1_out]",
            "op0: tag[dev:cpu0/tag:safeio%3Aso].Pt01Data := tag[dev:cpu0/tag:twooftwo_1].Out",
        ]
    );
    // AOI call: instance first, then the required parameters in order; the alias
    // Door_Closed is rewritten to its target.
    assert_eq!(
        ops(&f, "dev:cpu0/prog:safetyprogram/routine:main"),
        [
            "op0: call dev:cpu0/aoi:twooftwo inst=tag[dev:cpu0/tag:twooftwo_1] in(In1 := tag[dev:cpu0/tag:safeio%3Asi].Pt00Data, In2 := tag[dev:cpu0/tag:safeio%3Asi].Pt01Data) inout() out(Out => tag[dev:cpu0/prog:safetyprogram/var:ok_local])",
            "op0: call dev:cpu0/prog:safetyprogram/routine:interlock in() inout() out()",
        ]
    );
    let main = ops(&f, "dev:cpu0/prog:mainprogram/routine:mainroutine");
    assert_eq!(
        main[1],
        "op0: tag[dev:cpu0/tag:lamp] := and(tag[dev:cpu0/tag:t1].DN, tag[dev:cpu0/tag:local%3A1%3Ai].Data.0)"
    );
    assert_eq!(
        main[2],
        "op0: tag[dev:cpu0/tag:cnt] := 5 when or(tag[dev:cpu0/tag:lamp], not(tag[dev:cpu0/tag:mtr].Run))"
    );
    // A variable index widens the written element to every element.
    assert!(
        main[4].contains("tag[dev:cpu0/tag:mtr].Hist[*] :="),
        "{}",
        main[4]
    );
    assert!(main[4].contains("{variable-index}"), "{}", main[4]);
    assert_eq!(
        ops(&f, "dev:cpu0/aoi:twooftwo"),
        ["op0: #Both := and(#In1, #In2)", "op0: #Out := #Both"]
    );
}

#[test]
fn st_routines_go_through_lp_st() {
    let f = cell();
    assert_eq!(
        ops(&f, "dev:cpu0/prog:mainprogram/routine:calc"),
        [
            "op0: jump $else if not and(tag[dev:cpu0/tag:lamp], tag[dev:cpu0/tag:local%3A1%3Ai].Data.1)",
            "op1: tag[dev:cpu0/tag:mtr].Speed := mul(tag[dev:cpu0/tag:cnt], 2)",
        ]
    );
    let u = f.lowered.units.iter().find(|u| u.name == "Calc").unwrap();
    assert_eq!(u.language.value(), Some(&Language::St));
}

#[test]
fn protected_and_unmodelled_content_is_opaque() {
    let f = cell();
    let unit = |s: &str| {
        f.lowered
            .units
            .iter()
            .find(|u| u.sik.as_str() == s)
            .unwrap()
    };
    for s in [
        "dev:cpu0/aoi:vendorblock",
        "dev:cpu0/prog:mainprogram/routine:secret",
    ] {
        let u = unit(s);
        assert_eq!(u.protection.value(), Some(&Protection::SourceProtected));
        let Some(Body::Opaque(o)) = &u.body else {
            panic!("{s}: not opaque")
        };
        assert_eq!(o.reason, OpaqueReason::SourceProtected);
        assert_eq!(o.content_status, ContentStatus::Invisible);
        assert!(
            o.content_digest.is_none(),
            "protected content is never hashed"
        );
    }
    // The clear-text parameters of the protected AOI are kept.
    let names: Vec<&str> = unit("dev:cpu0/aoi:vendorblock")
        .interface
        .iter()
        .map(|d| d.name.as_str())
        .collect();
    assert_eq!(names, ["EnableIn", "EnableOut", "Cmd", "Fb"]);
    let Some(Body::Opaque(o)) = &unit("dev:cpu0/prog:mainprogram/routine:seq").body else {
        panic!("SFC not opaque")
    };
    assert_eq!(o.reason, OpaqueReason::Sfc);
    assert!(o.content_digest.is_some());
}

#[test]
fn reading_is_deterministic() {
    let a = cell();
    let b = cell();
    assert_eq!(a, b);
    for u in &a.lowered.units {
        assert!(u.sem_hash().is_ok(), "{}", u.sik.as_str());
    }
}

/// Every op and network carries provenance (found by the `l5x_reader` fuzz target: program
/// bodies and AOI routines without ops had none).
#[test]
fn every_op_has_provenance() {
    let aoi = "<?xml version=\"1.0\"?>\n<RSLogix5000Content SchemaRevision=\"1.0\">\
         <Controller Name=\"C\"><AddOnInstructionDefinitions>\
         <AddOnInstructionDefinition Name=\"A\"><Routines>\
         <Routine Name=\"Logic\" Type=\"RLL\"><RLLContent/></Routine>\
         <Routine Name=\"Prescan\" Type=\"RLL\"><RLLContent/></Routine>\
         <Routine Name=\"Postscan\" Type=\"FBD\"><FBDContent/></Routine>\
         </Routines></AddOnInstructionDefinition></AddOnInstructionDefinitions>\
         </Controller></RSLogix5000Content>";
    for f in [
        cell(),
        read_default(
            &wrap("<Rung Number=\"0\" Type=\"N\"><Text><![CDATA[XIC(a)OTE(b);]]></Text></Rung>"),
            "w.L5X",
        ),
        read_default(aoi.as_bytes(), "a.L5X"),
    ] {
        assert!(!f.lowered.units.is_empty());
        for u in &f.lowered.units {
            if let Some(Body::Networks(nets)) = &u.body {
                for n in nets {
                    assert!(
                        !n.provenance.is_empty(),
                        "{} network {}",
                        u.sik.as_str(),
                        n.ordinal
                    );
                    for op in &n.ops.ops {
                        assert!(
                            !op.provenance.is_empty(),
                            "{} network {}",
                            u.sik.as_str(),
                            n.ordinal
                        );
                    }
                }
            }
        }
    }
}

fn wrap(body: &str) -> Vec<u8> {
    format!(
        "<?xml version=\"1.0\"?>\n<RSLogix5000Content SchemaRevision=\"1.0\" TargetType=\"Routine\">\
         <Controller Name=\"C\"><Programs><Program Name=\"P\" MainRoutineName=\"R\"><Routines>\
         <Routine Name=\"R\" Type=\"RLL\"><RLLContent>{body}</RLLContent></Routine>\
         </Routines></Program></Programs></Controller></RSLogix5000Content>"
    )
    .into_bytes()
}

#[test]
fn hostile_and_broken_inputs_are_reported() {
    // DOCTYPE / entities: rejected as a whole, no units.
    let f = read_default(
        b"<?xml version=\"1.0\"?><!DOCTYPE x [<!ENTITY a \"aaaa\">]><RSLogix5000Content/>",
        "x.L5X",
    );
    assert!(f.lowered.units.is_empty());
    assert!(codes(&f).contains(&("l5x.xml-rejected".to_owned(), Severity::Blocking)));
    // Another XML root.
    let f = read_default(b"<Document/>", "d.L5X");
    assert!(codes(&f).contains(&("l5x.not-l5x".to_owned(), Severity::Blocking)));
    // A rung that does not parse: opaque network and a blocking diagnostic.
    let f = read_default(
        &wrap("<Rung Number=\"0\" Type=\"N\"><Text>XIC(a)[OTE(b);</Text></Rung>"),
        "r.L5X",
    );
    assert!(codes(&f).contains(&("l5x.rung-parse".to_owned(), Severity::Blocking)));
    assert_eq!(f.stats.rungs_opaque, 1);
    // An unknown instruction: a warning and an opaque op reading and writing its operands.
    let f = read_default(
        &wrap("<Rung Number=\"0\" Type=\"N\"><Text>XIC(a)ZZZ(b,c);</Text></Rung>"),
        "u.L5X",
    );
    assert!(
        codes(&f)
            .iter()
            .any(|(c, s)| c == "l5x.unknown-instruction" && *s == Severity::Warning),
        "{:?}",
        codes(&f)
    );
    let r = ops(&f, "dev:cpu0/prog:p/routine:r");
    assert_eq!(r.len(), 1);
    assert!(r[0].contains("opaque"), "{}", r[0]);
}

#[test]
fn l5k_is_recognised_not_read() {
    assert!(lp_l5x::looks_like_l5k(b"IE_VER := 2.25;\n\nCONTROLLER C"));
    assert!(lp_l5x::looks_like_l5x(&fixture()));
}

/// The SYNTHETIC class-isolation fixture (`tests/fixtures/isolation/Isolation.L5X`).
fn isolation() -> L5xFile {
    let bytes = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/isolation/Isolation.L5X"),
    )
    .unwrap();
    read_default(&bytes, "Isolation.L5X")
}

#[test]
fn alias_uses_are_recorded_as_presentation() {
    let f = isolation();
    let unit = |s: &str| {
        f.lowered
            .units
            .iter()
            .find(|u| u.sik.as_str() == s)
            .unwrap_or_else(|| panic!("no unit {s}"))
    };
    let main = unit("dev:cpu0/prog:mainprogram/routine:mainroutine");
    let a = main.attributes.get("l5x.alias-uses").unwrap();
    // (rung ordinal, alias as written): rung Number 1 is network 2 ...
    assert_eq!(
        a.value,
        "2:Safe_Run 3:Door_Ch2 5:Door_Closed 7:Loop_A 8:P_Stop 10:Ghost"
    );
    assert_eq!(a.class, lp_ir::AttrClass::Presentation);
    // ST: one network.
    let calc = unit("dev:cpu0/prog:mainprogram/routine:calc");
    assert_eq!(
        calc.attributes.get("l5x.alias-uses").unwrap().value,
        "1:Std_View"
    );
    // Presentation only: not part of `unit.sem`.
    let mut without = main.clone();
    without.attributes.0.remove("l5x.alias-uses");
    assert_eq!(main.sem_hash().unwrap(), without.sem_hash().unwrap());
    // Ops still access the base (alias rewritten, L5-13).
    let o = ops(&f, "dev:cpu0/prog:mainprogram/routine:mainroutine");
    assert!(
        o.iter()
            .any(|l| l.contains("safe_cmd") && l.contains("Run")),
        "{o:#?}"
    );
    // Safety routines record their alias uses too; units naming no alias carry none.
    assert!(
        unit("dev:cpu0/prog:safetyprogram/routine:main")
            .attributes
            .get("l5x.alias-uses")
            .is_some(),
        "the safety routine names Door_Closed"
    );
    assert!(
        unit("dev:cpu0/aoi:twooftwo")
            .attributes
            .get("l5x.alias-uses")
            .is_none()
    );
}

/// A SYNTHETIC complete controller export (`TargetType="Controller"`) with one routine.
fn controller(tags: &str, rungs: &str) -> Vec<u8> {
    format!(
        "<?xml version=\"1.0\"?>\n<RSLogix5000Content SchemaRevision=\"1.0\" \
         TargetType=\"Controller\"><Controller Name=\"C\"><Tags>{tags}</Tags><Programs>\
         <Program Name=\"P\" MainRoutineName=\"R\"><Routines><Routine Name=\"R\" Type=\"RLL\">\
         <RLLContent>{rungs}</RLLContent></Routine></Routines></Program></Programs>\
         </Controller></RSLogix5000Content>"
    )
    .into_bytes()
}

/// L5-14 / L5-21: in a controller export an undeclared name is an enumeration constant only
/// as a non-output operand of an instruction whose catalogue entry declares enumerated
/// arguments (the safety instructions). A write through an alias whose base is undeclared, a
/// direct write or read of an undeclared name, and an undeclared name read by any other
/// instruction stay unresolved, i.e. widened (before `lp-analysis/4` the alias write was a
/// constant: the op was dropped with `graph.write-to-constant`).
#[test]
fn undeclared_names_are_widened_not_dropped() {
    let tags = "<Tag Name=\"Mode\" TagType=\"Base\" DataType=\"BOOL\"/>\
                <Tag Name=\"Lamp\" TagType=\"Base\" DataType=\"BOOL\"/>\
                <Tag Name=\"ChA\" TagType=\"Base\" DataType=\"BOOL\"/>\
                <Tag Name=\"Dcs1\" TagType=\"Base\" DataType=\"DCS\"/>\
                <Tag Name=\"Ghost\" TagType=\"Alias\" AliasFor=\"Missing_Tag\"/>";
    let rung = |n: u32, t: &str| format!("<Rung Number=\"{n}\" Type=\"N\"><Text>{t}</Text></Rung>");
    let rungs = [
        rung(0, "XIC(Mode)OTE(Ghost);"),
        rung(1, "XIC(Ghost)OTE(Lamp);"),
        rung(2, "XIC(Mode)OTE(Undecl_W);"),
        rung(3, "XIC(Undecl_R)OTE(Lamp);"),
        rung(4, "MOV(Mode,Undecl_D);"),
        rung(5, "DCS(Dcs1,MANUAL,ChA);"),
    ]
    .concat();
    let f = read_default(&controller(tags, &rungs), "c.L5X");
    let o = ops(&f, "dev:cpu0/prog:p/routine:r");
    let net = |n: usize| {
        o.get(n)
            .unwrap_or_else(|| panic!("network {n} has no op: {o:#?}"))
            .as_str()
    };
    assert!(
        net(0).starts_with("op0: <unresolved:Missing_Tag> := tag[dev:cpu0/tag:mode]"),
        "{o:#?}"
    );
    assert!(net(1).contains(":= <unresolved:Missing_Tag>"), "{o:#?}");
    assert!(
        net(2).starts_with("op0: <unresolved:Undecl_W> :="),
        "{o:#?}"
    );
    assert!(net(3).contains("<unresolved:Undecl_R>"), "{o:#?}");
    assert!(net(4).contains("<unresolved:Undecl_D>"), "{o:#?}");
    for (c, _) in codes(&f) {
        assert_ne!(c, "graph.write-to-constant", "{:?}", codes(&f));
    }
    // The safety instruction's configuration word stays an enumeration constant.
    assert!(f.stats.enums.contains("MANUAL"), "{:?}", f.stats.enums);
    assert!(!net(5).contains("unresolved"), "{o:#?}");
    assert_eq!(f.stats.enums.len(), 1, "{:?}", f.stats.enums);
}
