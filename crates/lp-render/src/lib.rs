//! Deterministic SVG rendering of LAD/FBD networks and diffs.
//!
//! The same SVG is used in the web UI and in HTML (and later PDF) reports. Changed elements
//! are marked by shape and text, not colour alone (FR-051): a dashed frame with a diamond
//! badge and the word "changed", a solid frame with a plus badge and "added", a dotted frame
//! with a cross badge and "removed". SCL/ST text is shown as a line diff with intra-line
//! highlights and `-`/`+` markers.
//!
//! Every function here is a pure function of its arguments: integer coordinates only, no
//! clock, no environment, no randomness, stable iteration order. Accessible: each SVG has
//! `role="img"`, a `<title>` and a `<desc>`, and every view comes with [`Row`]s for a table
//! alternative (WCAG 2.2 AA, NFR-060). Decisions: `DESIGN_NOTES.md` (RD-xx).
#![forbid(unsafe_code)]
#![allow(
    clippy::many_single_char_names,
    reason = "drawing code uses x, y, s (svg), c (catalogue), d (diff) consistently"
)]

pub mod access;
pub mod graph;
pub mod svg;
pub mod text;

use lp_i18n::{Arg, Catalog, Lang};
use lp_ir::{Network, NetworkContent};

use crate::graph::{Layout, Model, draw_panel, layout, marks};
use crate::svg::{A, Svg, clip};
use crate::text::{LineRow, Seg, TextDiff};

/// Version of the rendering rules, printed in reports (bump when the drawing changes).
pub const RENDER_VERSION: &str = "lp-render/1";

/// Which version a panel or row belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    /// The old version.
    Old,
    /// The new version.
    New,
}

impl Side {
    /// `old` / `new`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Old => "old",
            Self::New => "new",
        }
    }
}

/// How an element or line is marked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Mark {
    /// Unchanged.
    Unchanged,
    /// Changed (present in both versions, drawn differently).
    Changed,
    /// Only in the new version.
    Added,
    /// Only in the old version.
    Removed,
}

impl Mark {
    /// `unchanged` / `changed` / `added` / `removed`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unchanged => "unchanged",
            Self::Changed => "changed",
            Self::Added => "added",
            Self::Removed => "removed",
        }
    }

    /// The Fluent id of the visible label.
    pub const fn label_id(self) -> &'static str {
        match self {
            Self::Unchanged => "render-mark-unchanged",
            Self::Changed => "render-mark-changed",
            Self::Added => "render-mark-added",
            Self::Removed => "render-mark-removed",
        }
    }
}

/// One row of the table alternative of a view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Version, for diffs.
    pub side: Option<Side>,
    /// Element (`E3`) or line number.
    pub element: String,
    /// Kind (localised).
    pub kind: String,
    /// Description: operands, connections, or the line text with markers.
    pub detail: String,
    /// Mark.
    pub mark: Mark,
}

/// A rendered view: the SVG and everything needed for an accessible alternative.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    /// Title (also the SVG `<title>`).
    pub title: String,
    /// Description (also the SVG `<desc>`).
    pub desc: String,
    /// The SVG document (standalone, with the SVG namespace).
    pub svg: String,
    /// Table alternative.
    pub rows: Vec<Row>,
    /// A note shown with the view (e.g. no visual difference although the analysis reports a
    /// change).
    pub note: Option<String>,
}

impl View {
    /// The SVG for inline use in HTML: without the namespace declaration, which HTML does not
    /// need, so a report holds no URL besides its citations.
    pub fn svg_inline(&self) -> String {
        self.svg
            .replacen(" xmlns=\"http://www.w3.org/2000/svg\"", "", 1)
    }
}

/// Rendering failed: the message catalogue does not load (a build defect).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderError(pub String);

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RenderError {}

fn cat() -> Result<&'static Catalog, RenderError> {
    lp_i18n::catalog().map_err(|e| RenderError(e.to_string()))
}

/// Only ASCII letters, digits and `-` in SVG ids (they are used in `aria-labelledby`).
fn safe_id(id: &str) -> String {
    let s: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if s.is_empty() { "lp".to_owned() } else { s }
}

