//! The document, controller and component levels (streamed) and unit construction.

use std::collections::{BTreeMap, BTreeSet};

use lp_canon::{Sha256Digest, sha256};
use lp_ir::{
    AttrClass, Body, Callee, ContentStatus, Declaration, Diagnostic, Expr, ExprId, ExprPool, Fact,
    FactSource, HmiExposure, IoBinding, IoDirection, Language, Literal, Location, MultilingualText,
    Network, NetworkContent, NetworkOps, Op, OpKind, OpOrder, OpaqueBody, OpaqueReason, Protection,
    Safety, SafetyClass, Scope, Severity, Sik, Task, TaskClass, TaskKind, Type, Unit, UnitKind,
    VendorKey,
};
use lp_lower::graph::InstructionCatalog;
use lp_lower::st::LoweredFile;
use lp_model::scope::{GlobalKind, GlobalScope, fold_key};
use lp_xml::{LineIndex, XmlError};

use crate::catalog::L5xCatalog;
use crate::names::{AoiSig, Names, module_roots};
use crate::operand::Operand;
use crate::rll::{RungCx, rung};
use crate::src::Src;
use crate::xml::{Cursor, El, Ev, Head};
use crate::{L5xFile, ReadOptions, Stats};

fn diag(
    code: &str,
    severity: Severity,
    message: impl Into<String>,
    source: lp_ir::SourceRef,
) -> Diagnostic {
    Diagnostic {
        code: code.to_owned(),
        severity,
        message: message.into(),
        source: Some(source),
    }
}

/// Truncates vendor text for messages.
fn short(s: &str) -> String {
    let mut out: String = s.chars().take(80).collect();
    if s.chars().count() > 80 {
        out.push('…');
    }
    out
}

/// Longest tag-data text kept verbatim in a raw start value; longer data is kept as its
/// SHA-256 (deterministic; any change of the text still changes the value).
const MAX_DATA_TEXT: usize = 512;

/// A raw start value for tag data whose layout is not interpreted (L5-19): `form:text`, or
/// `form:sha256:<hex>` when the text is longer than [`MAX_DATA_TEXT`].
fn raw_data(form: &str, text: &str) -> Literal {
    let value = if text.len() > MAX_DATA_TEXT {
        format!("{form}:sha256:{}", sha256(text.as_bytes()).to_hex())
    } else {
        format!("{form}:{text}")
    };
    Literal::raw(value, None)
}

/// Records the SHA-256 of the encoded (source-protected) content of an `EncodedData`
/// element as attribute `l5x.encoded-sha256`: the element's direct text with ASCII
/// whitespace removed. The blob is never decoded (ground rule 6). The attribute is
/// presentation (not in `unit.sem`, `ANALYSIS_SPEC.md` §f.2: encoded bodies may differ between
/// exports); lp-impact uses it, together with an equal `SignatureID`, to establish the
/// unchanged status of the unit (§g.3 V4, holdout2 F-1).
fn encoded_digest(el: &El, u: &mut Unit) {
    let blob: String = el
        .text()
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    if !blob.is_empty() {
        u.attributes.insert(
            "l5x.encoded-sha256",
            sha256(blob.as_bytes()).to_hex(),
            AttrClass::Presentation,
        );
    }
}

/// Elementary Logix data types (general knowledge; their kinds come from the `lp-ir` table).
const ELEMENTARY: &[&str] = &[
    "BOOL", "BIT", "SINT", "INT", "DINT", "LINT", "USINT", "UINT", "UDINT", "ULINT", "REAL",
    "LREAL",
];

/// A module connection tag derived from the `Modules` section (`DESIGN_NOTES.md` L5-12).
#[derive(Debug, Clone)]
struct ModuleTag {
    name: String,
    dir: Option<IoDirection>,
    safety: Option<bool>,
    module: String,
    at: u64,
}

struct Rd<'a, 'o> {
    cur: Cursor<'a>,
    src: Src<'a>,
    opt: &'o ReadOptions,
    catalog: L5xCatalog,
    device: Sik,
    file: LoweredFile,
    tasks: BTreeMap<Sik, Task>,
    /// Controller-level names: external AOIs, types and controller tags, then this file's.
    ctrl: GlobalScope,
    ctrl_aliases: BTreeMap<String, String>,
    aois: BTreeMap<String, AoiSig>,
    module_tags: BTreeMap<String, ModuleTag>,
    controller_export: bool,
    safety_controller: bool,
    /// Alias tags named in the routine last read by `routine_body`: (network ordinal, name as
    /// written). Recorded as presentation attribute `l5x.alias-uses` (L5-21).
    alias_uses: BTreeSet<(u32, String)>,
    stats: Stats,
    software_revision: Option<String>,
    target_type: Option<String>,
    target_name: Option<String>,
    controller: Option<String>,
}

/// Only controller-level names of other files: AOIs, UDTs and controller tags (program tags
/// and routines of other files are never visible here, `DESIGN_NOTES.md` L5-11).
fn controller_level(externals: &GlobalScope) -> GlobalScope {
    let mut g = GlobalScope::new();
    for b in externals.blocks.iter() {
        if matches!(
            b.kind,
            GlobalKind::Block {
                kind: UnitKind::Aoi,
                ..
            }
        ) {
            let _ = g.blocks.insert(b.clone());
        }
    }
    for t in externals.types.iter() {
        let _ = g.types.insert(t.clone());
    }
    for t in externals.tags.iter() {
        if t.sik.as_str().contains("/tag:") && !t.sik.as_str().contains("/prog:") {
            let _ = g.tags.insert(t.clone());
        }
    }
    g
}

/// Reads an L5X file (see [`crate::read`]).
pub(crate) fn read(
    bytes: &[u8],
    path: &str,
    opt: &ReadOptions,
    externals: &GlobalScope,
    catalog: L5xCatalog,
) -> L5xFile {
    let src = Src {
        path: path.replace('\\', "/"),
        sha: sha256(bytes),
        lines: LineIndex::new(bytes),
    };
    let empty = LoweredFile {
        units: Vec::new(),
        tags: BTreeMap::new(),
        diagnostics: Vec::new(),
        unparsed: Vec::new(),
        lossless: false,
    };
    let done = |file: LoweredFile, tasks, stats, rd: Option<&Rd<'_, '_>>| L5xFile {
        lowered: file,
        tasks,
        catalog_version: catalog.version(),
        software_revision: rd.and_then(|r| r.software_revision.clone()),
        target_type: rd.and_then(|r| r.target_type.clone()),
        target_name: rd.and_then(|r| r.target_name.clone()),
        controller: rd.and_then(|r| r.controller.clone()),
        stats,
    };
    let cur = match Cursor::new(bytes, opt.xml_limits) {
        Ok(c) => c,
        Err(e) => {
            let mut file = empty;
            file.diagnostics.push(xml_diag(&src, &e));
            return done(file, BTreeMap::new(), Stats::default(), None);
        }
    };
    let mut rd = Rd {
        cur,
        src,
        opt,
        catalog,
        device: Sik::device(&opt.device),
        file: empty,
        tasks: BTreeMap::new(),
        ctrl: controller_level(externals),
        ctrl_aliases: BTreeMap::new(),
        aois: BTreeMap::new(),
        module_tags: BTreeMap::new(),
        controller_export: false,
        safety_controller: false,
        alias_uses: BTreeSet::new(),
        stats: Stats::default(),
        software_revision: None,
        target_type: None,
        target_name: None,
        controller: None,
    };
    match rd.run() {
        Ok(()) => rd.file.lossless = true,
        Err(e) => {
            let d = xml_diag(&rd.src, &e);
            rd.file.diagnostics.push(d);
            // A rejected input yields no units (ADR-0004: the input is rejected as a whole).
            rd.file.units.clear();
            rd.file.tags.clear();
            rd.tasks.clear();
        }
    }
    let file = std::mem::replace(
        &mut rd.file,
        LoweredFile {
            units: Vec::new(),
            tags: BTreeMap::new(),
            diagnostics: Vec::new(),
            unparsed: Vec::new(),
            lossless: false,
        },
    );
    let tasks = std::mem::take(&mut rd.tasks);
    let stats = std::mem::take(&mut rd.stats);
    done(file, tasks, stats, Some(&rd))
}

