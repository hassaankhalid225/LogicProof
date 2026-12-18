//! The shipped catalogue: loads, is deterministic, names itself, and resolves names
//! conservatively.
#![allow(clippy::expect_used, reason = "test code")]

use lp_catalog::{
    Catalogue, DepSet, Dialect, EdgeFlag, EntryClass, InstructionSemantics, LowersTo, PinDir,
    Query, Resolution, SideEffect, Treatment, Vendor, WideningReason,
};

const MANIFEST: &str = include_str!("../data/catalogue.json");
const FILES: [(&str, &str); 5] = [
    ("fallback.json", include_str!("../data/fallback.json")),
    ("siemens.json", include_str!("../data/siemens.json")),
    (
        "siemens-fsystem.json",
        include_str!("../data/siemens-fsystem.json"),
    ),
    (
        "st-operators.json",
        include_str!("../data/st-operators.json"),
    ),
    ("rockwell.json", include_str!("../data/rockwell.json")),
];

/// Version and content hash of the shipped catalogue. Any data change changes the hash: bump
/// the version in `data/catalogue.json` (IR-35: a catalogue change is a new catalogue version
/// and a new rule-set version) and update both values here. Cross-checked independently:
/// `sha256(b"LPIR/1\x00catalogue\x00" + canonical_json({schema, version, spec,
/// temps_initialized, entries sorted by id}))` in Python.
const PINNED_VERSION: &str = "2026.12.5";
const PINNED_HASH: &str = "6ffad723713e475f0ff889bcf516171677dbac6a072f48d03a38ea9e3efb9e9a";

fn catalogue() -> &'static Catalogue {
    Catalogue::builtin().expect("builtin catalogue loads")
}

fn look<'a>(c: &'a Catalogue, dialect: Dialect, name: &str) -> lp_catalog::Lookup<'a> {
    c.lookup(&Query::new(dialect, name))
}

#[test]
fn builtin_loads_with_version_and_hash() {
    let c = catalogue();
    assert_eq!(c.version(), PINNED_VERSION);
    assert!(!c.spec().is_empty());
    assert!(
        !c.temps_initialized(),
        "temps initialisation is UNVERIFIED (VB-8)"
    );
    let stamp = c.stamp();
    assert_eq!(stamp.version, PINNED_VERSION);
    assert_eq!(stamp.hash, c.content_hash());
    assert_eq!(
        lp_canon::to_canonical_string(&stamp.to_value()),
        format!(
            r#"{{"hash":"{}","version":"{PINNED_VERSION}"}}"#,
            c.content_hash()
        )
    );
    assert_eq!(
        stamp.to_string(),
        format!("{PINNED_VERSION} sha256:{}", c.content_hash())
    );
}

#[test]
fn content_hash_is_pinned_to_the_version() {
    let c = catalogue();
    assert_eq!(
        (c.version(), c.content_hash().to_hex().as_str()),
        (PINNED_VERSION, PINNED_HASH),
        "catalogue content changed: bump the version in data/catalogue.json and update the pin"
    );
}

#[test]
fn every_file_entry_loads() {
    let c = catalogue();
    let mut total = 0;
    for (name, content) in FILES {
        let v: serde_json::Value = serde_json::from_str(content).expect("json");
        let entries = v["entries"].as_array().expect("entries");
        assert!(!entries.is_empty(), "{name} has no entries");
        for e in entries {
            let id = e["id"].as_str().expect("id");
            assert!(c.entry(id).is_some(), "{name}: {id} not loaded");
        }
        total += entries.len();
    }
    assert_eq!(total, c.entries().len());
    assert_eq!(c.entries().len(), 152);
    assert_eq!(c.entries_by_vendor(Vendor::Siemens).count(), 75);
    assert_eq!(c.entries_by_vendor(Vendor::Rockwell).count(), 56);
    assert_eq!(c.entries_by_vendor(Vendor::Generic).count(), 21);
}

