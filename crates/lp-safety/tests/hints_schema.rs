//! `schemas/hints/logicproof.model-hints-2.schema.json` against the loader
//! (`Hints::parse`, ADR-0054): every file the loader accepts satisfies the schema, every file
//! the schema rejects the loader rejects too (the loader is stricter), and the closed lists
//! (schemas, channels) agree.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::path::PathBuf;

use lp_safety::Hints;
use lp_safety::hints::{AccessChannel, HINTS_SCHEMAS};
use proptest::prelude::*;
use serde_json::{Value, json};

fn schema() -> Value {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../schemas/hints/logicproof.model-hints-2.schema.json");
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

/// A validator for the JSON Schema subset the hints schema uses: `type`, `enum`, `const`,
/// `required`, `properties`, `additionalProperties: false`, `items`, `minLength`, `$ref` to
/// `#/$defs/...`, and `if`/`then`. Returns the first violation.
fn validate(root: &Value, s: &Value, v: &Value, at: &str) -> Result<(), String> {
    if let Some(r) = s.get("$ref").and_then(Value::as_str) {
        let name = r.strip_prefix("#/$defs/").unwrap();
        return validate(root, &root["$defs"][name], v, at);
    }
    if let Some(t) = s.get("type").and_then(Value::as_str) {
        let ok = match t {
            "object" => v.is_object(),
            "array" => v.is_array(),
            "string" => v.is_string(),
            "integer" => v.is_i64() || v.is_u64(),
            "boolean" => v.is_boolean(),
            other => panic!("type {other} not supported"),
        };
        if !ok {
            return Err(format!("{at}: not {t}"));
        }
    }
    if let Some(e) = s.get("enum").and_then(Value::as_array)
        && !e.contains(v)
    {
        return Err(format!("{at}: {v} not in enum"));
    }
    if let Some(c) = s.get("const")
        && c != v
    {
        return Err(format!("{at}: not {c}"));
    }
    if let Some(n) = s.get("minLength").and_then(Value::as_u64)
        && v.as_str().is_some_and(|x| (x.chars().count() as u64) < n)
    {
        return Err(format!("{at}: shorter than {n}"));
    }
    if let Some(o) = v.as_object() {
        for r in s
            .get("required")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if !o.contains_key(r.as_str().unwrap()) {
                return Err(format!("{at}: {r} missing"));
            }
        }
        let props = s.get("properties").and_then(Value::as_object);
        for (k, x) in o {
            match props.and_then(|p| p.get(k)) {
                Some(ps) => validate(root, ps, x, &format!("{at}.{k}"))?,
                None if s.get("additionalProperties") == Some(&Value::Bool(false)) => {
                    return Err(format!("{at}: unknown field {k}"));
                }
                None => {}
            }
        }
    }
    if let (Some(items), Some(a)) = (s.get("items"), v.as_array()) {
        for (i, x) in a.iter().enumerate() {
            validate(root, items, x, &format!("{at}[{i}]"))?;
        }
    }
    if let (Some(cond), Some(then)) = (s.get("if"), s.get("then"))
        && validate(root, cond, v, at).is_ok()
    {
        validate(root, then, v, at)?;
    }
    Ok(())
}

fn check(v: &Value) -> Result<(), String> {
    let root = schema();
    validate(&root, &root, v, "$")
}

#[test]
fn closed_lists_agree_with_the_loader() {
    let root = schema();
    let schemas: Vec<&str> = root["properties"]["schema"]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    assert_eq!(schemas, HINTS_SCHEMAS);
    let channels: Vec<&str> = root["$defs"]["entry"]["properties"]["channel"]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    let rust: Vec<&str> = [
        AccessChannel::Hmi,
        AccessChannel::OpcUa,
        AccessChannel::Communication,
        AccessChannel::Other,
    ]
    .iter()
    .map(|c| c.as_str())
    .collect();
    assert_eq!(channels, rust);
}

