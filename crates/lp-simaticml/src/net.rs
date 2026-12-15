//! One `SW.Blocks.CompileUnit` → one `Network` (`IR_SPEC.md` §4.10, §7).

use std::collections::BTreeSet;

use lp_canon::Sha256Digest;
use lp_ir::{
    ContentStatus, Diagnostic, ExprId, ExprPool, Fact, GraphL2, Language, Location, Network,
    NetworkContent, NetworkOps, NodeKey, Op, OpKind, OpOrder, OpaqueReason, PseudoKind, Severity,
    SourceRef, TextL2, TokenSpan, Unit, VendorKey, Widening,
};
use lp_lower::graph::{FoldInput, FoldLimits, InstructionCatalog, fold_graph};
use lp_lower::{StOptions, TextOrigin};
use lp_model::scope::GlobalScope;
use lp_st::Dialect;

use crate::ns::{Family, NsMatch, classify, nearest};
use crate::src::Src;
use crate::xml::El;
use crate::{flgnet, scl};

/// What a network needs from the reader.
pub(crate) struct NetCx<'x> {
    pub src: &'x Src<'x>,
    pub uris: &'x [String],
    pub globals: &'x GlobalScope,
    pub catalog: &'x dyn InstructionCatalog,
    pub device: &'x str,
    pub try_nearest_version: bool,
    pub st_limits: lp_st::Limits,
    pub fold_limits: FoldLimits,
}

/// Result of lowering one compile unit.
pub(crate) struct NetOut {
    pub network: Network,
    pub diagnostics: Vec<Diagnostic>,
    /// An unsupported namespace version was met (FR-002).
    pub unsupported_version: bool,
    /// Namespace URIs used.
    pub namespaces: BTreeSet<String>,
    /// Compile-unit attributes other than `NetworkSource`/`ProgrammingLanguage`.
    pub extra_attributes: Vec<(String, String)>,
}

/// The language of a `ProgrammingLanguage` value.
pub(crate) fn language(s: &str) -> Language {
    match s {
        "LAD" | "F_LAD" => Language::Lad,
        "FBD" | "F_FBD" => Language::Fbd,
        "SCL" | "F_SCL" => Language::Scl,
        "STL" | "F_STL" => Language::Stl,
        "GRAPH" => Language::Graph,
        "DB" | "F_DB" => Language::Data,
        other => Language::Other(other.to_owned()),
    }
}

/// Title/comment texts of an `ObjectList` (`MultilingualText CompositionName=...`).
pub(crate) fn texts(list: Option<&El>, which: &str) -> lp_ir::MultilingualText {
    let mut t = lp_ir::MultilingualText::new();
    let Some(list) = list else { return t };
    for m in list
        .children("MultilingualText")
        .filter(|m| m.attr("CompositionName") == Some(which))
    {
        for item in m
            .child("ObjectList")
            .into_iter()
            .flat_map(|o| o.children("MultilingualTextItem"))
        {
            if let Some(al) = item.child("AttributeList") {
                let culture = al.child("Culture").map(El::text).unwrap_or_default();
                let text = al.child("Text").map(El::text).unwrap_or_default();
                if !text.is_empty() {
                    t.0.insert(culture.trim().to_owned(), text);
                }
            }
        }
    }
    t
}

fn hex16(d: &Sha256Digest) -> String {
    let h = d.to_hex();
    h.get(..16).unwrap_or(&h).to_owned()
}