#[test]
fn loading_is_deterministic() {
    let a = Catalogue::from_json(MANIFEST, &FILES).expect("load a");
    let b = Catalogue::from_json(MANIFEST, &FILES).expect("load b");
    assert_eq!(a.content_hash(), b.content_hash());
    assert_eq!(a.content_hash(), catalogue().content_hash());
    assert_eq!(a.entries(), b.entries());
}

/// Formatting, file order, file split and entry order do not change the hash.
#[test]
fn hash_ignores_layout() {
    let mut all = Vec::new();
    for (_, content) in FILES.iter().rev() {
        let v: serde_json::Value = serde_json::from_str(content).expect("json");
        let mut entries = v["entries"].as_array().expect("entries").clone();
        entries.reverse();
        for e in entries {
            let vendor = e["vendor"].as_str().expect("vendor").to_owned();
            all.push((vendor, e));
        }
    }
    let mut files = Vec::new();
    for vendor in ["rockwell", "generic", "siemens"] {
        let entries: Vec<serde_json::Value> = all
            .iter()
            .filter(|(v, _)| v == vendor)
            .map(|(_, e)| e.clone())
            .collect();
        let doc = serde_json::json!({
            "schema": "lp-catalogue-file/1", "vendor": vendor, "entries": entries
        });
        // Compact, not pretty: formatting is not hashed.
        files.push((format!("{vendor}.json"), doc.to_string()));
    }
    let mut manifest: serde_json::Value = serde_json::from_str(MANIFEST).expect("manifest");
    manifest["files"] = serde_json::json!(["rockwell.json", "generic.json", "siemens.json"]);
    let manifest = manifest.to_string();
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(n, c)| (n.as_str(), c.as_str()))
        .collect();
    let re = Catalogue::from_json(&manifest, &refs).expect("relayout loads");
    assert_eq!(re.content_hash(), catalogue().content_hash());
}

/// Any content change (here: one note, or the version) changes the hash.
#[test]
fn hash_covers_content_and_version() {
    let changed_note = FILES[1].1.replacen(
        "L5X `XIC` is entry rockwell.xic.",
        "L5X `XIC` is entry rockwell.xic (edited).",
        1,
    );
    assert_ne!(changed_note, FILES[1].1);
    let mut files = FILES;
    files[1].1 = &changed_note;
    let c = Catalogue::from_json(MANIFEST, &files).expect("loads");
    assert_ne!(c.content_hash(), catalogue().content_hash());

    let bumped = MANIFEST.replacen(PINNED_VERSION, "2027.1.0", 1);
    let c = Catalogue::from_json(&bumped, &FILES).expect("loads");
    assert_eq!(c.version(), "2027.1.0");
    assert_ne!(c.content_hash(), catalogue().content_hash());
}

#[test]
fn unknown_names_resolve_to_the_unknown_entry() {
    let c = catalogue();
    for (dialect, name) in [
        (Dialect::SimaticmlPart, "FOO_BAR"),
        (Dialect::SimaticmlPart, "contact"), // Part names match exactly
        (Dialect::SimaticmlPart, "XOR"),
        (Dialect::SimaticmlPart, "TONR"),
        (Dialect::SystemType, "CTU_BOOL"), // not a documented counter type
        (Dialect::SystemType, "TONR_DINT"),
        (Dialect::L5x, "xic"),
        (Dialect::L5x, "Contact"),
        (Dialect::Sd, "XIC"),
        (Dialect::St, ""),
        (Dialect::SclInstruction, "DEMUX"), // page read, not catalogued (ADR-0058)
        (Dialect::SclInstruction, "_TO_"),
    ] {
        let hit = look(c, dialect, name);
        assert_eq!(hit.resolution, Resolution::Unknown, "{dialect:?} {name}");
        assert!(hit.matched.is_none());
        let e = hit.entry;
        assert_eq!(e.id, "unknown");
        assert_eq!(e.class, EntryClass::Fallback);
        assert_eq!(e.lowers_to, LowersTo::Opaque);
        assert_eq!(e.dependence_of("anything"), DepSet::All);
        assert!(e.is_stateful(), "fresh persistent state (CR-3)");
        assert_eq!(
            e.edge_flag(),
            EdgeFlag::Widened(WideningReason::UnknownInstruction)
        );
    }
    assert_eq!(c.unknown().id, "unknown");
    assert_eq!(c.known_name_unverified().id, "known-name-unverified");
}

