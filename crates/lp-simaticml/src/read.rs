//! The document and block levels (streamed) and unit construction.

use std::collections::{BTreeMap, BTreeSet};

use lp_canon::{Sha256Digest, sha256};
use lp_ir::{
    AbsAddress, AttrClass, Body, ContentStatus, Declaration, Diagnostic, Fact, FactSource,
    Language, Network, OpaqueBody, OpaqueReason, Protection, Safety, SafetyClass, Scope, Severity,
    Sik, SourceRef, Unit, UnitKind,
};
use lp_lower::graph::InstructionCatalog;
use lp_lower::st::LoweredFile;
use lp_model::scope::GlobalScope;
use lp_xml::{LineIndex, XmlError};

use crate::iface::{TypeCx, multilingual, truncate};
use crate::net::{NetCx, compile_unit, language, texts};
use crate::ns::{NsMatch, classify, nearest};
use crate::src::Src;
use crate::xml::{Cursor, El, Ev, Head};
use crate::{ReadOptions, SimaticFile};

/// Block element name → unit kind.
fn block_kind(name: &str) -> Option<UnitKind> {
    Some(match name {
        "SW.Blocks.FB" => UnitKind::Fb,
        "SW.Blocks.FC" => UnitKind::Fc,
        "SW.Blocks.OB" => UnitKind::Ob,
        "SW.Blocks.GlobalDB" => UnitKind::GlobalDb,
        "SW.Blocks.InstanceDB" => UnitKind::InstanceDb,
        "SW.Types.PlcStruct" => UnitKind::Udt,
        "SW.Tags.PlcTagTable" => UnitKind::TagTable,
        _ => return None,
    })
}

/// Class of a block attribute (IR-08, IR-32; `DESIGN_NOTES.md` SM-06).
fn attr_class(name: &str) -> AttrClass {
    match name {
        "ProgrammingLanguage"
        | "IsKnowHowProtected"
        | "IsFailsafeCompliant"
        | "SetENOAutomatically"
        | "MemoryLayout"
        | "IsIECCheckEnabled"
        | "InstanceOfName"
        | "InstanceOfType"
        | "IsRetainMemResEnabled" => AttrClass::Semantic,
        "MemoryReserve"
        | "AutoNumber"
        | "HeaderAuthor"
        | "HeaderFamily"
        | "HeaderName"
        | "HeaderVersion"
        | "UDABlockProperties"
        | "UDAEnableTagReadback"
        | "CodeModifiedDate"
        | "CompileDate"
        | "CreationDate"
        | "InterfaceModifiedDate"
        | "ModifiedDate"
        | "ParameterModified"
        | "IsConsistent"
        | "InstanceOfNumber"
        | "StructureModified" => AttrClass::Presentation,
        _ => AttrClass::Unknown,
    }
}

const fn is_code(kind: UnitKind) -> bool {
    matches!(kind, UnitKind::Fb | UnitKind::Fc | UnitKind::Ob)
}

struct Rd<'a, 'o> {
    cur: Cursor<'a>,
    src: Src<'a>,
    opt: &'o ReadOptions,
    catalog: &'o dyn InstructionCatalog,
    globals: GlobalScope,
    device: Sik,
    file: LoweredFile,
    engineering: Option<String>,
    file_sha: Sha256Digest,
    unsupported: bool,
    namespaces: BTreeSet<String>,
    stem: String,
}

fn diag(
    code: &str,
    severity: Severity,
    message: impl Into<String>,
    source: SourceRef,
) -> Diagnostic {
    Diagnostic {
        code: code.to_owned(),
        severity,
        message: message.into(),
        source: Some(source),
    }
}

