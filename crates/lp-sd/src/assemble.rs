//! Assembles LPIR units from an `.s7dcl` file (see the crate documentation).

use std::collections::{BTreeMap, BTreeSet};

use lp_canon::Sha256Digest;
use lp_ir::{
    ArtefactFormat, AttrClass, Body, ContentStatus, Diagnostic, ExprId, ExprPool, Fact, FactSource,
    Language, Location, MultilingualText, Network, NetworkContent, NetworkOps, NodeKey, Op, OpKind,
    OpOrder, OpaqueBody, OpaqueReason, Protection, PseudoKind, Safety, SafetyClass, Severity, Sik,
    SourceRef, Span, Unit, UnitKind, VendorKey, Widening,
};
use lp_lower::graph::{FoldInput, FoldLimits, LpCatalog, fold_graph};
use lp_lower::lines::LineIndex;
use lp_lower::{LoweredFile, StOptions, TextOrigin, UnparsedRegion};
use lp_model::scope::{GlobalScope, NameTable};
use lp_st::{Dialect, SyntaxKind};

use crate::error::SdError;
use crate::graph;
use crate::pragma::Pragma;
use crate::precise;
use crate::resolve::{GlobalRef, Resolver};
use crate::structure::{self, Block, BlockNs, NetSlice, Part};
use crate::tokens::{Toks, unquote};
use crate::{NetworkKind, SdFile, SdNetwork, SdOptions};

/// Key of a [`MultilingualText`] entry that holds an unresolved `.s7res` text id (a BCP 47
/// private-use tag, so it cannot clash with a culture).
pub(crate) const MLC_KEY: &str = "x-mlc";

/// Prefix of unit attributes that keep network pragma entries other than language and texts.
pub(crate) const ATTR_NETWORK_PRAGMA: &str = "lp.sd.network.";

/// Widening reason of provisional SD graphical ops (IR-39).
const WIDEN_PROVISIONAL: &str = "sd-graphical-provisional";
/// Widening reason when a network calls user blocks whose effects are not visible here.
const WIDEN_CALL: &str = "sd-call-effects";

/// Source positions of one artefact.
pub(crate) struct Src<'a> {
    pub path: &'a str,
    pub sha: Sha256Digest,
    pub text: &'a str,
    pub lines: LineIndex,
}

impl Src<'_> {
    pub fn span(&self, start: usize, end: usize) -> Span {
        let (line, col) = self.lines.position(self.text, start);
        let (end_line, end_col) = self.lines.position(self.text, end.max(start));
        Span {
            line,
            col,
            end_line,
            end_col,
        }
    }

    pub fn sref(
        &self,
        start: usize,
        end: usize,
        unit: Option<&Sik>,
        ordinal: Option<u32>,
    ) -> SourceRef {
        let span = self.span(start, end);
        let mut r = SourceRef::artefact(self.sha, self.path, ArtefactFormat::SimaticSdDcl);
        r.unit = unit.cloned();
        r.network_ordinal = ordinal;
        r.vendor_key = VendorKey::Line(span.line);
        r.span = Some(span);
        r
    }

    pub fn diag(
        &self,
        code: &str,
        severity: Severity,
        message: impl Into<String>,
        (start, end): (usize, usize),
        unit: Option<&Sik>,
        ordinal: Option<u32>,
    ) -> Diagnostic {
        Diagnostic {
            code: code.to_owned(),
            severity,
            message: message.into(),
            source: Some(self.sref(start, end, unit, ordinal)),
        }
    }

    pub fn err(&self, e: &SdError, unit: Option<&Sik>, ordinal: Option<u32>) -> Diagnostic {
        self.diag(
            e.code,
            Severity::Blocking,
            e.message.clone(),
            (e.start, e.end),
            unit,
            ordinal,
        )
    }
}

fn rejected(bytes: &[u8], path: &str, code: &str, message: &str) -> SdFile {
    let sha = lp_canon::sha256(bytes);
    let mut source = SourceRef::artefact(sha, path, ArtefactFormat::SimaticSdDcl);
    source.span = Some(Span {
        line: 1,
        col: 1,
        end_line: 1,
        end_col: 1,
    });
    let hex = sha.to_hex();
    SdFile {
        lowered: LoweredFile {
            units: Vec::new(),
            tags: BTreeMap::new(),
            diagnostics: vec![Diagnostic {
                code: code.to_owned(),
                severity: Severity::Blocking,
                message: format!("{message}; the file is listed as one unparsed region"),
                source: Some(source.clone()),
            }],
            unparsed: vec![UnparsedRegion {
                reason: code.trim_start_matches("sd.").to_owned(),
                source,
                digest: hex.get(..16).unwrap_or(&hex).to_owned(),
            }],
            lossless: false,
        },
        networks: Vec::new(),
    }
}

/// Global scope: the file's own symbols first, then `externals` (SD-20): the flat table of
/// the file's symbols followed by every entry of `externals`, with `externals`' shared base
/// shared rather than copied (`lp-model` LM-25), so a project read is near-linear.
fn global_scope(lowered: &LoweredFile, externals: &GlobalScope) -> GlobalScope {
    // Namespaced units under their qualified names (lp-lower L-17, SD-18).
    let own = lowered.global_scope();
    GlobalScope {
        blocks: NameTable::layered(own.blocks, &externals.blocks),
        types: NameTable::layered(own.types, &externals.types),
        tags: NameTable::layered(own.tags, &externals.tags),
    }
}

