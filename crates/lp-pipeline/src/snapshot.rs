//! Metadata of a derived snapshot, for a store that keeps derived snapshots and reuses them
//! (`IR_SPEC` IR-35; ADR-0036). A derived snapshot (model, `unit.sem`, `project.sem`) depends on
//! the input files **and** on the tool that derived it: a lowering change can change
//! `unit.sem` for the same files. The metadata therefore records the snapshot id together
//! with every version that shapes the derived form, including the analysis/lowering version
//! (`lp_ir::ANALYSIS_VERSION`), and [`SnapshotMeta::reuse`] says *rebuild* whenever one of
//! them differs from the running tool.
//!
//! Status (2026-12-16): no component persists derived snapshots yet. `lp-server` stores
//! snapshot ids and `lp-analyzer` re-derives both versions for every job, so nothing can
//! reuse a stale derivation today. This is the check a future store (`lp-cas`, `lp-incr`)
//! must call before reusing one.

use lp_canon::{Object, Sha256Digest, Value};
use lp_intake::Ingested;
use lp_ir::ToolVersions;

use crate::PipelineError;

/// `schema` of the snapshot metadata document.
pub const SNAPSHOT_META_SCHEMA: &str = "logicproof.snapshot-meta/1";

/// What a store keeps next to a derived snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotMeta {
    /// The `snapshot` hash over the input files.
    pub snapshot_id: Sha256Digest,
    /// `project.sem` of the derived project.
    pub project_sem: Sha256Digest,
    /// The versions that derived it (IR-35, with `analysis`).
    pub tool_versions: ToolVersions,
}

/// Whether a stored derivation may be reused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reuse {
    /// Same inputs, same tool versions: the stored derivation is what this tool would derive.
    Reuse,
    /// Derive again; the reasons say what differs.
    Rebuild(Vec<String>),
}

impl SnapshotMeta {
    /// The metadata of an ingested version.
    ///
    /// # Errors
    /// The version has no snapshot id, or `project.sem` cannot be computed.
    pub fn of(i: &Ingested) -> Result<Self, PipelineError> {
        Ok(Self {
            snapshot_id: i.inventory.snapshot_id.ok_or_else(|| {
                PipelineError::new(
                    "a folder has no snapshot id (see `logicproof inventory`)".to_owned(),
                )
            })?,
            project_sem: i.project_sem().map_err(PipelineError::new)?,
            tool_versions: i.tool_versions.clone(),
        })
    }

    /// Canonical JSON form.
    pub fn to_value(&self) -> Value {
        let t = &self.tool_versions;
        let mut v = Object::new();
        for (k, x) in [
            ("lpir_schema", &t.lpir_schema),
            ("canon", &t.canon),
            ("catalogue", &t.catalogue),
            ("attr_table", &t.attr_table),
            ("hash_alg", &t.hash_alg),
            ("analysis", &t.analysis),
        ] {
            v.insert(k, x.as_str());
        }
        let mut c = Object::new();
        for (k, x) in &t.components {
            c.insert(k.as_str(), x.as_str());
        }
        v.insert("components", Value::Object(c));
        let mut o = Object::new();
        o.insert("schema", SNAPSHOT_META_SCHEMA);
        o.insert("snapshot_id", self.snapshot_id.to_hex());
        o.insert("project_sem", self.project_sem.to_hex());
        o.insert("tool_versions", Value::Object(v));
        Value::Object(o)
    }