/// Reads a SimaticML file (see [`crate::read`]).
pub(crate) fn read(
    bytes: &[u8],
    path: &str,
    opt: &ReadOptions,
    externals: &GlobalScope,
    catalog: &dyn InstructionCatalog,
) -> SimaticFile {
    let src = Src {
        path: path.replace('\\', "/"),
        sha: sha256(bytes),
        lines: LineIndex::new(bytes),
    };
    let stem = std::path::Path::new(path).file_stem().map_or_else(
        || "fragment".to_owned(),
        |s| s.to_string_lossy().into_owned(),
    );
    let empty = LoweredFile {
        units: Vec::new(),
        tags: BTreeMap::new(),
        diagnostics: Vec::new(),
        unparsed: Vec::new(),
        lossless: false,
    };
    let cur = match Cursor::new(bytes, opt.xml_limits) {
        Ok(c) => c,
        Err(e) => {
            let mut file = empty;
            file.diagnostics.push(xml_diag(&src, &e));
            return SimaticFile {
                lowered: file,
                engineering_version: None,
                catalog_version: catalog.version(),
                namespaces: BTreeSet::new(),
            };
        }
    };
    let mut rd = Rd {
        cur,
        file_sha: src.sha,
        src,
        opt,
        catalog,
        // Shares the caller's symbols and adds this file's own on top: the copy costs the
        // caller's top layer only, not the whole project scope (SM-17, `lp-model` LM-24).
        globals: externals.clone(),
        device: Sik::device(&opt.device),
        file: empty,
        engineering: None,
        unsupported: false,
        namespaces: BTreeSet::new(),
        stem,
    };
    match rd.run() {
        Ok(()) => rd.file.lossless = true,
        Err(e) => {
            let d = xml_diag(&rd.src, &e);
            rd.file.diagnostics.push(d);
            // A rejected input yields no units (ADR-0004: the input is rejected as a whole).
            rd.file.units.clear();
            rd.file.tags.clear();
        }
    }
    if rd.unsupported {
        rd.make_unsupported_opaque();
    }
    SimaticFile {
        lowered: rd.file,
        engineering_version: rd.engineering,
        catalog_version: catalog.version(),
        namespaces: rd.namespaces,
    }
}

fn xml_diag(src: &Src<'_>, e: &XmlError) -> Diagnostic {
    diag(
        "simaticml.xml-rejected",
        Severity::Blocking,
        format!("XML input rejected: {e}"),
        src.at(e.offset().unwrap_or(0)),
    )
}

impl Rd<'_, '_> {
    fn run(&mut self) -> Result<(), XmlError> {
        loop {
            match self.cur.next()? {
                Ev::Start(h) => match h.name.as_str() {
                    "Document" => self.document()?,
                    "SW.Blocks.CompileUnit" => self.fragment(h)?,
                    // A block element as the root (no `Document` wrapper).
                    name if block_kind(name).is_some() => {
                        if let Some(kind) = block_kind(name) {
                            self.block(&h, kind)?;
                        }
                    }
                    other => {
                        let d = diag(
                            "simaticml.not-simaticml",
                            Severity::Blocking,
                            format!(
                                "root element <{}> is not a SimaticML document",
                                truncate(other)
                            ),
                            self.src.at(h.start),
                        );
                        self.file.diagnostics.push(d);
                        self.cur.skip()?;
                    }
                },
                Ev::Eof => return Ok(()),
                Ev::End(_) | Ev::Text(_) => {}
            }
        }
    }

    fn document(&mut self) -> Result<(), XmlError> {
        loop {
            match self.cur.next()? {
                Ev::Start(h) => {
                    if h.name == "Engineering" {
                        self.engineering = h.attr("version").map(str::to_owned);
                        self.cur.skip()?;
                    } else if h.name == "DocumentInfo" {
                        // Noise for comparison (IR-32): not read.
                        self.cur.skip()?;
                    } else if let Some(kind) = block_kind(&h.name) {
                        self.block(&h, kind)?;
                    } else {
                        let d = diag(
                            "simaticml.unsupported-element",
                            Severity::Warning,
                            format!("<{}> is not read", truncate(&h.name)),
                            self.src.at(h.start),
                        );
                        self.file.diagnostics.push(d);
                        self.cur.skip()?;
                    }
                }
                Ev::End(_) | Ev::Eof => return Ok(()),
                Ev::Text(_) => {}
            }
        }
    }