#[allow(clippy::too_many_lines)] // the per-block pipeline, kept in one place
pub(crate) fn read(
    bytes: &[u8],
    path: &str,
    options: &SdOptions,
    externals: &GlobalScope,
) -> SdFile {
    if bytes.len() > options.limits.max_input_bytes() {
        return rejected(
            bytes,
            path,
            "sd.too-large",
            &format!(
                "input is {} bytes; the limit is {} bytes",
                bytes.len(),
                options.limits.max_input_bytes()
            ),
        );
    }
    let text = match std::str::from_utf8(bytes) {
        Ok(t) => t,
        Err(e) => {
            return rejected(
                bytes,
                path,
                "sd.invalid-utf8",
                &format!(
                    "input is not valid UTF-8 (first invalid byte at offset {})",
                    e.valid_up_to()
                ),
            );
        }
    };
    let origin = TextOrigin::file(path, bytes, ArtefactFormat::SimaticSdDcl);
    let st = StOptions {
        dialect: Dialect::SiemensScl,
        device: options.device.clone(),
        namespace: options.namespace.clone(),
        limits: options.st_limits,
    };
    let toks = Toks::lex(text, &options.st_limits);
    let scan = structure::scan(&toks, options.limits);
    let skeleton = structure::skeleton(text, &scan.blanks);
    let mut lowered = lp_lower::lower_st_source_with(skeleton.as_bytes(), &origin, &st, externals);
    let src = Src {
        path,
        sha: origin.artefact_sha256,
        text,
        lines: LineIndex::new(text),
    };
    for e in &scan.errors {
        lowered.diagnostics.push(src.err(e, None, None));
    }
    if let Some(&first) = scan.root_ns.first() {
        lowered.diagnostics.push(src.diag(
            "sd.root-namespace",
            Severity::Info,
            format!(
                "{} type reference(s) written `_.Name` are read as `Name` (root namespace; \
                 UNVERIFIED)",
                scan.root_ns.len()
            ),
            (first, first + 2),
            None,
            None,
        ));
    }
    if let Some(&first) = scan.root_ns_in_namespace.first() {
        lowered.diagnostics.push(src.diag(
            "sd.root-namespace-in-namespace",
            Severity::Blocking,
            format!(
                "{} type reference(s) written `_.Name` inside a NAMESPACE block are not read \
                 (an explicit root reference must not resolve in the own namespace; UNVERIFIED)",
                scan.root_ns_in_namespace.len()
            ),
            (first, first + 2),
            None,
            None,
        ));
    }
    let globals = global_scope(&lowered, externals);
    let device = Sik::device(&options.device);
    let mut networks = Vec::new();
    let mut used: BTreeSet<usize> = BTreeSet::new();
    for block in &scan.blocks {
        let Some(idx) = find_unit(&lowered.units, block, &options.namespace, &used) else {
            if block.parts.iter().any(|p| matches!(p, Part::Network(_))) {
                let (start, end) = block_range(&toks, block);
                lowered.diagnostics.push(src.diag(
                    "sd.block-not-lowered",
                    Severity::Blocking,
                    "the block's declarations were not lowered; its networks are listed as one \
                     unparsed region",
                    (start, end),
                    None,
                    None,
                ));
                let digest = lp_canon::sha256(toks_text(&toks, block).as_bytes()).to_hex();
                lowered.unparsed.push(UnparsedRegion {
                    reason: "networks-without-unit".to_owned(),
                    source: src.sref(start, end, None, None),
                    digest: digest.get(..16).unwrap_or(&digest).to_owned(),
                });
            }
            continue;
        };
        used.insert(idx);
        let Some(unit) = lowered.units.get_mut(idx) else {
            continue;
        };
        let mut cx = UnitBuild {
            src: &src,
            toks: &toks,
            options,
            st: &st,
            globals: &globals,
            device: device.clone(),
            f_evidence: BTreeSet::new(),
            diags: Vec::new(),
            infos: Vec::new(),
            languages: BTreeSet::new(),
            graphical: 0,
            provisional_why: Vec::new(),
        };
        let header = HeaderInfo::apply(&mut cx, unit, block.header.as_ref());
        if block.kw.is_code() {
            if unit.protection.value() == Some(&Protection::KnowHowProtected) {
                cx.diags.push(src.diag(
                    "sd.know-how-protected",
                    Severity::Warning,
                    "know-how-protected block: its body is kept opaque and is not read",
                    block_range(&toks, block),
                    Some(&unit.sik),
                    None,
                ));
                unit.body = Some(Body::Opaque(OpaqueBody {
                    reason: OpaqueReason::KnowHowProtected,
                    operand_set: Fact::unknown("know-how-protected"),
                    content_status: ContentStatus::Invisible,
                    content_digest: None,
                }));
            } else if !block.parts.is_empty() {
                cx.body(unit, block, &header);
            }
            set_language(unit, &header, &cx.languages);
        }
        set_safety(&mut cx, unit, &header, block);
        if cx.graphical > 0 {
            cx.diags.push(Diagnostic {
                code: "sd.graphical-provisional".to_owned(),
                severity: Severity::Info,
                message: format!(
                    "{} LAD/FBD network(s) are provisional (IR-39): the graph is recorded, the \
                     effects are one opaque op over the named variables; outside the documented \
                     SD subset (SD-19): {}",
                    cx.graphical,
                    cx.provisional_why
                        .iter()
                        .map(|(n, why)| format!("network {n}: {why}"))
                        .collect::<Vec<_>>()
                        .join("; ")
                ),
                source: Some(src.sref(
                    toks.start(block.kw_tok),
                    toks.end(block.kw_tok),
                    Some(&unit.sik),
                    None,
                )),
            });
        }
        unit.diagnostics.append(&mut cx.diags);
        networks.append(&mut cx.infos);
    }
    SdFile { lowered, networks }
}

fn block_range(t: &Toks<'_>, b: &Block) -> (usize, usize) {
    let start = b.header.as_ref().map_or(t.start(b.kw_tok), |p| p.start);
    let end = b
        .parts
        .iter()
        .map(|p| match p {
            Part::Network(n) => n.end,
            Part::Stray { to, .. } => t.start(*to),
        })
        .max()
        .unwrap_or(t.end(b.kw_tok));
    (start, end)
}

