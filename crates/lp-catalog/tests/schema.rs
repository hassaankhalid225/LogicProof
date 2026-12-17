//! Bad catalogue files are rejected (fail closed). Each test mutates a minimal valid catalogue
//! in one way and expects a specific error.
#![allow(clippy::panic, reason = "test code")]

use lp_catalog::{Catalogue, CatalogueError, Dialect, MAX_FILE_BYTES, Query, Resolution};
use serde_json::{Value, json};

fn manifest() -> Value {
    json!({
        "schema": "lp-catalogue/1",
        "version": "2026.12.0",
        "spec": "test",
        "temps_initialized": false,
        "files": ["a.json"]
    })
}

fn fallback(id: &str, class: &str) -> Value {
    json!({
        "id": id, "title": "Fallback", "vendor": "generic", "class": class, "spec_ref": "§3.12",
        "names": [], "pins": [], "state": [{"name": "fresh", "kind": "internal", "status": "observed"}],
        "timed": false, "dependence": "all-to-all",
        "semantics": {"named": {"kind": "unknown", "description": "Unknown."}},
        "lowers_to": "opaque", "equiv": false, "safety_op": false, "treatment": "widened",
        "sources": [{"doc": "docs/x.md", "section": "§1"}]
    })
}

fn contact() -> Value {
    json!({
        "id": "test.contact", "title": "NO contact", "vendor": "generic", "class": "operator",
        "spec_ref": "§3.1",
        "names": [{"dialect": "st", "name": "CONTACT", "status": "observed"}],
        "pins": [
            {"name": "in", "dir": "power-in", "status": "observed"},
            {"name": "operand", "dir": "in", "status": "observed"},
            {"name": "out", "dir": "power-out", "status": "observed"}
        ],
        "timed": false,
        "dependence": {"exact": [{"out": "out", "from": ["in", "operand"]}]},
        "semantics": {"formulas": [{"target": "out", "value": {"and": [{"pin": "in"}, {"pin": "operand"}]}}]},
        "lowers_to": "expression", "equiv": true, "safety_op": false,
        "encoding_status": "E-OBS", "semantics_status": "S-RES", "treatment": "precise",
        "sources": [{"url": "https://example.invalid/doc", "accessed": "2026-12-15"}]
    })
}

fn file(entries: &[Value]) -> Value {
    json!({"schema": "lp-catalogue-file/1", "vendor": "generic", "entries": entries})
}

fn valid_file() -> Value {
    file(&[
        fallback("unknown", "fallback"),
        fallback("known-name-unverified", "known-name-unverified"),
        contact(),
    ])
}

fn load(manifest: &Value, file: &Value) -> Result<Catalogue, CatalogueError> {
    Catalogue::from_json(&manifest.to_string(), &[("a.json", &file.to_string())])
}

/// Applies `f` to the test entry and expects an error whose text contains `needle`.
fn reject_entry(f: impl FnOnce(&mut Value), needle: &str) {
    let mut file = valid_file();
    f(&mut file["entries"][2]);
    expect_err(load(&manifest(), &file), needle);
}

fn expect_err(r: Result<Catalogue, CatalogueError>, needle: &str) {
    match r {
        Ok(_) => panic!("accepted; expected an error containing {needle:?}"),
        Err(e) => {
            let text = e.to_string();
            assert!(text.contains(needle), "error {text:?} lacks {needle:?}");
        }
    }
}

#[test]
fn minimal_catalogue_loads() {
    let c = load(&manifest(), &valid_file()).expect("valid");
    assert_eq!(c.version(), "2026.12.0");
    assert_eq!(c.entries().len(), 3);
    assert_eq!(
        c.lookup(&Query::new(Dialect::St, "contact")).entry.id,
        "test.contact"
    );
}

#[test]
fn manifest_errors() {
    let file = valid_file();
    let mut m = manifest();
    m["extra"] = json!(1);
    expect_err(load(&m, &file), "unknown field `extra`");

    let mut m = manifest();
    m["schema"] = json!("lp-catalogue/2");
    expect_err(load(&m, &file), "schema");

    for bad in ["2026.12", "2026.13.0", "2026.12.0-draft", "v1", ""] {
        let mut m = manifest();
        m["version"] = json!(bad);
        expect_err(load(&m, &file), "is not YYYY.M.PATCH");
    }

    let mut m = manifest();
    m.as_object_mut()
        .expect("object")
        .remove("temps_initialized");
    expect_err(load(&m, &file), "missing field `temps_initialized`");

    let mut m = manifest();
    m["temps_initialized"] = json!(1.5);
    expect_err(load(&m, &file), "invalid type");
}