#[test]
fn documented_examples_pass_both() {
    let examples = [
        json!({"schema": "logicproof.model-hints/1"}),
        json!({"schema": "logicproof.model-hints/1", "source": "user",
               "tasks": [{"ob": "Cyclic", "kind": "cyclic", "priority": 7},
                         {"ob": "Startup", "kind": "startup", "restart_only": true}],
               "runtime_groups": [{"id": "RTG1", "main_block": "SafetyMain", "calling_ob": "Cyclic"}],
               "f_io": [{"tag": "estop_ch", "direction": "in", "module": "F-DI 8x24VDC", "channel": "0"}],
               "standard_io": ["ack_btn", "lamp"],
               "external_access": {"writable": ["\"HMI_Reset\"", "\"Recipe\".speed_sp"],
                                   "complete": false, "note": "HMI tag list exported 2026-12-01"}}),
        json!({"schema": "logicproof.model-hints/2",
               "external_access": {"writable": ["\"Recipe\".speed_sp"],
                                   "entries": [{"ref": "\"HMI_Reset\"", "channel": "hmi",
                                                "source": "HMI tag list exported 2026-12-01"},
                                               {"ref": "\"Line\".mode", "channel": "opc-ua"},
                                               {"ref": "\"Gw\".cmd", "channel": "other",
                                                "source": "Modbus TCP gateway, config of 2026-11-30"}],
                                   "complete": true}}),
    ];
    for e in examples {
        check(&e).unwrap();
        Hints::parse(&e.to_string()).unwrap();
    }
}

#[test]
fn schema_rejections_are_loader_rejections() {
    let bad = [
        json!({"schema": "logicproof.model-hints/3"}),
        json!({}),
        json!({"schema": "logicproof.model-hints/2", "external_access": {"entries": [{"ref": "a", "channel": "modbus"}]}}),
        json!({"schema": "logicproof.model-hints/2", "external_access": {"entries": [{"ref": "a"}]}}),
        json!({"schema": "logicproof.model-hints/2", "external_access": {"entries": [{"ref": "a", "channel": "other"}]}}),
        json!({"schema": "logicproof.model-hints/2", "external_access": {"entries": [{"ref": "", "channel": "hmi"}]}}),
        json!({"schema": "logicproof.model-hints/2", "external_access": {"entries": [{"ref": "a", "channel": "hmi", "port": 1}]}}),
        json!({"schema": "logicproof.model-hints/2", "external_access": {"readable": ["a"]}}),
        json!({"schema": "logicproof.model-hints/2", "tasks": [{"ob": "A", "kind": "often"}]}),
    ];
    for b in bad {
        assert!(check(&b).is_err(), "schema accepts {b}");
        assert!(Hints::parse(&b.to_string()).is_err(), "loader accepts {b}");
    }
}

fn entry() -> impl Strategy<Value = Value> {
    (
        prop::sample::select(vec!["\"A\"", "\"B\".x", "c", "\"D\".e.f", ""]),
        prop::sample::select(vec!["hmi", "opc-ua", "communication", "other", "can"]),
        prop::option::of(prop::sample::select(vec!["HMI list", "", "gateway"])),
    )
        .prop_map(|(r, c, s)| match s {
            Some(s) => json!({"ref": r, "channel": c, "source": s}),
            None => json!({"ref": r, "channel": c}),
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Whatever the loader accepts, the schema accepts.
    #[test]
    fn loader_accepted_files_satisfy_the_schema(
        v2 in any::<bool>(),
        writable in prop::collection::vec(prop::sample::select(vec!["\"A\"", "w", "\"B\".x", ""]), 0..3),
        entries in prop::collection::vec(entry(), 0..4),
        complete in prop::option::of(any::<bool>()),
    ) {
        let mut x = serde_json::Map::new();
        x.insert("writable".into(), json!(writable));
        x.insert("entries".into(), Value::Array(entries));
        if let Some(c) = complete {
            x.insert("complete".into(), json!(c));
        }
        let schema = if v2 { "logicproof.model-hints/2" } else { "logicproof.model-hints/1" };
        let doc = json!({"schema": schema, "external_access": Value::Object(x)});
        let loaded = Hints::parse(&doc.to_string());
        if loaded.is_ok() {
            prop_assert!(check(&doc).is_ok(), "{} / {:?}", doc, check(&doc));
        }
        if check(&doc).is_err() {
            prop_assert!(loaded.is_err(), "{}", doc);
        }
    }
}