#[test]
fn bit_logic_lookups() {
    let c = catalogue();
    let no = look(c, Dialect::SimaticmlPart, "Contact");
    assert_eq!(no.entry.id, "siemens.contact");
    assert_eq!(no.resolution, Resolution::Matched);
    assert!(no.entry.equiv);
    assert_eq!(no.entry.edge_flag(), EdgeFlag::None);

    let nc = c.lookup(&Query::new(Dialect::SimaticmlPart, "Contact").negated(&["operand"]));
    assert_eq!(nc.entry.id, "siemens.contact.negated");
    assert_eq!(nc.absorbed_negations, ["operand".to_owned()]);

    // A negation on another pin is not absorbed: NO contact plus a pin negation.
    let other = c.lookup(&Query::new(Dialect::SimaticmlPart, "Contact").negated(&["in"]));
    assert_eq!(other.entry.id, "siemens.contact");
    assert!(other.absorbed_negations.is_empty());

    assert_eq!(
        look(c, Dialect::Sd, "I_Contact").entry.id,
        "siemens.contact.negated"
    );
    assert_eq!(look(c, Dialect::L5x, "XIC").entry.id, "rockwell.xic");
    assert_eq!(look(c, Dialect::L5x, "OTE").entry.id, "rockwell.ote");
    assert_eq!(
        look(c, Dialect::SimaticmlElement, "Negated").entry.id,
        "siemens.pin-negation"
    );
    assert_eq!(look(c, Dialect::St, "and").entry.id, "st.and");
    assert_eq!(look(c, Dialect::St, "&").entry.id, "st.and");

    let coil = c.entry("siemens.coil").expect("coil");
    assert_eq!(coil.dependence_of("out"), DepSet::Exact(&["in".to_owned()]));
    assert_eq!(coil.catalogue_dir("operand"), Some(PinDir::Out));
    // Unlisted pins and pins without a row are all-to-all (conservative).
    assert_eq!(coil.dependence_of("nonexistent"), DepSet::All);
    let mv = c.entry("siemens.move").expect("move");
    assert_eq!(mv.dependence_of("eno"), DepSet::All);
    assert_eq!(mv.dependence_of("out2"), DepSet::All);
    // Unverified pin names give no catalogue direction (CR-2: wiring decides).
    assert_eq!(mv.catalogue_dir("in"), None);
    assert_eq!(mv.catalogue_dir("en"), Some(PinDir::In));
}

