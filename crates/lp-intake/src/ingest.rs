//! From a walked folder to one linked LPIR project: dispatch every artefact to its frontend
//! (`lp-simaticml`, `lp-sd`, `lp-lower`, `lp-l5x`), link them with [`lp_model::link`] and build the
//! [`ProjectModel`] (`lp-model/DESIGN_NOTES.md` LM-01, LM-14).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use lp_canon::{Object, Sha256Digest, Value, to_canonical_string};
use lp_ir::{ArtefactFormat, Diagnostic, Form, Severity, ToCanonical as _, ToolVersions};
use lp_lower::graph::{InstructionCatalog as _, LpCatalog};
use lp_lower::st::LoweredFile;
use lp_lower::{StOptions, TextOrigin};
use lp_model::link::{LinkInfo, LinkOptions, Linked, LoweredArtefact, SourceFile};
use lp_model::model::{DEFAULT_DEVICE, ProjectModel};
use lp_model::scope::GlobalScope;
use lp_model::tasks::ModelHints;
use lp_sd::{ResFile, SdOptions};
use lp_simaticml::ReadOptions;
use lp_st::Dialect;

use crate::limits::IntakeLimits;
use crate::source::Source;
use crate::walk::{Entry, Inventory, walk};

/// Version of the attribute table (`IR_SPEC.md` §10): not versioned yet.
pub const ATTR_TABLE_VERSION: &str = "unversioned";

/// Ingest options.
#[derive(Debug, Clone, Default)]
pub struct IngestOptions {
    /// Walk limits.
    pub limits: IntakeLimits,
    /// Link options.
    pub link: LinkOptions,
    /// Task and F-runtime group facts from outside the export (user or agent).
    pub hints: ModelHints,
    /// SimaticML: read an unsupported namespace version with the nearest supported one.
    pub nearest: bool,
}

/// A linked project with everything it was built from.
///
/// Every lowered unit is held once: in the model's device ([`Ingested::units`]); the link
/// result keeps the per-file unit SIKs only (`lp-model` LM-23, ADR-0050).
#[derive(Debug, Clone)]
pub struct Ingested {
    /// The folder inventory.
    pub inventory: Inventory,
    /// The link result without the merged units and tags (see [`Ingested::units`] and
    /// [`Ingested::tags`]).
    pub link: LinkInfo,
    /// The project model; its device holds the merged units and tags.
    pub model: ProjectModel,
    /// `.s7res` text files by path.
    pub resources: BTreeMap<String, ResFile>,
    /// Ingest diagnostics (resource files, empty input).
    pub diagnostics: Vec<Diagnostic>,
    /// Tool versions (hash comparability, IR-35).
    pub tool_versions: ToolVersions,
}

const fn lowers(format: ArtefactFormat) -> bool {
    matches!(
        format,
        ArtefactFormat::SimaticMl
            | ArtefactFormat::SimaticSdDcl
            | ArtefactFormat::SclSource
            | ArtefactFormat::StSource
            | ArtefactFormat::L5x
    )
}

fn from_lowered(f: LoweredFile) -> LoweredArtefact {
    LoweredArtefact {
        units: f.units,
        tags: f.tags,
        diagnostics: f.diagnostics,
        ..LoweredArtefact::default()
    }
}

/// The `.s7res` partner of an `.s7dcl` path: same directory and stem.
fn res_partner(dcl: &str) -> String {
    let stem = dcl.rsplit_once('.').map_or(dcl, |(s, _)| s);
    format!("{stem}.s7res")
}

struct Frontends<'a> {
    catalog: LpCatalog<'static>,
    l5x_catalog: lp_l5x::L5xCatalog,
    l5x: lp_l5x::ReadOptions,
    simatic: ReadOptions,
    sd: SdOptions,
    resources: &'a BTreeMap<String, ResFile>,
}

