//! LAD/FBD networks (`lp_ir::GraphL2`): element model, deterministic layout, presentation
//! diff and SVG (`DESIGN_NOTES.md` RD-03 … RD-07).
//!
//! The same code draws SimaticML `FlgNet`, SIMATIC SD rungs and L5X RLL rungs, because all
//! three front ends produce the L2 graph of `lp-ir` (nodes with named pins, hyperedge wires).

#![allow(
    clippy::many_single_char_names,
    reason = "geometry and diff code uses x, y, s (svg), c (catalogue), m (model) consistently"
)]

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use lp_i18n::{Arg, Catalog, Lang};
use lp_ir::{Endpoint, GraphL2, Language, Node, NodeKey};

use crate::access::access_text;
use crate::svg::{A, Svg, clip, points};
use crate::{Mark, Row, Side};

// Geometry (pixels, integers only).
const RAIL_X: i64 = 16;
const LEFT: i64 = 40;
const TOP: i64 = 44;
const ELEM_W: i64 = 160;
const COL_GAP: i64 = 70;
const ROW_GAP: i64 = 34;
const HEAD: i64 = 22;
const PIN_H: i64 = 16;
const SYMBOL_H: i64 = 54;
const LABEL_CHARS: usize = 21;
const TITLE_CHARS: usize = 19;

/// What an element is drawn as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Shape {
    /// A LAD contact; the letter inside (`None`, `P`, `N`) and whether it is normally closed.
    Contact {
        /// `Some('P')` / `Some('N')` for edge contacts.
        letter: Option<char>,
        /// Normally closed (negated operand or `XIO`).
        closed: bool,
    },
    /// A LAD coil with an optional letter (`S`, `R`, `L`, `U`).
    Coil {
        /// Letter inside the coil.
        letter: Option<char>,
    },
    /// A box (FBD block, LAD box instruction).
    Box,
    /// A call of a user block.
    Call,
    /// A jump label.
    Label,
}

impl Shape {
    fn of(vendor: &str, negated: &BTreeSet<String>) -> Self {
        let neg = negated.contains("operand");
        match vendor {
            "Contact" | "XIC" => Self::Contact {
                letter: None,
                closed: neg,
            },
            "XIO" => Self::Contact {
                letter: None,
                closed: !neg,
            },
            "PContact" => Self::Contact {
                letter: Some('P'),
                closed: neg,
            },
            "NContact" => Self::Contact {
                letter: Some('N'),
                closed: neg,
            },
            "Coil" | "OTE" => Self::Coil { letter: None },
            "SCoil" => Self::Coil { letter: Some('S') },
            "RCoil" => Self::Coil { letter: Some('R') },
            "OTL" => Self::Coil { letter: Some('L') },
            "OTU" => Self::Coil { letter: Some('U') },
            _ => Self::Box,
        }
    }

    const fn is_symbol(self) -> bool {
        matches!(self, Self::Contact { .. } | Self::Coil { .. })
    }

    fn kind_id(self) -> &'static str {
        match self {
            Self::Contact { closed: false, .. } => "render-kind-contact-no",
            Self::Contact { closed: true, .. } => "render-kind-contact-nc",
            Self::Coil { .. } => "render-kind-coil",
            Self::Box => "render-kind-box",
            Self::Call => "render-kind-call",
            Self::Label => "render-kind-label",
        }
    }
}

/// A pin of an element and what is attached to it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pin {
    /// Pin name.
    pub name: String,
    /// Operands wired to the pin (display text, sorted).
    pub operands: BTreeSet<String>,
    /// Connected to the power rail.
    pub rail: bool,
    /// Negated pin.
    pub negated: bool,
    /// Elements on the other end (their index), sorted.
    pub peers: BTreeSet<usize>,
}