fn open_svg(s: &mut Svg, id: &str, w: i64, h: i64, title: &str, desc: &str) {
    let labelled = format!("{id}-title {id}-desc");
    let vb = format!("0 0 {w} {h}");
    s.open(
        "svg",
        &[
            ("xmlns", "http://www.w3.org/2000/svg".into()),
            ("role", "img".into()),
            ("aria-labelledby", labelled.as_str().into()),
            ("viewBox", vb.as_str().into()),
            ("width", w.into()),
            ("height", h.into()),
            (
                "font-family",
                "DejaVu Sans Mono, Consolas, monospace".into(),
            ),
        ],
    );
    let tid = format!("{id}-title");
    let did = format!("{id}-desc");
    s.leaf("title", &[("id", tid.as_str().into())], title);
    s.leaf("desc", &[("id", did.as_str().into())], desc);
    s.empty(
        "rect",
        &[
            ("x", 0.into()),
            ("y", 0.into()),
            ("width", w.into()),
            ("height", h.into()),
            ("fill", "#ffffff".into()),
        ],
    );
}

fn content_kind(c: &NetworkContent) -> &'static str {
    match c {
        NetworkContent::Empty => "empty",
        NetworkContent::Graph(_) => "graph",
        NetworkContent::Text(_) => "text",
        NetworkContent::Opaque { .. } => "opaque",
    }
}

fn counts(rows: &[Row], m: Mark) -> i64 {
    i64::try_from(rows.iter().filter(|r| r.mark == m).count()).unwrap_or(i64::MAX)
}

/// Renders one network: a LAD/FBD diagram for graph content; text networks are shown as
/// their text; empty and opaque networks as a short message.
///
/// # Errors
/// The message catalogue does not load.
pub fn render_network(
    net: &Network,
    unit: &str,
    lang: Lang,
    id: &str,
) -> Result<View, RenderError> {
    let c = cat()?;
    let id = safe_id(id);
    let title = c.fmt(
        lang,
        "render-network-title",
        &[
            ("unit", Arg::from(unit)),
            ("net", Arg::Int(i64::from(net.ordinal))),
            (
                "language",
                Arg::from(net.language.value().map_or("?", |l| l.as_str())),
            ),
        ],
    );
    match &net.content {
        NetworkContent::Graph(g) => {
            let m = Model::of_network(g, net.language.value());
            let l = layout(&m);
            let mut rows = Vec::new();
            let mut body = Svg::new();
            draw_panel(&mut body, c, lang, &m, &l, None, (0, 0), None, &mut rows);
            let desc = c.fmt(
                lang,
                "render-network-desc",
                &[("elements", Arg::from(m.elems.len()))],
            );
            let mut s = Svg::new();
            open_svg(&mut s, &id, l.width, l.height, &title, &desc);
            let mut out = s.finish();
            out.push_str(&body.finish());
            out.push_str("</svg>\n");
            Ok(View {
                title,
                desc,
                svg: out,
                rows,
                note: None,
            })
        }
        NetworkContent::Text(t) => {
            let d = TextDiff::new(&t.text, &t.text);
            Ok(text_view(c, lang, &id, title, &d, true))
        }
        other => {
            let desc = c.fmt(
                lang,
                "render-diff-noview",
                &[("kind", Arg::from(content_kind(other)))],
            );
            Ok(message_view(&id, title, desc))
        }
    }
}

fn message_view(id: &str, title: String, desc: String) -> View {
    let mut s = Svg::new();
    open_svg(&mut s, id, 520, 60, &title, &desc);
    s.leaf(
        "text",
        &[
            ("x", 12.into()),
            ("y", 34.into()),
            ("font-size", 13.into()),
            ("fill", "#111827".into()),
        ],
        &clip(&desc, 70),
    );
    s.close("svg");
    View {
        title,
        desc,
        svg: s.finish(),
        rows: Vec::new(),
        note: None,
    }
}

const PANEL_HEAD: i64 = 30;
const LEGEND_H: i64 = 34;
const PANEL_GAP: i64 = 30;

fn panel_heading(s: &mut Svg, x: i64, text: &str) {
    s.leaf(
        "text",
        &[
            ("x", x.into()),
            ("y", 20.into()),
            ("font-size", 14.into()),
            ("font-weight", "bold".into()),
            ("fill", "#111827".into()),
        ],
        text,
    );
}

