//! `holdout2`: a fresh, blind hold-out written by a second independent evaluator
//! (ADR-0025 addendum: the first hold-out is no longer blind; ADR-0028: no Rockwell cases).
//!
//! Five SYNTHETIC machines, designed for this set only:
//! - `PAL` palletiser with light-curtain muting (SIMATIC SD SCL/FBD networks + SCL sources),
//! - `MIX` mixer with lid interlock (SimaticML LAD / F_LAD / F_FBD),
//! - `GLX` GuardLogix-style robot cell (Rockwell L5X: safety task, safety tags, AOIs,
//!   standard-to-safety feeders, a periodic and a continuous standard task),
//! - `DUO` press + robot cell with two F-runtime groups and cross-task data (SimaticML + SD + SCL),
//! - `PRT` small L5X cell with source-protected content (`EncodedData`, the shape of the
//!   `lp-l5x` test fixture only).
//!
//! Each machine is a set of text templates (`«ID»…«/»` marks a labelled element) or program
//! models rendered with [`crate::model`]. Expected verdicts come from hand-written per-element
//! labels (`in`/`out`/widened) and the rules of `EVALUATION_PLAN` §5.2; nothing was derived from
//! the analyser's source or from earlier evaluation results.

// Corpus data code: templates are assembled with `push_str(&format!(..))` for readability, and
// module docs name PLC languages and block names (F_LAD, RTG_P) that are not Rust items.
#![allow(clippy::format_push_string, clippy::doc_markdown)]

pub(crate) mod ops;
pub(crate) mod run;

mod duo;
mod glx;
mod mix;
mod pal;
mod prt;

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::model::{FlgUnit, GlobalDb, Layout, Net, render_db, render_flg};
use crate::project::V;
use crate::rng::Rng;

/// Generator seed of `holdout2` ("LPH2" 2026-12-16).
pub(crate) const SEED2: u64 = 0x4c50_4832_2026_1216;

/// At most this many automatic variants per (element, operator).
const CAP: usize = 2;

/// Truth label of an element for one safety function.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Lab {
    /// No dependence path to an output of the function.
    Out,
    /// No true path; a construct the spec widens may include it (unknown acceptable).
    WOut,
    /// True path through a construct the spec widens (unknown expected).
    WIn,
    /// On a true dependence path.
    In,
}

impl Lab {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Lab::In => "in",
            Lab::Out => "out",
            Lab::WIn => "widen_ok (true path through a widened construct)",
            Lab::WOut => "widen_ok (no true path; conservative inclusion allowed)",
        }
    }
}

/// Element kind: steers the automatic operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Rockwell relay ladder rung text.
    Rll,
    /// Rockwell structured text line.
    St,
    /// Siemens SCL statement (SCL source or SD SCL network).
    Scl,
    /// SimaticML graphical network (model).
    Flg,
    /// Anything else (declarations, tags, calls): hand-written operators only.
    Other,
}

/// A labelled element.
#[derive(Clone, Debug)]
pub(crate) struct El {
    pub id: String,
    pub kind: Kind,
    pub desc: String,
    pub labels: Vec<(String, Lab)>,
    pub why: String,
    pub decoy: bool,
    /// Automatic operators that apply ("01", "02", ...).
    pub ops: Vec<&'static str>,
    /// Operand pool for MO-02 swaps and MO-03 insertions.
    pub pool: Option<&'static str>,
}

/// Parse `"SF-01:in SF-02:wout"` (`in`, `out`, `win`, `wout`).
pub(crate) fn labs(s: &str) -> Vec<(String, Lab)> {
    s.split_whitespace()
        .map(|kv| {
            let (k, v) = kv.split_once(':').expect("label syntax");
            let l = match v {
                "in" => Lab::In,
                "out" => Lab::Out,
                "win" => Lab::WIn,
                "wout" => Lab::WOut,
                _ => panic!("bad label {v}"),
            };
            (k.to_owned(), l)
        })
        .collect()
}

/// Element constructor: `ops` is a space-separated list of automatic operators.
pub(crate) fn el(
    id: &str,
    kind: Kind,
    labels: &str,
    ops: &'static str,
    desc: &str,
    why: &str,
) -> El {
    El {
        id: id.into(),
        kind,
        desc: desc.into(),
        labels: labs(labels),
        why: why.into(),
        decoy: false,
        ops: ops.split_whitespace().collect(),
        pool: None,
    }
}

impl El {
    pub(crate) fn pool(mut self, p: &'static str) -> Self {
        self.pool = Some(p);
        self
    }
    pub(crate) fn decoy(mut self) -> Self {
        self.decoy = true;
        self
    }
    pub(crate) fn label(&self, sf: &str) -> Lab {
        self.labels
            .iter()
            .find(|(s, _)| s == sf)
            .map_or(Lab::Out, |(_, l)| *l)
    }
}