/// One drawn element of a network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Elem {
    /// The node key (never shown; used to keep the vendor identity).
    pub key: NodeKey,
    /// Shape.
    pub shape: Shape,
    /// Header text: vendor instruction name, callee or label.
    pub title: String,
    /// Instance access, if any.
    pub instance: Option<String>,
    /// Input pins, by name.
    pub inputs: BTreeMap<String, Pin>,
    /// Output pins, by name.
    pub outputs: BTreeMap<String, Pin>,
}

impl Elem {
    /// The operand shown on a LAD symbol: the operands of its `operand` pin (either
    /// direction).
    fn symbol_operand(&self) -> String {
        let mut ops: BTreeSet<&str> = BTreeSet::new();
        for p in self.inputs.values().chain(self.outputs.values()) {
            if p.name == "operand" || (p.name != "in" && p.name != "out" && !p.operands.is_empty())
            {
                ops.extend(p.operands.iter().map(String::as_str));
            }
        }
        ops.into_iter().collect::<Vec<_>>().join(", ")
    }

    /// Pins drawn on the box (all but a symbol's operand pin), inputs then outputs.
    fn drawn_inputs(&self) -> Vec<&Pin> {
        self.inputs
            .values()
            .filter(|p| !(self.shape.is_symbol() && p.name == "operand"))
            .collect()
    }

    fn drawn_outputs(&self) -> Vec<&Pin> {
        self.outputs
            .values()
            .filter(|p| !(self.shape.is_symbol() && p.name == "operand"))
            .collect()
    }

    fn height(&self) -> i64 {
        if self.shape.is_symbol() {
            return SYMBOL_H;
        }
        // Inputs first, then outputs below them: long operand texts never overlap (RD-04).
        let rows = (self.drawn_inputs().len() + self.drawn_outputs().len()).max(1);
        let inst = if self.instance.is_some() { PIN_H } else { 0 };
        HEAD + inst + PIN_H * i64::try_from(rows).unwrap_or(i64::MAX / 64) + 8
    }

    /// A signature over what is drawn, without vendor keys (presentation diff, RD-06).
    fn signature(&self, all: &[Self]) -> String {
        let mut s = format!("{:?}|{}|{:?}", self.shape, self.title, self.instance);
        for (dir, pins) in [("i", &self.inputs), ("o", &self.outputs)] {
            for p in pins.values() {
                let peers: BTreeSet<&str> = p
                    .peers
                    .iter()
                    .filter_map(|i| all.get(*i).map(|e| e.title.as_str()))
                    .collect();
                let _ = write!(
                    s,
                    "|{dir}:{}:{}:{}:{:?}:{:?}",
                    p.name, p.rail, p.negated, p.operands, peers
                );
            }
        }
        s
    }

    /// Shape family and title: elements of one class can be paired as "changed".
    fn class(&self) -> String {
        let family = match self.shape {
            Shape::Contact { .. } => "contact",
            Shape::Coil { .. } => "coil",
            Shape::Box => "box",
            Shape::Call => "call",
            Shape::Label => "label",
        };
        format!("{family}|{}", self.title)
    }
}

/// The elements of a graph network and the wires between them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Model {
    /// Elements in document order.
    pub elems: Vec<Elem>,
    /// Wires between elements: (from, output pin, to, input pin), sorted.
    pub links: BTreeSet<(usize, String, usize, String)>,
}

fn key_of(n: &Node) -> NodeKey {
    match n {
        Node::Operand { key, .. }
        | Node::Instr { key, .. }
        | Node::Call { key, .. }
        | Node::Rail { key }
        | Node::Label { key, .. } => *key,
    }
}

impl Model {
    /// Builds the element model of a graph with LAD symbols (contacts, coils).
    pub fn of(g: &GraphL2) -> Self {
        Self::build(g, true)
    }

    /// Builds the element model of a network: LAD symbols except in FBD networks, where every
    /// instruction is drawn as a box (RD-03).
    pub fn of_network(g: &GraphL2, language: Option<&Language>) -> Self {
        Self::build(
            g,
            !matches!(language, Some(Language::Fbd | Language::L5xFbd)),
        )
    }