fn legend(s: &mut Svg, c: &Catalog, lang: Lang, y: i64) {
    let mut x = 12;
    for m in [Mark::Changed, Mark::Added, Mark::Removed] {
        let label = c.text(lang, m.label_id());
        graph_badge(s, m, x, y + 20, &label);
        x += 40 + i64::try_from(label.chars().count()).unwrap_or(0) * 8;
    }
}

fn graph_badge(s: &mut Svg, m: Mark, x: i64, y: i64, label: &str) {
    // Reuse the element badge: drawn at (x + 8, y - 12) relative to the element corner.
    graph::badge(s, m, x, y, label);
}

/// Side-by-side diff of one network (FR-051). A side that is `None` shows "not present". A
/// graph network on both sides is drawn as two diagrams with marks; text networks as a line
/// diff; other content as a message per side.
///
/// # Errors
/// The message catalogue does not load.
#[allow(
    clippy::too_many_lines,
    reason = "two panels, legend and summary in one place"
)]
pub fn render_network_diff(
    old: Option<&Network>,
    new: Option<&Network>,
    unit: &str,
    net_no: u32,
    lang: Lang,
    id: &str,
) -> Result<View, RenderError> {
    let c = cat()?;
    let id = safe_id(id);
    let title = c.fmt(
        lang,
        "render-diff-title",
        &[
            ("unit", Arg::from(unit)),
            ("net", Arg::Int(i64::from(net_no))),
        ],
    );
    let text_of = |n: Option<&Network>| match n.map(|n| &n.content) {
        Some(NetworkContent::Text(t)) => Some(t.text.clone()),
        _ => None,
    };
    let is_text =
        |n: Option<&Network>| matches!(n.map(|n| &n.content), Some(NetworkContent::Text(_)));
    if (is_text(old) || old.is_none())
        && (is_text(new) || new.is_none())
        && (old.is_some() || new.is_some())
    {
        let d = TextDiff::new(
            &text_of(old).unwrap_or_default(),
            &text_of(new).unwrap_or_default(),
        );
        return Ok(text_view(c, lang, &id, title, &d, false));
    }
    let graph = |n: Option<&Network>| match n {
        Some(Network {
            content: NetworkContent::Graph(g),
            language,
            ..
        }) => Some(Model::of_network(g, language.value())),
        _ => None,
    };
    let (mo, mn) = (graph(old), graph(new));
    let empty = Model::default();
    let (ma, mb) = marks(mo.as_ref().unwrap_or(&empty), mn.as_ref().unwrap_or(&empty));
    let lo = mo.as_ref().map(layout);
    let ln = mn.as_ref().map(layout);
    let absent = Layout {
        pos: Vec::new(),
        width: 360,
        height: 80,
    };
    let (wo, ho) = lo
        .as_ref()
        .map_or((absent.width, absent.height), |l| (l.width, l.height));
    let (wn, hn) = ln
        .as_ref()
        .map_or((absent.width, absent.height), |l| (l.width, l.height));
    let width = wo + PANEL_GAP + wn;
    let height = PANEL_HEAD + ho.max(hn) + LEGEND_H;
    let mut rows = Vec::new();
    let mut body = Svg::new();
    for (side, net, model, lay, mk, x) in [
        (Side::Old, old, mo.as_ref(), lo.as_ref(), &ma, 0),
        (
            Side::New,
            new,
            mn.as_ref(),
            ln.as_ref(),
            &mb,
            wo + PANEL_GAP,
        ),
    ] {
        let head = match side {
            Side::Old => c.text(lang, "render-side-old"),
            Side::New => c.text(lang, "render-side-new"),
        };
        panel_heading(&mut body, x + 12, &head);
        match (net, model, lay) {
            (Some(_), Some(m), Some(l)) => {
                draw_panel(
                    &mut body,
                    c,
                    lang,
                    m,
                    l,
                    Some(mk),
                    (x, PANEL_HEAD),
                    Some(side),
                    &mut rows,
                );
            }
            (None, _, _) => {
                let t = c.text(lang, "render-diff-absent");
                body.leaf(
                    "text",
                    &[
                        ("x", (x + 12).into()),
                        ("y", (PANEL_HEAD + 30).into()),
                        ("font-size", 13.into()),
                        ("fill", "#111827".into()),
                    ],
                    &t,
                );
            }
            (Some(n), _, _) => {
                let t = c.fmt(
                    lang,
                    "render-diff-noview",
                    &[("kind", Arg::from(content_kind(&n.content)))],
                );
                body.leaf(
                    "text",
                    &[
                        ("x", (x + 12).into()),
                        ("y", (PANEL_HEAD + 30).into()),
                        ("font-size", 13.into()),
                        ("fill", "#111827".into()),
                    ],
                    &clip(&t, 48),
                );
            }
        }
    }
    let changed = counts(&rows, Mark::Changed);
    let added = counts(&rows, Mark::Added);
    let removed = counts(&rows, Mark::Removed);
    let desc = c.fmt(
        lang,
        "render-diff-desc",
        &[
            ("changed", Arg::Int(changed)),
            ("added", Arg::Int(added)),
            ("removed", Arg::Int(removed)),
        ],
    );
    let note = (changed + added + removed == 0 && old.is_some() && new.is_some())
        .then(|| c.text(lang, "render-diff-no-visual"));
    let mut s = Svg::new();
    open_svg(&mut s, &id, width, height, &title, &desc);
    let mut out = s.finish();
    out.push_str(&body.finish());
    let mut lg = Svg::new();
    legend(&mut lg, c, lang, height - LEGEND_H);
    out.push_str(&lg.finish());
    out.push_str("</svg>\n");
    Ok(View {
        title,
        desc,
        svg: out,
        rows,
        note,
    })
}