    /// Reads the canonical form back (strict: every member, no other).
    ///
    /// # Errors
    /// A message naming the problem.
    pub fn parse(v: &Value) -> Result<Self, String> {
        let obj = |v: &Value, ctx: &str| match v {
            Value::Object(o) => Ok(o.clone()),
            _ => Err(format!("{ctx}: not an object")),
        };
        let s = |o: &Object, k: &str, ctx: &str| match o.get(k) {
            Some(Value::String(x)) => Ok(x.clone()),
            _ => Err(format!("{ctx}.{k}: missing or not a string")),
        };
        let only = |o: &Object, keys: &[&str], ctx: &str| match o
            .iter()
            .find(|(k, _)| !keys.contains(k))
        {
            Some((k, _)) => Err(format!("{ctx}.{k}: unknown member")),
            None => Ok(()),
        };
        let o = obj(v, "snapshot-meta")?;
        only(
            &o,
            &["schema", "snapshot_id", "project_sem", "tool_versions"],
            "snapshot-meta",
        )?;
        let schema = s(&o, "schema", "snapshot-meta")?;
        if schema != SNAPSHOT_META_SCHEMA {
            return Err(format!(
                "snapshot-meta.schema {schema:?}, expected {SNAPSHOT_META_SCHEMA:?}"
            ));
        }
        let digest = |k: &str| {
            s(&o, k, "snapshot-meta")?
                .parse::<Sha256Digest>()
                .map_err(|_| format!("snapshot-meta.{k}: not a SHA-256 hex digest"))
        };
        let tv = obj(
            o.get("tool_versions")
                .ok_or("snapshot-meta.tool_versions: missing")?,
            "snapshot-meta.tool_versions",
        )?;
        let ctx = "snapshot-meta.tool_versions";
        only(
            &tv,
            &[
                "lpir_schema",
                "canon",
                "catalogue",
                "attr_table",
                "hash_alg",
                "analysis",
                "components",
            ],
            ctx,
        )?;
        let comps = obj(
            tv.get("components")
                .ok_or("snapshot-meta.tool_versions.components: missing")?,
            "snapshot-meta.tool_versions.components",
        )?;
        let mut components = std::collections::BTreeMap::new();
        for (k, x) in comps.iter() {
            let Value::String(x) = x else {
                return Err(format!("{ctx}.components.{k}: not a string"));
            };
            components.insert(k.to_owned(), x.clone());
        }
        Ok(Self {
            snapshot_id: digest("snapshot_id")?,
            project_sem: digest("project_sem")?,
            tool_versions: ToolVersions {
                lpir_schema: s(&tv, "lpir_schema", ctx)?,
                canon: s(&tv, "canon", ctx)?,
                catalogue: s(&tv, "catalogue", ctx)?,
                attr_table: s(&tv, "attr_table", ctx)?,
                hash_alg: s(&tv, "hash_alg", ctx)?,
                analysis: s(&tv, "analysis", ctx)?,
                components,
            },
        })
    }