fn toks_text(t: &Toks<'_>, b: &Block) -> String {
    let mut s = String::new();
    for p in &b.parts {
        match p {
            Part::Network(n) => s.push_str(&t.normalised(n.net_tok, n.body.1 + 1)),
            Part::Stray { from, to } => s.push_str(&t.normalised(*from, *to)),
        }
        s.push('\n');
    }
    s
}

fn find_unit(units: &[Unit], b: &Block, default_ns: &str, used: &BTreeSet<usize>) -> Option<usize> {
    let name = b.name.as_deref()?;
    let code = b.kw.is_code();
    // A block is matched only with a unit of its own namespace (SD-18).
    let ns = match &b.ns {
        BlockNs::Root => default_ns,
        BlockNs::Named(n) => n.as_str(),
        BlockNs::Unusable => return None,
    };
    let fits = |u: &Unit| {
        let is_code = matches!(
            u.kind,
            UnitKind::Fb | UnitKind::Fc | UnitKind::Ob | UnitKind::Program | UnitKind::Function
        );
        is_code == code && u.namespace.as_deref().unwrap_or("") == ns
    };
    let pick = |exact: bool| {
        units.iter().enumerate().find_map(|(i, u)| {
            let same = if exact {
                u.name == name
            } else {
                u.name.eq_ignore_ascii_case(name)
            };
            (same && fits(u) && !used.contains(&i)).then_some(i)
        })
    };
    pick(true).or_else(|| pick(false))
}

/// What the header pragma says.
#[derive(Debug, Default)]
pub(crate) struct HeaderInfo {
    preferred: Option<String>,
    language: Option<String>,
    safety: Option<String>,
}

impl HeaderInfo {
    fn apply(cx: &mut UnitBuild<'_, '_>, unit: &mut Unit, p: Option<&Pragma>) -> Self {
        let mut h = Self::default();
        let Some(p) = p else { return h };
        unit.provenance
            .push(cx.src.sref(p.start, p.end, Some(&unit.sik), None));
        for e in &p.entries {
            let upper = e.name.to_ascii_uppercase();
            let class = match upper.as_str() {
                "S7_OPTIMIZED" | "S7_SAFETY" | "S7_IECCHECK" | "S7_STANDARDRETAIN" => {
                    AttrClass::Semantic
                }
                "S7_VERSION"
                | "S7_AUTHOR"
                | "S7_FAMILY"
                | "S7_EDITORMODE"
                | "S7_BLOCKNUMBER"
                | "S7_BLOCKTITLE"
                | "S7_BLOCKCOMMENT"
                | "S7_PREFERREDLANGUAGE"
                | "S7_LANGUAGE" => AttrClass::Presentation,
                _ => AttrClass::Unknown,
            };
            unit.attributes
                .insert(e.name.clone(), e.value.clone(), class);
            match upper.as_str() {
                "S7_PREFERREDLANGUAGE" => h.preferred = Some(e.value.clone()),
                "S7_LANGUAGE" => h.language = Some(e.value.clone()),
                "S7_SAFETY" => h.safety = Some(e.value.clone()),
                "S7_BLOCKNUMBER" => {
                    unit.number = Some(match e.value.trim().parse::<i64>() {
                        Ok(n) if n >= 0 => Fact::exported(n),
                        _ => {
                            cx.diags.push(cx.src.diag(
                                "sd.block-number",
                                Severity::Warning,
                                format!("S7_BlockNumber `{}` is not a block number", e.value),
                                (e.start, e.end),
                                Some(&unit.sik),
                                None,
                            ));
                            Fact::unknown("sd-invalid-block-number")
                        }
                    });
                }
                "S7_BLOCKTITLE" => {
                    unit.title.0.insert(MLC_KEY.to_owned(), e.value.clone());
                }
                "S7_BLOCKCOMMENT" => {
                    unit.comment.0.insert(MLC_KEY.to_owned(), e.value.clone());
                }
                _ => {}
            }
            // Know-how protection: no SD sample shows it; any protection-looking pragma name is
            // taken as protection (conservative, UNVERIFIED; DESIGN_NOTES SD-11).
            let lower = e.name.to_ascii_lowercase();
            if (lower.contains("knowhow")
                || lower.contains("know_how")
                || lower.contains("protect"))
                && !e.value.eq_ignore_ascii_case("false")
            {
                unit.protection = Fact::known(Protection::KnowHowProtected, FactSource::Inferred);
            }
        }
        h
    }
}

/// Maps an `S7_Language` value: (IR language, graphical, safety evidence).
fn language_of(value: &str) -> (Language, bool, bool) {
    match value.to_ascii_uppercase().as_str() {
        "LAD" => (Language::Lad, true, false),
        "FBD" => (Language::Fbd, true, false),
        "F_LAD" => (Language::Lad, true, true),
        "F_FBD" => (Language::Fbd, true, true),
        "SCL" => (Language::Scl, false, false),
        "STL" => (Language::Stl, false, false),
        "GRAPH" => (Language::Graph, false, false),
        _ => (Language::Other(value.to_owned()), false, false),
    }
}

fn set_language(unit: &mut Unit, h: &HeaderInfo, seen: &BTreeSet<Language>) {
    if let Some(v) = h.preferred.as_deref().or(h.language.as_deref()) {
        unit.language = Fact::exported(language_of(v).0);
        return;
    }
    let mut it = seen.iter();
    match (it.next(), it.next()) {
        (Some(l), None) => unit.language = Fact::known(l.clone(), FactSource::Inferred),
        (Some(_), Some(_)) => unit.language = Fact::known(Language::Mixed, FactSource::Inferred),
        // lp-lower's default (SCL) is not evidence for an SD block.
        _ => unit.language = Fact::unknown("sd-no-language"),
    }
}