fn xml_diag(src: &Src<'_>, e: &XmlError) -> Diagnostic {
    diag(
        "l5x.xml-rejected",
        Severity::Blocking,
        format!("XML input rejected: {e}"),
        src.at(e.offset().unwrap_or(0)),
    )
}

fn attr<'e>(el: &'e El, name: &str) -> Option<&'e str> {
    el.attr(name)
}

fn description(el: &El) -> MultilingualText {
    let mut t = MultilingualText::new();
    if let Some(d) = el.child("Description") {
        let s = d.text();
        let s = s.trim();
        if !s.is_empty() {
            t.0.insert(String::new(), s.to_owned());
        }
        for l in d.children("LocalizedDescription") {
            let s = l.text();
            if !s.trim().is_empty() {
                t.0.insert(
                    attr(l, "Lang").unwrap_or_default().to_owned(),
                    s.trim().to_owned(),
                );
            }
        }
    }
    t
}

fn class_safety(class: Option<&str>, inherited: Option<&Safety>, what: &str) -> Safety {
    match class {
        Some("Safety") => Safety::new(SafetyClass::Safety, format!("{what} Class=Safety")),
        Some("Standard") => Safety::new(SafetyClass::Standard, format!("{what} Class=Standard")),
        Some(other) => Safety::new(
            SafetyClass::Unknown,
            format!("{what} Class={}", short(other)),
        ),
        None => inherited.cloned().unwrap_or_else(Safety::not_recorded),
    }
}

impl Rd<'_, '_> {
    fn next_child(&mut self) -> Result<Option<Head>, XmlError> {
        loop {
            match self.cur.next()? {
                Ev::Start(h) => return Ok(Some(h)),
                Ev::End(_) | Ev::Eof => return Ok(None),
                Ev::Text(_) => {}
            }
        }
    }

    fn subtree(&mut self, h: Head, what: &str) -> Result<Option<El>, XmlError> {
        let at = h.start;
        let t = self.cur.subtree(h, self.opt.max_subtree_nodes)?;
        if t.is_none() {
            let d = diag(
                "l5x.too-large",
                Severity::Blocking,
                format!(
                    "{what} has more than {} elements; it is not read",
                    self.opt.max_subtree_nodes
                ),
                self.src.at(at),
            );
            self.file.diagnostics.push(d);
        }
        Ok(t)
    }

    fn run(&mut self) -> Result<(), XmlError> {
        loop {
            match self.cur.next()? {
                Ev::Start(h) => {
                    if h.name == "RSLogix5000Content" {
                        self.content(&h)?;
                    } else {
                        let d = diag(
                            "l5x.not-l5x",
                            Severity::Blocking,
                            format!(
                                "root element <{}> is not an L5X document (RSLogix5000Content)",
                                short(&h.name)
                            ),
                            self.src.at(h.start),
                        );
                        self.file.diagnostics.push(d);
                        self.cur.skip()?;
                    }
                }
                Ev::Eof => return Ok(()),
                Ev::End(_) | Ev::Text(_) => {}
            }
        }
    }