    /// Whether the stored derivation described by `self` may be reused for input files with
    /// `snapshot_id` by a tool with versions `current`. Any difference in the snapshot id, the
    /// analysis/lowering version, the canonical form, the hash algorithm, the catalogue, the
    /// attribute table, the IR schema or a component version means *rebuild*.
    pub fn reuse(&self, snapshot_id: &Sha256Digest, current: &ToolVersions) -> Reuse {
        let mut why = Vec::new();
        if &self.snapshot_id != snapshot_id {
            why.push("the input files differ (snapshot id)".to_owned());
        }
        let t = &self.tool_versions;
        for (name, stored, now) in [
            ("analysis", &t.analysis, &current.analysis),
            ("canon", &t.canon, &current.canon),
            ("hash_alg", &t.hash_alg, &current.hash_alg),
            ("catalogue", &t.catalogue, &current.catalogue),
            ("attr_table", &t.attr_table, &current.attr_table),
            ("lpir_schema", &t.lpir_schema, &current.lpir_schema),
        ] {
            if stored != now {
                why.push(format!(
                    "{name}: derived with {stored}, this tool runs {now}"
                ));
            }
        }
        if t.components != current.components {
            why.push("component versions differ".to_owned());
        }
        if why.is_empty() {
            Reuse::Reuse
        } else {
            Reuse::Rebuild(why)
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]
    use super::*;

    fn ingested(main: &str) -> Ingested {
        let mut m = lp_intake::MemSource::new();
        m.file("main.scl", main.as_bytes().to_vec());
        crate::ingest(&m, &lp_safety::Hints::none())
    }

    const MAIN: &str = "ORGANIZATION_BLOCK \"Main\"\nVAR_TEMP t : Bool; END_VAR\nBEGIN\n  #t := TRUE;\nEND_ORGANIZATION_BLOCK\n";

    #[test]
    fn the_metadata_carries_the_analysis_version_and_round_trips() {
        let meta = SnapshotMeta::of(&ingested(MAIN)).unwrap();
        assert_eq!(meta.tool_versions.analysis, lp_ir::ANALYSIS_VERSION);
        let v = meta.to_value();
        let text = lp_canon::to_canonical_string(&v);
        assert!(text.contains(&format!("\"analysis\":\"{}\"", lp_ir::ANALYSIS_VERSION)));
        assert_eq!(SnapshotMeta::parse(&v).unwrap(), meta);
    }

    #[test]
    fn same_inputs_and_versions_are_reused() {
        let i = ingested(MAIN);
        let meta = SnapshotMeta::of(&i).unwrap();
        assert_eq!(
            meta.reuse(&i.inventory.snapshot_id.unwrap(), &i.tool_versions),
            Reuse::Reuse
        );
    }

    #[test]
    fn an_analysis_version_change_forces_a_rebuild() {
        let i = ingested(MAIN);
        let mut stored = SnapshotMeta::of(&i).unwrap();
        // A snapshot derived by the previous lowering: same files, older analysis version.
        stored.tool_versions.analysis = "lp-analysis/3".to_owned();
        match stored.reuse(&i.inventory.snapshot_id.unwrap(), &i.tool_versions) {
            Reuse::Rebuild(why) => {
                assert_eq!(why.len(), 1, "{why:?}");
                assert!(
                    why[0].starts_with("analysis: derived with lp-analysis/3"),
                    "{why:?}"
                );
            }
            Reuse::Reuse => panic!("a lowering change must force a rebuild"),
        }
    }

    #[test]
    fn other_differences_force_a_rebuild() {
        let i = ingested(MAIN);
        let id = i.inventory.snapshot_id.unwrap();
        let base = SnapshotMeta::of(&i).unwrap();
        let other_files = ingested(&MAIN.replace("TRUE", "FALSE"));
        assert!(matches!(
            base.reuse(
                &other_files.inventory.snapshot_id.unwrap(),
                &i.tool_versions
            ),
            Reuse::Rebuild(_)
        ));
        for f in [
            |t: &mut ToolVersions| t.canon = "lpir-canon/0".to_owned(),
            |t: &mut ToolVersions| t.catalogue = "2026.1.0".to_owned(),
            |t: &mut ToolVersions| t.attr_table = "attr/0".to_owned(),
            |t: &mut ToolVersions| t.hash_alg = "sha3".to_owned(),
            |t: &mut ToolVersions| t.lpir_schema = "lpir/0.9".to_owned(),
            |t: &mut ToolVersions| {
                t.components.insert("st-parser".to_owned(), "0".to_owned());
            },
        ] {
            let mut stored = base.clone();
            f(&mut stored.tool_versions);
            assert!(matches!(
                stored.reuse(&id, &i.tool_versions),
                Reuse::Rebuild(_)
            ));
        }
    }

    #[test]
    fn parsing_is_strict() {
        let meta = SnapshotMeta::of(&ingested(MAIN)).unwrap();
        let Value::Object(o) = meta.to_value() else {
            panic!("object")
        };
        let mut extra = o.clone();
        extra.insert("x", 1_u32);
        assert!(SnapshotMeta::parse(&Value::Object(extra)).is_err());
        let mut no_analysis = Object::new();
        for (k, v) in o.iter() {
            if k == "tool_versions" {
                let Value::Object(t) = v else { panic!() };
                let mut t2 = Object::new();
                for (k2, v2) in t.iter().filter(|(k2, _)| *k2 != "analysis") {
                    t2.insert(k2, v2.clone());
                }
                no_analysis.insert(k, Value::Object(t2));
            } else {
                no_analysis.insert(k, v.clone());
            }
        }
        assert!(SnapshotMeta::parse(&Value::Object(no_analysis)).is_err());
        let mut bad_schema = o;
        bad_schema.insert("schema", "logicproof.snapshot-meta/2");
        assert!(SnapshotMeta::parse(&Value::Object(bad_schema)).is_err());
    }
}