fn set_safety(cx: &mut UnitBuild<'_, '_>, unit: &mut Unit, h: &HeaderInfo, block: &Block) {
    unit.safety = match h.safety.as_deref() {
        Some(v) if v.eq_ignore_ascii_case("TRUE") => {
            Safety::new(SafetyClass::Safety, "sd-pragma:S7_Safety=TRUE")
        }
        _ if !cx.f_evidence.is_empty() => {
            let ev: Vec<&str> = cx.f_evidence.iter().map(String::as_str).collect();
            cx.diags.push(cx.src.diag(
                "sd.safety-inferred",
                Severity::Warning,
                format!(
                    "no S7_Safety pragma, but F-system evidence was found ({}); the unit is flagged \
                     as safety (inferred)",
                    ev.join(", ")
                ),
                (cx.toks.start(block.kw_tok), cx.toks.end(block.kw_tok)),
                Some(&unit.sik),
                None,
            ));
            Safety::new(SafetyClass::Safety, format!("sd-inferred:{}", ev.join(",")))
        }
        Some(v) => Safety::new(
            SafetyClass::Unknown,
            format!("sd-pragma:S7_Safety={v} (meaning UNVERIFIED)"),
        ),
        None => Safety::new(
            SafetyClass::Unknown,
            "sd: no S7_Safety pragma (absence does not prove standard code; UNVERIFIED)",
        ),
    };
}

struct UnitBuild<'a, 't> {
    src: &'a Src<'a>,
    toks: &'a Toks<'t>,
    options: &'a SdOptions,
    st: &'a StOptions,
    globals: &'a GlobalScope,
    device: Sik,
    f_evidence: BTreeSet<String>,
    diags: Vec<Diagnostic>,
    infos: Vec<SdNetwork>,
    languages: BTreeSet<Language>,
    graphical: usize,
    /// Why each provisional graphical network is not read precisely (SD-19).
    provisional_why: Vec<(u32, String)>,
}

/// What a graphical network needs besides its text.
struct GraphicalCx<'g, 'a> {
    r: &'g Resolver<'a>,
    /// The unit before its body was assembled (interface for the fold).
    snapshot: &'g Unit,
    sik: &'g Sik,
    ordinal: u32,
    sref: &'g SourceRef,
    /// The network language is an exported `S7_Language` of `LAD` or `FBD`.
    lang_exported: bool,
}

fn short(hex: &str) -> &str {
    hex.get(..16).unwrap_or(hex)
}

/// One opaque op that reads and writes `operands` (IR-21), with a digest state location.
fn opaque_ops(
    reason: OpaqueReason,
    mut operands: BTreeSet<Location>,
    state: String,
    widening: BTreeSet<Widening>,
    provenance: Vec<SourceRef>,
    graph: bool,
) -> NetworkOps {
    let mut exprs = ExprPool::new();
    let guard = exprs.true_().unwrap_or(ExprId(0));
    if widening
        .iter()
        .any(|w| matches!(w, Widening::PointerTarget))
        || widening.contains(&Widening::Other(WIDEN_CALL.to_owned()))
    {
        operands.insert(Location::top());
    }
    let mut op = Op::new(
        OpKind::Opaque {
            reason,
            reads: operands.clone(),
            writes: operands,
            state: Location::pseudo(PseudoKind::State, state),
            content_status: ContentStatus::Visible,
        },
        guard,
    );
    op.widening = widening;
    op.provenance = provenance;
    NetworkOps {
        exprs,
        ops: vec![op],
        order: if graph {
            OpOrder::Partial {
                before: BTreeSet::new(),
            }
        } else {
            OpOrder::Sequential
        },
    }
}

/// Operands named by tokens `from..to` (a coarse scan for content that did not parse).
fn token_operands(t: &Toks<'_>, from: usize, to: usize, r: &Resolver<'_>) -> BTreeSet<Location> {
    let mut out = BTreeSet::new();
    let mut i = from;
    while i < to {
        if t.is_wire(i) {
            i += 3;
            continue;
        }
        let prev_dot = i > from && t.kind(i - 1) == SyntaxKind::DOT;
        match t.kind(i) {
            SyntaxKind::HASH
                if i + 1 < to
                    && (t.is_wordlike(i + 1) || t.kind(i + 1) == SyntaxKind::QUOTED_IDENT) =>
            {
                if !prev_dot {
                    out.insert(r.local_location(&unquote(t.text_of(i + 1))));
                }
                i += 2;
                continue;
            }
            SyntaxKind::QUOTED_IDENT if !prev_dot => {
                out.extend(r.global_location(&unquote(t.text_of(i))));
            }
            SyntaxKind::DIRECT_ADDRESS if !prev_dot => {
                out.insert(r.address_location(t.text_of(i)));
            }
            SyntaxKind::IDENT if !prev_dot && !t.is_wire(i) => {
                let name = t.text_of(i);
                if r.local_symbol(name).is_some() {
                    out.insert(r.local_location(name));
                } else if matches!(r.global(name), GlobalRef::Tag { .. } | GlobalRef::Db { .. }) {
                    out.extend(r.global_location(name));
                }
            }
            SyntaxKind::CARET => {
                out.insert(Location::top());
            }
            _ => {}
        }
        i += 1;
    }
    out
}