    #[allow(clippy::too_many_lines, reason = "one pass over nodes, one over wires")]
    fn build(g: &GraphL2, symbols: bool) -> Self {
        let mut operands: BTreeMap<NodeKey, String> = BTreeMap::new();
        let mut rails: BTreeSet<NodeKey> = BTreeSet::new();
        let mut index: BTreeMap<NodeKey, usize> = BTreeMap::new();
        let mut elems = Vec::new();
        for n in &g.nodes {
            let key = key_of(n);
            let elem = match n {
                Node::Operand { access, .. } => {
                    operands.insert(key, access_text(access));
                    None
                }
                Node::Rail { .. } => {
                    rails.insert(key);
                    None
                }
                Node::Instr {
                    vendor_name,
                    negated_pins,
                    instance,
                    ..
                } => Some(Elem {
                    key,
                    shape: if symbols {
                        Shape::of(vendor_name, negated_pins)
                    } else {
                        Shape::Box
                    },
                    title: vendor_name.clone(),
                    instance: instance.as_ref().map(access_text),
                    inputs: BTreeMap::new(),
                    outputs: BTreeMap::new(),
                }),
                Node::Call {
                    callee_name,
                    block_type,
                    instance,
                    ..
                } => Some(Elem {
                    key,
                    shape: Shape::Call,
                    title: if block_type.is_empty() {
                        callee_name.clone()
                    } else {
                        format!("{callee_name} ({block_type})")
                    },
                    instance: instance.as_ref().map(access_text),
                    inputs: BTreeMap::new(),
                    outputs: BTreeMap::new(),
                }),
                Node::Label { name, .. } => Some(Elem {
                    key,
                    shape: Shape::Label,
                    title: name.clone(),
                    instance: None,
                    inputs: BTreeMap::new(),
                    outputs: BTreeMap::new(),
                }),
            };
            if let Some(e) = elem {
                // A duplicate key keeps the first node (the lowering reports the duplicate).
                if let Entry::Vacant(v) = index.entry(key) {
                    v.insert(elems.len());
                    elems.push(e);
                }
            }
        }
        let negated: BTreeMap<NodeKey, BTreeSet<String>> = g
            .nodes
            .iter()
            .filter_map(|n| match n {
                Node::Instr {
                    key, negated_pins, ..
                } => Some((*key, negated_pins.clone())),
                _ => None,
            })
            .collect();
        let mut links = BTreeSet::new();
        for w in &g.wires {
            let ends: Vec<&Endpoint> = std::iter::once(&w.driver).chain(&w.sinks).collect();
            let mut ops = BTreeSet::new();
            let mut rail = false;
            let mut pins: Vec<(usize, &str, bool)> = Vec::new();
            for (pos, e) in ends.iter().enumerate() {
                match e {
                    Endpoint::Powerrail => rail = true,
                    Endpoint::IdentCon(k) => {
                        if let Some(t) = operands.get(k) {
                            ops.insert(t.clone());
                        }
                    }
                    Endpoint::NameCon { node, pin } => {
                        if rails.contains(node) {
                            rail = true;
                        } else if let Some(i) = index.get(node) {
                            pins.push((*i, pin.as_str(), pos == 0));
                        }
                    }
                    Endpoint::OpenCon(_) => {}
                }
            }
            let driver = pins.iter().find(|p| p.2).map(|p| (p.0, p.1.to_owned()));
            for (i, pin, is_driver) in &pins {
                let Some(e) = elems.get_mut(*i) else { continue };
                let neg = negated.get(&e.key).is_some_and(|n| n.contains(*pin));
                let map = if *is_driver {
                    &mut e.outputs
                } else {
                    &mut e.inputs
                };
                let p = map.entry((*pin).to_owned()).or_insert_with(|| Pin {
                    name: (*pin).to_owned(),
                    ..Pin::default()
                });
                p.operands.extend(ops.iter().cloned());
                p.rail |= rail;
                p.negated |= neg;
            }
            if let Some((from, out)) = driver {
                for (to, pin, is_driver) in &pins {
                    if !is_driver && *to != from {
                        links.insert((from, out.clone(), *to, (*pin).to_owned()));
                    }
                }
            }
        }
        for (from, out, to, inp) in &links {
            if let Some(p) = elems.get_mut(*from).and_then(|e| e.outputs.get_mut(out)) {
                p.peers.insert(*to);
            }
            if let Some(p) = elems.get_mut(*to).and_then(|e| e.inputs.get_mut(inp)) {
                p.peers.insert(*from);
            }
        }
        Self { elems, links }
    }

