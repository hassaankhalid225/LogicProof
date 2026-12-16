//! EP-11 SBOM-style list (FR-068) as a `CycloneDX` 1.6 JSON document (PK-08).
//!
//! Schema: `CycloneDX` 1.6, `http://cyclonedx.org/schema/bom-1.6.schema.json`, copy in
//! `schemas/cyclonedx/1.6/` (from <https://github.com/CycloneDX/specification/tree/1.6/schema>,
//! Apache-2.0, accessed 2026-12-16). The document is validated against that schema in the
//! tests when Python `jsonschema` is available.
//!
//! Scope: only the safety-relevant software components known to LogicProof for this release
//! (the confirmed identification entries and the components the release manager entered). The
//! scope is stated three times so that no reader takes it for a whole-machine SBOM: in
//! `metadata.properties` (`logicproof:scope`), in the description of the machine component,
//! and with `compositions[0].aggregate = "incomplete"`.
//!
//! Deterministic: no `serialNumber` (the schema recommends a unique serial per generation,
//! which would make two generations of the same pack differ; it is optional), `metadata.timestamp`
//! is the release time, component order is the entered order.

use lp_canon::{Object, Value};

use crate::model::{Component, IdentItem, ReleaseDef};

/// The scope statement (EN; the pack's human-readable files carry it in the pack language).
pub const SCOPE: &str = "Scope: only the safety-relevant software of this project that LogicProof knows for this release (the programs, blocks and libraries confirmed in the identification manifest, and the components entered by the release manager). This is not a software bill of materials of the whole machine.";

fn prop(name: &str, value: &str) -> Value {
    let mut o = Object::new();
    o.insert("name", name);
    o.insert("value", value);
    Value::Object(o)
}

fn sha_hash(hex: &str) -> Value {
    let mut h = Object::new();
    h.insert("alg", "SHA-256");
    h.insert("content", hex);
    Value::Array(vec![Value::Object(h)])
}

fn ident_type(kind: &str) -> &'static str {
    match kind {
        "program" => "application",
        "library" => "library",
        "firmware" => "firmware",
        _ => "file",
    }
}

fn component_type(kind: &str) -> &'static str {
    match kind {
        "firmware" => "firmware",
        "library" => "library",
        "device" => "device",
        _ => "application",
    }
}

/// An identification entry with the SHA-256 of its export file (taken from the signed record).
pub struct IdentRow<'a> {
    /// The entry.
    pub item: &'a IdentItem,
    /// SHA-256 of the export file, if the entry names one.
    pub sha256: Option<String>,
}

/// The `CycloneDX` document.
pub fn bom(rel: &ReleaseDef, idents: &[IdentRow<'_>], pack_id: &str, tool: &str) -> Value {
    let mut tool_c = Object::new();
    tool_c.insert("type", "application");
    tool_c.insert("name", "LogicProof");
    tool_c.insert("version", tool);
    let mut tools = Object::new();
    tools.insert("components", Value::Array(vec![Value::Object(tool_c)]));

    let mut manufacturer = Object::new();
    manufacturer.insert("name", rel.manufacturer.as_str());
    let mut machine = Object::new();
    machine.insert("type", "device");
    machine.insert("bom-ref", "machine");
    machine.insert("name", rel.machine_type.as_str());
    machine.insert("version", rel.label.as_str());
    machine.insert("manufacturer", Value::Object(manufacturer));
    machine.insert("description", SCOPE);

    let mut metadata = Object::new();
    metadata.insert("timestamp", rel.released_at.as_str());
    metadata.insert("tools", Value::Object(tools));
    metadata.insert("component", Value::Object(machine));
    metadata.insert(
        "properties",
        Value::Array(vec![
            prop("logicproof:scope", SCOPE),
            prop("logicproof:pack-id", pack_id),
            prop("logicproof:release-id", &rel.release_id),
            prop("logicproof:project", &rel.project_name),
        ]),
    );

    let mut components = Vec::new();
    let mut refs = Vec::new();
    for (i, r) in idents.iter().enumerate() {
        let it = r.item;
        let bref = format!("ident-{}", i + 1);
        let mut c = Object::new();
        c.insert("type", ident_type(&it.kind));
        c.insert("bom-ref", bref.as_str());
        c.insert("name", it.name.as_str());
        c.insert("version", it.version.as_str());
        c.insert(
            "description",
            format!("Safety-relevant {} (identification manifest)", it.kind),
        );
        if let Some(h) = &r.sha256 {
            c.insert("hashes", sha_hash(h));
        }
        let mut props = vec![prop("logicproof:kind", &it.kind)];
        if let Some(s) = &it.signature {
            props.push(prop("logicproof:vendor-signature", s));
            props.push(prop(
                "logicproof:vendor-signature-confirmation",
                "human-confirmed",
            ));
        }
        if let Some(f) = &it.file {
            props.push(prop("logicproof:export-file", f));
        }
        c.insert("properties", Value::Array(props));
        components.push(Value::Object(c));
        refs.push(bref);
    }
    for (i, comp) in rel.components.iter().enumerate() {
        let Component {
            name,
            kind,
            version,
            supplier,
            sha256,
        } = comp;
        let bref = format!("component-{}", i + 1);
        let mut c = Object::new();
        c.insert("type", component_type(kind));
        c.insert("bom-ref", bref.as_str());
        c.insert("name", name.as_str());
        c.insert("version", version.as_str());
        if let Some(s) = supplier {
            let mut o = Object::new();
            o.insert("name", s.as_str());
            c.insert("supplier", Value::Object(o));
        }
        c.insert(
            "description",
            format!("Entered by the release manager ({kind})"),
        );
        if let Some(h) = sha256 {
            c.insert("hashes", sha_hash(h));
        }
        c.insert(
            "properties",
            Value::Array(vec![prop("logicproof:source", "entered")]),
        );
        components.push(Value::Object(c));
        refs.push(bref);
    }

    let mut composition = Object::new();
    composition.insert("aggregate", "incomplete");
    composition.insert(
        "assemblies",
        Value::Array(refs.iter().map(|r| Value::from(r.as_str())).collect()),
    );

    let mut o = Object::new();
    o.insert("bomFormat", "CycloneDX");
    o.insert("specVersion", "1.6");
    o.insert("version", 1_u32);
    o.insert("metadata", Value::Object(metadata));
    o.insert("components", Value::Array(components));
    o.insert(
        "compositions",
        Value::Array(vec![Value::Object(composition)]),
    );
    Value::Object(o)
}