impl UnitBuild<'_, '_> {
    fn body(&mut self, unit: &mut Unit, block: &Block, header: &HeaderInfo) {
        let resolver = Resolver::new(
            &unit.interface,
            self.globals,
            unit.namespace.as_deref().unwrap_or(""),
            self.device.clone(),
        );
        let snapshot = unit.clone();
        let mut nets: Vec<Network> = Vec::new();
        // Text before the first network (lowered by lp-lower from the skeleton).
        match unit.body.take() {
            Some(Body::Networks(pre)) => {
                for n in pre {
                    let blank = n.ops.ops.is_empty()
                        && match &n.content {
                            NetworkContent::Text(t) => t.text.trim().is_empty(),
                            NetworkContent::Empty => true,
                            _ => false,
                        };
                    if !blank {
                        self.text_before(&n, &unit.sik);
                        self.infos.push(SdNetwork {
                            unit: unit.sik.clone(),
                            ordinal: n.ordinal,
                            kind: NetworkKind::Text,
                            language: String::new(),
                            digest: None,
                            provisional: None,
                        });
                        nets.push(n);
                    }
                }
            }
            Some(Body::Opaque(ob)) => {
                let ordinal = 1;
                let kw = block.kw_tok;
                let prov = vec![self.src.sref(
                    self.toks.start(kw),
                    self.toks.end(kw),
                    Some(&unit.sik),
                    Some(ordinal),
                )];
                let state = format!(
                    "sd-text:{}",
                    ob.content_digest
                        .map(|d| short(&d.to_hex()).to_owned())
                        .unwrap_or_default()
                );
                let operands = ob.operand_set.value().cloned().unwrap_or_default();
                let mut n = Network::new(
                    ordinal,
                    Fact::exported(Language::Scl),
                    NetworkContent::Opaque {
                        reason: ob.reason.clone(),
                    },
                    opaque_ops(
                        ob.reason,
                        operands,
                        state,
                        BTreeSet::new(),
                        prov.clone(),
                        false,
                    ),
                );
                n.provenance = prov;
                self.diags.push(Diagnostic {
                    code: "sd.text-before-networks".to_owned(),
                    severity: Severity::Warning,
                    message: "text before the first network did not parse; it is kept as an \
                              opaque network"
                        .to_owned(),
                    source: unit.provenance.first().cloned(),
                });
                self.infos.push(SdNetwork {
                    unit: unit.sik.clone(),
                    ordinal,
                    kind: NetworkKind::Opaque,
                    language: String::new(),
                    digest: None,
                    provisional: None,
                });
                nets.push(n);
            }
            None => {}
        }
        for part in &block.parts {
            let ordinal = u32::try_from(nets.len() + 1).unwrap_or(u32::MAX);
            let net = match part {
                Part::Stray { from, to } => self.stray(&resolver, &unit.sik, ordinal, *from, *to),
                Part::Network(ns) => self.network(&resolver, &snapshot, unit, ordinal, ns, header),
            };
            nets.push(net);
        }
        unit.body = Some(Body::Networks(nets));
    }

    fn text_before(&mut self, n: &Network, sik: &Sik) {
        self.diags.push(Diagnostic {
            code: "sd.text-before-networks".to_owned(),
            severity: Severity::Warning,
            message: "statements before the first network are not an SD layout seen in samples; \
                      they are lowered as SCL network 1"
                .to_owned(),
            source: n.provenance.first().cloned().map(|mut r| {
                r.unit = Some(sik.clone());
                r
            }),
        });
    }

    fn stray(
        &mut self,
        r: &Resolver<'_>,
        sik: &Sik,
        ordinal: u32,
        from: usize,
        to: usize,
    ) -> Network {
        let t = self.toks;
        let (start, end) = (t.start(from), t.end(to.saturating_sub(1).max(from)));
        let digest = lp_canon::sha256(t.normalised(from, to).as_bytes()).to_hex();
        self.diags.push(self.src.diag(
            "sd.stray-content",
            Severity::Blocking,
            "content between networks that is not a network; kept as an opaque network",
            (start, end),
            Some(sik),
            Some(ordinal),
        ));
        let sref = self.src.sref(start, end, Some(sik), Some(ordinal));
        let mut n = Network::new(
            ordinal,
            Fact::unknown("sd-stray-content"),
            NetworkContent::Opaque {
                reason: OpaqueReason::ParseFailure,
            },
            opaque_ops(
                OpaqueReason::ParseFailure,
                token_operands(t, from, to, r),
                format!("sd-stray:{}", short(&digest)),
                BTreeSet::new(),
                vec![sref.clone()],
                false,
            ),
        );
        n.provenance = vec![sref];
        self.infos.push(SdNetwork {
            unit: sik.clone(),
            ordinal,
            kind: NetworkKind::Opaque,
            language: String::new(),
            digest: Some(digest),
            provisional: None,
        });
        n
    }