/// Safety function of the register.
#[derive(Clone, Debug)]
pub(crate) struct Sf {
    pub id: &'static str,
    pub name: &'static str,
    pub outputs: Vec<&'static str>,
    pub inputs: Vec<&'static str>,
}

/// One chunk of a text file; `el` marks a labelled element.
#[derive(Clone, Debug)]
pub(crate) struct Chunk {
    pub el: Option<String>,
    pub text: String,
}

/// A file of a machine.
#[derive(Clone, Debug)]
pub(crate) enum File {
    Text { path: String, chunks: Vec<Chunk> },
    Flg(FlgUnit),
    Db(GlobalDb),
}

impl File {
    pub(crate) fn path(&self) -> &str {
        match self {
            File::Text { path, .. } => path,
            File::Flg(u) => &u.path,
            File::Db(u) => &u.path,
        }
    }
}

/// A text file from a template: `«ID»text«/»` marks the chunk of element `ID`.
pub(crate) fn tpl(path: &str, text: &str) -> File {
    let mut chunks = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find('«') {
        if i > 0 {
            chunks.push(Chunk {
                el: None,
                text: rest[..i].to_owned(),
            });
        }
        let after = &rest[i + '«'.len_utf8()..];
        let j = after.find('»').expect("unclosed element marker");
        let id = &after[..j];
        assert!(!id.starts_with('/'), "stray end marker in {path}");
        let body = &after[j + '»'.len_utf8()..];
        let k = body.find("«/»").expect("element without end marker");
        assert!(!body[..k].contains('«'), "nested marker in {path} at {id}");
        chunks.push(Chunk {
            el: Some(id.to_owned()),
            text: body[..k].to_owned(),
        });
        rest = &body[k + "«/»".len()..];
    }
    if !rest.is_empty() {
        chunks.push(Chunk {
            el: None,
            text: rest.to_owned(),
        });
    }
    File::Text {
        path: path.into(),
        chunks,
    }
}

/// An edit of a mutation.
#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)] // generator data, built a few hundred times
pub(crate) enum Edit {
    /// Replace the single occurrence of `old` in the chunk of element `el`.
    Chunk(String, String, String),
    /// Replace the whole chunk text of element `el`.
    ChunkSet(String, String),
    /// Replace the network of element `el` (SimaticML model).
    Net(String, Net),
    /// Replace a file (model or text).
    File(File),
    /// Add a file.
    Add(File),
    /// Remove a file by path.
    Remove(String),
    /// After rendering: replace the single occurrence of `old` in file `path`.
    Text(String, String, String),
    /// After rendering: rename every whole-word occurrence (at least two) in file `path`.
    Rename(String, String, String),
    /// After rendering: swap the two lines that contain the two markers.
    Swap(String, String, String),
    /// After rendering: insert a line (same indentation) before the line containing `anchor`.
    LineBefore(String, String, String),
    /// After rendering: delete the line that contains `anchor`.
    DelLine(String, String),
    /// After rendering: whitespace layout of a text file.
    Ws(String, Ws),
    /// Layout of every SimaticML model file.
    Lay(Layout),
}

/// Whitespace layout changes.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Ws {
    /// Tabs to four spaces, four spaces to tabs.
    Indent,
    /// A blank line after every line ending in `;`.
    Blank,
    /// Two trailing spaces on every non-empty line.
    Trailing,
    /// CRLF line endings.
    Crlf,
    /// UTF-8 byte order mark.
    Bom,
}

/// How expected verdicts are derived.
#[derive(Clone, Debug)]
pub(crate) enum Truth {
    /// Behaviour change of the element (R1/R2/R3).
    Beh,
    /// Behaviour change; labels are the union of these elements' labels.
    Like(Vec<String>),
    /// Behaviour change with explicit labels (new or changed dependences, R7/R8).
    Labels(String),
    /// Consistent rename (R5).
    Rename,
    /// Equivalence-keeping refactor (R6).
    Refactor,
    /// Comment or layout only (R4): zero changes, not affected.
    Noise,
    /// Change inside protected content that the export does not show (R10).
    Limit(V),
}

/// A hand-written mutation.
#[derive(Clone, Debug)]
pub(crate) struct Hand {
    pub op: &'static str,
    pub variant: &'static str,
    pub el: String,
    pub desc: String,
    pub edits: Vec<Edit>,
    pub truth: Truth,
    pub why: String,
    pub qual: Option<&'static str>,
    pub hop: Option<&'static str>,
    /// `holdout3`: expected RC-01 findings in the mutant, `(SF, location, must)`: `must` = the
    /// finding is required, otherwise it must be absent (empty for `holdout2`).
    pub rc01: Vec<(&'static str, &'static str, bool)>,
}

/// Hand-written mutation constructor.
pub(crate) fn hand(
    op: &'static str,
    variant: &'static str,
    el: &str,
    desc: &str,
    truth: Truth,
    edits: Vec<Edit>,
    why: &str,
) -> Hand {
    Hand {
        op,
        variant,
        el: el.into(),
        desc: desc.into(),
        edits,
        truth,
        why: why.into(),
        qual: None,
        hop: None,
        rc01: Vec::new(),
    }
}