/// Line diff of two texts (SCL/ST source, or the old and new value of a changed element).
///
/// # Errors
/// The message catalogue does not load.
pub fn render_text_diff(
    old: &str,
    new: &str,
    name: &str,
    lang: Lang,
    id: &str,
) -> Result<View, RenderError> {
    let c = cat()?;
    let title = c.fmt(lang, "render-text-title", &[("name", Arg::from(name))]);
    let d = TextDiff::new(old, new);
    Ok(text_view(c, lang, &safe_id(id), title, &d, false))
}

const LINE_H: i64 = 18;
const CHAR_W10: i64 = 72; // character width in tenths of a pixel at font size 12
const NUM_W: i64 = 44;
const TEXT_CHARS: usize = 90;

fn seg_text(v: &[Seg]) -> String {
    v.iter().map(|s| s.text.as_str()).collect()
}

fn marked(v: &[Seg], open: &str, close: &str) -> String {
    let mut s = String::new();
    for g in v {
        if g.changed {
            s.push_str(open);
            s.push_str(&g.text);
            s.push_str(close);
        } else {
            s.push_str(&g.text);
        }
    }
    s
}

/// Draws one line of a text panel: number, marker, text with highlighted segments.
#[allow(clippy::too_many_arguments, reason = "drawing context")]
fn text_line(
    s: &mut Svg,
    x: i64,
    y: i64,
    no: Option<usize>,
    marker: &str,
    segs: &[Seg],
    side: Side,
    colour: &str,
) {
    if let Some(n) = no {
        s.leaf(
            "text",
            &[
                ("x", (x + NUM_W - 8).into()),
                ("y", y.into()),
                ("font-size", 11.into()),
                ("text-anchor", "end".into()),
                ("fill", "#4b5563".into()),
            ],
            &n.to_string(),
        );
    }
    s.leaf(
        "text",
        &[
            ("x", (x + NUM_W).into()),
            ("y", y.into()),
            ("font-size", 12.into()),
            ("font-weight", "bold".into()),
            ("fill", colour.into()),
        ],
        marker,
    );
    let mut col: i64 = 0;
    let base = x + NUM_W + 14;
    let mut used = 0usize;
    for g in segs {
        if used >= TEXT_CHARS {
            break;
        }
        let t = clip(&g.text, TEXT_CHARS - used);
        let n = i64::try_from(t.chars().count()).unwrap_or(0);
        used += t.chars().count();
        let tx = base + col * CHAR_W10 / 10;
        if g.changed {
            let w = (n * CHAR_W10 / 10).max(4);
            s.empty(
                "rect",
                &[
                    ("x", tx.into()),
                    ("y", (y - 13).into()),
                    ("width", w.into()),
                    ("height", 17.into()),
                    (
                        "fill",
                        if side == Side::Old {
                            "#fee2e2"
                        } else {
                            "#dcfce7"
                        }
                        .into(),
                    ),
                ],
            );
        }
        let mut a: Vec<(&str, A<'_>)> = vec![
            ("x", tx.into()),
            ("y", y.into()),
            ("font-size", 12.into()),
            ("fill", "#111827".into()),
            ("xml:space", "preserve".into()),
        ];
        if g.changed {
            a.push((
                "text-decoration",
                if side == Side::Old {
                    "line-through"
                } else {
                    "underline"
                }
                .into(),
            ));
            a.push(("font-weight", "bold".into()));
        }
        s.leaf("text", &a, &t);
        col += n;
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "header, two panels and rows in one pass"
)]
fn text_view(c: &Catalog, lang: Lang, id: &str, title: String, d: &TextDiff, single: bool) -> View {
    let panel_w = NUM_W + 14 + i64::try_from(TEXT_CHARS).unwrap_or(0) * CHAR_W10 / 10 + 16;
    let width = if single {
        panel_w
    } else {
        panel_w * 2 + PANEL_GAP
    };
    let n_rows = i64::try_from(d.rows.len()).unwrap_or(0);
    let height = PANEL_HEAD + n_rows.max(1) * LINE_H + 16;
    let desc = if single {
        c.fmt(
            lang,
            "render-text-desc-single",
            &[("lines", Arg::from(d.same))],
        )
    } else {
        c.fmt(
            lang,
            "render-text-desc",
            &[
                ("removed", Arg::from(d.removed)),
                ("added", Arg::from(d.added)),
                ("same", Arg::from(d.same)),
            ],
        )
    };
    let mut s = Svg::new();
    open_svg(&mut s, id, width, height, &title, &desc);
    let mut rows = Vec::new();
    if !single {
        panel_heading(&mut s, 12, &c.text(lang, "render-side-old"));
        panel_heading(
            &mut s,
            panel_w + PANEL_GAP + 12,
            &c.text(lang, "render-side-new"),
        );
    }
    let kind_same = c.text(lang, "render-kind-line");
    for (i, r) in d.rows.iter().enumerate() {
        let y = PANEL_HEAD + i64::try_from(i).unwrap_or(0) * LINE_H + 13;
        match r {
            LineRow::Same { old, new, text } => {
                let seg = [Seg {
                    text: text.clone(),
                    changed: false,
                }];
                text_line(&mut s, 0, y, Some(*old), " ", &seg, Side::Old, "#111827");
                if !single {
                    text_line(
                        &mut s,
                        panel_w + PANEL_GAP,
                        y,
                        Some(*new),
                        " ",
                        &seg,
                        Side::New,
                        "#111827",
                    );
                }
                rows.push(Row {
                    side: None,
                    element: if single {
                        old.to_string()
                    } else {
                        format!("{old} / {new}")
                    },
                    kind: kind_same.clone(),
                    detail: text.clone(),
                    mark: Mark::Unchanged,
                });
            }
            LineRow::Change { old, new } => {
                let both = old.is_some() && new.is_some();
                if let Some((n, v)) = old {
                    text_line(&mut s, 0, y, Some(*n), "−", v, Side::Old, "#b91c1c");
                    rows.push(Row {
                        side: Some(Side::Old),
                        element: n.to_string(),
                        kind: kind_same.clone(),
                        detail: marked(v, "[-", "-]"),
                        mark: if both { Mark::Changed } else { Mark::Removed },
                    });
                }
                if let Some((n, v)) = new {
                    text_line(
                        &mut s,
                        panel_w + PANEL_GAP,
                        y,
                        Some(*n),
                        "+",
                        v,
                        Side::New,
                        "#15803d",
                    );
                    rows.push(Row {
                        side: Some(Side::New),
                        element: n.to_string(),
                        kind: kind_same.clone(),
                        detail: marked(v, "{+", "+}"),
                        mark: if both { Mark::Changed } else { Mark::Added },
                    });
                }
                let _ = seg_text;
            }
        }
    }
    s.close("svg");
    let note = d.coarse.then(|| c.text(lang, "render-text-coarse"));
    View {
        title,
        desc,
        svg: s.finish(),
        rows,
        note,
    }
}

#[cfg(test)]
mod tests;