    #[allow(clippy::too_many_lines)] // one branch per network kind, kept together
    fn network(
        &mut self,
        r: &Resolver<'_>,
        snapshot: &Unit,
        unit: &mut Unit,
        ordinal: u32,
        ns: &NetSlice,
        header: &HeaderInfo,
    ) -> Network {
        let t = self.toks;
        let sik = unit.sik.clone();
        let sref = self.src.sref(ns.start, ns.end, Some(&sik), Some(ordinal));
        // Network pragma: language, texts, other entries.
        let mut title = MultilingualText::new();
        let mut comment = MultilingualText::new();
        let mut lang_text: Option<(String, bool)> = None;
        let mut digest_pragmas: BTreeMap<String, String> = BTreeMap::new();
        if let Some(p) = &ns.pragma {
            for e in &p.entries {
                match e.name.to_ascii_uppercase().as_str() {
                    "S7_LANGUAGE" => lang_text = Some((e.value.clone(), true)),
                    "S7_NETWORKTITLE" => {
                        title.0.insert(MLC_KEY.to_owned(), e.value.clone());
                    }
                    "S7_NETWORKCOMMENT" => {
                        comment.0.insert(MLC_KEY.to_owned(), e.value.clone());
                    }
                    _ => {
                        unit.attributes.insert(
                            format!("{ATTR_NETWORK_PRAGMA}{ordinal}.{}", e.name),
                            e.value.clone(),
                            AttrClass::Unknown,
                        );
                        digest_pragmas.insert(e.name.clone(), e.value.clone());
                    }
                }
            }
        }
        if lang_text.is_none() {
            lang_text = header.language.clone().map(|l| (l, false));
        }
        let (from, to) = ns.body;
        let mut info = SdNetwork {
            unit: sik.clone(),
            ordinal,
            kind: NetworkKind::Opaque,
            language: lang_text
                .as_ref()
                .map(|(l, _)| l.clone())
                .unwrap_or_default(),
            digest: None,
            provisional: None,
        };
        let starts_with_rung = from >= to || t.is_word(from, "RUNG");
        let (language, graphical, f_lang) = match &lang_text {
            Some((l, _)) => language_of(l),
            None if starts_with_rung => (Language::Other(String::new()), true, false),
            None => (Language::Other(String::new()), false, false),
        };
        let lang_fact = match &lang_text {
            Some((_, true)) => Fact::exported(language.clone()),
            Some((_, false)) => Fact::known(language.clone(), FactSource::Inferred),
            None => Fact::unknown("sd-no-network-language"),
        };
        if lang_text.is_some() {
            self.languages.insert(language.clone());
        }
        if f_lang {
            self.f_evidence
                .insert(format!("network language {}", info.language));
        }
        if !ns.terminated {
            self.diags.push(self.src.diag(
                "sd.network-unterminated",
                Severity::Blocking,
                "NETWORK without END_NETWORK; the network is kept opaque",
                (ns.start, ns.end),
                Some(&sik),
                Some(ordinal),
            ));
        }
        let mut digest_pragmas_with_lang = digest_pragmas.clone();
        digest_pragmas_with_lang.insert("S7_Language".to_owned(), info.language.clone());
        let opaque = |reason: OpaqueReason, key: &str, info: &mut SdNetwork| {
            let digest = lp_canon::sha256(
                format!("{}\n{}", info.language, t.normalised(from, to)).as_bytes(),
            )
            .to_hex();
            let ops = opaque_ops(
                reason.clone(),
                token_operands(t, from, to, r),
                format!("{key}:{}", short(&digest)),
                BTreeSet::new(),
                vec![sref.clone()],
                graphical,
            );
            info.digest = Some(digest);
            info.kind = NetworkKind::Opaque;
            (NetworkContent::Opaque { reason }, ops)
        };
        let (content, ops, labels) = if !ns.terminated {
            let (c, o) = opaque(OpaqueReason::ParseFailure, "sd-network", &mut info);
            (c, o, BTreeSet::new())
        } else if language == Language::Scl {
            let (line, col) = self.src.lines.position(self.src.text, t.end(ns.net_tok));
            let inner_start = t.end(ns.net_tok);
            let inner_end = t.start(to);
            let inner = self.src.text.get(inner_start..inner_end).unwrap_or("");
            let origin = TextOrigin {
                path: self.src.path.to_owned(),
                artefact_sha256: self.src.sha,
                format: ArtefactFormat::SimaticSdDcl,
                line,
                col,
            };
            let lowered =
                lp_lower::lower_st_body(inner.as_bytes(), &origin, self.st, snapshot, self.globals);
            for mut d in lowered.diagnostics {
                if let Some(s) = &mut d.source {
                    s.network_ordinal = Some(ordinal);
                }
                self.diags.push(d);
            }
            let mut n = lowered.network;
            for op in &mut n.ops.ops {
                for p in &mut op.provenance {
                    p.network_ordinal = Some(ordinal);
                }
            }
            info.kind = NetworkKind::Scl;
            n.ordinal = ordinal;
            n.title = title;
            n.comment = comment;
            n.provenance = vec![sref];
            n.language = lang_fact;
            self.infos.push(info);
            return n;
        } else if graphical {
            let lang_exported = matches!(&lang_text, Some((_, true)));
            self.graphical_content(
                &GraphicalCx {
                    r,
                    snapshot,
                    sik: &sik,
                    ordinal,
                    sref: &sref,
                    lang_exported: lang_exported && !f_lang,
                },
                ns,
                &digest_pragmas_with_lang,
                &language,
                &mut info,
            )
            .unwrap_or_else(|| {
                let (c, o) = opaque(OpaqueReason::ParseFailure, "sd-network", &mut info);
                (c, o, BTreeSet::new())
            })
        } else {
            let reason = match &language {
                Language::Stl => OpaqueReason::Stl,
                Language::Graph => OpaqueReason::Graph,
                _ => OpaqueReason::Other(format!("sd-language:{}", info.language)),
            };
            self.diags.push(self.src.diag(
                "sd.language-unsupported",
                Severity::Warning,
                format!(
                    "network language `{}` is not modelled; the network is kept opaque",
                    info.language
                ),
                (ns.start, ns.end),
                Some(&sik),
                Some(ordinal),
            ));
            let (c, o) = opaque(reason, "sd-network", &mut info);
            (c, o, BTreeSet::new())
        };
        let mut n = Network::new(ordinal, lang_fact, content, ops);
        n.labels = labels;
        n.title = title;
        n.comment = comment;
        n.provenance = vec![sref];
        self.infos.push(info);
        n
    }