impl Hand {
    pub(crate) fn qual(mut self, q: &'static str) -> Self {
        self.qual = Some(q);
        self
    }
    pub(crate) fn hop(mut self, h: &'static str) -> Self {
        self.hop = Some(h);
        self
    }
    /// `holdout3`: an RC-01 finding for `sf` on `location` is required (`must`) or forbidden.
    pub(crate) fn rc01(mut self, sf: &'static str, location: &'static str, must: bool) -> Self {
        self.rc01.push((sf, location, must));
        self
    }
}

/// Edit shorthands.
pub(crate) fn ch(el: &str, old: &str, new: &str) -> Edit {
    Edit::Chunk(el.into(), old.into(), new.into())
}
pub(crate) fn tx(path: &str, old: &str, new: &str) -> Edit {
    Edit::Text(path.into(), old.into(), new.into())
}
pub(crate) fn rn(path: &str, old: &str, new: &str) -> Edit {
    Edit::Rename(path.into(), old.into(), new.into())
}

/// Mutation class (`EVALUATION_PLAN` §2.2, plus `known_limit`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum C2 {
    SafetyRelevant,
    EquivalentOnPath,
    NeutralOffPath,
    NeutralNoise,
    WideningInduced,
    KnownLimit,
}

impl C2 {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            C2::SafetyRelevant => "safety_relevant",
            C2::EquivalentOnPath => "equivalent_on_path",
            C2::NeutralOffPath => "neutral_off_path",
            C2::NeutralNoise => "neutral_noise",
            C2::WideningInduced => "widening_induced",
            C2::KnownLimit => "known_limit",
        }
    }
}

/// Placement (`EVALUATION_PLAN` §5.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Pl {
    OnPath,
    OffPath,
    Decoy,
    Widened,
    None,
}

impl Pl {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Pl::OnPath => "on_path",
            Pl::OffPath => "off_path",
            Pl::Decoy => "decoy",
            Pl::Widened => "widened",
            Pl::None => "none",
        }
    }
}

/// Expected verdict for one SF.
#[derive(Clone, Debug)]
pub(crate) struct Exp {
    pub sf: String,
    pub verdict: V,
    pub acceptable: Vec<V>,
    pub class: C2,
    pub why: String,
}

/// A generated mutation.
#[derive(Clone, Debug)]
pub(crate) struct Mut {
    pub id: String,
    pub machine: &'static str,
    pub vendor: &'static str,
    pub op: &'static str,
    pub variant: String,
    pub placement: Pl,
    pub element: String,
    pub desc: String,
    pub files: BTreeMap<String, String>,
    pub changed: Vec<String>,
    pub expected: Vec<Exp>,
    pub zero: bool,
    pub qual: Option<&'static str>,
    pub hop: Option<&'static str>,
    pub rc01: Vec<(&'static str, &'static str, bool)>,
}