    /// `true` if any element input is connected to the power rail (LAD).
    pub fn has_rail(&self) -> bool {
        self.elems.iter().any(|e| e.inputs.values().any(|p| p.rail))
    }
}

/// Positions of the elements: column, then (x, y, height).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// Per element: (x, y, height).
    pub pos: Vec<(i64, i64, i64)>,
    /// Width of the drawing.
    pub width: i64,
    /// Height of the drawing.
    pub height: i64,
}

fn to_i64(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX / 1024)
}

/// Longest-path layering, then barycentre ordering per column (RD-04).
pub fn layout(m: &Model) -> Layout {
    let n = m.elems.len();
    let mut layer = vec![0usize; n];
    // Relaxation, at most n rounds: cycles (a defect the lowering reports) stop growing.
    for _ in 0..n {
        let mut changed = false;
        for (from, _, to, _) in &m.links {
            let want = layer.get(*from).copied().unwrap_or(0) + 1;
            if let Some(l) = layer.get_mut(*to)
                && *l < want
                && want < n.max(1)
            {
                *l = want;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let cols = layer.iter().copied().max().map_or(0, |c| c + 1);
    let mut rank = vec![0usize; n];
    let mut pos = vec![(0i64, 0i64, 0i64); n];
    let mut height = TOP;
    for c in 0..cols {
        let mut members: Vec<usize> = (0..n).filter(|i| layer[*i] == c).collect();
        // Barycentre of the predecessors' ranks as a fraction (sum, count); no floats.
        let bary = |i: usize| -> (usize, usize) {
            let preds: Vec<usize> = m
                .links
                .iter()
                .filter(|l| l.2 == i && layer[l.0] < c)
                .map(|l| rank[l.0])
                .collect();
            (preds.iter().sum(), preds.len())
        };
        members.sort_by(|a, b| {
            let (sa, ca) = bary(*a);
            let (sb, cb) = bary(*b);
            match (ca, cb) {
                (0, 0) => a.cmp(b),
                (0, _) => std::cmp::Ordering::Less,
                (_, 0) => std::cmp::Ordering::Greater,
                _ => (sa * cb).cmp(&(sb * ca)).then(a.cmp(b)),
            }
        });
        let x = LEFT + to_i64(c) * (ELEM_W + COL_GAP);
        let mut y = TOP;
        for (r, i) in members.iter().enumerate() {
            rank[*i] = r;
            let h = m.elems[*i].height();
            pos[*i] = (x, y, h);
            y += h + ROW_GAP;
        }
        height = height.max(y);
    }
    let width = LEFT + to_i64(cols.max(1)) * (ELEM_W + COL_GAP);
    Layout {
        pos,
        width,
        height: height + 8,
    }
}

/// Presentation diff of two element models (RD-06): exact signature matches are unchanged,
/// remaining elements of the same shape and title are paired in document order as changed,
/// the rest are removed (old) or added (new).
pub fn marks(old: &Model, new: &Model) -> (Vec<Mark>, Vec<Mark>) {
    let mut mo = vec![Mark::Removed; old.elems.len()];
    let mut mn = vec![Mark::Added; new.elems.len()];
    let so: Vec<String> = old.elems.iter().map(|e| e.signature(&old.elems)).collect();
    let sn: Vec<String> = new.elems.iter().map(|e| e.signature(&new.elems)).collect();
    let mut by_sig: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, s) in so.iter().enumerate().rev() {
        by_sig.entry(s.as_str()).or_default().push(i);
    }
    for (j, s) in sn.iter().enumerate() {
        if let Some(i) = by_sig.get_mut(s.as_str()).and_then(Vec::pop) {
            mo[i] = Mark::Unchanged;
            mn[j] = Mark::Unchanged;
        }
    }
    let mut by_class: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, e) in old.elems.iter().enumerate().rev() {
        if mo[i] == Mark::Removed {
            by_class.entry(e.class()).or_default().push(i);
        }
    }
    for (j, e) in new.elems.iter().enumerate() {
        if mn[j] != Mark::Added {
            continue;
        }
        if let Some(i) = by_class.get_mut(&e.class()).and_then(Vec::pop) {
            mo[i] = Mark::Changed;
            mn[j] = Mark::Changed;
        }
    }
    (mo, mn)
}

fn mark_style(m: Mark) -> (&'static str, i64, Option<&'static str>) {
    match m {
        Mark::Unchanged => ("#1f2937", 1, None),
        Mark::Changed => ("#b45309", 3, Some("7 4")),
        Mark::Added => ("#15803d", 3, None),
        Mark::Removed => ("#b91c1c", 3, Some("2 3")),
    }
}

/// Draws the mark badge (shape) and its text label above an element (RD-05).
pub(crate) fn badge(s: &mut Svg, m: Mark, x: i64, y: i64, label: &str) {
    let (colour, _, _) = mark_style(m);
    let bx = x + 8;
    let by = y - 12;
    match m {
        Mark::Unchanged => return,
        Mark::Changed => {
            let p = points(&[(bx, by - 7), (bx + 7, by), (bx, by + 7), (bx - 7, by)]);
            s.empty(
                "polygon",
                &[
                    ("points", p.as_str().into()),
                    ("fill", "#ffffff".into()),
                    ("stroke", colour.into()),
                    ("stroke-width", 2.into()),
                ],
            );
        }
        Mark::Added => {
            s.empty(
                "circle",
                &[
                    ("cx", bx.into()),
                    ("cy", by.into()),
                    ("r", 7.into()),
                    ("fill", "#ffffff".into()),
                    ("stroke", colour.into()),
                    ("stroke-width", 2.into()),
                ],
            );
            let p = format!("M{} {by}H{}M{bx} {}V{}", bx - 4, bx + 4, by - 4, by + 4);
            s.empty(
                "path",
                &[
                    ("d", p.as_str().into()),
                    ("stroke", colour.into()),
                    ("stroke-width", 2.into()),
                ],
            );
        }
        Mark::Removed => {
            s.empty(
                "rect",
                &[
                    ("x", (bx - 7).into()),
                    ("y", (by - 7).into()),
                    ("width", 14.into()),
                    ("height", 14.into()),
                    ("fill", "#ffffff".into()),
                    ("stroke", colour.into()),
                    ("stroke-width", 2.into()),
                ],
            );
            let p = format!(
                "M{} {}L{} {}M{} {}L{} {}",
                bx - 4,
                by - 4,
                bx + 4,
                by + 4,
                bx + 4,
                by - 4,
                bx - 4,
                by + 4
            );
            s.empty(
                "path",
                &[
                    ("d", p.as_str().into()),
                    ("stroke", colour.into()),
                    ("stroke-width", 2.into()),
                ],
            );
        }
    }
    s.leaf(
        "text",
        &[
            ("x", (bx + 12).into()),
            ("y", (by + 4).into()),
            ("font-size", 12.into()),
            ("font-weight", "bold".into()),
            ("fill", colour.into()),
        ],
        label,
    );
}

fn pin_y(e: &Elem, (_, y, _): (i64, i64, i64), pin: &str, output: bool) -> i64 {
    if e.shape.is_symbol() {
        return y + 34;
    }
    let pins = if output {
        e.drawn_outputs()
    } else {
        e.drawn_inputs()
    };
    let inst = if e.instance.is_some() { PIN_H } else { 0 };
    let before = if output { e.drawn_inputs().len() } else { 0 };
    let i = before + pins.iter().position(|p| p.name == pin).unwrap_or(0);
    y + HEAD + inst + to_i64(i) * PIN_H + PIN_H / 2 + 2
}

fn text(s: &mut Svg, x: i64, y: i64, anchor: &str, size: i64, t: &str) {
    s.leaf(
        "text",
        &[
            ("x", x.into()),
            ("y", y.into()),
            ("font-size", size.into()),
            ("text-anchor", anchor.into()),
            ("fill", "#111827".into()),
        ],
        t,
    );
}

fn pin_label(p: &Pin) -> String {
    let mut s = p.name.clone();
    if !p.operands.is_empty() {
        s.push_str(": ");
        s.push_str(&p.operands.iter().cloned().collect::<Vec<_>>().join(", "));
    }
    s
}

fn elem_title(c: &Catalog, lang: Lang, idx: usize, e: &Elem) -> String {
    let kind = c.text(lang, e.shape.kind_id());
    let mut t = format!("E{} {kind} {}", idx + 1, e.title);
    if e.shape.is_symbol() {
        let op = e.symbol_operand();
        if !op.is_empty() {
            t.push(' ');
            t.push_str(&op);
        }
    }
    t
}

#[allow(
    clippy::too_many_lines,
    reason = "one drawing routine per shape, kept together"
)]
fn draw_elem(
    s: &mut Svg,
    c: &Catalog,
    lang: Lang,
    idx: usize,
    e: &Elem,
    p: (i64, i64, i64),
    mark: Mark,
) {
    let (x, y, h) = p;
    let (colour, width, dash) = mark_style(mark);
    let id = format!("E{}", idx + 1);
    s.open("g", &[("data-element", id.as_str().into())]);
    s.leaf("title", &[], &elem_title(c, lang, idx, e));
    let mut stroke: Vec<(&str, A<'_>)> = vec![
        ("fill", "none".into()),
        ("stroke", colour.into()),
        ("stroke-width", width.into()),
    ];
    if let Some(d) = dash {
        stroke.push(("stroke-dasharray", d.into()));
    }
    let cy = y + 34;
    let cx = x + ELEM_W / 2;
    match e.shape {
        Shape::Contact { letter, closed } => {
            let d = format!("M{x} {cy}H{}M{} {cy}H{}", cx - 8, cx + 8, x + ELEM_W);
            s.empty(
                "path",
                &[
                    ("d", d.as_str().into()),
                    ("stroke", "#111827".into()),
                    ("stroke-width", 1.into()),
                ],
            );
            let bars = format!(
                "M{} {}V{}M{} {}V{}",
                cx - 8,
                cy - 11,
                cy + 11,
                cx + 8,
                cy - 11,
                cy + 11
            );
            let mut a = stroke.clone();
            a.push(("d", bars.as_str().into()));
            if width == 1 {
                a.retain(|(k, _)| *k != "stroke-width");
                a.push(("stroke-width", 2.into()));
            }
            s.empty("path", &a);
            if closed {
                let slash = format!("M{} {}L{} {}", cx - 6, cy + 9, cx + 6, cy - 9);
                s.empty(
                    "path",
                    &[
                        ("d", slash.as_str().into()),
                        ("stroke", "#111827".into()),
                        ("stroke-width", 2.into()),
                    ],
                );
            }
            if let Some(l) = letter {
                text(s, cx, cy + 4, "middle", 11, &l.to_string());
            }
            text(
                s,
                cx,
                y + 14,
                "middle",
                12,
                &clip(&e.symbol_operand(), LABEL_CHARS),
            );
        }
        Shape::Coil { letter } => {
            let d = format!("M{x} {cy}H{}M{} {cy}H{}", cx - 9, cx + 9, x + ELEM_W);
            s.empty(
                "path",
                &[
                    ("d", d.as_str().into()),
                    ("stroke", "#111827".into()),
                    ("stroke-width", 1.into()),
                ],
            );
            let arcs = format!(
                "M{} {}A12 12 0 0 0 {} {}M{} {}A12 12 0 0 1 {} {}",
                cx - 5,
                cy - 11,
                cx - 5,
                cy + 11,
                cx + 5,
                cy - 11,
                cx + 5,
                cy + 11
            );
            let mut a = stroke.clone();
            a.push(("d", arcs.as_str().into()));
            if width == 1 {
                a.retain(|(k, _)| *k != "stroke-width");
                a.push(("stroke-width", 2.into()));
            }
            s.empty("path", &a);
            if let Some(l) = letter {
                text(s, cx, cy + 4, "middle", 11, &l.to_string());
            }
            text(
                s,
                cx,
                y + 14,
                "middle",
                12,
                &clip(&e.symbol_operand(), LABEL_CHARS),
            );
        }
        Shape::Box | Shape::Call | Shape::Label => {
            let mut a = stroke.clone();
            a.retain(|(k, _)| *k != "fill");
            a.push(("fill", "#ffffff".into()));
            a.extend([
                ("x", x.into()),
                ("y", y.into()),
                ("width", ELEM_W.into()),
                ("height", h.into()),
            ]);
            if e.shape == Shape::Call {
                a.push(("rx", 8.into()));
            }
            s.empty("rect", &a);
            s.leaf(
                "text",
                &[
                    ("x", cx.into()),
                    ("y", (y + 15).into()),
                    ("font-size", 12.into()),
                    ("font-weight", "bold".into()),
                    ("text-anchor", "middle".into()),
                    ("fill", "#111827".into()),
                ],
                &clip(&e.title, TITLE_CHARS),
            );
            let mut top = y + HEAD;
            if let Some(i) = &e.instance {
                text(s, cx, top + 11, "middle", 11, &clip(i, LABEL_CHARS));
                top += PIN_H;
            }
            for (i, p) in e.drawn_inputs().iter().enumerate() {
                let py = top + to_i64(i) * PIN_H + 12;
                text(s, x + 6, py, "start", 11, &clip(&pin_label(p), LABEL_CHARS));
                if p.negated {
                    s.empty(
                        "circle",
                        &[
                            ("cx", (x - 4).into()),
                            ("cy", (py - 4).into()),
                            ("r", 4.into()),
                            ("fill", "#ffffff".into()),
                            ("stroke", "#111827".into()),
                        ],
                    );
                }
            }
            let n_in = e.drawn_inputs().len();
            for (i, p) in e.drawn_outputs().iter().enumerate() {
                let py = top + to_i64(n_in + i) * PIN_H + 12;
                text(
                    s,
                    x + ELEM_W - 6,
                    py,
                    "end",
                    11,
                    &clip(&pin_label(p), LABEL_CHARS),
                );
            }
        }
    }
    if mark != Mark::Unchanged {
        if e.shape.is_symbol() {
            // A dashed or solid frame around the symbol: the shape cue besides the badge.
            let mut a = stroke.clone();
            a.extend([
                ("x", (x + 2).into()),
                ("y", (y + 2).into()),
                ("width", (ELEM_W - 4).into()),
                ("height", (h - 4).into()),
            ]);
            s.empty("rect", &a);
        }
        let key = match mark {
            Mark::Changed => "render-mark-changed",
            Mark::Added => "render-mark-added",
            Mark::Removed => "render-mark-removed",
            Mark::Unchanged => "render-mark-unchanged",
        };
        badge(s, mark, x, y, &c.text(lang, key));
    }
    s.close("g");
}