    /// Reads a parsed graphical network precisely when it stays inside the documented SD
    /// subset (`precise`, SD-19): the network is translated into SimaticML conventions and
    /// folded by `lp_lower::graph::fold_graph`, as a SimaticML LAD/FBD network is. `Err` gives
    /// the reason it stays provisional.
    fn fold_precise(
        &mut self,
        g: &GraphicalCx<'_, '_>,
        ast: &crate::rung::NetAst,
        language: &Language,
    ) -> Result<(NetworkOps, BTreeSet<String>), String> {
        if !g.lang_exported {
            return Err(
                "the network language is not an exported S7_Language LAD or FBD".to_owned(),
            );
        }
        let lang = match language {
            Language::Lad => precise::Lang::Lad,
            Language::Fbd => precise::Lang::Fbd,
            _ => return Err("the network language is not LAD or FBD".to_owned()),
        };
        let fg = precise::translate(ast, lang, g.r).map_err(|p| p.0)?;
        let node_refs: BTreeMap<NodeKey, SourceRef> = fg
            .spans
            .iter()
            .map(|(k, (s, e))| (*k, self.src.sref(*s, *e, Some(g.sik), Some(g.ordinal))))
            .collect();
        let catalog = LpCatalog::builtin();
        let folded = fold_graph(&FoldInput {
            graph: &fg.graph,
            unit: g.snapshot,
            globals: self.globals,
            catalog: &catalog,
            node_refs: &node_refs,
            network_ref: g.sref,
            limits: FoldLimits::default(),
        });
        if folded.opaque {
            let msg = folded
                .diagnostics
                .iter()
                .find(|d| d.severity == Severity::Blocking)
                .map_or_else(|| "the fold failed".to_owned(), |d| d.message.clone());
            return Err(format!("not folded ({msg})"));
        }
        for mut d in folded.diagnostics {
            if let Some(s) = &mut d.source {
                s.unit = Some(g.sik.clone());
                s.network_ordinal = Some(g.ordinal);
            }
            self.diags.push(d);
        }
        Ok((folded.ops, folded.labels))
    }

    /// A graphical network; `None` if it does not parse (diagnostics are already reported).
    fn graphical_content(
        &mut self,
        g: &GraphicalCx<'_, '_>,
        ns: &NetSlice,
        pragmas: &BTreeMap<String, String>,
        language: &Language,
        info: &mut SdNetwork,
    ) -> Option<(NetworkContent, NetworkOps, BTreeSet<String>)> {
        let (r, sik, ordinal, sref) = (g.r, g.sik, g.ordinal, g.sref);
        let (from, to) = ns.body;
        let ast = match crate::rung::parse_network(self.toks, from, to, self.options.limits) {
            Ok(a) => a,
            Err(e) => {
                self.diags.push(self.src.err(&e, Some(sik), Some(ordinal)));
                return None;
            }
        };
        let problems = graph::check_wires(&ast);
        if !problems.is_empty() {
            for (code, msg, s, e) in problems {
                self.diags.push(self.src.diag(
                    code,
                    Severity::Blocking,
                    msg,
                    (s, e),
                    Some(sik),
                    Some(ordinal),
                ));
            }
            return None;
        }
        let built = graph::build(&ast, r);
        let size = built.graph.nodes.len()
            + built
                .graph
                .wires
                .iter()
                .map(|w| w.sinks.len())
                .sum::<usize>();
        if size > self.options.limits.max_network_elements() {
            self.diags.push(self.src.diag(
                "sd.limit",
                Severity::Blocking,
                format!(
                    "network has {size} graph elements; the limit is {}",
                    self.options.limits.max_network_elements()
                ),
                (ns.start, ns.end),
                Some(sik),
                Some(ordinal),
            ));
            return None;
        }
        for (code, msg, s, e) in &built.notes {
            self.diags.push(self.src.diag(
                code,
                Severity::Warning,
                msg.clone(),
                (*s, *e),
                Some(sik),
                Some(ordinal),
            ));
        }
        self.f_evidence.extend(built.f_evidence.iter().cloned());
        let canonical = graph::canonical(&ast, language.as_str(), pragmas);
        let digest = lp_canon::sha256(&lp_canon::to_canonical_bytes(&canonical)).to_hex();
        info.digest = Some(digest.clone());
        if built.empty {
            info.kind = NetworkKind::Empty;
            return Some((
                NetworkContent::Empty,
                NetworkOps::empty_graph(),
                built.labels,
            ));
        }
        let why = match self.fold_precise(g, &ast, language) {
            Ok((ops, labels)) => {
                info.kind = NetworkKind::Folded;
                return Some((NetworkContent::Graph(built.graph), ops, labels));
            }
            Err(why) => why,
        };
        info.kind = NetworkKind::Graphical;
        info.provisional = Some(why.clone());
        self.graphical += 1;
        self.provisional_why.push((ordinal, why));
        let mut widening = BTreeSet::new();
        widening.insert(Widening::Other(WIDEN_PROVISIONAL.to_owned()));
        if built.calls_block {
            widening.insert(Widening::Other(WIDEN_CALL.to_owned()));
        }
        if built.pointer_like {
            widening.insert(Widening::PointerTarget);
        }
        let mut provenance = vec![sref.clone()];
        for (s, e) in built.spans.values() {
            provenance.push(self.src.sref(*s, *e, Some(sik), Some(ordinal)));
        }
        let ops = opaque_ops(
            OpaqueReason::SdGraphicalProvisional,
            built.operands.clone(),
            format!("sd-graphical:{}", short(&digest)),
            widening,
            provenance,
            true,
        );
        Some((NetworkContent::Graph(built.graph), ops, built.labels))
    }
}

#[cfg(test)]
mod scope_tests {
    //! SD-20: the per-file scope answers exactly as the flat table built before (the file's
    //! symbols, then every entry of `externals` inserted after them), for every fixture, with
    //! `externals` in any layer shape and with clashing, shadowing and duplicate entries.
    #![allow(clippy::expect_used, reason = "unit tests")]

    use lp_model::scope::{GlobalKind, GlobalSymbol};

    use super::*;