impl Frontends<'_> {
    fn lower(&self, entry: &Entry, format: ArtefactFormat, scope: &GlobalScope) -> LoweredArtefact {
        let bytes = entry.bytes().unwrap_or_default();
        let path = entry.path.as_str();
        match format {
            ArtefactFormat::SimaticMl => {
                let f = lp_simaticml::read(bytes, path, &self.simatic, scope, &self.catalog);
                let mut out = from_lowered(f.lowered);
                if !f.namespaces.is_empty() {
                    out.format_keys
                        .insert("simaticml.namespace".to_owned(), f.namespaces);
                }
                out.engineering_version = f.engineering_version;
                out
            }
            ArtefactFormat::SimaticSdDcl => {
                let mut f = lp_sd::read_s7dcl_with(bytes, path, &self.sd, scope);
                if let Some(res) = self.resources.get(&res_partner(path)) {
                    let _ = lp_sd::apply_texts(&mut f, res);
                }
                from_lowered(f.lowered)
            }
            ArtefactFormat::SclSource | ArtefactFormat::StSource => {
                let dialect = if format == ArtefactFormat::StSource {
                    Dialect::Iec61131
                } else {
                    Dialect::SiemensScl
                };
                let mut opts = StOptions::new(dialect);
                DEFAULT_DEVICE.clone_into(&mut opts.device);
                let origin = TextOrigin::file(path, bytes, format);
                from_lowered(lp_lower::lower_st_source_with(bytes, &origin, &opts, scope))
            }
            ArtefactFormat::L5x => {
                let f = lp_l5x::read(bytes, path, &self.l5x, scope, &self.l5x_catalog);
                let mut out = from_lowered(f.lowered);
                out.tasks = f.tasks;
                if let Some(t) = f.target_type {
                    out.format_keys
                        .insert("l5x.target-type".to_owned(), [t].into_iter().collect());
                }
                out.engineering_version = f.software_revision;
                out
            }
            _ => LoweredArtefact::default(),
        }
    }
}

/// Links `entries` in the order given (callers sort by path, D-06): every entry with a
/// lowering format is lowered by its frontend with the merged scope of the previous pass;
/// `.s7dcl` files get the texts of the `.s7res` file with the same name from `resources`.
/// Entries without bytes or with another format are ignored.
pub fn link_entries(
    entries: &[&Entry],
    resources: &BTreeMap<String, ResFile>,
    options: &IngestOptions,
) -> Linked {
    let lowered: Vec<(&Entry, ArtefactFormat)> = entries
        .iter()
        .filter(|e| e.bytes().is_some())
        .filter_map(|e| e.format.filter(|f| lowers(*f)).map(|f| (*e, f)))
        .collect();
    let files: Vec<SourceFile> = lowered
        .iter()
        .map(|(e, f)| SourceFile {
            path: e.path.clone(),
            sha256: e
                .sha256
                .unwrap_or_else(|| lp_canon::sha256(e.bytes().unwrap_or_default())),
            format: *f,
        })
        .collect();
    let mut simatic = ReadOptions::default();
    DEFAULT_DEVICE.clone_into(&mut simatic.device);
    simatic.try_nearest_version = options.nearest;
    let mut sd = SdOptions::default();
    DEFAULT_DEVICE.clone_into(&mut sd.device);
    let mut l5x = lp_l5x::ReadOptions::default();
    DEFAULT_DEVICE.clone_into(&mut l5x.device);
    let fe = Frontends {
        catalog: LpCatalog::builtin(),
        l5x_catalog: lp_l5x::L5xCatalog::builtin(),
        l5x,
        simatic,
        sd,
        resources,
    };
    lp_model::link(&files, &options.link, |i, scope| {
        lowered
            .get(i)
            .map(|(e, f)| fe.lower(e, *f, scope))
            .unwrap_or_default()
    })
}

/// Walks `source` and builds the linked project.
pub fn ingest(source: &dyn Source, options: &IngestOptions) -> Ingested {
    ingest_inventory(walk(source, options.limits), options)
}