#[test]
fn stateful_and_edge_entries_are_all_to_all() {
    let c = catalogue();
    let ton = look(c, Dialect::SystemType, "ton_time").entry;
    assert_eq!(ton.id, "siemens.ton");
    assert!(ton.timed);
    assert_eq!(ton.lowers_to, LowersTo::Stateful);
    assert_eq!(ton.dependence_of("Q"), DepSet::All);
    assert_eq!(ton.catalogue_dir("pt"), Some(PinDir::In), "V15.1 alias");
    assert_eq!(ton.catalogue_dir("q"), Some(PinDir::Out));
    assert_eq!(
        c.system_type("R_TRIG").map(|e| e.id.as_str()),
        Some("siemens.r_trig")
    );
    // Catalogue 2026.12.3 (holdout2 F-6) added the IEC timer instance family; since 2026.12.4
    // (ADR-0054) the names are documented in the vendor help and the entries are precise.
    for (name, id) in [
        ("TOF_TIME", "siemens.tof.iec-instance"),
        ("TOF_LTIME", "siemens.tof.iec-instance"),
        ("TP_TIME", "siemens.tp.iec-instance"),
        ("TP_LTIME", "siemens.tp.iec-instance"),
        ("TON_LTIME", "siemens.ton.iec-instance"),
    ] {
        assert_eq!(
            c.system_type(name).map(|e| e.id.as_str()),
            Some(id),
            "{name}"
        );
    }
    assert_eq!(
        c.system_type("TONR_TIME").map(|e| e.id.as_str()),
        Some("siemens.tonr")
    );

    let pc = look(c, Dialect::SimaticmlPart, "PContact").entry;
    assert_eq!(pc.treatment, Treatment::Coarse);
    assert_eq!(pc.edge_flag(), EdgeFlag::Coarse("siemens.pcontact"));

    // F_TRIG: E-OBS since catalogue 2026.12.1 (FBD V21 public sample), hence precise.
    let ft = c.system_type("F_TRIG").expect("F_TRIG");
    assert_eq!(ft.id, "siemens.f_trig");
    assert_eq!(ft.treatment, Treatment::Precise);
    assert_eq!(ft.edge_flag(), EdgeFlag::None);
    assert!(ft.pins_observed(), "CLK and Q are observed");
    assert_eq!(ft.catalogue_dir("CLK"), Some(PinDir::In));
    assert_eq!(ft.catalogue_dir("Q"), Some(PinDir::Out));

    for e in c.entries() {
        if e.state
            .iter()
            .any(|s| s.kind == lp_catalog::StateKind::Internal)
        {
            assert_eq!(
                e.dependence,
                lp_catalog::Dependence::AllToAll,
                "{} (CR-1)",
                e.id
            );
        }
    }
}

#[test]
fn f_system_entries_are_conservative() {
    let c = catalogue();
    for name in ["ESTOP1", "FDBACK", "ACK_GL", "ACK_OP", "TWO_H_EN"] {
        let hit = c.lookup(&Query::new(Dialect::SimaticmlPart, name).version(Some("1.6")));
        assert_eq!(hit.resolution, Resolution::Matched, "{name}");
        let e = hit.entry;
        assert!(e.safety_op && e.timed && e.is_stateful(), "{name}");
        assert_eq!(e.lowers_to, LowersTo::Stateful);
        assert_eq!(e.treatment, Treatment::Coarse, "{name}: CR-6 coarse");
        assert_eq!(e.dependence_of("ERROR"), DepSet::All);
        assert_eq!(
            c.system_type(name).map(|x| x.id.as_str()),
            Some(e.id.as_str())
        );
    }
    // Only FDBACK has a pin known from samples.
    assert_eq!(
        c.entry("siemens.fsys.fdback")
            .expect("fdback")
            .catalogue_dir("ERROR"),
        Some(PinDir::Out)
    );
    assert!(
        c.entry("siemens.fsys.estop1")
            .expect("estop1")
            .pins
            .is_empty()
    );
    assert_eq!(
        c.entry("siemens.fsys.ack_gl").expect("ack_gl").side_effects,
        [SideEffect::FioStatusRuntimeGroup]
    );
    assert_eq!(
        c.entry("siemens.fsys.estop1")
            .expect("estop1")
            .versions
            .observed,
        ["1.6".to_owned()]
    );

    for name in ["SFDOOR", "MUTING"] {
        let hit = look(c, Dialect::SimaticmlPart, name);
        assert_eq!(hit.resolution, Resolution::Matched);
        assert_eq!(hit.entry.class, EntryClass::KnownNameUnverified);
        assert_eq!(
            hit.entry.edge_flag(),
            EdgeFlag::Widened(WideningReason::UnverifiedSemantics)
        );
    }

    // Every safety instruction comes from §3.9 or §3.10.
    for e in c.entries().iter().filter(|e| e.safety_op) {
        assert!(matches!(e.spec_ref.as_str(), "§3.9" | "§3.10"), "{}", e.id);
        assert_ne!(e.treatment, Treatment::Precise, "{}", e.id);
    }
    assert_eq!(c.entries().iter().filter(|e| e.safety_op).count(), 13);
}