    fn subtree(&mut self, h: Head, what: &str) -> Result<Option<El>, XmlError> {
        let at = h.start;
        let t = self.cur.subtree(h, self.opt.max_subtree_nodes)?;
        if t.is_none() {
            let d = diag(
                "simaticml.too-large",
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

    #[allow(clippy::too_many_lines)] // the block layout, element by element
    fn block(&mut self, head: &Head, kind: UnitKind) -> Result<(), XmlError> {
        let block_start = head.start;
        let mut attrs: Vec<(String, String)> = Vec::new();
        let mut interface: Option<El> = None;
        let mut interface_too_large = false;
        let mut unit: Option<Unit> = None;
        let mut networks: Vec<Network> = Vec::new();
        let mut objects: Vec<El> = Vec::new();
        let mut cu_count = 0_u32;
        let mut object_list = false;
        let mut block_end = block_start;
        loop {
            match self.cur.next()? {
                Ev::Start(h) if h.name == "AttributeList" => loop {
                    match self.cur.next()? {
                        Ev::Start(a) => {
                            let name = a.name.clone();
                            match self.subtree(a, "an attribute")? {
                                Some(el) if name == "Interface" => interface = Some(el),
                                Some(el) => attrs.push((name, el.text().trim().to_owned())),
                                None => interface_too_large |= name == "Interface",
                            }
                        }
                        Ev::End(_) | Ev::Eof => break,
                        Ev::Text(_) => {}
                    }
                },
                Ev::Start(h) if h.name == "ObjectList" => {
                    object_list = true;
                    if unit.is_none() {
                        unit = Some(self.make_unit(
                            kind,
                            &attrs,
                            interface.as_ref(),
                            interface_too_large,
                            block_start,
                        ));
                    }
                    loop {
                        match self.cur.next()? {
                            Ev::Start(o) if o.name == "SW.Blocks.CompileUnit" => {
                                cu_count += 1;
                                let khp = unit.as_ref().is_some_and(|u| {
                                    u.protection.value() == Some(&Protection::KnowHowProtected)
                                });
                                if khp {
                                    self.cur.skip()?;
                                    continue;
                                }
                                let at = o.start;
                                match self.subtree(o, "a compile unit")? {
                                    Some(cu) => {
                                        if let Some(u) = unit.as_mut() {
                                            let n = self.network(u, &cu, cu_count);
                                            networks.push(n);
                                        }
                                    }
                                    None => {
                                        if let Some(u) = unit.as_ref() {
                                            let r = self.src.sref(
                                                at,
                                                at,
                                                Some(&u.sik),
                                                Some(cu_count),
                                                None,
                                            );
                                            networks.push(crate::net::opaque_network(
                                                cu_count,
                                                u.language.clone(),
                                                OpaqueReason::ParseFailure,
                                                &sha256(format!("too-large:{at}").as_bytes()),
                                                r,
                                            ));
                                        }
                                    }
                                }
                            }
                            Ev::Start(o)
                                if matches!(
                                    o.name.as_str(),
                                    "SW.Tags.PlcTag" | "SW.Tags.PlcUserConstant"
                                ) =>
                            {
                                if let Some(el) = self.subtree(o, "a tag")? {
                                    self.tag(&el, unit.as_ref());
                                }
                            }
                            Ev::Start(o) => {
                                if let Some(el) = self.subtree(o, "an object")? {
                                    objects.push(el);
                                }
                            }
                            Ev::End(_) | Ev::Eof => break,
                            Ev::Text(_) => {}
                        }
                    }
                }
                Ev::Start(_) => self.cur.skip()?,
                Ev::End(off) => {
                    block_end = off;
                    break;
                }
                Ev::Eof => break,
                Ev::Text(_) => {}
            }
        }
        let mut unit = unit.unwrap_or_else(|| {
            self.make_unit(
                kind,
                &attrs,
                interface.as_ref(),
                interface_too_large,
                block_start,
            )
        });
        // Titles and comments of the block (presentation).
        let wrap = El {
            name: "ObjectList".to_owned(),
            ns: None,
            attrs: Vec::new(),
            kids: objects.into_iter().map(crate::xml::Kid::El).collect(),
            start: 0,
            end: 0,
        };
        unit.title = texts(Some(&wrap), "Title");
        unit.comment = texts(Some(&wrap), "Comment");
        unit.provenance = vec![
            self.src
                .sref(block_start, block_end, Some(&unit.sik), None, None),
        ];
        if is_code(kind) {
            let khp = unit.protection.value() == Some(&Protection::KnowHowProtected);
            if khp {
                unit.body = Some(Body::Opaque(OpaqueBody {
                    reason: OpaqueReason::KnowHowProtected,
                    operand_set: Fact::unknown("know-how-protected"),
                    content_status: ContentStatus::Invisible,
                    content_digest: None,
                }));
            } else if cu_count == 0
                && kind == UnitKind::Ob
                && object_list
                && interface.is_some()
                && matches!(
                    unit.protection,
                    Fact::Known {
                        value: Protection::None,
                        source: FactSource::Export,
                        ..
                    }
                )
                && attrs.iter().any(|(k, _)| k == "ProgrammingLanguage")
            {
                // SM-15 (finding F-6): an OB whose export is complete in every other respect
                // (interface, object list, `IsKnowHowProtected` = false, language) but has no
                // compile unit is read as an empty body (no networks). How TIA Portal exports
                // an OB without networks is UNVERIFIED; any other shape stays opaque below.
                let d = diag(
                    "simaticml.empty-body",
                    Severity::Info,
                    "OB without compile units, exported with interface, object list and \
                     know-how protection off: read as an empty body (export shape UNVERIFIED)",
                    self.src.at(block_start),
                );
                unit.diagnostics.push(d);
                unit.body = Some(Body::Networks(Vec::new()));
            } else if cu_count == 0 {
                let d = diag(
                    "simaticml.body-not-exported",
                    Severity::Warning,
                    "code block without compile units: body treated as not exported (opaque)",
                    self.src.at(block_start),
                );
                unit.diagnostics.push(d);
                unit.body = Some(Body::Opaque(OpaqueBody {
                    reason: OpaqueReason::Other("body-not-exported".to_owned()),
                    operand_set: Fact::unknown("body-not-exported"),
                    content_status: ContentStatus::Invisible,
                    content_digest: None,
                }));
            } else {
                if !unit.protection.is_known() {
                    unit.protection = Fact::known(Protection::None, FactSource::Inferred);
                }
                unit.body = Some(Body::Networks(networks));
            }
        }
        self.file.units.push(unit);
        Ok(())
    }

    #[allow(clippy::too_many_lines)] // one block per attribute family
    fn make_unit(
        &mut self,
        kind: UnitKind,
        attrs: &[(String, String)],
        interface: Option<&El>,
        interface_too_large: bool,
        at: u64,
    ) -> Unit {
        let get = |n: &str| attrs.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str());
        let name = match get("Name") {
            Some(n) if !n.is_empty() => n.to_owned(),
            _ => {
                let d = diag(
                    "simaticml.unnamed-block",
                    Severity::Warning,
                    "block without Name; named after the file",
                    self.src.at(at),
                );
                self.file.diagnostics.push(d);
                self.stem.clone()
            }
        };
        let namespace = get("Namespace")
            .filter(|n| !n.is_empty())
            .map(str::to_owned);
        let sik = Sik::siemens_unit(&self.device, namespace.as_deref().unwrap_or(""), &name);
        let mut u = Unit::new(sik, kind, name);
        u.namespace = namespace;
        if let Some(n) = get("Number") {
            u.number = Some(match n.parse::<i64>() {
                Ok(v) => Fact::exported(v),
                Err(_) => Fact::unknown(format!("number:{}", truncate(n))),
            });
        }
        let lang_text = get("ProgrammingLanguage");
        if let Some(l) = lang_text {
            u.language = Fact::exported(language(l));
        } else if matches!(kind, UnitKind::GlobalDb | UnitKind::InstanceDb) {
            u.language = Fact::known(Language::Data, FactSource::Inferred);
        }
        // Safety (UNVERIFIED rule, `DESIGN_NOTES.md` SM-04): F_ languages mark F-blocks; the
        // export carries no F-signature (research/08 §1.4).
        u.safety = match lang_text {
            Some(l) if l.starts_with("F_") => {
                Safety::new(SafetyClass::Safety, format!("ProgrammingLanguage {l}"))
            }
            Some(l) if is_code(kind) => {
                Safety::new(SafetyClass::Standard, format!("ProgrammingLanguage {l}"))
            }
            _ => Safety::not_recorded(),
        };
        u.protection = match get("IsKnowHowProtected") {
            Some("true") => Fact::exported(Protection::KnowHowProtected),
            Some("false") => Fact::exported(Protection::None),
            Some(other) => Fact::unknown(format!("IsKnowHowProtected:{}", truncate(other))),
            None => Fact::not_recorded(),
        };
        for (k, v) in attrs {
            if matches!(k.as_str(), "Name" | "Number" | "Namespace") {
                continue;
            }
            u.attributes.insert(k.clone(), v.clone(), attr_class(k));
        }
        if let Some(b) = get("InstanceOfName") {
            u.attributes
                .insert(lp_model::scope::ATTR_DB_BASED_ON, b, AttrClass::Semantic);
        }
        if let Some(e) = &self.engineering {
            u.attributes
                .insert("Engineering.version", e.clone(), AttrClass::Presentation);
        }
        if interface_too_large {
            u.diagnostics.push(diag(
                "simaticml.interface-not-read",
                Severity::Blocking,
                "the interface was too large to read",
                self.src.at(at),
            ));
        }
        if let Some(sections) = interface.and_then(|i| i.child("Sections")) {
            let uri = self.cur.uri(sections.ns).map(str::to_owned);
            if let Some(u2) = &uri {
                self.namespaces.insert(u2.clone());
                u.attributes
                    .insert("ns.Interface", u2.clone(), AttrClass::Presentation);
            }
            let ok = match classify(uri.as_deref()) {
                NsMatch::Supported(_) => true,
                NsMatch::Unsupported { family, version } => {
                    if self.opt.try_nearest_version && nearest(family, &version).is_some() {
                        u.diagnostics.push(diag(
                            "simaticml.provisional-version",
                            Severity::Warning,
                            format!(
                                "interface namespace {} read provisionally",
                                uri.as_deref().unwrap_or_default()
                            ),
                            self.src.at(sections.start),
                        ));
                        true
                    } else {
                        self.unsupported = true;
                        u.diagnostics.push(diag(
                            "simaticml.unsupported-version",
                            Severity::Blocking,
                            format!(
                                "unsupported namespace version: {}",
                                uri.as_deref().unwrap_or_default()
                            ),
                            self.src.at(sections.start),
                        ));
                        false
                    }
                }
                NsMatch::Foreign => {
                    u.diagnostics.push(diag(
                        "simaticml.unknown-interface",
                        Severity::Blocking,
                        "interface Sections without a known namespace",
                        self.src.at(sections.start),
                    ));
                    false
                }
            };
            if ok {
                let cx = TypeCx {
                    globals: &self.globals,
                };
                u.interface = cx.sections(sections, kind);
                for d in &mut u.interface {
                    d.provenance = vec![self.src.at(sections.start)];
                }
            }
        }
        // The unit is visible to the folding of its own and later networks.
        let _ = self.globals.add_unit(&u);
        u
    }

    fn network(&mut self, unit: &mut Unit, cu: &El, ordinal: u32) -> Network {
        let cx = NetCx {
            src: &self.src,
            uris: &self.cur.uris,
            globals: &self.globals,
            catalog: self.catalog,
            device: &self.opt.device,
            try_nearest_version: self.opt.try_nearest_version,
            st_limits: self.opt.st_limits,
            fold_limits: self.opt.fold_limits,
        };
        let out = compile_unit(&cx, unit, cu, ordinal);
        self.unsupported |= out.unsupported_version;
        for (k, v) in out.extra_attributes {
            unit.attributes
                .insert(format!("network.{ordinal}.{k}"), v, AttrClass::Unknown);
        }
        for ns in &out.namespaces {
            unit.attributes.insert(
                format!("ns.network.{ordinal}"),
                ns.clone(),
                AttrClass::Presentation,
            );
        }
        self.namespaces.extend(out.namespaces);
        unit.diagnostics.extend(out.diagnostics);
        out.network
    }

    fn tag(&mut self, el: &El, table: Option<&Unit>) {
        let Some(al) = el.child("AttributeList") else {
            return;
        };
        let text = |n: &str| al.child(n).map(|e| e.text().trim().to_owned());
        let Some(name) = text("Name").filter(|n| !n.is_empty()) else {
            let d = diag(
                "simaticml.unnamed-tag",
                Severity::Warning,
                "tag without Name; not read",
                self.src.at(el.start),
            );
            self.file.diagnostics.push(d);
            return;
        };
        let cx = TypeCx {
            globals: &self.globals,
        };
        let ty = cx.datatype(&text("DataTypeName").unwrap_or_default(), None, None, 0);
        let mut d = Declaration::new(name.clone(), Scope::GlobalTag, ty);
        if let Some(addr) = text("LogicalAddress").filter(|a| !a.is_empty()) {
            d.address = Some(match lp_lower::address::parse(&addr) {
                Some(a) => Fact::exported(AbsAddress {
                    area: a.area,
                    bit_offset: a.bit_offset,
                    bit_width: a.bit_width,
                }),
                None => Fact::unknown(format!("address:{}", truncate(&addr))),
            });
        }
        if el.name == "SW.Tags.PlcUserConstant" {
            d.constant = true;
            if let Some(v) = text("Value") {
                let lit = crate::access::literal(&v, text("DataTypeName").as_deref());
                d.start_value = Some(match lit.value {
                    lp_ir::LiteralValue::Raw(_) => {
                        Fact::unknown(format!("non-literal:{}", truncate(&v)))
                    }
                    _ => Fact::exported(lit),
                });
            }
        }
        for a in al.elems() {
            if !matches!(
                a.name.as_str(),
                "Name" | "DataTypeName" | "LogicalAddress" | "Value"
            ) {
                d.attributes.insert(
                    a.name.clone(),
                    a.text().trim().to_owned(),
                    AttrClass::Unknown,
                );
            }
        }
        if let Some(t) = table {
            d.attributes
                .insert("TagTable", t.name.clone(), AttrClass::Presentation);
        }
        if let Some(c) = el.child("Comment") {
            d.comment = multilingual(c);
        }
        d.provenance = vec![self.src.sref(el.start, el.end, None, None, None)];
        let sik = Sik::tag(&self.device, &name);
        let _ = self.globals.add_tag(sik.clone(), &d);
        if self.file.tags.insert(sik, d).is_some() {
            let dg = diag(
                "simaticml.duplicate-tag",
                Severity::Warning,
                format!(
                    "tag '{}' is defined twice; the last definition is kept",
                    truncate(&name)
                ),
                self.src.at(el.start),
            );
            self.file.diagnostics.push(dg);
        }
    }

    /// A bare `SW.Blocks.CompileUnit` root: one network of a synthetic FC named after the file.
    fn fragment(&mut self, h: Head) -> Result<(), XmlError> {
        let at = h.start;
        let Some(cu) = self.subtree(h, "a compile unit")? else {
            return Ok(());
        };
        let d = diag(
            "simaticml.fragment",
            Severity::Warning,
            "the file is a single compile unit; it is read as the only network of a block named after the file (no interface: every local is unresolved)",
            self.src.at(at),
        );
        self.file.diagnostics.push(d);
        let mut u = Unit::new(
            Sik::siemens_unit(&self.device, "", &self.stem),
            UnitKind::Fc,
            self.stem.clone(),
        );
        let n = self.network(&mut u, &cu, 1);
        u.language = n.language.clone();
        u.provenance = vec![self.src.sref(cu.start, cu.end, Some(&u.sik), None, None)];
        u.body = Some(Body::Networks(vec![n]));
        self.file.units.push(u);
        Ok(())
    }

    /// FR-002/IR-07: an unsupported namespace version makes every code unit of the file opaque.
    fn make_unsupported_opaque(&mut self) {
        for u in &mut self.file.units {
            if is_code(u.kind) {
                u.body = Some(Body::Opaque(OpaqueBody {
                    reason: OpaqueReason::Other("unsupported-version".to_owned()),
                    operand_set: Fact::unknown("unsupported-version"),
                    content_status: ContentStatus::Visible,
                    content_digest: Some(self.file_sha),
                }));
            }
        }
        let d = diag(
            "simaticml.unsupported-version",
            Severity::Blocking,
            "the file uses an unsupported namespace version; its code units are opaque (FR-002)",
            self.src.at(0),
        );
        self.file.diagnostics.push(d);
    }
}