    fn content(&mut self, h: &Head) -> Result<(), XmlError> {
        self.software_revision = h.attr("SoftwareRevision").map(str::to_owned);
        self.target_type = h.attr("TargetType").map(str::to_owned);
        self.target_name = h.attr("TargetName").map(str::to_owned);
        self.controller_export = self.target_type.as_deref() == Some("Controller");
        while let Some(c) = self.next_child()? {
            if c.name == "Controller" {
                self.controller(&c)?;
            } else {
                self.cur.skip()?;
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_lines)] // one arm per controller section
    fn controller(&mut self, h: &Head) -> Result<(), XmlError> {
        self.controller = h.attr("Name").map(str::to_owned);
        let mut pending_programs: Vec<El> = Vec::new();
        while let Some(c) = self.next_child()? {
            match c.name.as_str() {
                "SafetyInfo" => {
                    self.safety_controller = true;
                    self.cur.skip()?;
                }
                "DataTypes" => {
                    while let Some(d) = self.next_child()? {
                        if d.name == "DataType" {
                            if let Some(el) = self.subtree(d, "a data type")? {
                                self.datatype(&el);
                            }
                        } else {
                            self.cur.skip()?;
                        }
                    }
                }
                "Modules" => {
                    while let Some(d) = self.next_child()? {
                        if d.name == "Module" {
                            if let Some(el) = self.subtree(d, "a module")? {
                                self.module(&el);
                            }
                        } else {
                            self.cur.skip()?;
                        }
                    }
                    self.declare_module_tags();
                }
                "AddOnInstructionDefinitions" => {
                    while let Some(d) = self.next_child()? {
                        match d.name.as_str() {
                            "AddOnInstructionDefinition" => {
                                if let Some(el) = self.subtree(d, "an AOI definition")? {
                                    self.aoi(&el);
                                }
                            }
                            "EncodedData" => {
                                if let Some(el) = self.subtree(d, "an encoded AOI")? {
                                    self.aoi_encoded(&el);
                                }
                            }
                            _ => self.cur.skip()?,
                        }
                    }
                }
                "Tags" => {
                    while let Some(d) = self.next_child()? {
                        if d.name == "Tag" {
                            if let Some(el) = self.subtree(d, "a tag")? {
                                self.controller_tag(&el);
                            }
                        } else {
                            self.cur.skip()?;
                        }
                    }
                }
                "Programs" => {
                    while let Some(d) = self.next_child()? {
                        if d.name == "Program" {
                            if let Some(el) = self.subtree(d, "a program")? {
                                pending_programs.push(el);
                                // Programs are lowered when every controller-level name of
                                // this file is known, but not held longer than needed:
                                // Tags precede Programs in exports (research/08 §3).
                                if let Some(p) = pending_programs.pop() {
                                    self.program(&p);
                                }
                            }
                        } else {
                            self.cur.skip()?;
                        }
                    }
                }
                "Tasks" => {
                    while let Some(d) = self.next_child()? {
                        if d.name == "Task" {
                            if let Some(el) = self.subtree(d, "a task")? {
                                self.task(&el);
                            }
                        } else {
                            self.cur.skip()?;
                        }
                    }
                }
                _ => self.cur.skip()?,
            }
        }
        self.handler_tasks(h);
        Ok(())
    }

    /// L5-20 (holdout2 F-4): programs the controller runs outside its tasks. A `Controller`
    /// attribute whose name ends in `Program` and whose value is not empty (for example
    /// `MajorFaultProgram`, `PowerLossProgram`: controller fault handler and power-up handler;
    /// attribute names and behaviour UNVERIFIED, no Rockwell source read) names such a program.
    /// It becomes the root of a pseudo-task `$handler-<attribute>` of unknown priority, so the
    /// program counts as executing (conservative: it only adds code that runs).
    fn handler_tasks(&mut self, h: &Head) {
        for (k, v) in &h.attrs {
            let v = v.trim();
            if !k.ends_with("Program") || v.is_empty() {
                continue;
            }
            let mut t = Task::new(format!("$handler-{k}"));
            t.kind = Fact::known(TaskKind::Event, FactSource::Inferred);
            t.priority = Fact::unknown("handler-program");
            t.period_ns = Fact::unknown("handler-program");
            t.class = Fact::not_recorded();
            t.roots = Fact::known(
                BTreeSet::from([Sik::l5x_program(&self.device, &fold_key(v))]),
                FactSource::Inferred,
            );
            t.restart_only = false;
            t.provenance = vec![self.src.at(h.start)];
            let sik = Sik::task(&self.device, &fold_key(&format!("$handler-{k}")));
            self.tasks.insert(sik, t);
        }
    }

    // ------------------------------------------------------------------ types

    fn type_of(&self, data_type: &str, dims: Option<&str>) -> Type {
        let upper = data_type.to_ascii_uppercase();
        let base = if ELEMENTARY.contains(&upper.as_str()) {
            Type::elementary(data_type)
        } else if let Some(t) = self.ctrl.types.lookup(data_type).found() {
            Type::UserType { sik: t.sik.clone() }
        } else if let Some(b) = self.ctrl.blocks.lookup(data_type).found() {
            Type::FbInstance { fb: b.sik.clone() }
        } else {
            // Built-in structured types (TIMER, COUNTER, safety instruction types ...) and
            // types defined elsewhere: members overlap (`IR_SPEC.md` §5).
            Type::Opaque {
                reason: format!("l5x-type:{}", short(data_type)),
            }
        };
        let dims: Vec<lp_ir::ArrayDim> = dims
            .unwrap_or_default()
            .split_whitespace()
            .filter_map(|d| d.parse::<i64>().ok())
            .filter(|d| *d > 0)
            .map(|d| lp_ir::ArrayDim::Fixed { lo: 0, hi: d - 1 })
            .collect();
        if dims.is_empty() {
            base
        } else {
            Type::Array {
                dims,
                elem: Box::new(base),
            }
        }
    }

    fn datatype(&mut self, el: &El) {
        let Some(name) = attr(el, "Name").filter(|n| !n.is_empty()) else {
            return;
        };
        let sik = Sik::l5x_udt(&self.device, &fold_key(name));
        let mut u = Unit::new(sik.clone(), UnitKind::Udt, name);
        u.language = Fact::known(Language::Data, FactSource::Inferred);
        for (k, v) in &el.attrs {
            if k != "Name" {
                let class = if k == "Use" {
                    AttrClass::Presentation
                } else {
                    AttrClass::Unknown
                };
                u.attributes.insert(format!("l5x.{k}"), v.clone(), class);
            }
        }
        for m in el
            .child("Members")
            .into_iter()
            .flat_map(|ms| ms.children("Member"))
        {
            let Some(mn) = attr(m, "Name") else { continue };
            let ty = self.type_of(
                attr(m, "DataType").unwrap_or_default(),
                attr(m, "Dimension"),
            );
            let mut d = Declaration::new(mn, Scope::Static, ty);
            for (k, v) in &m.attrs {
                if !matches!(k.as_str(), "Name" | "DataType" | "Dimension") {
                    d.attributes
                        .insert(format!("l5x.{k}"), v.clone(), AttrClass::Unknown);
                }
            }
            d.comment = description(m);
            u.interface.push(d);
        }
        u.comment = description(el);
        u.safety = Safety::not_recorded();
        u.provenance = vec![
            self.src
                .sref(el.start, el.end, Some(&sik), None, VendorKey::None),
        ];
        let _ = self.ctrl.add_unit(&u);
        self.file.units.push(u);
    }

    // ------------------------------------------------------------------ modules

    fn module(&mut self, el: &El) {
        let Some(name) = attr(el, "Name") else { return };
        let parent = attr(el, "ParentModule").unwrap_or_default();
        if name == parent {
            // The controller itself (`Local`).
            return;
        }
        let up = el
            .child("Ports")
            .into_iter()
            .flat_map(|p| p.children("Port"))
            .find(|p| attr(p, "Upstream") == Some("true"));
        let slot = up
            .and_then(|p| attr(p, "Address"))
            .filter(|a| !a.is_empty() && a.chars().all(|c| c.is_ascii_digit()));
        let prefix = match slot {
            Some(s) => format!("{parent}:{s}"),
            None => name.to_owned(),
        };
        let conns = el
            .child("Communications")
            .into_iter()
            .flat_map(|c| c.children("Connections"))
            .flat_map(|c| c.children("Connection"));
        let mut found: Vec<ModuleTag> = Vec::new();
        for c in conns {
            for (tag, dir, default, suffix_attr) in [
                ("InputTag", IoDirection::In, "I", "InputTagSuffix"),
                ("OutputTag", IoDirection::Out, "O", "OutputTagSuffix"),
            ] {
                if let Some(t) = c.child(tag) {
                    let suffix = attr(c, suffix_attr).unwrap_or(default);
                    found.push(ModuleTag {
                        name: format!("{prefix}:{suffix}"),
                        dir: Some(dir),
                        safety: attr(t, "Class").map(|x| x == "Safety"),
                        module: name.to_owned(),
                        at: t.start,
                    });
                }
            }
        }
        for t in found {
            let key = fold_key(&t.name);
            match self.module_tags.get_mut(&key) {
                // Two connections with one tag name: safety only if both say so.
                Some(prev) => {
                    prev.safety = match (prev.safety, t.safety) {
                        (Some(a), Some(b)) if a == b => Some(a),
                        _ => None,
                    };
                }
                None => {
                    self.module_tags.insert(key, t);
                }
            }
        }
    }

    fn declare_module_tags(&mut self) {
        let tags: Vec<ModuleTag> = self.module_tags.values().cloned().collect();
        for t in tags {
            self.module_tag(&t.name, Some(&t));
        }
    }

    /// Declares the controller tag of a module connection (derived from `Modules`, or only
    /// referenced) unless a tag of that name exists.
    fn module_tag(&mut self, name: &str, derived: Option<&ModuleTag>) {
        if self
            .file
            .tags
            .contains_key(&Sik::tag(&self.device, &fold_key(name)))
        {
            return;
        }
        // A declared tag of that name wins; an implicit one (this file's from the previous
        // link pass, or another file's) does not.
        if let Some(t) = self.ctrl.tags.lookup(name).found()
            && !matches!(&t.kind, GlobalKind::Tag { ty: Type::Opaque { reason }, .. } if reason == "l5x-module-io")
        {
            return;
        }
        let derived = derived
            .cloned()
            .or_else(|| self.module_tags.get(&fold_key(name)).cloned());
        let mut d = Declaration::new(
            name,
            Scope::ControllerTag,
            Type::Opaque {
                reason: "l5x-module-io".to_owned(),
            },
        );
        let dir = derived.as_ref().and_then(|t| t.dir).or_else(|| {
            let suffix = name.rsplit(':').next().unwrap_or_default();
            match suffix {
                "I" | "SI" => Some(IoDirection::In),
                "O" | "SO" => Some(IoDirection::Out),
                _ => None,
            }
        });
        let safety = derived.as_ref().and_then(|t| t.safety);
        if let Some(direction) = dir {
            d.io_binding = Some(Fact::known(
                IoBinding {
                    direction,
                    area: "module".to_owned(),
                    address: name.to_owned(),
                    is_f_io: safety.map_or_else(
                        || Fact::unknown("module-class-not-in-export"),
                        |s| Fact::known(s, FactSource::Inferred),
                    ),
                    f_channel: Fact::not_recorded(),
                },
                FactSource::Inferred,
            ));
        }
        d.safety = match (&derived, safety) {
            (Some(t), Some(true)) => Safety::new(
                SafetyClass::Safety,
                format!(
                    "connection tag of module {} has Class=Safety (tag name derived, UNVERIFIED)",
                    t.module
                ),
            ),
            (Some(t), Some(false)) => Safety::new(
                SafetyClass::Standard,
                format!(
                    "connection tag of module {} has Class=Standard (tag name derived, UNVERIFIED)",
                    t.module
                ),
            ),
            _ => Safety::not_recorded(),
        };
        d.attributes.insert(
            "l5x.implicit",
            if derived.is_some() {
                "module-connection"
            } else {
                "referenced"
            },
            AttrClass::Semantic,
        );
        if let Some(t) = &derived {
            d.attributes
                .insert("l5x.module", t.module.clone(), AttrClass::Semantic);
            d.provenance = vec![self.src.at(t.at)];
        }
        let sik = Sik::tag(&self.device, &fold_key(name));
        let _ = self.ctrl.add_tag(sik.clone(), &d);
        self.file.tags.insert(sik, d);
    }

    // ------------------------------------------------------------------ tags

    /// A `Tag`, `Parameter` or `LocalTag` element as a declaration.
    fn declaration(
        &self,
        el: &El,
        scope: Scope,
        inherited: Option<&Safety>,
    ) -> Option<Declaration> {
        let name = attr(el, "Name").filter(|n| !n.is_empty())?;
        let alias = attr(el, "TagType") == Some("Alias");
        let ty = if alias {
            Type::Opaque {
                reason: "l5x-alias".to_owned(),
            }
        } else {
            self.type_of(
                attr(el, "DataType").unwrap_or_default(),
                attr(el, "Dimensions"),
            )
        };
        let mut d = Declaration::new(name, scope, ty);
        d.constant = attr(el, "Constant") == Some("true");
        d.safety = class_safety(attr(el, "Class"), inherited, "tag");
        d.hmi = match attr(el, "ExternalAccess") {
            Some("Read/Write") => HmiExposure {
                readable: Fact::exported(true),
                writable: Fact::exported(true),
            },
            Some("Read Only") => HmiExposure {
                readable: Fact::exported(true),
                writable: Fact::exported(false),
            },
            Some("None") => HmiExposure {
                readable: Fact::exported(false),
                writable: Fact::exported(false),
            },
            _ => HmiExposure::not_recorded(),
        };
        if alias {
            d.alias_of = Some(Fact::unknown(format!(
                "l5x-alias:{}",
                short(attr(el, "AliasFor").unwrap_or_default())
            )));
        }
        for (k, v) in &el.attrs {
            if matches!(
                k.as_str(),
                "Name" | "DataType" | "Dimensions" | "Constant" | "Class" | "ExternalAccess"
            ) {
                continue;
            }
            let class = match k.as_str() {
                "Radix" | "Use" | "OpcUaAccess" => AttrClass::Presentation,
                "TagType" | "AliasFor" | "Usage" | "Required" | "Visible" => AttrClass::Semantic,
                _ => AttrClass::Unknown,
            };
            d.attributes.insert(format!("l5x.{k}"), v.clone(), class);
        }
        if let Some(v) = Self::start_value(el) {
            d.start_value = Some(Fact::exported(v));
        }
        d.comment = description(el);
        d.provenance = vec![self.src.sref(el.start, el.end, None, None, VendorKey::None)];
        Some(d)
    }

    /// The start value (exported tag data) of a tag (L5-19).
    ///
    /// - `L5K` data that is one integer or real literal (a scalar) → that literal, decoded.
    /// - Any other data (structures such as `TIMER`, UDTs, arrays, strings; layout not
    ///   interpreted, UNVERIFIED) → one raw literal for the **whole tag**: the canonical text of
    ///   the `Decorated` form when present (member names), else the trimmed `L5K` text. A change
    ///   of any member is therefore a start-value change of the whole tag (F-3, holdout2). No
    ///   member is excluded, runtime members such as a timer's `ACC` included.
    fn start_value(el: &El) -> Option<Literal> {
        let datas = || el.children("Data").chain(el.children("DefaultData"));
        let l5k = datas().find(|d| attr(d, "Format") == Some("L5K"));
        if let Some(d) = l5k
            && let Operand::Literal(l) = crate::operand::parse(d.text().trim())
        {
            return Some(l);
        }
        if let Some(d) = datas().find(|d| attr(d, "Format") == Some("Decorated")) {
            return Some(raw_data("l5x-decorated", &d.canonical_text()));
        }
        let text = l5k?.text();
        let text = text.trim();
        (!text.is_empty()).then(|| raw_data("l5x-l5k", text))
    }

    fn controller_tag(&mut self, el: &El) {
        let Some(d) = self.declaration(el, Scope::ControllerTag, None) else {
            return;
        };
        let key = fold_key(&d.name);
        if let Some(a) = attr(el, "AliasFor").filter(|_| attr(el, "TagType") == Some("Alias")) {
            self.ctrl_aliases.insert(key.clone(), a.to_owned());
        }
        let sik = Sik::tag(&self.device, &key);
        let _ = self.ctrl.add_tag(sik.clone(), &d);
        if self.file.tags.insert(sik, d).is_some() {
            let dg = diag(
                "l5x.duplicate-tag",
                Severity::Warning,
                format!(
                    "controller tag '{}' is defined twice; the last definition is kept",
                    short(attr(el, "Name").unwrap_or_default())
                ),
                self.src.at(el.start),
            );
            self.file.diagnostics.push(dg);
        }
    }

    // ------------------------------------------------------------------ AOIs

    fn aoi_interface(
        &self,
        el: &El,
        aliases: &mut BTreeMap<String, String>,
    ) -> (Vec<Declaration>, Vec<(String, &'static str)>) {
        let mut iface = Vec::new();
        let mut required = Vec::new();
        for p in el
            .child("Parameters")
            .into_iter()
            .flat_map(|ps| ps.children("Parameter"))
        {
            let (scope, section) = match attr(p, "Usage") {
                Some("Output") => (Scope::Output, "Output"),
                Some("InOut") => (Scope::InOut, "InOut"),
                _ => (Scope::Input, "Input"),
            };
            let Some(mut d) = self.declaration(p, scope, None) else {
                continue;
            };
            d.attributes
                .insert("l5x.scope", "AoiParam", AttrClass::Semantic);
            if let Some(a) = attr(p, "AliasFor").filter(|_| attr(p, "TagType") == Some("Alias")) {
                aliases.insert(fold_key(&d.name), a.to_owned());
            }
            let enable =
                d.name.eq_ignore_ascii_case("EnableIn") || d.name.eq_ignore_ascii_case("EnableOut");
            if !enable && (attr(p, "Required") == Some("true") || scope == Scope::InOut) {
                required.push((d.name.clone(), section));
            }
            iface.push(d);
        }
        for l in el
            .child("LocalTags")
            .into_iter()
            .flat_map(|ls| ls.children("LocalTag"))
        {
            if let Some(mut d) = self.declaration(l, Scope::Static, None) {
                d.attributes
                    .insert("l5x.scope", "AoiLocal", AttrClass::Semantic);
                iface.push(d);
            }
        }
        (iface, required)
    }

    fn aoi_unit(&self, el: &El, name: &str) -> Unit {
        let sik = Sik::l5x_aoi(&self.device, &fold_key(name));
        let mut u = Unit::new(sik.clone(), UnitKind::Aoi, name);
        u.safety = class_safety(
            attr(el, "Class"),
            Some(&Safety::new(
                SafetyClass::Standard,
                "AOI without Class attribute (standard by default, UNVERIFIED)",
            )),
            "AOI",
        );
        for (k, v) in &el.attrs {
            if matches!(k.as_str(), "Name" | "Class") {
                continue;
            }
            let class = match k.as_str() {
                "Revision"
                | "ExecutePrescan"
                | "ExecutePostscan"
                | "ExecuteEnableInFalse"
                | "SignatureID"
                | "EncryptionConfig"
                | "EncodedType" => AttrClass::Semantic,
                "CreatedDate" | "CreatedBy" | "EditedDate" | "EditedBy" | "SoftwareRevision"
                | "Use" | "SignatureTimestamp" | "RevisionExtension" | "Vendor" => {
                    AttrClass::Presentation
                }
                _ => AttrClass::Unknown,
            };
            u.attributes.insert(format!("l5x.{k}"), v.clone(), class);
        }
        u.comment = description(el);
        u.provenance = vec![
            self.src
                .sref(el.start, el.end, Some(&sik), None, VendorKey::None),
        ];
        u
    }

    fn aoi(&mut self, el: &El) {
        let Some(name) = attr(el, "Name")
            .filter(|n| !n.is_empty())
            .map(str::to_owned)
        else {
            return;
        };
        let mut aliases = BTreeMap::new();
        let (iface, required) = self.aoi_interface(el, &mut aliases);
        let mut u = self.aoi_unit(el, &name);
        u.interface = iface;
        u.protection = Fact::known(Protection::None, FactSource::Inferred);
        if !aliases.is_empty() {
            let d = diag(
                "l5x.aoi-parameter-alias",
                Severity::Warning,
                format!(
                    "AOI '{}' has alias parameters: accesses inside the AOI are rewritten to \
                     the aliased member; reads of the parameter through an instance tag are \
                     not linked to that member (coverage gap)",
                    short(&name)
                ),
                self.src.at(el.start),
            );
            u.diagnostics.push(d);
        }
        self.aois.insert(
            fold_key(&name),
            AoiSig {
                name: name.clone(),
                required,
            },
        );
        let _ = self.ctrl.add_unit(&u);
        let aois = self.aois.clone();
        // AOIs see their parameters, local tags and other AOIs; not controller tags.
        let mut scope = GlobalScope::new();
        scope.blocks = self.ctrl.blocks.clone();
        scope.types = self.ctrl.types.clone();
        let names = Names {
            globals: &scope,
            locals: u.interface.iter().map(|d| fold_key(&d.name)).collect(),
            aliases: &aliases,
            enums: self.controller_export,
            aois: &aois,
        };
        let mut networks = Vec::new();
        let mut diags = Vec::new();
        let routines: Vec<&El> = el
            .child("Routines")
            .into_iter()
            .flat_map(|r| r.children("Routine"))
            .collect();
        let mut extra: Vec<(String, Vec<Network>, lp_ir::SourceRef)> = Vec::new();
        let mut language = Fact::not_recorded();
        for r in &routines {
            let rname = attr(r, "Name").unwrap_or_default();
            let (lang, body) = self.routine_body(r, &u, &names, &BTreeSet::new(), &mut diags);
            let at = self.src.sref(r.start, r.end, None, None, VendorKey::None);
            if rname == "Logic" {
                language = lang;
                match body {
                    Body::Networks(n) => networks = n,
                    Body::Opaque(o) => {
                        u.body = Some(Body::Opaque(o));
                    }
                }
            } else if let Body::Networks(n) = body {
                extra.push((rname.to_owned(), n, at));
            } else if let Body::Opaque(o) = body {
                u.diagnostics.push(diag(
                    "l5x.aoi-routine-opaque",
                    Severity::Warning,
                    format!(
                        "AOI routine {} is not modelled ({})",
                        short(rname),
                        o.reason.as_str()
                    ),
                    self.src.at(r.start),
                ));
                extra.push((
                    rname.to_owned(),
                    vec![top_network(rname, o.content_digest, at.clone())],
                    at,
                ));
            }
        }
        u.language = language;
        u.diagnostics.extend(diags);
        if u.body.is_none() {
            // Prescan / Postscan / EnableInFalse routines run under other conditions than
            // Logic: each is one opaque network that may write what it writes (L5-16).
            let mut ord = u32::try_from(networks.len()).unwrap_or(u32::MAX);
            for (rname, nets, at) in extra {
                ord = ord.saturating_add(1);
                networks.push(summary_network(ord, &rname, &nets, at));
            }
            u.body = Some(Body::Networks(networks));
        }
        self.file.units.push(u);
    }

    fn aoi_encoded(&mut self, el: &El) {
        let Some(name) = attr(el, "Name")
            .filter(|n| !n.is_empty())
            .map(str::to_owned)
        else {
            return;
        };
        if attr(el, "EncodedType") != Some("AddOnInstructionDefinition") {
            return;
        }
        let mut aliases = BTreeMap::new();
        let (iface, required) = self.aoi_interface(el, &mut aliases);
        let mut u = self.aoi_unit(el, &name);
        u.interface = iface;
        u.protection = Fact::exported(Protection::SourceProtected);
        encoded_digest(el, &mut u);
        u.body = Some(Body::Opaque(OpaqueBody {
            reason: OpaqueReason::SourceProtected,
            operand_set: Fact::unknown("source-protected"),
            content_status: ContentStatus::Invisible,
            content_digest: None,
        }));
        u.diagnostics.push(diag(
            "l5x.source-protected",
            Severity::Warning,
            format!(
                "AOI '{}' is source-protected (EncodedData): its logic is not read and stays \
                 opaque (protection is never broken)",
                short(&name)
            ),
            self.src.at(el.start),
        ));
        self.aois.insert(
            fold_key(&name),
            AoiSig {
                name: name.clone(),
                required,
            },
        );
        let _ = self.ctrl.add_unit(&u);
        self.file.units.push(u);
    }

    // ------------------------------------------------------------------ routines

    /// The body of one routine element (`Routine` or `EncodedData EncodedType="Routine"`).
    #[allow(clippy::too_many_lines)] // one arm per routine type
    fn routine_body(
        &mut self,
        r: &El,
        unit: &Unit,
        names: &Names<'_>,
        routines: &BTreeSet<String>,
        diags: &mut Vec<Diagnostic>,
    ) -> (Fact<Language>, Body) {
        self.alias_uses.clear();
        if r.name == "EncodedData" {
            diags.push(diag(
                "l5x.source-protected",
                Severity::Warning,
                format!(
                    "routine '{}' is source-protected (EncodedData): not read, opaque",
                    short(attr(r, "Name").unwrap_or_default())
                ),
                self.src.at(r.start),
            ));
            return (
                Fact::not_recorded(),
                Body::Opaque(OpaqueBody {
                    reason: OpaqueReason::SourceProtected,
                    operand_set: Fact::unknown("source-protected"),
                    content_status: ContentStatus::Invisible,
                    content_digest: None,
                }),
            );
        }
        // Component exports (`TargetType="Rung"`) write the context routine without `Type`:
        // the content element tells the language (L5-04).
        let ty = attr(r, "Type").unwrap_or_else(|| {
            [
                ("RLLContent", "RLL"),
                ("STContent", "ST"),
                ("FBDContent", "FBD"),
                ("SFCContent", "SFC"),
            ]
            .into_iter()
            .find(|(c, _)| r.child(c).is_some())
            .map_or("", |(_, t)| t)
        });
        match ty {
            "RLL" => {
                self.stats.rll_routines += 1;
                let cx = RungCx {
                    unit,
                    names,
                    catalog: &self.catalog,
                    limits: self.opt.fold_limits,
                };
                let mut nets = Vec::new();
                let rungs = r
                    .child("RLLContent")
                    .into_iter()
                    .flat_map(|c| c.children("Rung"));
                for (i, rg) in rungs.enumerate() {
                    let ordinal = u32::try_from(i + 1).unwrap_or(u32::MAX);
                    let number = attr(rg, "Number").and_then(|n| n.parse::<u32>().ok());
                    let rref = self.src.sref(
                        rg.start,
                        rg.end,
                        Some(&unit.sik),
                        Some(ordinal),
                        VendorKey::Rung(number),
                    );
                    let text = rg.child("Text").map(El::text).unwrap_or_default();
                    match attr(rg, "Type") {
                        None | Some("N") => {}
                        Some(t) => diags.push(diag(
                            "l5x.rung-edit-pending",
                            Severity::Warning,
                            format!(
                                "rung {} has Type=\"{}\" (pending online edit); it is read as a \
                                 normal rung",
                                number.unwrap_or(0),
                                short(t)
                            ),
                            rref.clone(),
                        )),
                    }
                    let out = rung(&cx, &text, ordinal, &rref);
                    self.stats.rungs += 1;
                    if matches!(out.network.content, NetworkContent::Opaque { .. }) {
                        self.stats.rungs_opaque += 1;
                    }
                    self.stats.enums.extend(out.enums);
                    self.alias_uses
                        .extend(out.aliases.into_iter().map(|a| (ordinal, a)));
                    let mut n = out.network;
                    if let Some(c) = rg.child("Comment") {
                        let t = c.text();
                        if !t.trim().is_empty() {
                            n.comment.0.insert(String::new(), t.trim().to_owned());
                        }
                    }
                    diags.extend(out.diagnostics);
                    nets.push(n);
                }
                (Fact::exported(Language::Rll), Body::Networks(nets))
            }
            "ST" => {
                self.stats.st_routines += 1;
                let lines: Vec<(String, u32, Option<u32>)> = r
                    .child("STContent")
                    .into_iter()
                    .flat_map(|c| c.children("Line"))
                    .map(|l| {
                        (
                            l.text().replace('\n', " "),
                            self.src.line(l.start),
                            attr(l, "Number").and_then(|n| n.parse::<u32>().ok()),
                        )
                    })
                    .collect();
                let text: String = lines
                    .iter()
                    .map(|l| l.0.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                let adapted = crate::st::adapt(&text, names, routines);
                // An ST routine is one network (ordinal 1).
                self.alias_uses
                    .extend(adapted.aliases.iter().map(|a| (1, a.clone())));
                let input = crate::st::StIn {
                    lines: &lines,
                    path: &self.src.path,
                    sha: self.src.sha,
                    device: &self.opt.device,
                    limits: self.opt.st_limits,
                };
                let out = crate::st::lower(&input, &adapted.text, unit, names);
                if out
                    .diagnostics
                    .iter()
                    .any(|d| d.severity == Severity::Blocking)
                {
                    self.stats.st_blocking += 1;
                }
                diags.extend(out.diagnostics);
                (
                    Fact::exported(Language::St),
                    Body::Networks(vec![out.network]),
                )
            }
            "FBD" | "SFC" => {
                let (reason, lang) = if ty == "FBD" {
                    self.stats.fbd_routines += 1;
                    (OpaqueReason::L5xFbdUnsupported, Language::L5xFbd)
                } else {
                    self.stats.sfc_routines += 1;
                    (OpaqueReason::Sfc, Language::Sfc)
                };
                diags.push(diag(
                    "l5x.opaque-language",
                    Severity::Warning,
                    format!(
                        "{ty} routine '{}' is not modelled; kept as an opaque body (coverage gap)",
                        short(attr(r, "Name").unwrap_or_default())
                    ),
                    self.src.at(r.start),
                ));
                (
                    Fact::exported(lang),
                    Body::Opaque(OpaqueBody {
                        reason,
                        operand_set: Fact::unknown("not-modelled"),
                        content_status: ContentStatus::Visible,
                        content_digest: Some(r.digest()),
                    }),
                )
            }
            other => {
                diags.push(diag(
                    "l5x.unknown-routine-type",
                    Severity::Blocking,
                    format!("routine type {:?} is not supported; opaque", short(other)),
                    self.src.at(r.start),
                ));
                (
                    Fact::exported(Language::Other(other.to_owned())),
                    Body::Opaque(OpaqueBody {
                        reason: OpaqueReason::Other(format!("l5x-routine-type:{}", short(other))),
                        operand_set: Fact::unknown("not-modelled"),
                        content_status: ContentStatus::Visible,
                        content_digest: Some(r.digest()),
                    }),
                )
            }
        }
    }

    /// Module-tag roots referenced anywhere in a routine (rung operands and ST text).
    fn routine_module_roots(r: &El, out: &mut BTreeSet<String>) {
        for rg in r
            .child("RLLContent")
            .into_iter()
            .flat_map(|c| c.children("Rung"))
        {
            let text = rg.child("Text").map(El::text).unwrap_or_default();
            if let Ok(parsed) = crate::rung::parse(&text) {
                collect_rung_roots(&parsed.elems, out);
            }
        }
        let lines: Vec<String> = r
            .child("STContent")
            .into_iter()
            .flat_map(|c| c.children("Line"))
            .map(El::text)
            .collect();
        if !lines.is_empty() {
            // The adapter skips comments and strings; names are not needed to find roots.
            let empty = GlobalScope::new();
            let none = BTreeMap::new();
            let no_aois = BTreeMap::new();
            let names = Names {
                globals: &empty,
                locals: BTreeSet::new(),
                aliases: &none,
                enums: false,
                aois: &no_aois,
            };
            let a = crate::st::adapt(&lines.join("\n"), &names, &BTreeSet::new());
            out.extend(a.module_roots);
        }
    }

    // ------------------------------------------------------------------ programs

    #[allow(clippy::too_many_lines)] // program tags, scope, routines, program body
    fn program(&mut self, el: &El) {
        let Some(pname) = attr(el, "Name")
            .filter(|n| !n.is_empty())
            .map(str::to_owned)
        else {
            return;
        };
        let pkey = fold_key(&pname);
        let psik = Sik::l5x_program(&self.device, &pkey);
        let mut pu = Unit::new(psik.clone(), UnitKind::Program, pname.clone());
        pu.safety = class_safety(
            attr(el, "Class"),
            Some(&Safety::new(
                SafetyClass::Standard,
                "program without Class attribute (standard by default, UNVERIFIED)",
            )),
            "program",
        );
        pu.language = Fact::known(Language::Mixed, FactSource::Inferred);
        pu.protection = Fact::known(Protection::None, FactSource::Inferred);
        for (k, v) in &el.attrs {
            if matches!(k.as_str(), "Name" | "Class") {
                continue;
            }
            let class = match k.as_str() {
                "MainRoutineName" | "FaultRoutineName" | "Disabled" | "Type" => AttrClass::Semantic,
                "TestEdits" | "UseAsFolder" | "Use" => AttrClass::Presentation,
                _ => AttrClass::Unknown,
            };
            pu.attributes.insert(format!("l5x.{k}"), v.clone(), class);
        }
        pu.comment = description(el);
        pu.provenance = vec![
            self.src
                .sref(el.start, el.end, Some(&psik), None, VendorKey::None),
        ];
        let safety_inherited = pu.safety.clone();

        // Program tags.
        let mut ptags: Vec<(Sik, Declaration)> = Vec::new();
        let mut paliases: BTreeMap<String, String> = BTreeMap::new();
        for t in el
            .child("Tags")
            .into_iter()
            .flat_map(|ts| ts.children("Tag"))
        {
            let inherited = Safety::new(
                safety_inherited.class,
                format!(
                    "program tag in program {pname} ({})",
                    safety_inherited.reason
                ),
            );
            let Some(d) = self.declaration(t, Scope::ProgramTag, Some(&inherited)) else {
                continue;
            };
            let key = fold_key(&d.name);
            if let Some(a) = attr(t, "AliasFor").filter(|_| attr(t, "TagType") == Some("Alias")) {
                paliases.insert(key.clone(), a.to_owned());
            }
            let mut d = d;
            d.attributes
                .insert("l5x.program", pname.clone(), AttrClass::Semantic);
            ptags.push((Sik::declaration(&psik, &[&key]), d));
        }
        let pnames: BTreeSet<String> = ptags.iter().map(|(_, d)| fold_key(&d.name)).collect();

        // Module tags referenced by the routines.
        // `Use="Reference"` routines only name a routine of another export: no unit (a JSR
        // to it stays unresolved and is widened, L5-04).
        let routine_els: Vec<&El> = el
            .child("Routines")
            .into_iter()
            .flat_map(El::elems)
            .filter(|r| r.name == "Routine" || r.name == "EncodedData")
            .filter(|r| attr(r, "Use") != Some("Reference"))
            .collect();
        let mut roots = BTreeSet::new();
        for r in &routine_els {
            Self::routine_module_roots(r, &mut roots);
        }
        for root in roots {
            if !pnames.contains(&fold_key(&root)) {
                self.module_tag(&root, None);
            }
        }

        // Routine units (names first: JSR targets).
        let mut runits: Vec<(Unit, &El)> = Vec::new();
        for r in &routine_els {
            let Some(rname) = attr(r, "Name").filter(|n| !n.is_empty()) else {
                continue;
            };
            let sik = Sik::l5x_routine(&self.device, &pkey, &fold_key(rname));
            let mut u = Unit::new(sik.clone(), UnitKind::Routine, rname);
            u.safety = Safety::new(
                safety_inherited.class,
                format!("routine of program {pname} ({})", safety_inherited.reason),
            );
            u.protection = if r.name == "EncodedData" {
                Fact::exported(Protection::SourceProtected)
            } else {
                Fact::known(Protection::None, FactSource::Inferred)
            };
            for (k, v) in &r.attrs {
                if k == "Name" {
                    continue;
                }
                let class = match k.as_str() {
                    "Type" | "EncodedType" | "SignatureID" | "EncryptionConfig" => {
                        AttrClass::Semantic
                    }
                    "Use" | "EditedDate" | "SoftwareRevision" | "SignatureTimestamp" => {
                        AttrClass::Presentation
                    }
                    _ => AttrClass::Unknown,
                };
                u.attributes.insert(format!("l5x.{k}"), v.clone(), class);
            }
            if r.name == "EncodedData" {
                encoded_digest(r, &mut u);
            }
            u.attributes
                .insert("l5x.program", pname.clone(), AttrClass::Semantic);
            u.comment = description(r);
            u.provenance = vec![
                self.src
                    .sref(r.start, r.end, Some(&sik), None, VendorKey::None),
            ];
            runits.push((u, *r));
        }

        // The program's scope: its tags shadow controller tags (L5-11).
        let mut scope = GlobalScope::new();
        for (sik, d) in &ptags {
            let _ = scope.add_tag(sik.clone(), d);
        }
        for t in self.ctrl.tags.iter() {
            if !pnames.contains(&fold_key(&t.name)) {
                let _ = scope.tags.insert(t.clone());
            }
        }
        for (u, _) in &runits {
            let _ = scope.add_unit(u);
        }
        for b in self.ctrl.blocks.iter() {
            let _ = scope.blocks.insert(b.clone());
        }
        scope.types = self.ctrl.types.clone();
        let mut aliases = paliases;
        for (k, v) in &self.ctrl_aliases {
            if !pnames.contains(k) {
                aliases.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
        let routines: BTreeSet<String> = runits.iter().map(|(u, _)| fold_key(&u.name)).collect();
        let aois = self.aois.clone();
        let names = Names {
            globals: &scope,
            locals: BTreeSet::new(),
            aliases: &aliases,
            enums: self.controller_export,
            aois: &aois,
        };
        let mut done_units = Vec::new();
        for (mut u, r) in runits {
            let mut diags = Vec::new();
            let (lang, body) = self.routine_body(r, &u, &names, &routines, &mut diags);
            if !self.alias_uses.is_empty() {
                // Evidence for lp-safety (class isolation); presentation, not in `unit.sem`.
                let uses: Vec<String> = self
                    .alias_uses
                    .iter()
                    .map(|(n, a)| format!("{n}:{a}"))
                    .collect();
                u.attributes
                    .insert("l5x.alias-uses", uses.join(" "), AttrClass::Presentation);
            }
            u.language = lang;
            u.body = Some(body);
            u.diagnostics.extend(diags);
            done_units.push(u);
        }

        // The program body: its main routine and fault routine (L5-17).
        let mut calls: Vec<(Sik, bool)> = Vec::new();
        for (attr_name, fault) in [("MainRoutineName", false), ("FaultRoutineName", true)] {
            let Some(rn) = attr(el, attr_name).filter(|n| !n.is_empty()) else {
                if !fault {
                    pu.diagnostics.push(diag(
                        "l5x.no-main-routine",
                        Severity::Warning,
                        format!("program '{}' has no MainRoutineName", short(&pname)),
                        self.src.at(el.start),
                    ));
                }
                continue;
            };
            match done_units
                .iter()
                .find(|u| fold_key(&u.name) == fold_key(rn))
            {
                Some(u) => calls.push((u.sik.clone(), fault)),
                None => pu.diagnostics.push(diag(
                    "l5x.routine-not-found",
                    Severity::Warning,
                    format!(
                        "program '{}': {attr_name} '{}' is not in the export",
                        short(&pname),
                        short(rn)
                    ),
                    self.src.at(el.start),
                )),
            }
        }
        let body = program_network(&calls, &pu.provenance);
        pu.body = Some(Body::Networks(vec![body]));

        for (sik, d) in ptags {
            if self.file.tags.insert(sik, d).is_some() {
                let dg = diag(
                    "l5x.duplicate-tag",
                    Severity::Warning,
                    format!("program '{}' defines a tag twice", short(&pname)),
                    self.src.at(el.start),
                );
                self.file.diagnostics.push(dg);
            }
        }
        self.file.units.push(pu);
        self.file.units.extend(done_units);
    }

    // ------------------------------------------------------------------ tasks

    fn task(&mut self, el: &El) {
        let Some(name) = attr(el, "Name").filter(|n| !n.is_empty()) else {
            return;
        };
        let mut t = Task::new(name);
        let ty = attr(el, "Type");
        t.kind = match ty {
            Some("CONTINUOUS") => Fact::exported(TaskKind::Continuous),
            Some("PERIODIC") => Fact::exported(TaskKind::Periodic),
            Some("EVENT") => Fact::exported(TaskKind::Event),
            Some(other) => Fact::unknown(format!("task-type:{}", short(other))),
            None => Fact::unknown("not-in-export"),
        };
        t.priority = attr(el, "Priority")
            .and_then(|p| p.trim().parse::<i64>().ok())
            .map_or_else(|| Fact::unknown("not-in-export"), Fact::exported);
        // `Rate` is in milliseconds for periodic tasks (UNVERIFIED unit; informational).
        t.period_ns = match (
            ty,
            attr(el, "Rate").and_then(|r| r.trim().parse::<i64>().ok()),
        ) {
            (Some("PERIODIC"), Some(ms)) => ms.checked_mul(1_000_000).map_or_else(
                || Fact::unknown("rate-overflow"),
                |ns| Fact::known(ns, FactSource::Inferred),
            ),
            _ => Fact::unknown("not-periodic"),
        };
        t.class = match attr(el, "Class") {
            Some("Safety") => Fact::exported(TaskClass::Safety),
            Some("Standard") => Fact::exported(TaskClass::Standard),
            _ => Fact::not_recorded(),
        };
        let roots: BTreeSet<Sik> = el
            .child("ScheduledPrograms")
            .into_iter()
            .flat_map(|s| s.children("ScheduledProgram"))
            .filter_map(|p| attr(p, "Name"))
            .map(|p| Sik::l5x_program(&self.device, &fold_key(p)))
            .collect();
        t.roots = Fact::exported(roots);
        t.restart_only = false;
        t.provenance = vec![self.src.sref(el.start, el.end, None, None, VendorKey::None)];
        if attr(el, "InhibitTask") == Some("true") {
            self.file.diagnostics.push(diag(
                "l5x.task-inhibited",
                Severity::Info,
                format!(
                    "task '{}' is inhibited in the export; it is analysed as running \
                     (conservative)",
                    short(name)
                ),
                self.src.at(el.start),
            ));
        }
        let sik = Sik::task(&self.device, &fold_key(name));
        self.tasks.insert(sik, t);
    }
}

fn collect_rung_roots(elems: &[crate::rung::Elem], out: &mut BTreeSet<String>) {
    for e in elems {
        match e {
            crate::rung::Elem::Instr(i) => {
                for a in &i.args {
                    module_roots(a, out);
                }
            }
            crate::rung::Elem::Branch(legs) => {
                for l in legs {
                    collect_rung_roots(l, out);
                }
            }
        }
    }
}

/// The program body: calls of the main routine (always) and of the fault routine (under an
/// opaque condition), in this order.
/// Every op and the network carry the program element's provenance.
fn program_network(calls: &[(Sik, bool)], provenance: &[lp_ir::SourceRef]) -> Network {
    let mut pool = ExprPool::new();
    let t = pool.true_().unwrap_or(ExprId(0));
    let mut ops = Vec::new();
    for (sik, fault) in calls {
        let en = if *fault {
            pool.intern(Expr::Opaque {
                reason: "l5x-fault-routine".to_owned(),
                inputs: Vec::new(),
            })
            .unwrap_or(t)
        } else {
            t
        };
        let mut op = Op::new(
            OpKind::Call {
                callee: Callee::Unit(sik.clone()),
                instance: None,
                in_bind: BTreeMap::new(),
                inout_bind: BTreeMap::new(),
                out_bind: BTreeMap::new(),
                en,
            },
            t,
        );
        op.provenance = provenance.to_vec();
        ops.push(op);
    }
    let mut n = Network::new(
        1,
        Fact::known(Language::Mixed, FactSource::Inferred),
        NetworkContent::Empty,
        NetworkOps {
            exprs: pool,
            ops,
            order: OpOrder::Sequential,
        },
    );
    n.provenance = provenance.to_vec();
    n
}

/// A network that reads and may-writes `Top` (an AOI routine that is not modelled).
fn top_network(name: &str, digest: Option<Sha256Digest>, at: lp_ir::SourceRef) -> Network {
    let d = digest.map_or_else(|| name.to_owned(), |d| d.to_hex());
    crate::rll::opaque_network(
        1,
        Language::Other("l5x-aoi-routine".to_owned()),
        OpaqueReason::Other("l5x-aoi-routine".to_owned()),
        &d,
        at,
    )
}

/// One opaque op that reads and may-writes every location `nets` read or write, with fresh
/// state keyed by their content (L5-16). Provenance: the ops' sources, or the routine element
/// `at` when the routine has no ops.
fn summary_network(ordinal: u32, name: &str, nets: &[Network], at: lp_ir::SourceRef) -> Network {
    let mut reads = BTreeSet::new();
    let mut writes = BTreeSet::new();
    let mut provenance = Vec::new();
    for n in nets {
        for (i, op) in n.ops.ops.iter().enumerate() {
            if let Some(du) = lp_lower::defuse::op_defuse(&n.ops, i) {
                reads.extend(du.uses);
                reads.extend(du.control_uses);
                writes.extend(du.must_defs);
                writes.extend(du.may_defs);
                if du.unknown_effects {
                    writes.insert(Location::top());
                }
            } else {
                reads.insert(Location::top());
                writes.insert(Location::top());
            }
            provenance.extend(op.provenance.iter().cloned());
        }
    }
    let mut pool = ExprPool::new();
    let t = pool.true_().unwrap_or(ExprId(0));
    let key = sha256(format!("{name}:{nets:?}").as_bytes()).to_hex();
    let reason = OpaqueReason::Other(format!("l5x-aoi-{}", name.to_ascii_lowercase()));
    let mut op = Op::new(
        OpKind::Opaque {
            reason: reason.clone(),
            reads,
            writes,
            state: Location::pseudo(
                lp_ir::PseudoKind::State,
                format!("aoi-routine:{}", key.get(..16).unwrap_or(&key)),
            ),
            content_status: ContentStatus::Visible,
        },
        t,
    );
    provenance.sort();
    provenance.dedup();
    if provenance.is_empty() {
        provenance.push(at);
    }
    op.provenance.clone_from(&provenance);
    let mut n = Network::new(
        ordinal,
        Fact::exported(Language::Rll),
        NetworkContent::Opaque { reason },
        NetworkOps {
            exprs: pool,
            ops: vec![op],
            order: OpOrder::Partial {
                before: BTreeSet::new(),
            },
        },
    );
    n.provenance = provenance.into_iter().take(1).collect();
    n
}