#[test]
fn pure_functions_and_patterns() {
    let c = catalogue();
    for name in ["INT_TO_REAL", "int_to_real", "DINT_TO_LREAL"] {
        let e = c.pure_function(name).expect(name);
        assert_eq!(e.id, "siemens.convert");
    }
    // ADR-0054: documented standard functions.
    for (name, id) in [
        ("ABS", "siemens.abs"),
        ("sqrt", "siemens.sqrt"),
        ("MIN", "siemens.min"),
        ("MAX", "siemens.max"),
        ("LIMIT", "siemens.limit"),
        ("SEL", "siemens.sel"),
    ] {
        assert_eq!(
            c.pure_function(name).map(|e| e.id.as_str()),
            Some(id),
            "{name}"
        );
    }
    // ADR-0058: SQR and MUX from the vendor SCL pages (MUX only with a non-negative K: lp-lower).
    for (name, id) in [("SQR", "siemens.sqr"), ("mux", "siemens.mux")] {
        assert_eq!(
            c.pure_function(name).map(|e| e.id.as_str()),
            Some(id),
            "{name}"
        );
    }
    assert!(
        c.pure_function("DEMUX").is_none(),
        "read, not catalogued: unknown"
    );
    assert!(c.pure_function("TON").is_none());
}

/// ADR-0054: entries upgraded or added from vendor help pages carry the documented levels,
/// a URL source, and the conservative all-to-all dependence of stateful entries.
#[test]
fn vendor_documented_entries() {
    let c = catalogue();
    let cases = [
        ("CTU_INT", "siemens.ctu"),
        ("CTU_ULINT", "siemens.ctu"),
        ("CTD_DINT", "siemens.ctd"),
        ("CTUD_INT", "siemens.ctud"),
        ("IEC_COUNTER", "siemens.iec-counter"),
        ("IEC_ULCOUNTER", "siemens.iec-counter"),
        ("IEC_TIMER", "siemens.iec-timer"),
        ("IEC_LTIMER", "siemens.iec-timer"),
        ("TONR_TIME", "siemens.tonr"),
        ("TONR_LTIME", "siemens.tonr"),
        ("TOF_TIME", "siemens.tof.iec-instance"),
    ];
    for (name, id) in cases {
        let e = c.system_type(name).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(e.id, id, "{name}");
        assert_eq!(e.treatment, Treatment::Precise, "{name}");
        assert_eq!(
            e.dependence,
            lp_catalog::Dependence::AllToAll,
            "{name}: CR-1"
        );
        assert!(
            e.sources.iter().any(|s| s.url.is_some()),
            "{name}: URL source"
        );
        assert!(e.pins_observed(), "{name}: pins documented");
    }
    let ctud = c.entry("siemens.ctud").expect("ctud");
    for (pin, dir) in [
        ("CU", PinDir::In),
        ("CD", PinDir::In),
        ("R", PinDir::In),
        ("LD", PinDir::In),
        ("PV", PinDir::In),
        ("QU", PinDir::Out),
        ("QD", PinDir::Out),
        ("CV", PinDir::Out),
    ] {
        assert_eq!(ctud.catalogue_dir(pin), Some(dir), "CTUD {pin}");
    }
    assert!(
        c.entry("siemens.ctd-ctud").is_none(),
        "replaced by ctd and ctud"
    );
    assert!(c.entry("siemens.tonr").is_some_and(|e| e.timed));
    assert!(c.entry("siemens.ctud").is_some_and(|e| !e.timed));
    // SR / RS: dominance documented (VB-2, FBD page).
    let sr = c.entry("siemens.sr").expect("sr");
    assert_eq!(sr.dominance, Some(lp_catalog::Dominance::Reset));
    let rs = c.entry("siemens.rs").expect("rs");
    assert_eq!(rs.dominance, Some(lp_catalog::Dominance::Set));
}