/// Expected safety-rule results of a machine (`holdout3`: run with `impact --rules`).
#[derive(Clone, Debug)]
pub(crate) struct RulesExp {
    /// Expected RC-01 status on base vs identical copy (`checked`, `partial`, `not-checked`).
    pub rc01_status: &'static str,
    /// `(SF, location, must, why)`: an RC-01 finding is required (`must`) or forbidden.
    pub rc01: Vec<(&'static str, &'static str, bool, &'static str)>,
    /// The machine's bypass operand (MO-08) is declared externally writable in the hints, so
    /// every MO-08 mutation must raise RC-01 for each SF it is safety-relevant for.
    pub bypass_writable: bool,
}

/// A machine.
pub(crate) struct Machine {
    pub id: &'static str,
    pub title: &'static str,
    pub vendor: &'static str,
    pub files: Vec<File>,
    pub els: Vec<El>,
    pub sfs: Vec<Sf>,
    pub hints: String,
    /// Operand pools (name → operands; text spelling, or `g:`/`l:` for model operands).
    pub pools: Vec<(&'static str, Vec<&'static str>)>,
    /// HMI-writable bypass operand for MO-08 (text spelling, or `g:` model operand).
    pub bypass: &'static str,
    pub hand: Vec<Hand>,
    /// Expected verdict per SF when the base is compared with an identical copy.
    pub sanity: Vec<(&'static str, V, &'static str)>,
    /// Task/OB and F-runtime-group mapping, as text for the manifest.
    pub tasks: Vec<&'static str>,
    /// Generator seed (automatic operator streams are keyed by machine and element id).
    pub seed: u64,
    /// `holdout3`: expected safety-rule results (None: `impact` runs without `--rules`).
    pub rules: Option<RulesExp>,
}

impl Machine {
    pub(crate) fn el(&self, id: &str) -> &El {
        self.els
            .iter()
            .find(|e| e.id == id)
            .unwrap_or_else(|| panic!("{}: no element {id}", self.id))
    }
    pub(crate) fn pool(&self, name: &str) -> &[&'static str] {
        self.pools
            .iter()
            .find(|(n, _)| *n == name)
            .map_or(&[][..], |(_, v)| v.as_slice())
    }
    /// The network of element `el` (SimaticML model).
    pub(crate) fn net(&self, el: &str) -> Net {
        for f in &self.files {
            if let File::Flg(u) = f
                && let Some(n) = u.nets.iter().find(|n| n.el == el)
            {
                return n.clone();
            }
        }
        panic!("{}: no network {el}", self.id)
    }
    /// Register (`logicproof.sf-register/1`). Machines with rule expectations belong to
    /// `holdout3` and name that evaluator; `holdout2` registers stay byte-identical.
    pub(crate) fn register(&self) -> String {
        let (who, when) = if self.rules.is_some() {
            ("SYNTHETIC holdout3 evaluator", "2026-12-17")
        } else {
            ("SYNTHETIC holdout2 evaluator", "2026-12-16")
        };
        let fns: Vec<Value> = self
            .sfs
            .iter()
            .map(|s| {
                json!({
                    "id": s.id,
                    "name": s.name,
                    "inputs": s.inputs.iter().map(|o| json!({"ref": o})).collect::<Vec<_>>(),
                    "outputs": s.outputs.iter().map(|o| json!({"ref": o})).collect::<Vec<_>>(),
                    "tests": [{"id": format!("VT-{}", s.id), "text": format!("Validate: {}", s.name)}],
                    "owner": who,
                    "status": "confirmed",
                    "confirmed_by": who,
                    "confirmed_at": when
                })
            })
            .collect();
        let v = json!({
            "schema": "logicproof.sf-register/1",
            "project": format!("SYNTHETIC {} ({})", self.title, self.id),
            "safety_functions": fns
        });
        serde_json::to_string_pretty(&v).expect("json") + "\n"
    }
}

/// Render every file with a SimaticML layout.
pub(crate) fn render(files: &[File], lay: &Layout) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for f in files {
        let text = match f {
            File::Text { chunks, .. } => chunks.iter().map(|c| c.text.as_str()).collect(),
            File::Flg(u) => render_flg(u, lay),
            File::Db(u) => render_db(u, lay),
        };
        assert!(
            out.insert(f.path().to_owned(), text).is_none(),
            "duplicate path {}",
            f.path()
        );
    }
    out
}

/// Final pass over rendered files: L5X rung and line numbering.
pub(crate) fn finish(mut files: BTreeMap<String, String>) -> BTreeMap<String, String> {
    for (p, t) in &mut files {
        if p.to_ascii_lowercase().ends_with(".l5x") {
            *t = renumber_l5x(t);
        }
    }
    files
}

/// The rendered base of a machine.
pub(crate) fn base_files(m: &Machine) -> BTreeMap<String, String> {
    finish(render(&m.files, &Layout::default()))
}

/// Renumber `<Rung Number=` and `<Line Number=` within each routine (deterministic, so that
/// inserted or deleted rungs keep a consecutive numbering as an export would).
fn renumber_l5x(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rung = 0usize;
    let mut line = 0usize;
    let mut rest = s;
    loop {
        let cand = [
            rest.find("<RLLContent>"),
            rest.find("<STContent>"),
            rest.find("<Rung Number=\""),
            rest.find("<Line Number=\""),
        ];
        let Some((which, pos)) = cand
            .iter()
            .enumerate()
            .filter_map(|(i, p)| p.map(|p| (i, p)))
            .min_by_key(|(_, p)| *p)
        else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..pos]);
        rest = &rest[pos..];
        match which {
            0 | 1 => {
                rung = 0;
                line = 0;
                let n = if which == 0 {
                    "<RLLContent>".len()
                } else {
                    "<STContent>".len()
                };
                out.push_str(&rest[..n]);
                rest = &rest[n..];
            }
            _ => {
                let pre = if which == 2 {
                    "<Rung Number=\""
                } else {
                    "<Line Number=\""
                };
                let after = &rest[pre.len()..];
                let q = after.find('"').expect("number end");
                let k = if which == 2 { &mut rung } else { &mut line };
                out.push_str(pre);
                out.push_str(&k.to_string());
                *k += 1;
                rest = &after[q..];
            }
        }
    }
    out
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Replace every whole-word occurrence of `old`; returns the count.
pub(crate) fn rename_words(s: &str, old: &str, new: &str) -> (String, usize) {
    let mut out = String::with_capacity(s.len());
    let mut n = 0;
    let mut i = 0;
    while let Some(p) = s[i..].find(old) {
        let a = i + p;
        let b = a + old.len();
        let before = s[..a].chars().next_back();
        let after = s[b..].chars().next();
        out.push_str(&s[i..a]);
        if before.is_none_or(|c| !is_word(c)) && after.is_none_or(|c| !is_word(c)) {
            out.push_str(new);
            n += 1;
        } else {
            out.push_str(old);
        }
        i = b;
    }
    out.push_str(&s[i..]);
    (out, n)
}