/// A network that is not modelled: one opaque op reading and writing `Top` with fresh state
/// keyed by the content digest (IR-21, IR-40).
pub(crate) fn opaque_network(
    ordinal: u32,
    lang: Fact<Language>,
    reason: OpaqueReason,
    digest: &Sha256Digest,
    source: SourceRef,
) -> Network {
    let mut pool = ExprPool::new();
    let t = pool.true_().unwrap_or(ExprId(0));
    let top = BTreeSet::from([Location::top()]);
    let mut op = Op::new(
        OpKind::Opaque {
            reason: reason.clone(),
            reads: top.clone(),
            writes: top,
            state: Location::pseudo(PseudoKind::State, format!("network:{}", hex16(digest))),
            content_status: ContentStatus::Visible,
        },
        t,
    );
    op.provenance = vec![source.clone()];
    let mut n = Network::new(
        ordinal,
        lang,
        NetworkContent::Opaque { reason },
        NetworkOps {
            exprs: pool,
            ops: vec![op],
            order: OpOrder::Partial {
                before: BTreeSet::new(),
            },
        },
    );
    n.provenance = vec![source];
    n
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

/// Lowers one compile unit of `unit`.
#[allow(clippy::too_many_lines)] // one arm per network-source family
pub(crate) fn compile_unit(cx: &NetCx<'_>, unit: &Unit, cu: &El, ordinal: u32) -> NetOut {
    let net_ref = cx
        .src
        .sref(cu.start, cu.end, Some(&unit.sik), Some(ordinal), None);
    let attrs = cu.child("AttributeList");
    let lang_text = attrs
        .and_then(|a| a.child("ProgrammingLanguage"))
        .map(|e| e.text().trim().to_owned());
    let lang = match &lang_text {
        Some(l) => Fact::exported(language(l)),
        None => unit.language.clone(),
    };
    let mut out = NetOut {
        network: Network::new(
            ordinal,
            lang.clone(),
            NetworkContent::Empty,
            NetworkOps::empty_graph(),
        ),
        diagnostics: Vec::new(),
        unsupported_version: false,
        namespaces: BTreeSet::new(),
        extra_attributes: Vec::new(),
    };
    for a in attrs.into_iter().flat_map(El::elems) {
        if !matches!(a.name.as_str(), "NetworkSource" | "ProgrammingLanguage") {
            out.extra_attributes
                .push((a.name.clone(), a.text().trim().to_owned()));
        }
    }
    let objects = cu.child("ObjectList");
    let finish = |mut n: Network, out: &mut NetOut| {
        n.title = texts(objects, "Title");
        n.comment = texts(objects, "Comment");
        if n.provenance.is_empty() {
            n.provenance = vec![net_ref.clone()];
        }
        out.network = n;
    };
    let source = attrs.and_then(|a| a.child("NetworkSource"));
    let Some(content) = source.and_then(|s| s.elems().next()) else {
        let n = Network::new(
            ordinal,
            lang,
            NetworkContent::Empty,
            NetworkOps::empty_graph(),
        );
        finish(n, &mut out);
        return out;
    };
    let uri = content
        .ns
        .and_then(|i| cx.uris.get(i as usize))
        .map(String::as_str);
    if let Some(u) = uri {
        out.namespaces.insert(u.to_owned());
    }
    let mut provisional = false;
    let family = match classify(uri) {
        NsMatch::Supported(h) => h.family,
        NsMatch::Unsupported { family, version } => {
            let near = cx
                .try_nearest_version
                .then(|| nearest(family, &version))
                .flatten();
            if let Some(h) = near {
                provisional = true;
                out.diagnostics.push(diag(
                    "simaticml.provisional-version",
                    Severity::Warning,
                    format!(
                        "namespace {} is not supported; read as version {} (provisional)",
                        uri.unwrap_or_default(),
                        h.version
                    ),
                    net_ref.clone(),
                ));
                family
            } else {
                out.unsupported_version = true;
                out.diagnostics.push(diag(
                    "simaticml.unsupported-version",
                    Severity::Blocking,
                    format!("unsupported namespace version: {}", uri.unwrap_or_default()),
                    net_ref.clone(),
                ));
                let n = opaque_network(
                    ordinal,
                    lang,
                    OpaqueReason::Other("unsupported-version".to_owned()),
                    &content.digest(),
                    net_ref.clone(),
                );
                finish(n, &mut out);
                return out;
            }
        }
        NsMatch::Foreign => {
            out.diagnostics.push(diag(
                "simaticml.unknown-network-source",
                Severity::Blocking,
                format!(
                    "network source <{}> in namespace {:?} is not supported",
                    content.name,
                    uri.unwrap_or("(none)")
                ),
                net_ref.clone(),
            ));
            let n = opaque_network(
                ordinal,
                lang,
                OpaqueReason::Other("unknown-network-source".to_owned()),
                &content.digest(),
                net_ref.clone(),
            );
            finish(n, &mut out);
            return out;
        }
    };
    let mut n = match family {
        Family::FlgNet => {
            graph_network(cx, unit, content, ordinal, lang.clone(), &net_ref, &mut out)
        }
        Family::StructuredText => {
            text_network(cx, unit, content, ordinal, lang.clone(), &net_ref, &mut out)
        }
        Family::StatementList | Family::Graph => {
            let (reason, what) = if family == Family::Graph {
                (OpaqueReason::Graph, "GRAPH")
            } else {
                (OpaqueReason::Stl, "STL")
            };
            out.diagnostics.push(diag(
                "simaticml.opaque-language",
                Severity::Warning,
                format!("{what} network is not modelled; kept as one opaque op (coverage gap)"),
                net_ref.clone(),
            ));
            opaque_network(
                ordinal,
                lang.clone(),
                reason,
                &content.digest(),
                net_ref.clone(),
            )
        }
        Family::Interface => {
            out.diagnostics.push(diag(
                "simaticml.unknown-network-source",
                Severity::Blocking,
                "an interface namespace inside a network source",
                net_ref.clone(),
            ));
            opaque_network(
                ordinal,
                lang.clone(),
                OpaqueReason::ParseFailure,
                &content.digest(),
                net_ref.clone(),
            )
        }
    };
    if provisional {
        for op in &mut n.ops.ops {
            op.widening.insert(Widening::ProvisionalVersion);
        }
    }
    finish(n, &mut out);
    out
}

fn graph_network(
    cx: &NetCx<'_>,
    unit: &Unit,
    flg: &El,
    ordinal: u32,
    lang: Fact<Language>,
    net_ref: &SourceRef,
    out: &mut NetOut,
) -> Network {
    let built = match flgnet::build(flg, cx.src, &unit.sik, ordinal) {
        Ok(b) => b,
        Err(e) => {
            out.diagnostics.push(diag(
                e.code,
                Severity::Blocking,
                format!("{}; the network is kept as one opaque op", e.message),
                cx.src
                    .sref(e.at, e.at, Some(&unit.sik), Some(ordinal), None),
            ));
            return opaque_network(
                ordinal,
                lang,
                OpaqueReason::ParseFailure,
                &flg.digest(),
                net_ref.clone(),
            );
        }
    };
    for (name, at) in &built.unknown_elements {
        out.diagnostics.push(diag(
            "simaticml.unknown-part-element",
            Severity::Warning,
            format!("<{name}> in Parts is modelled as an unknown instruction"),
            cx.src.sref(*at, *at, Some(&unit.sik), Some(ordinal), None),
        ));
    }
    let folded = fold_graph(&FoldInput {
        graph: &built.graph,
        unit,
        globals: cx.globals,
        catalog: cx.catalog,
        node_refs: &built.refs,
        network_ref: net_ref,
        limits: cx.fold_limits,
    });
    out.diagnostics.extend(folded.diagnostics);
    let mut n = Network::new(
        ordinal,
        lang,
        NetworkContent::Graph(GraphL2 {
            nodes: built.graph.nodes,
            wires: built.graph.wires,
        }),
        folded.ops,
    );
    n.labels = folded.labels;
    n
}

/// Char offsets of line starts and a byte → char map of `text`.
struct TextIndex {
    line_starts: Vec<u32>,
    char_of_byte: Vec<u32>,
}

impl TextIndex {
    fn new(text: &str) -> Self {
        let mut line_starts = vec![0];
        let mut char_of_byte = vec![0_u32; text.len() + 1];
        let mut ci = 0_u32;
        for (b, c) in text.char_indices() {
            for slot in char_of_byte.iter_mut().skip(b).take(c.len_utf8()) {
                *slot = ci;
            }
            ci += 1;
            if c == '\n' {
                line_starts.push(ci);
            }
        }
        if let Some(last) = char_of_byte.last_mut() {
            *last = ci;
        }
        Self {
            line_starts,
            char_of_byte,
        }
    }

    fn ch(&self, byte: usize) -> u32 {
        self.char_of_byte.get(byte).copied().unwrap_or(u32::MAX)
    }

    fn offset(&self, line: u32, col: u32) -> Option<u32> {
        let ls = *self
            .line_starts
            .get(usize::try_from(line.checked_sub(1)?).ok()?)?;
        Some(ls + col.checked_sub(1)?)
    }
}

fn text_network(
    cx: &NetCx<'_>,
    unit: &Unit,
    st: &El,
    ordinal: u32,
    lang: Fact<Language>,
    net_ref: &SourceRef,
    out: &mut NetOut,
) -> Network {
    let rebuilt = match scl::rebuild(st) {
        Ok(r) => r,
        Err((m, at)) => {
            out.diagnostics.push(diag(
                "simaticml.scl-rebuild",
                Severity::Blocking,
                format!("{m}; the network is kept as one opaque op"),
                cx.src.sref(at, at, Some(&unit.sik), Some(ordinal), None),
            ));
            return opaque_network(
                ordinal,
                lang,
                OpaqueReason::ParseFailure,
                &st.digest(),
                net_ref.clone(),
            );
        }
    };
    let origin = TextOrigin {
        path: cx.src.path.clone(),
        artefact_sha256: cx.src.sha,
        format: lp_ir::ArtefactFormat::SimaticMl,
        line: 1,
        col: 1,
    };
    let mut options = StOptions::new(Dialect::SiemensScl);
    cx.device.clone_into(&mut options.device);
    options.namespace = unit.namespace.clone().unwrap_or_default();
    options.limits = cx.st_limits;
    let lowered =
        lp_lower::lower_st_body(rebuilt.text.as_bytes(), &origin, &options, unit, cx.globals);
    let idx = TextIndex::new(&rebuilt.text);
    // Pieces with UIds as char ranges, innermost first when searched by length.
    let mut pieces: Vec<(u32, u32, u64, u64)> = rebuilt
        .pieces
        .iter()
        .filter_map(|p| Some((idx.ch(p.start), idx.ch(p.end), p.uid?, p.el_start)))
        .filter(|(s, e, _, _)| s < e)
        .collect();
    pieces.sort_by_key(|(s, e, _, _)| (e - s, *s));
    let map_ref = |r: &mut SourceRef| {
        r.network_ordinal = Some(ordinal);
        r.unit = Some(unit.sik.clone());
        let Some(span) = r.span else { return };
        let Some(off) = idx.offset(span.line, span.col) else {
            return;
        };
        if let Some((_, _, uid, el)) = pieces.iter().find(|(s, e, _, _)| *s <= off && off < *e) {
            r.vendor_key = VendorKey::Uid(*uid);
            let lc = cx.src.lines.line_col(*el);
            r.xml_line = Some(u32::try_from(lc.line).unwrap_or(u32::MAX));
        }
    };
    let mut n = lowered.network;
    for op in &mut n.ops.ops {
        op.provenance.iter_mut().for_each(map_ref);
    }
    for mut d in lowered.diagnostics {
        if let Some(r) = d.source.as_mut() {
            map_ref(r);
        }
        out.diagnostics.push(d);
    }
    let tokens: Vec<TokenSpan> = {
        let mut t: Vec<TokenSpan> = pieces
            .iter()
            .map(|(s, e, uid, _)| TokenSpan {
                start: *s,
                end: *e,
                key: NodeKey::Uid(*uid),
            })
            .collect();
        t.sort();
        t
    };
    n.content = NetworkContent::Text(TextL2 {
        text: rebuilt.text,
        tokens,
    });
    n.ordinal = ordinal;
    n.language = lang;
    n.provenance = vec![net_ref.clone()];
    n
}