/// ADR-0058: the SCL standard functions document `EN`/`ENO` (vendor LAD page of the same
/// instruction, a URL source); `ENO` depends on `EN` and every input, the function value does
/// not depend on `EN` in the catalogue row (lp-lower keeps a named `EN :=` as an argument).
#[test]
fn standard_functions_document_en_and_eno() {
    let c = catalogue();
    for (id, inputs) in [
        ("siemens.abs", &["argument"][..]),
        ("siemens.sqrt", &["argument"][..]),
        ("siemens.sqr", &["argument"][..]),
        ("siemens.min", &["IN"][..]),
        ("siemens.max", &["IN"][..]),
        ("siemens.limit", &["IN", "MN", "MX"][..]),
        ("siemens.sel", &["G", "IN0", "IN1"][..]),
        ("siemens.mux", &["IN", "INELSE", "K"][..]),
    ] {
        let e = c.entry(id).unwrap_or_else(|| panic!("{id}"));
        assert_eq!(e.lowers_to, LowersTo::PureCall, "{id}");
        assert_eq!(e.catalogue_dir("ENO"), Some(PinDir::Out), "{id}");
        assert_eq!(e.catalogue_dir("EN"), Some(PinDir::In), "{id}");
        let mut want: Vec<String> = inputs.iter().map(|s| (*s).to_owned()).collect();
        want.push("EN".to_owned());
        want.sort();
        assert_eq!(e.dependence_of("ENO"), DepSet::Exact(&want), "{id}");
        let ins: Vec<String> = inputs.iter().map(|s| (*s).to_owned()).collect();
        assert_eq!(e.dependence_of("result"), DepSet::Exact(&ins), "{id}");
        assert!(
            e.sources.iter().any(|s| s
                .url
                .as_deref()
                .is_some_and(|u| u.contains("/lad-s7-1200-s7-1500/"))),
            "{id}: ENO from the LAD page"
        );
        assert!(
            e.sources.iter().any(|s| s
                .url
                .as_deref()
                .is_some_and(|u| u.contains("/scl-s7-1200-s7-1500/"))),
            "{id}: name and parameters from the SCL page"
        );
    }
}

/// ADR-0054: a documented level without a URL source is rejected (fail closed).
#[test]
fn documented_level_needs_a_url_source() {
    let content = FILES
        .iter()
        .find(|(n, _)| *n == "siemens.json")
        .expect("siemens file")
        .1;
    let mut v: serde_json::Value = serde_json::from_str(content).expect("json");
    let abs = v["entries"]
        .as_array_mut()
        .expect("entries")
        .iter_mut()
        .find(|e| e["id"] == "siemens.abs")
        .expect("siemens.abs");
    abs["sources"] = serde_json::json!([
        {"doc": "docs/research/08-format-samples.md", "section": "§1.3"}
    ]);
    let broken = serde_json::to_string(&v).expect("json");
    let mut files = FILES;
    for f in &mut files {
        if f.0 == "siemens.json" {
            f.1 = &broken;
        }
    }
    let e = Catalogue::from_json(MANIFEST, &files).expect_err("must fail");
    assert!(e.to_string().contains("ADR-0054"), "{e}");
}

#[test]
fn trait_object_works() {
    let c: &dyn InstructionSemantics = catalogue();
    assert_eq!(c.stamp(), catalogue().stamp());
    assert_eq!(
        c.resolve(&Query::new(Dialect::L5x, "NOPE")).resolution,
        Resolution::Unknown
    );
    assert!(c.entry_by_id("siemens.sr").is_some());
}

#[test]
fn every_entry_has_sources_and_a_spec_section() {
    for e in catalogue().entries() {
        assert!(!e.sources.is_empty(), "{}", e.id);
        assert!(e.spec_ref.starts_with("§3."), "{}", e.id);
    }
}