    /// The flat table before SD-20 (the oracle), verbatim apart from the name.
    fn old_global_scope(lowered: &LoweredFile, externals: &GlobalScope) -> GlobalScope {
        let mut g = lowered.global_scope();
        for s in externals.blocks.iter() {
            g.blocks.insert(s.clone());
        }
        for s in externals.types.iter() {
            g.types.insert(s.clone());
        }
        for s in externals.tags.iter() {
            g.tags.insert(s.clone());
        }
        g
    }

    const FIXTURES: [&str; 11] = [
        "lad_fb",
        "data",
        "fbd_fc",
        "khp",
        "namespace",
        "namespace_root_prefix",
        "ob_header_language",
        "safety",
        "safety_inferred",
        "documented_subset",
        "broken",
    ];

    fn lowered(name: &str) -> LoweredFile {
        let path = format!("{}/tests/fixtures/{name}.s7dcl", env!("CARGO_MANIFEST_DIR"));
        let bytes = std::fs::read(&path).expect("fixture");
        crate::read_s7dcl(&bytes, &format!("{name}.s7dcl"), &SdOptions::default()).lowered
    }

    fn sym(name: &str, sik: &Sik, kind: GlobalKind) -> GlobalSymbol {
        GlobalSymbol {
            name: name.to_owned(),
            sik: sik.clone(),
            kind,
        }
    }

    /// Entries that clash with a file's own symbols: the same spelling (other SIK), the same
    /// SIK (other spelling), another letter case, and a name of their own.
    fn clashing(own: &GlobalScope) -> GlobalScope {
        let mut g = GlobalScope::new();
        let other = Sik::device("other");
        for (table, out) in [
            (&own.blocks, &mut g.blocks),
            (&own.types, &mut g.types),
            (&own.tags, &mut g.tags),
        ] {
            for s in table.iter() {
                out.insert(sym(&s.name, &other, s.kind.clone()));
                out.insert(sym(&format!("{}_x", s.name), &s.sik, s.kind.clone()));
                out.insert(sym(&s.name.to_ascii_uppercase(), &other, s.kind.clone()));
                out.insert(sym(&s.name.to_ascii_lowercase(), &s.sik, s.kind.clone()));
            }
        }
        g
    }

    /// `ext` as one layer, as a copy with everything on top, and split between both.
    fn shapes(ext: &GlobalScope) -> Vec<(GlobalScope, Option<GlobalScope>)> {
        let mut out = vec![(ext.clone(), None)];
        let base = GlobalScope::new();
        let mut top = base.clone();
        for s in ext.blocks.iter() {
            top.blocks.insert(s.clone());
        }
        for s in ext.types.iter() {
            top.types.insert(s.clone());
        }
        for s in ext.tags.iter() {
            top.tags.insert(s.clone());
        }
        out.push((top, Some(base)));
        let mut half = GlobalScope::new();
        let n = ext.blocks.len() / 2;
        for s in ext.blocks.iter().take(n) {
            half.blocks.insert(s.clone());
        }
        let keep = half.clone();
        for s in ext.blocks.iter().skip(n) {
            half.blocks.insert(s.clone());
        }
        for s in ext.types.iter() {
            half.types.insert(s.clone());
        }
        for s in ext.tags.iter() {
            half.tags.insert(s.clone());
        }
        out.push((half, Some(keep)));
        out
    }

    #[test]
    fn the_per_file_scope_is_the_flat_table() {
        let all: Vec<LoweredFile> = FIXTURES.iter().map(|f| lowered(f)).collect();
        let mut project = GlobalScope::new();
        for l in &all {
            let g = l.global_scope();
            for s in g.blocks.iter() {
                project.blocks.insert(s.clone());
            }
            for s in g.types.iter() {
                project.types.insert(s.clone());
            }
            for s in g.tags.iter() {
                project.tags.insert(s.clone());
            }
        }
        for (name, l) in FIXTURES.iter().zip(&all) {
            let own = l.global_scope();
            let mut ext = project.clone();
            let t = clashing(&own);
            for s in t.blocks.iter() {
                ext.blocks.insert(s.clone());
            }
            for s in t.types.iter() {
                ext.types.insert(s.clone());
            }
            for s in t.tags.iter() {
                ext.tags.insert(s.clone());
            }
            for (shape, _keep) in shapes(&ext) {
                let before = format!("{shape:?}");
                let new = global_scope(l, &shape);
                let old = old_global_scope(l, &shape);
                assert_eq!(format!("{new:?}"), format!("{old:?}"), "{name}");
                assert_eq!(new, old, "{name}");
                let names: BTreeSet<String> = old
                    .blocks
                    .iter()
                    .chain(old.types.iter())
                    .chain(old.tags.iter())
                    .flat_map(|s| {
                        [
                            s.name.clone(),
                            s.name.to_ascii_uppercase(),
                            s.name.to_ascii_lowercase(),
                        ]
                    })
                    .collect();
                for n in &names {
                    for (a, b) in [
                        (&new.blocks, &old.blocks),
                        (&new.types, &old.types),
                        (&new.tags, &old.tags),
                    ] {
                        assert_eq!(a.lookup(n), b.lookup(n), "{name}: {n}");
                    }
                    for ns in [None, Some("Hall1.Press"), Some("Hall1")] {
                        assert_eq!(new.block_in(ns, n), old.block_in(ns, n), "{name}: {n}");
                    }
                }
                for s in old
                    .blocks
                    .iter()
                    .chain(old.types.iter())
                    .chain(old.tags.iter())
                {
                    for (a, b) in [
                        (&new.blocks, &old.blocks),
                        (&new.types, &old.types),
                        (&new.tags, &old.tags),
                    ] {
                        assert_eq!(a.by_sik(&s.sik), b.by_sik(&s.sik), "{name}");
                    }
                }
                // The caller's scope is never changed.
                assert_eq!(format!("{shape:?}"), before, "{name}");
            }
        }
    }
}