/// Builds the linked project from an inventory.
pub fn ingest_inventory(inventory: Inventory, options: &IngestOptions) -> Ingested {
    let mut diagnostics = Vec::new();
    let mut resources = BTreeMap::new();
    for e in inventory.read() {
        if e.format == Some(ArtefactFormat::SimaticSdRes) {
            let res = lp_sd::read_s7res(
                e.bytes().unwrap_or_default(),
                &e.path,
                lp_sd::SdLimits::default(),
            );
            diagnostics.extend(res.diagnostics.iter().cloned());
            resources.insert(e.path.clone(), res);
        }
    }
    let lowered: Vec<(&Entry, ArtefactFormat)> = inventory
        .read()
        .filter_map(|e| e.format.filter(|f| lowers(*f)).map(|f| (e, f)))
        .collect();
    for path in resources.keys() {
        let paired = lowered
            .iter()
            .any(|(e, f)| *f == ArtefactFormat::SimaticSdDcl && res_partner(&e.path) == *path);
        if !paired {
            diagnostics.push(Diagnostic {
                code: "intake.res-unpaired".to_owned(),
                severity: Severity::Info,
                message: format!("{path}: no .s7dcl file with the same name; texts not applied"),
                source: None,
            });
        }
    }
    if lowered.is_empty() {
        diagnostics.push(Diagnostic {
            code: "intake.no-artefacts".to_owned(),
            severity: Severity::Warning,
            message: "the folder contains no SimaticML, SIMATIC SD, SCL, ST or L5X file".to_owned(),
            source: None,
        });
    }
    let entries: Vec<&Entry> = lowered.iter().map(|(e, _)| *e).collect();
    let linked = link_entries(&entries, &resources, options);
    let (model, link) = ProjectModel::build_owned(linked, &options.hints);
    let tool_versions = ToolVersions::current(LpCatalog::builtin().version(), ATTR_TABLE_VERSION);
    Ingested {
        inventory,
        link,
        model,
        resources,
        diagnostics,
        tool_versions,
    }
}

static NO_UNITS: BTreeMap<lp_ir::Sik, lp_ir::Unit> = BTreeMap::new();
static NO_TAGS: BTreeMap<lp_ir::Sik, lp_ir::Declaration> = BTreeMap::new();

impl Ingested {
    /// The merged units by SIK (the model's device; conflicts replaced, `lp-model` LM-03).
    pub fn units(&self) -> &BTreeMap<lp_ir::Sik, lp_ir::Unit> {
        self.model
            .project
            .devices
            .get(&self.model.device)
            .map_or(&NO_UNITS, |d| &d.units)
    }

    /// The merged global tags by SIK (the model's device).
    pub fn tags(&self) -> &BTreeMap<lp_ir::Sik, lp_ir::Declaration> {
        self.model
            .project
            .devices
            .get(&self.model.device)
            .map_or(&NO_TAGS, |d| &d.tags)
    }

    /// The `project.sem` hash.
    ///
    /// # Errors
    /// A structural error of a unit.
    pub fn project_sem(&self) -> Result<Sha256Digest, String> {
        self.model.project.sem_hash().map_err(|e| e.to_string())
    }

    /// Every diagnostic: inventory, ingest, link, file, unit and model.
    pub fn all_diagnostics(&self) -> impl Iterator<Item = &Diagnostic> {
        self.inventory
            .diagnostics
            .iter()
            .chain(&self.diagnostics)
            .chain(&self.link.diagnostics)
            .chain(
                self.link
                    .files
                    .iter()
                    .flat_map(|f| &f.lowered.diagnostics),
            )
            .chain(self.units().values().flat_map(|u| &u.diagnostics))
            .chain(&self.model.diagnostics)
    }

    /// `true` if anything blocks: an inventory entry or any diagnostic.
    pub fn has_blocking(&self) -> bool {
        self.inventory.has_blocking()
            || self
                .all_diagnostics()
                .any(|d| d.severity == Severity::Blocking)
    }

    /// The linked project as canonical JSON: snapshot id, `project.sem`, tool versions,
    /// inventory, units with `unit.sem` (and their presentation form if `pres`), tags, file
    /// diagnostics and the model.
    ///
    /// # Errors
    /// A structural error of a unit.
    pub fn to_value(&self, pres: bool) -> Result<Value, String> {
        let mut root = Object::new();
        root.insert(
            "snapshot_id",
            self.inventory
                .snapshot_id
                .map_or(Value::Null, |h| Value::from(h.to_hex())),
        );
        root.insert("project.sem", self.project_sem()?.to_hex());
        root.insert(
            "tool_versions",
            self.tool_versions.to_canonical(Form::Semantic),
        );
        root.insert("inventory", self.inventory.to_value());
        root.insert("units", self.units_value(pres)?);
        let mut tags = Object::new();
        for (sik, d) in self.tags() {
            tags.insert(sik.as_str(), d.to_canonical(Form::Semantic));
        }
        root.insert("tags", Value::Object(tags));
        root.insert("files", self.files_value());
        root.insert("model", self.model.to_value(&self.link));
        let diags = |ds: &[Diagnostic]| -> Value {
            Value::Array(
                ds.iter()
                    .map(|d| d.to_canonical(Form::Presentation))
                    .collect(),
            )
        };
        let mut d = Object::new();
        d.insert("intake", diags(&self.diagnostics));
        d.insert("link", diags(&self.link.diagnostics));
        d.insert("model", diags(&self.model.diagnostics));
        root.insert("diagnostics", Value::Object(d));
        root.insert("blocking", self.has_blocking());
        Ok(Value::Object(root))
    }