/// Draws one network panel at an offset. Returns nothing; rows are added for the table
/// alternative.
#[allow(clippy::too_many_arguments, reason = "drawing context")]
pub(crate) fn draw_panel(
    s: &mut Svg,
    c: &Catalog,
    lang: Lang,
    m: &Model,
    l: &Layout,
    marks: Option<&[Mark]>,
    (ox, oy): (i64, i64),
    side: Option<Side>,
    rows: &mut Vec<Row>,
) {
    let t = format!("translate({ox} {oy})");
    s.open("g", &[("transform", t.as_str().into())]);
    if m.has_rail() {
        let d = format!("M{RAIL_X} {}V{}", TOP - 14, l.height - 8);
        s.empty(
            "path",
            &[
                ("d", d.as_str().into()),
                ("stroke", "#111827".into()),
                ("stroke-width", 3.into()),
            ],
        );
    }
    // Wires first, elements on top.
    for (from, out, to, inp) in &m.links {
        let (Some(a), Some(b)) = (m.elems.get(*from), m.elems.get(*to)) else {
            continue;
        };
        let (pa, pb) = (l.pos[*from], l.pos[*to]);
        let (x1, y1) = (pa.0 + ELEM_W, pin_y(a, pa, out, true));
        let (x2, y2) = (pb.0, pin_y(b, pb, inp, false));
        let xm = if x2 > x1 { x2 - 18 } else { x1 + 18 };
        let p = points(&[(x1, y1), (xm, y1), (xm, y2), (x2, y2)]);
        s.empty(
            "polyline",
            &[
                ("points", p.as_str().into()),
                ("fill", "none".into()),
                ("stroke", "#4b5563".into()),
                ("stroke-width", 1.into()),
            ],
        );
    }
    for (i, e) in m.elems.iter().enumerate() {
        for p in e.inputs.values().filter(|p| p.rail) {
            let pos = l.pos[i];
            let y = pin_y(e, pos, &p.name, false);
            let d = format!("M{RAIL_X} {y}H{}", pos.0);
            s.empty(
                "path",
                &[
                    ("d", d.as_str().into()),
                    ("stroke", "#4b5563".into()),
                    ("stroke-width", 1.into()),
                ],
            );
        }
    }
    for (i, e) in m.elems.iter().enumerate() {
        let mark = marks
            .and_then(|ms| ms.get(i))
            .copied()
            .unwrap_or(Mark::Unchanged);
        draw_elem(s, c, lang, i, e, l.pos[i], mark);
        rows.push(Row {
            side,
            element: format!("E{}", i + 1),
            kind: c.text(lang, e.shape.kind_id()),
            detail: describe(c, lang, m, e),
            mark,
        });
    }
    s.close("g");
}

/// The table-alternative text of an element: title, operands and connections.
fn describe(c: &Catalog, lang: Lang, m: &Model, e: &Elem) -> String {
    let mut parts = vec![e.title.clone()];
    if let Some(i) = &e.instance {
        parts.push(c.fmt(
            lang,
            "render-detail-instance",
            &[("name", Arg::from(i.as_str()))],
        ));
    }
    for (dir, pins) in [("in", &e.inputs), ("out", &e.outputs)] {
        for p in pins.values() {
            let mut what: Vec<String> = p.operands.iter().cloned().collect();
            if p.rail {
                what.push(c.text(lang, "render-detail-rail"));
            }
            for peer in &p.peers {
                if let Some(o) = m.elems.get(*peer) {
                    what.push(format!("E{} {}", peer + 1, o.title));
                }
            }
            let neg = if p.negated {
                format!(" ({})", c.text(lang, "render-detail-negated"))
            } else {
                String::new()
            };
            let arrow = if dir == "in" { "←" } else { "→" };
            parts.push(format!("{}{neg} {arrow} {}", p.name, what.join(", ")));
        }
    }
    parts.join("; ")
}
