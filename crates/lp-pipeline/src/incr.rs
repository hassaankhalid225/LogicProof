//! Keys of the cached analysis queries (`lp-incr`, ADR-0042; `crates/lp-incr/DESIGN_NOTES.md`
//! IN-09).
//!
//! [`key`] starts every key with **all** versions that shape an analysis result: the build
//! (SHA-256 of the running executable), the product version, the analysis/lowering version and
//! the other IR-35 versions (`SnapshotMeta`), the catalogue version and content hash, the
//! safety rule set id, version and content hash, and the result schemas. Callers add the
//! inputs: [`inventory_hash`] of each walked folder (every file read, by path and SHA-256,
//! every skipped entry, the limits and the walk diagnostics) and the SHA-256 of every side
//! file and option. A cached answer is therefore reused only for the same input bytes, the
//! same options and the same tool; anything else is a miss.
//!
//! Nothing here reads files or the clock: the build id is passed in by the caller.

use lp_canon::{Sha256Digest, Value, sha256, to_canonical_bytes};
use lp_incr::KeyBuilder;
use lp_intake::Inventory;

use crate::{PipelineError, TOOL_VERSION, catalogue};

/// Version of the cache layout of this crate's callers (bump when a query's record layout
/// changes; old entries then never match).
pub const CACHE_FORMAT: &str = "lp-pipeline-incr/1";

/// A key builder for `query` with every version that shapes an analysis result.
///
/// # Errors
/// The built-in catalogue or rule set does not load (an internal error).
pub fn key(query: &str, build_id: &Sha256Digest) -> Result<KeyBuilder, PipelineError> {
    let cat = catalogue()?;
    let rules = lp_rules::RuleSet::builtin().map_err(PipelineError::new)?;
    let tv = lp_ir::ToolVersions::current(cat.version(), lp_intake::ingest::ATTR_TABLE_VERSION);
    let mut components = lp_canon::Object::new();
    for (k, v) in &tv.components {
        components.insert(k.as_str(), v.as_str());
    }
    Ok(KeyBuilder::new(query)
        .version("cache_format", CACHE_FORMAT)
        .version("build", build_id.to_hex())
        .version("tool", TOOL_VERSION)
        .version("analysis", tv.analysis.as_str())
        .version("lpir_schema", tv.lpir_schema.as_str())
        .version("canon", tv.canon.as_str())
        .version("hash_alg", tv.hash_alg.as_str())
        .version("attr_table", tv.attr_table.as_str())
        .version("components", Value::Object(components))
        .version("catalogue", cat.version())
        .version("catalogue_hash", cat.content_hash().to_hex())
        .version("rule_set", rules.id.as_str())
        .version("rule_set_version", rules.version.as_str())
        .version("rule_set_hash", rules.content_hash.to_hex())
        .version("diff_schema", lp_diff::SCHEMA)
        .version("impact_schema", lp_impact::SCHEMA)
        .version("trace_schema", lp_impact::trace::TRACE_SCHEMA))
}

/// SHA-256 of the canonical inventory of a walked folder: the input hash of a folder.
pub fn inventory_hash(inventory: &Inventory) -> Sha256Digest {
    sha256(&to_canonical_bytes(&inventory.to_value()))
}

/// The input value of an optional side file: its SHA-256, or `null`.
pub fn file_input(bytes: Option<&[u8]>) -> Value {
    bytes.map_or(Value::Null, |b| Value::from(sha256(b).to_hex()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walked(text: &str) -> Inventory {
        let mut m = lp_intake::MemSource::new();
        m.file("main.scl", text.as_bytes().to_vec());
        crate::walk(&m)
    }

    #[test]
    fn the_key_names_every_version() {
        let id = sha256(b"build");
        let k = key("t.q/1", &id)
            .unwrap()
            .input("x", 1_u32)
            .build()
            .unwrap();
        let doc = String::from_utf8(k.document().to_vec()).unwrap();
        for needle in [
            format!("\"analysis\":\"{}\"", lp_ir::ANALYSIS_VERSION),
            format!("\"build\":\"{}\"", id.to_hex()),
            format!("\"tool\":\"{TOOL_VERSION}\""),
            format!("\"cache_format\":\"{CACHE_FORMAT}\""),
            "\"canon\":".to_owned(),
            "\"catalogue_hash\":".to_owned(),
            "\"rule_set_hash\":".to_owned(),
            "\"impact_schema\":".to_owned(),
        ] {
            assert!(doc.contains(&needle), "{needle} not in {doc}");
        }
        // Another build never shares a key.
        let other = key("t.q/1", &sha256(b"other build"))
            .unwrap()
            .input("x", 1_u32)
            .build()
            .unwrap();
        assert_ne!(k.id(), other.id());
    }

    #[test]
    fn the_inventory_hash_follows_every_byte() {
        let a = walked("A");
        assert_eq!(inventory_hash(&a), inventory_hash(&walked("A")));
        assert_ne!(inventory_hash(&a), inventory_hash(&walked("B")));
        let mut m = lp_intake::MemSource::new();
        m.file("other.scl", b"A".to_vec());
        assert_ne!(inventory_hash(&a), inventory_hash(&crate::walk(&m)));
        assert_eq!(file_input(None), Value::Null);
        assert_eq!(file_input(Some(b"x")), Value::from(sha256(b"x").to_hex()));
    }

    #[test]
    fn walk_then_link_is_ingest() {
        let src = "ORGANIZATION_BLOCK \"Main\"\nVAR_TEMP t : Bool; END_VAR\nBEGIN\n  #t := TRUE;\nEND_ORGANIZATION_BLOCK\n";
        let mut m = lp_intake::MemSource::new();
        m.file("main.scl", src.as_bytes().to_vec());
        let hints = lp_safety::Hints::none();
        let a = crate::ingest(&m, &hints);
        let b = crate::ingest_inventory(crate::walk(&m), &hints);
        assert_eq!(a.to_json(true).unwrap(), b.to_json(true).unwrap());
    }
}