    fn units_value(&self, pres: bool) -> Result<Value, String> {
        let mut units = Vec::new();
        for (sik, u) in self.units() {
            let mut o = Object::new();
            o.insert("sik", sik.as_str());
            o.insert("name", u.name.as_str());
            o.insert("kind", u.kind.as_str());
            o.insert(
                "unit.sem",
                u.sem_hash().map_err(|e| e.to_string())?.to_hex(),
            );
            if let Some(d) = self.link.definitions.get(sik) {
                o.insert(
                    "files",
                    Value::Array(d.paths().into_iter().map(Value::from).collect()),
                );
            }
            if pres {
                o.insert("pres", u.pres_value().map_err(|e| e.to_string())?);
            }
            o.insert(
                "diagnostics",
                Value::Array(
                    u.diagnostics
                        .iter()
                        .map(|d| d.to_canonical(Form::Presentation))
                        .collect(),
                ),
            );
            units.push(Value::Object(o));
        }
        Ok(Value::Array(units))
    }

    fn files_value(&self) -> Value {
        Value::Array(
            self.link
                .files
                .iter()
                .map(|f| {
                    let mut o = Object::new();
                    o.insert("path", f.source.path.as_str());
                    o.insert("format", f.source.format.as_str());
                    o.insert("sha256", f.source.sha256.to_hex());
                    o.insert(
                        "units",
                        Value::Array(
                            f.lowered
                                .units
                                .iter()
                                .map(|sik| Value::from(sik.as_str()))
                                .collect(),
                        ),
                    );
                    o.insert(
                        "diagnostics",
                        Value::Array(
                            f.lowered
                                .diagnostics
                                .iter()
                                .map(|d| d.to_canonical(Form::Presentation))
                                .collect(),
                        ),
                    );
                    Value::Object(o)
                })
                .collect(),
        )
    }

    /// Canonical JSON text of [`Ingested::to_value`].
    ///
    /// # Errors
    /// As [`Ingested::to_value`].
    pub fn to_json(&self, pres: bool) -> Result<String, String> {
        Ok(to_canonical_string(&self.to_value(pres)?))
    }

    /// `<hash>  <what>` lines: snapshot, project, then one per unit.
    ///
    /// # Errors
    /// As [`Ingested::to_value`].
    pub fn hashes(&self) -> Result<String, String> {
        let mut s = String::new();
        let snap = self
            .inventory
            .snapshot_id
            .map_or_else(|| "-".to_owned(), |h| h.to_hex());
        let _ = writeln!(s, "{snap}  snapshot");
        let _ = writeln!(s, "{}  project.sem", self.project_sem()?.to_hex());
        for (sik, u) in self.units() {
            let h = u.sem_hash().map_err(|e| e.to_string())?;
            let _ = writeln!(s, "{}  {}", h.to_hex(), sik.as_str());
        }
        Ok(s.trim_end().to_owned())
    }

    /// A human-readable listing: inventory, units, model, diagnostics.
    ///
    /// # Errors
    /// As [`Ingested::to_value`].
    pub fn dump(&self) -> Result<String, String> {
        let mut s = String::new();
        s.push_str("# inventory\n");
        s.push_str(&self.inventory.text());
        s.push('\n');
        let _ = writeln!(s, "project.sem {}", self.project_sem()?.to_hex());
        s.push_str("# units\n");
        for (sik, d) in self.tags() {
            let _ = writeln!(
                s,
                "tag {} {}",
                sik.as_str(),
                to_canonical_string(&d.to_canonical(Form::Semantic))
            );
        }
        for u in self.units().values() {
            s.push_str(&lp_lower::dump::unit(u));
        }
        s.push_str("# model\n");
        s.push_str(&self.model.dump(&self.link));
        s.push_str("# diagnostics\n");
        for d in self.all_diagnostics() {
            let _ = writeln!(s, "{} {}: {}", d.severity.as_str(), d.code, d.message);
        }
        Ok(s.trim_end().to_owned())
    }
}