fn once(s: &str, old: &str, new: &str, ctx: &str) -> String {
    let n = s.matches(old).count();
    assert!(n == 1, "{ctx}: `{old}` occurs {n} times");
    s.replacen(old, new, 1)
}

fn ws(s: &str, w: Ws) -> String {
    match w {
        Ws::Indent => {
            s.lines()
                .map(|l| {
                    let t = l.trim_start_matches([' ', '\t']);
                    let lead = &l[..l.len() - t.len()];
                    let tabs = lead.matches('\t').count();
                    let spaces = lead.matches(' ').count();
                    if tabs > 0 {
                        format!("{}{}{t}", "    ".repeat(tabs), " ".repeat(spaces))
                    } else {
                        format!("{}{}{t}", "\t".repeat(spaces / 4), " ".repeat(spaces % 4))
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
                + "\n"
        }
        Ws::Blank => {
            s.lines()
                .map(|l| {
                    if l.trim_end().ends_with(';') {
                        format!("{l}\n")
                    } else {
                        l.to_owned()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
                + "\n"
        }
        Ws::Trailing => {
            s.lines()
                .map(|l| {
                    if l.is_empty() {
                        String::new()
                    } else {
                        format!("{l}  ")
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
                + "\n"
        }
        Ws::Crlf => s.replace('\n', "\r\n"),
        Ws::Bom => format!("\u{feff}{s}"),
    }
}

/// Apply a list of edits to the machine's files; returns the rendered files.
pub(crate) fn apply(m: &Machine, edits: &[Edit], ctx: &str) -> BTreeMap<String, String> {
    let mut files = m.files.clone();
    let mut lay = Layout::default();
    for e in edits {
        match e {
            Edit::Chunk(el, old, new) => {
                let c = chunk_mut(&mut files, el, ctx);
                c.text = once(&c.text, old, new, &format!("{ctx} chunk {el}"));
            }
            Edit::ChunkSet(el, text) => {
                chunk_mut(&mut files, el, ctx).text.clone_from(text);
            }
            Edit::Net(el, net) => {
                let mut done = false;
                for f in &mut files {
                    if let File::Flg(u) = f
                        && let Some(n) = u.nets.iter_mut().find(|n| n.el == *el)
                    {
                        *n = net.clone();
                        done = true;
                    }
                }
                assert!(done, "{ctx}: no network {el}");
            }
            Edit::File(nf) => {
                let slot = files
                    .iter_mut()
                    .find(|f| f.path() == nf.path())
                    .unwrap_or_else(|| panic!("{ctx}: no file {}", nf.path()));
                *slot = nf.clone();
            }
            Edit::Add(nf) => {
                assert!(
                    files.iter().all(|f| f.path() != nf.path()),
                    "{ctx}: file exists"
                );
                files.push(nf.clone());
            }
            Edit::Remove(p) => {
                let n = files.len();
                files.retain(|f| f.path() != p);
                assert!(files.len() + 1 == n, "{ctx}: no file {p}");
            }
            Edit::Lay(l) => lay = l.clone(),
            Edit::Text(..)
            | Edit::Rename(..)
            | Edit::Swap(..)
            | Edit::LineBefore(..)
            | Edit::DelLine(..)
            | Edit::Ws(..) => {}
        }
    }
    let mut out = render(&files, &lay);
    for e in edits {
        match e {
            Edit::Text(p, old, new) => {
                let t = out
                    .get_mut(p)
                    .unwrap_or_else(|| panic!("{ctx}: no file {p}"));
                *t = once(t, old, new, &format!("{ctx} {p}"));
            }
            Edit::Rename(p, old, new) => {
                let t = out
                    .get_mut(p)
                    .unwrap_or_else(|| panic!("{ctx}: no file {p}"));
                let (s, n) = rename_words(t, old, new);
                assert!(n >= 1, "{ctx}: rename {old} found {n} times in {p}");
                *t = s;
            }
            Edit::Swap(p, a, b) => {
                let t = out
                    .get_mut(p)
                    .unwrap_or_else(|| panic!("{ctx}: no file {p}"));
                let mut lines: Vec<String> = t.split('\n').map(str::to_owned).collect();
                let ia = find_line(&lines, a, ctx);
                let ib = find_line(&lines, b, ctx);
                lines.swap(ia, ib);
                *t = lines.join("\n");
            }
            Edit::LineBefore(p, anchor, line) => {
                let t = out
                    .get_mut(p)
                    .unwrap_or_else(|| panic!("{ctx}: no file {p}"));
                let mut lines: Vec<String> = t.split('\n').map(str::to_owned).collect();
                let i = find_line(&lines, anchor, ctx);
                let lead: String = lines[i]
                    .chars()
                    .take_while(|c| *c == ' ' || *c == '\t')
                    .collect();
                lines.insert(i, format!("{lead}{line}"));
                *t = lines.join("\n");
            }
            Edit::DelLine(p, anchor) => {
                let t = out
                    .get_mut(p)
                    .unwrap_or_else(|| panic!("{ctx}: no file {p}"));
                let mut lines: Vec<String> = t.split('\n').map(str::to_owned).collect();
                let i = find_line(&lines, anchor, ctx);
                lines.remove(i);
                *t = lines.join("\n");
            }
            Edit::Ws(p, w) => {
                let t = out
                    .get_mut(p)
                    .unwrap_or_else(|| panic!("{ctx}: no file {p}"));
                *t = ws(t, *w);
            }
            _ => {}
        }
    }
    finish(out)
}

fn find_line(lines: &[String], needle: &str, ctx: &str) -> usize {
    let hits: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.contains(needle))
        .map(|(i, _)| i)
        .collect();
    assert!(hits.len() == 1, "{ctx}: `{needle}` on {} lines", hits.len());
    hits[0]
}

fn chunk_mut<'a>(files: &'a mut [File], el: &str, ctx: &str) -> &'a mut Chunk {
    for f in files.iter_mut() {
        if let File::Text { chunks, .. } = f
            && let Some(c) = chunks.iter_mut().find(|c| c.el.as_deref() == Some(el))
        {
            return c;
        }
    }
    panic!("{ctx}: no chunk {el}")
}

/// The chunk text of element `el`.
pub(crate) fn chunk_text(m: &Machine, el: &str) -> Option<String> {
    for f in &m.files {
        if let File::Text { chunks, .. } = f
            && let Some(c) = chunks.iter().find(|c| c.el.as_deref() == Some(el))
        {
            return Some(c.text.clone());
        }
    }
    None
}

/// Labels used for a truth rule: (SF, label, element ids that gave it).
fn truth_labels(m: &Machine, h: &Hand) -> Vec<(String, Lab)> {
    let union = |ids: &[String]| -> Vec<(String, Lab)> {
        m.sfs
            .iter()
            .map(|s| {
                let l = ids
                    .iter()
                    .map(|i| m.el(i).label(s.id))
                    .max()
                    .unwrap_or(Lab::Out);
                (s.id.to_owned(), l)
            })
            .collect()
    };
    match &h.truth {
        Truth::Like(ids) => union(ids),
        Truth::Labels(s) => {
            let l = labs(s);
            m.sfs
                .iter()
                .map(|s| {
                    let v = l
                        .iter()
                        .find(|(k, _)| k == s.id)
                        .map_or(Lab::Out, |(_, v)| *v);
                    (s.id.to_owned(), v)
                })
                .collect()
        }
        _ => union(std::slice::from_ref(&h.el)),
    }
}

/// Expected verdicts and placement of a mutation.
fn expect(m: &Machine, h: &Hand) -> (Vec<Exp>, Pl) {
    use V::{Affected as A, NotAffected as N, Unknown as U};
    let labels = truth_labels(m, h);
    let el_why = m
        .els
        .iter()
        .find(|e| e.id == h.el)
        .map(|e| e.why.clone())
        .unwrap_or_default();
    let mut out = Vec::new();
    for (sf, lab) in &labels {
        let base = format!(
            "{} is {} for {sf}{}{}",
            h.el,
            lab.as_str(),
            if el_why.is_empty() { "" } else { " (" },
            if el_why.is_empty() {
                String::new()
            } else {
                format!("{el_why})")
            }
        );
        let (verdict, acc, class, rule) = match (&h.truth, lab) {
            (Truth::Noise, _) => (N, vec![N], C2::NeutralNoise, "R4: comment/layout only"),
            (Truth::Limit(v), _) => (
                *v,
                vec![A, N, U],
                C2::KnownLimit,
                "R10: change not visible in the export",
            ),
            (Truth::Rename, Lab::In) => (
                N,
                vec![N, A],
                C2::EquivalentOnPath,
                "R5: consistent rename on the path",
            ),
            (Truth::Refactor, Lab::In) => (
                A,
                vec![A, U, N],
                C2::EquivalentOnPath,
                "R6: equivalence-keeping refactor on the path (structural rule; normalisation may also remove it)",
            ),
            (Truth::Rename | Truth::Refactor, Lab::Out) => {
                (N, vec![N], C2::NeutralOffPath, "R5/R6 off the path")
            }
            (_, Lab::In) => (
                A,
                vec![A, U],
                C2::SafetyRelevant,
                "R1/R7/R8: behaviour change on the path",
            ),
            (_, Lab::Out) => (
                N,
                vec![N],
                C2::NeutralOffPath,
                "R2: not on any path of the function",
            ),
            (_, Lab::WIn) => (
                U,
                vec![U, A],
                C2::WideningInduced,
                "R3: reaches the function only through a widened construct",
            ),
            (_, Lab::WOut) => (
                U,
                vec![U, N],
                C2::WideningInduced,
                "R3: no true path; widened construct may include it",
            ),
        };
        out.push(Exp {
            sf: sf.clone(),
            verdict,
            acceptable: acc,
            class,
            why: format!("{rule}; {base}. {}", h.why),
        });
    }
    let pl = match &h.truth {
        Truth::Noise => Pl::None,
        _ if labels.iter().any(|(_, l)| *l == Lab::In) => Pl::OnPath,
        _ if labels
            .iter()
            .any(|(_, l)| matches!(l, Lab::WIn | Lab::WOut)) =>
        {
            Pl::Widened
        }
        _ if m.els.iter().any(|e| e.id == h.el && e.decoy) => Pl::Decoy,
        _ => Pl::OffPath,
    };
    (out, pl)
}

/// All machines of `holdout2`.
pub(crate) fn machines() -> Vec<Machine> {
    vec![
        pal::machine(),
        mix::machine(),
        glx::machine(),
        duo::machine(),
        prt::machine(),
    ]
}

/// Check a machine's definitions (ids unique, every chunk labelled, labels name known SFs).
pub(crate) fn check(m: &Machine) {
    let mut ids = BTreeSet::new();
    for e in &m.els {
        assert!(
            ids.insert(e.id.clone()),
            "{}: duplicate element {}",
            m.id,
            e.id
        );
        for (sf, _) in &e.labels {
            assert!(
                m.sfs.iter().any(|s| s.id == sf),
                "{}: {} names unknown {sf}",
                m.id,
                e.id
            );
        }
        assert!(!e.why.is_empty(), "{}: {} has no rationale", m.id, e.id);
    }
    let mut seen = BTreeSet::new();
    for f in &m.files {
        match f {
            File::Text { chunks, path } => {
                for c in chunks {
                    if let Some(id) = &c.el {
                        assert!(
                            ids.contains(id),
                            "{}: chunk {id} in {path} has no element",
                            m.id
                        );
                        assert!(seen.insert(id.clone()), "{}: chunk {id} twice", m.id);
                    }
                }
            }
            File::Flg(u) => {
                for n in &u.nets {
                    assert!(
                        ids.contains(&n.el),
                        "{}: network {} has no element",
                        m.id,
                        n.el
                    );
                    assert!(
                        seen.insert(n.el.clone()),
                        "{}: network {} twice",
                        m.id,
                        n.el
                    );
                }
            }
            File::Db(_) => {}
        }
    }
    for e in &m.els {
        assert!(
            e.kind == Kind::Other || seen.contains(&e.id),
            "{}: element {} has no chunk",
            m.id,
            e.id
        );
    }
}

/// Generate every mutation of a machine (deterministic).
pub(crate) fn generate(m: &Machine) -> Vec<Mut> {
    check(m);
    let base = base_files(m);
    let mut cands: Vec<Hand> = Vec::new();
    for e in &m.els {
        let mut by_op: BTreeMap<&str, Vec<Hand>> = BTreeMap::new();
        for h in ops::auto(m, e) {
            by_op.entry(h.op).or_default().push(h);
        }
        for (op, mut v) in by_op {
            let mut rng = Rng::new(m.seed, &format!("{}/{}/{op}", m.id, e.id));
            rng.shuffle(&mut v);
            v.truncate(CAP);
            cands.extend(v);
        }
    }
    cands.extend(m.hand.iter().cloned());
    let mut out = Vec::new();
    let mut seen_text: BTreeMap<String, String> = BTreeMap::new();
    for h in &cands {
        let id = format!("{}-{:03}", m.id, out.len() + 1);
        let files = apply(m, &h.edits, &id);
        let changed: Vec<String> = files
            .iter()
            .filter(|(p, t)| base.get(*p) != Some(*t))
            .map(|(p, _)| p.clone())
            .chain(base.keys().filter(|p| !files.contains_key(*p)).cloned())
            .collect();
        assert!(
            !changed.is_empty(),
            "{id} ({} {}) changes nothing",
            h.op,
            h.desc
        );
        let fp = crate::sha256_hex(serde_json::to_string(&files).expect("json").as_bytes());
        // A candidate whose mutant equals an earlier one is dropped (first one wins).
        if seen_text.contains_key(&fp) {
            continue;
        }
        seen_text.insert(fp, id.clone());
        let (expected, placement) = expect(m, h);
        out.push(Mut {
            id,
            machine: m.id,
            vendor: m.vendor,
            op: h.op,
            variant: h.variant.to_owned(),
            placement,
            element: h.el.clone(),
            desc: h.desc.clone(),
            files,
            changed,
            expected,
            zero: matches!(h.truth, Truth::Noise),
            qual: h.qual,
            hop: h.hop,
            rc01: h.rc01.clone(),
        });
    }
    out
}

/// Set metadata written into a ground-truth manifest.
pub(crate) struct Meta {
    pub set: &'static str,
    pub author: &'static str,
    pub created: &'static str,
    pub tool: &'static str,
    pub reviewer: &'static str,
}

/// `holdout2` manifest metadata.
pub(crate) const META2: Meta = Meta {
    set: "holdout2",
    author: "holdout2 evaluator (independent agent session; did not read lp-diff, lp-impact, lp-slice, lp-graph, lp-lower, lp-model, lp-l5x or lp-pipeline code, their design notes, or earlier lp-eval results)",
    created: "2026-12-16",
    tool: "lp-eval holdout2 generator",
    reviewer: "holdout2 evaluator",
};

/// The ground-truth manifest of a machine (frozen with the corpus).
pub(crate) fn manifest(m: &Machine, muts: &[Mut]) -> Value {
    manifest_with(m, muts, &META2)
}

/// The ground-truth manifest of a machine for a set (frozen with the corpus). Fields that only
/// `holdout3` uses (RC-01 expectations) are written only when the machine has rule
/// expectations, so that the `holdout2` manifests stay byte-identical.
pub(crate) fn manifest_with(m: &Machine, muts: &[Mut], meta: &Meta) -> Value {
    let base = base_files(m);
    let artefacts: Vec<Value> = base
        .iter()
        .map(|(p, t)| json!({"path": format!("base/{p}"), "sha256": crate::sha256_hex(t.as_bytes())}))
        .collect();
    let sfs: Vec<Value> = m
        .sfs
        .iter()
        .map(|s| json!({"id": s.id, "name": s.name, "outputs": s.outputs, "inputs": s.inputs}))
        .collect();
    let els: Vec<Value> = m
        .els
        .iter()
        .map(|e| {
            json!({
                "id": e.id,
                "description": e.desc,
                "decoy": e.decoy,
                "labels": m.sfs.iter().map(|s| json!({"sf": s.id, "label": e.label(s.id).as_str()})).collect::<Vec<_>>(),
                "rationale": e.why,
                "locator": if e.kind == Kind::Flg { format!("network title LP:{}", e.id) } else if e.kind == Kind::Other { "declaration (see mutations)".to_owned() } else { format!("element chunk {} (comment marker LP:{} where the format has comments)", e.id, e.id) }
            })
        })
        .collect();
    let ms: Vec<Value> = muts
        .iter()
        .map(|x| {
            let mut v = json!({
                "id": x.id,
                "operator": x.op,
                "variant": x.variant,
                "placement": x.placement.as_str(),
                "seed_element": x.element,
                "description": x.desc,
                "expect_zero_changes": x.zero,
                "artefacts": x.changed.iter().map(|p| json!({"path": p, "sha256": x.files.get(p).map(|t| crate::sha256_hex(t.as_bytes()))})).collect::<Vec<_>>(),
                "expected": x.expected.iter().map(|e| json!({
                    "sf": e.sf, "verdict": e.verdict.file(),
                    "acceptable": e.acceptable.iter().map(|v| v.file()).collect::<Vec<_>>(),
                    "class": e.class.as_str(), "rationale": e.why
                })).collect::<Vec<_>>(),
                "expected_qualifier": x.qual,
                "expected_hop": x.hop
            });
            if m.rules.is_some() {
                v["expected_rc01"] = json!(x.rc01.iter().map(|(sf, loc, must)| json!({"sf": sf, "location": loc, "finding": if *must { "required" } else { "forbidden" }})).collect::<Vec<_>>());
            }
            v
        })
        .collect();
    let mut out = json!({
        "schema_version": "1.0.0",
        "set": meta.set,
        "project": {
            "id": m.id,
            "title": m.title,
            "tier": "S",
            "vendor": m.vendor,
            "holdout": true,
            "provenance": {
                "authors": [meta.author],
                "created": meta.created,
                "method": "hand_written",
                "tool": meta.tool,
                "no_vendor_code_statement": "SYNTHETIC. Written from scratch from PLC semantics. No vendor sample, library block, manual text or earlier corpus logic copied; only the input syntax of the repository's own self-authored fixtures was followed."
            },
            "licence": "LicenseRef-LogicProof-Internal"
        },
        "generator": {"seed": format!("{:#x}", m.seed), "cap_per_element_and_operator": CAP},
        "versions": [{"id": "BASE", "artefacts": artefacts}],
        "tasks": m.tasks,
        "sanity": m.sanity.iter().map(|(sf, v, why)| json!({"sf": sf, "verdict": v.file(), "rationale": why})).collect::<Vec<_>>(),
        "safety_functions": sfs,
        "elements": els,
        "mutations": ms,
        "reviews": [{"by": meta.reviewer, "role": "author", "date": meta.created, "scope": "full", "result": "approved (single author: no second review yet)"}]
    });
    if let Some(r) = &m.rules {
        out["expected_rules"] = json!({
            "rc01_status": r.rc01_status,
            "rc01": r.rc01.iter().map(|(sf, loc, must, why)| json!({"sf": sf, "location": loc, "finding": if *must { "required" } else { "forbidden" }, "rationale": why})).collect::<Vec<_>>()
        });
    }
    out
}