#[test]
fn file_set_errors() {
    let file = valid_file().to_string();
    let m = manifest().to_string();
    expect_err(Catalogue::from_json(&m, &[]), "were supplied");
    expect_err(
        Catalogue::from_json(&m, &[("a.json", &file), ("b.json", &file)]),
        "were supplied",
    );
    expect_err(
        Catalogue::from_json(&m, &[("a.json", &file), ("a.json", &file)]),
        "supplied twice",
    );
    let mut two = manifest();
    two["files"] = json!(["a.json", "a.json"]);
    expect_err(
        Catalogue::from_json(&two.to_string(), &[("a.json", &file)]),
        "duplicate file name",
    );
    let mut f = valid_file();
    f["schema"] = json!("lp-catalogue-file/0");
    expect_err(load(&manifest(), &f), "schema");
    let mut f = valid_file();
    f["vendor"] = json!("siemens");
    expect_err(load(&manifest(), &f), "vendor generic in a siemens file");
}

#[test]
fn syntax_errors() {
    let m = manifest().to_string();
    // Duplicate field (serde_json alone would keep the last value).
    let dup =
        valid_file()
            .to_string()
            .replacen(r#""timed":false"#, r#""timed":false,"timed":true"#, 1);
    expect_err(
        Catalogue::from_json(&m, &[("a.json", &dup)]),
        "duplicate field `timed`",
    );
    // Trailing data.
    let trailing = format!("{} {{}}", valid_file());
    expect_err(
        Catalogue::from_json(&m, &[("a.json", &trailing)]),
        "trailing",
    );
    // Not JSON.
    expect_err(Catalogue::from_json(&m, &[("a.json", "{")]), "a.json");
    // Too large.
    let big = " ".repeat(MAX_FILE_BYTES + 1);
    expect_err(
        Catalogue::from_json(&m, &[("a.json", &big)]),
        "exceeds the limit",
    );
}

#[test]
fn unknown_fields_and_values_are_errors() {
    reject_entry(|e| e["colour"] = json!("red"), "unknown field `colour`");
    reject_entry(
        |e| e["pins"][0]["width"] = json!(1),
        "unknown field `width`",
    );
    reject_entry(
        |e| e["names"][0]["case"] = json!("x"),
        "unknown field `case`",
    );
    reject_entry(
        |e| e["sources"][0]["note"] = json!("x"),
        "unknown field `note`",
    );
    reject_entry(
        |e| e["names"][0]["dialect"] = json!("plcopen"),
        "unknown variant `plcopen`",
    );
    reject_entry(
        |e| e["encoding_status"] = json!("E-VER"),
        "unknown variant `E-VER`",
    );
    reject_entry(
        |e| e["semantics_status"] = json!("S-VER"),
        "unknown variant `S-VER`",
    );
    reject_entry(
        |e| e["treatment"] = json!("exact"),
        "unknown variant `exact`",
    );
    reject_entry(
        |e| e["semantics"]["formulas"][0]["value"] = json!({"nand": []}),
        "unknown variant `nand`",
    );
    reject_entry(
        |e| e["semantics"] = json!({"named": {"kind": "magic", "description": "x"}}),
        "unknown variant `magic`",
    );
    reject_entry(
        |e| e["dependence"] = json!("some"),
        "unknown variant `some`",
    );
    reject_entry(
        |e| {
            e.as_object_mut().expect("object").remove("sources");
        },
        "missing field `sources`",
    );
}

#[test]
fn identity_and_name_errors() {
    reject_entry(|e| e["id"] = json!("Test.Contact"), "id must be");
    reject_entry(|e| e["id"] = json!("unknown"), "duplicate id");
    reject_entry(|e| e["title"] = json!(" x"), "title");
    reject_entry(|e| e["spec_ref"] = json!("§2"), "spec_ref");
    reject_entry(
        |e| e["names"][0]["dialect"] = json!("l5x"),
        "dialect l5x not allowed",
    );
    reject_entry(
        |e| e["names"][0]["name"] = json!(""),
        "empty or untrimmed name",
    );
    reject_entry(
        |e| e["names"][0]["pattern"] = json!("conversion"),
        "exactly one of `name` and `pattern`",
    );
    reject_entry(|e| e["names"][0]["negated"] = json!(["nope"]), "`negated`");
    reject_entry(
        |e| {
            e["names"] = json!([
                {"dialect": "st", "name": "CONTACT", "status": "observed"},
                {"dialect": "st", "name": "contact", "status": "observed"}
            ]);
        },
        "duplicate name",
    );
    reject_entry(|e| e["names"] = json!([]), "without names must be widened");
}

#[test]
fn duplicate_name_across_entries() {
    let mut other = contact();
    other["id"] = json!("test.contact2");
    let f = file(&[
        fallback("unknown", "fallback"),
        fallback("known-name-unverified", "known-name-unverified"),
        contact(),
        other,
    ]);
    expect_err(load(&manifest(), &f), "also used by");
}

#[test]
fn required_fallbacks() {
    let f = file(&[
        fallback("known-name-unverified", "known-name-unverified"),
        contact(),
    ]);
    expect_err(load(&manifest(), &f), "required entry `unknown` is missing");
    let f = file(&[fallback("unknown", "fallback"), contact()]);
    expect_err(
        load(&manifest(), &f),
        "required entry `known-name-unverified` is missing",
    );
    let mut weak = fallback("unknown", "fallback");
    weak["state"] = json!([]);
    let f = file(&[
        weak,
        fallback("known-name-unverified", "known-name-unverified"),
    ]);
    expect_err(load(&manifest(), &f), "fresh internal state (CR-3)");
    let mut precise = fallback("unknown", "fallback");
    precise["treatment"] = json!("precise");
    let f = file(&[
        precise,
        fallback("known-name-unverified", "known-name-unverified"),
    ]);
    expect_err(load(&manifest(), &f), "CR-6");
}

#[test]
fn pin_and_dependence_errors() {
    reject_entry(
        |e| e["pins"][1]["name"] = json!("IN"),
        "used twice (case-insensitive)",
    );
    reject_entry(|e| e["pins"][1]["aliases"] = json!(["out"]), "ambiguous");
    reject_entry(
        |e| e["dependence"]["exact"][0]["from"] = json!(["in", "nope"]),
        "dependence source \"nope\"",
    );
    reject_entry(
        |e| e["dependence"]["exact"][0]["from"] = json!(["operand", "in"]),
        "sorted and unique",
    );
    reject_entry(
        |e| e["dependence"]["exact"][0]["from"] = json!(["$clock", "in", "operand"]),
        "clock of a timed entry",
    );
    reject_entry(
        |e| e["dependence"]["exact"][0]["out"] = json!("operand"),
        "not a written pin or state",
    );
    reject_entry(
        |e| e["dependence"]["exact"][0]["from"] = json!(["in"]),
        "which its dependence row omits",
    );
    // CR-1: internal state forces all-to-all.
    reject_entry(
        |e| e["state"] = json!([{"name": "mem", "kind": "internal", "status": "observed"}]),
        "CR-1",
    );
    reject_entry(
        |e| e["state"] = json!([{"name": "operand", "kind": "operand", "status": "observed"}]),
        "must be a written pin",
    );
}

#[test]
fn formula_errors() {
    reject_entry(
        |e| e["semantics"]["formulas"][0]["value"] = json!({"pin": "ghost"}),
        "\"ghost\"",
    );
    reject_entry(
        |e| e["semantics"]["formulas"][0]["value"] = json!({"group": "in"}),
        "is not declared",
    );
    reject_entry(
        |e| {
            e["pins"][0]["variadic"] = json!(true);
            e["semantics"]["formulas"][0]["value"] = json!({"not": {"group": "in"}});
        },
        "outside an n-ary operator",
    );
    reject_entry(
        |e| e["semantics"]["formulas"][0]["value"] = json!({"and": []}),
        "without operands",
    );
    reject_entry(
        |e| {
            e["equiv"] = json!(false);
            e["semantics"]["formulas"][0]["value"] = json!({"sub": [{"pin": "in"}]});
        },
        "exactly two operands",
    );
    reject_entry(
        |e| e["semantics"]["formulas"] = json!([]),
        "empty formula list",
    );
    reject_entry(
        |e| e["semantics"]["formulas"][0]["target"] = json!("in"),
        "formula target",
    );
}

#[test]
fn status_rule_errors() {
    // Formulas only for S-RES; S-UNV never precise or equiv.
    reject_entry(|e| e["semantics_status"] = json!("S-UNV"), "S-RES");
    reject_entry(
        |e| {
            e["semantics_status"] = json!("S-UNV");
            e["equiv"] = json!(false);
            e["semantics"] = json!({"named": {"kind": "unknown", "description": "x"}});
        },
        "CR-6: an S-UNV entry cannot be precise",
    );
    // CR-4: equiv needs Boolean formulas and E-OBS (operators exempt from E-OBS only).
    reject_entry(
        |e| {
            e["class"] = json!("instruction");
            e["encoding_status"] = json!("E-3P");
            e["treatment"] = json!("widened");
        },
        "CR-4",
    );
    reject_entry(
        |e| {
            e["semantics"]["formulas"][0]["value"] =
                json!({"cmp": {"op": "eq", "lhs": {"pin": "in"}, "rhs": {"pin": "operand"}}});
        },
        "CR-4",
    );
    // CR-6: an instruction whose encoding is not observed is widened.
    reject_entry(
        |e| {
            e["class"] = json!("instruction");
            e["encoding_status"] = json!("E-UNV");
            e["equiv"] = json!(false);
        },
        "must be widened",
    );
    reject_entry(
        |e| e["safety_op"] = json!(true),
        "safety instructions are timed",
    );
    reject_entry(|e| e["lowers_to"] = json!("edge"), "`edge` is required");
    reject_entry(|e| e["dominance"] = json!("set"), "`dominance` is required");
    reject_entry(
        |e| e["lowers_to"] = json!("stateful"),
        "internal (instance) state",
    );
}

#[test]
fn source_errors() {
    for bad in [
        json!([]),
        json!([{"doc": "docs/x.md"}]),
        json!([{"url": "https://example.invalid/"}]),
        json!([{"url": "http://example.invalid/", "accessed": "2026-12-15"}]),
        json!([{"url": "https://example.invalid/", "accessed": "2026-13-15"}]),
        json!([{"url": "https://example.invalid/", "accessed": "15.12.2026"}]),
        json!([{}]),
    ] {
        reject_entry(|e| e["sources"] = bad, "source");
    }
}

#[test]
fn version_applicability() {
    let mut file = valid_file();
    file["entries"][2]["versions"] = json!({"applies": ["1.5"], "observed": ["1.5"]});
    let c = load(&manifest(), &file).expect("valid");
    let q = Query::new(Dialect::St, "CONTACT");
    let hit = c.lookup(&q.version(Some("1.5")));
    assert_eq!(hit.resolution, Resolution::Matched);
    assert_eq!(hit.entry.id, "test.contact");
    for v in [Some("1.6"), None] {
        let hit = c.lookup(&q.version(v));
        assert_eq!(hit.resolution, Resolution::VersionNotCovered);
        assert_eq!(hit.entry.id, "known-name-unverified");
        assert_eq!(hit.matched.map(|e| e.id.as_str()), Some("test.contact"));
    }
    let mut file = valid_file();
    file["entries"][2]["versions"] = json!({"applies": []});
    expect_err(load(&manifest(), &file), "versions.applies");
}

/// ADR-0054: the vendor-documented levels load with a URL source and are rejected without one.
#[test]
fn vendor_documented_levels_need_a_url_source() {
    let mut file = valid_file();
    file["entries"][2]["encoding_status"] = json!("E-VEN");
    file["entries"][2]["semantics_status"] = json!("S-VEN");
    file["entries"][2]["names"][0]["status"] = json!("documented");
    file["entries"][2]["pins"][0]["status"] = json!("documented");
    assert!(
        load(&manifest(), &file).is_ok(),
        "E-VEN/S-VEN with a URL source"
    );
    for (field, value) in [
        ("encoding_status", json!("E-VEN")),
        ("semantics_status", json!("S-VEN")),
    ] {
        reject_entry(
            |e| {
                e[field] = value;
                e["sources"] =
                    json!([{"doc": "docs/research/08-format-samples.md", "section": "§1.2"}]);
            },
            "ADR-0054",
        );
    }
    reject_entry(
        |e| {
            e["names"][0]["status"] = json!("documented");
            e["sources"] =
                json!([{"doc": "docs/research/08-format-samples.md", "section": "§1.2"}]);
        },
        "ADR-0054",
    );
}
