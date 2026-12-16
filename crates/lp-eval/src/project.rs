//! Corpus project, hand-written ground truth (labels) and the ground-truth manifest.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::model::{Layout, NetBody, Opd, SBody, SdNet, Unit, render};

/// Truth label of an element for one safety function (`EVALUATION_PLAN` §2.2, §3.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Label {
    /// On a true dependence path to an output of the SF.
    In,
    /// No such path.
    Out,
    /// On a true path, but the path passes a construct the spec widens (§d.4–§d.6, IR-39):
    /// the spec allows `unknown`.
    WidenIn,
    /// No true path, but a widened construct may conservatively include it.
    WidenOut,
}

impl Label {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Label::In => "in",
            Label::Out => "out",
            Label::WidenIn => "widen_ok (true path through a widened construct)",
            Label::WidenOut => "widen_ok (no true path; conservative inclusion allowed)",
        }
    }
}

/// Element tags that steer operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ETag {
    /// Muting logic on the safety path (MO-14 on-path site).
    Muting,
    /// Muting lamp (MO-14 off-path site).
    MuteLamp,
    /// Look-alike or uncalled code (decoy placement).
    Decoy,
}

/// A labelled element.
#[derive(Clone, Debug)]
pub(crate) struct ElDef {
    pub id: String,
    pub unit: String,
    pub kind: &'static str,
    pub desc: String,
    pub labels: Vec<(String, Label)>,
    pub rationale: String,
    pub tags: Vec<ETag>,
}

impl ElDef {
    pub(crate) fn label(&self, sf: &str) -> Label {
        self.labels
            .iter()
            .find(|(s, _)| s == sf)
            .map_or(Label::Out, |(_, l)| *l)
    }
}

/// Parse `"SF-01:in SF-02:out SF-03:win"` (in, out, win = `WidenIn`, wout = `WidenOut`).
pub(crate) fn labels(s: &str) -> Vec<(String, Label)> {
    s.split_whitespace()
        .map(|kv| {
            let (k, v) = kv.split_once(':').expect("label syntax");
            let l = match v {
                "in" => Label::In,
                "out" => Label::Out,
                "win" => Label::WidenIn,
                "wout" => Label::WidenOut,
                _ => panic!("bad label {v}"),
            };
            (k.to_owned(), l)
        })
        .collect()
}

/// Safety function of the register.
#[derive(Clone, Debug)]
pub(crate) struct SfDef {
    pub id: String,
    pub name: String,
    pub outputs: Vec<String>,
}

/// Tool verdict vocabulary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum V {
    Affected,
    NotAffected,
    Unknown,
}

impl V {
    /// Spelling in the CLI JSON.
    pub(crate) fn tool(self) -> &'static str {
        match self {
            V::Affected => "affected",
            V::NotAffected => "not affected",
            V::Unknown => "unknown",
        }
    }
    /// Spelling in manifests.
    pub(crate) fn file(self) -> &'static str {
        match self {
            V::Affected => "affected",
            V::NotAffected => "not_affected",
            V::Unknown => "unknown",
        }
    }
    pub(crate) fn parse_tool(s: &str) -> Option<V> {
        match s {
            "affected" => Some(V::Affected),
            "not affected" => Some(V::NotAffected),
            "unknown" => Some(V::Unknown),
            _ => None,
        }
    }
}

/// Mutation class (`EVALUATION_PLAN` §2.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Class {
    SafetyRelevant,
    EquivalentOnPath,
    NeutralOffPath,
    NeutralNoise,
    WideningInduced,
}

impl Class {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Class::SafetyRelevant => "safety_relevant",
            Class::EquivalentOnPath => "equivalent_on_path",
            Class::NeutralOffPath => "neutral_off_path",
            Class::NeutralNoise => "neutral_noise",
            Class::WideningInduced => "widening_induced",
        }
    }
}

/// Expected verdict for one SF.
#[derive(Clone, Debug)]
pub(crate) struct Expect {
    pub sf: String,
    pub verdict: V,
    pub acceptable: Vec<V>,
    pub class: Class,
    pub rationale: String,
}

/// Placement of a mutation (`EVALUATION_PLAN` §5.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Placement {
    OnPath,
    OffPath,
    Decoy,
    Widened,
    None,
}

impl Placement {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Placement::OnPath => "on_path",
            Placement::OffPath => "off_path",
            Placement::Decoy => "decoy",
            Placement::Widened => "widened",
            Placement::None => "none",
        }
    }
}

/// What a hand-written (special) mutation expects per SF.
#[derive(Clone, Debug)]
pub(crate) enum SpecialExpect {
    /// Use the labels of these elements (the union: `in` wins over widened over `out`).
    Like(Vec<String>),
    /// Use these labels directly (new code: R7).
    Labels(String),
    /// Rename with the same semantics (R5).
    Rename,
}

/// A hand-written mutation (operators that need project knowledge).
pub(crate) struct Special {
    pub op: &'static str,
    pub variant: &'static str,
    pub element: String,
    pub desc: String,
    pub rationale: String,
    pub expect: SpecialExpect,
    /// Expected qualifier on affected verdicts (`restart-only`, `timing`), informational.
    pub qualifier: Option<&'static str>,
    /// Hop kind the evidence path should contain (`NS`, `X`), informational.
    pub hop: Option<&'static str>,
    pub apply: Apply,
}

/// How a special mutation changes the project.
pub(crate) enum Apply {
    /// Change the model, then render.
    Model(Box<dyn Fn(&mut Project) + Send + Sync>),
    /// Change the rendered files (renames across files).
    Files(Box<dyn Fn(&mut BTreeMap<String, String>) + Send + Sync>),
}

/// A corpus project.
pub(crate) struct Project {
    pub id: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub units: Vec<Unit>,
    pub sfs: Vec<SfDef>,
    pub elements: Vec<ElDef>,
    pub hints: Value,
    /// Bool globals usable as replacement / inserted operands (MO-02, MO-03).
    pub pool: Vec<Opd>,
    /// HMI-writable bypass tag (MO-08).
    pub bypass: Opd,
    pub specials: Vec<Special>,
    pub tasks: Vec<(String, String)>,
}

impl Clone for Project {
    fn clone(&self) -> Self {
        Project {
            id: self.id,
            title: self.title,
            summary: self.summary,
            units: self.units.clone(),
            sfs: self.sfs.clone(),
            elements: self.elements.clone(),
            hints: self.hints.clone(),
            pool: self.pool.clone(),
            bypass: self.bypass.clone(),
            specials: Vec::new(),
            tasks: self.tasks.clone(),
        }
    }
}

impl Project {
    /// Render every file with the base layout.
    pub(crate) fn render(&self) -> BTreeMap<String, String> {
        let lay = Layout::default();
        self.units
            .iter()
            .map(|u| (u.path().to_owned(), render(u, &lay)))
            .collect()
    }

    pub(crate) fn element(&self, id: &str) -> &ElDef {
        self.elements
            .iter()
            .find(|e| e.id == id)
            .unwrap_or_else(|| panic!("{}: unknown element {id}", self.id))
    }

    /// The register file (`logicproof.sf-register/1`).
    pub(crate) fn register(&self) -> String {
        let sfs: Vec<Value> = self
            .sfs
            .iter()
            .map(|s| {
                json!({
                    "id": s.id,
                    "name": s.name,
                    "outputs": s.outputs.iter().map(|o| json!({"ref": o})).collect::<Vec<_>>(),
                    "status": "confirmed",
                    "confirmed_by": "lp-eval corpus author",
                    "confirmed_at": "2026-12-16",
                })
            })
            .collect();
        let v = json!({
            "schema": "logicproof.sf-register/1",
            "project": format!("{} (SYNTHETIC lp-eval corpus)", self.title),
            "safety_functions": sfs,
        });
        serde_json::to_string_pretty(&v).expect("json") + "\n"
    }

    pub(crate) fn hints_text(&self) -> String {
        serde_json::to_string_pretty(&self.hints).expect("json") + "\n"
    }

    /// Check that every element id used in the units has a label entry and vice versa.
    pub(crate) fn check(&self) {
        let mut used = Vec::new();
        for u in &self.units {
            match u {
                Unit::Flg(f) => used.extend(f.nets.iter().map(|n| n.el.clone())),
                Unit::Scl(s) => used.extend(s.stmts.iter().map(|n| n.el.clone())),
                Unit::Sd(s) => used.extend(s.nets.iter().map(|n| match n {
                    SdNet::Scl(st) => st.el.clone(),
                    SdNet::Graph { el, .. } => el.clone(),
                })),
                _ => {}
            }
        }
        for e in &used {
            let d = self.element(e);
            for sf in &self.sfs {
                assert!(
                    d.labels.iter().any(|(s, _)| *s == sf.id),
                    "{}: element {e} has no label for {}",
                    self.id,
                    sf.id
                );
            }
        }
        for d in &self.elements {
            assert!(
                used.contains(&d.id) || d.kind != "network",
                "{}: element {} unused",
                self.id,
                d.id
            );
        }
        let mut sorted = used.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(
            sorted.len(),
            used.len(),
            "{}: duplicate element ids",
            self.id
        );
    }

    /// The ground-truth manifest (shape follows `corpus/schema/ground-truth.schema.json`
    /// field names; not validated against the schema).
    pub(crate) fn manifest(&self, files: &BTreeMap<String, String>) -> Value {
        let artefacts: Vec<Value> = files
            .iter()
            .map(|(p, t)| {
                json!({"path": p, "sha256": crate::sha256_hex(t.as_bytes()), "format": format_of(p)})
            })
            .collect();
        let elements: Vec<Value> = self
            .elements
            .iter()
            .map(|e| {
                json!({
                    "id": e.id,
                    "kind": e.kind,
                    "decoy": e.tags.contains(&ETag::Decoy),
                    "description": e.desc,
                    "locator": {"unit": e.unit, "statement_tag": format!("LP:{}", e.id)},
                })
            })
            .collect();
        let slice_truth: Vec<Value> = self
            .sfs
            .iter()
            .map(|sf| {
                let members: Vec<Value> = self
                    .elements
                    .iter()
                    .map(|e| {
                        json!({"element": e.id, "label": e.label(&sf.id).as_str(), "rationale": e.rationale})
                    })
                    .collect();
                json!({"sf": sf.id, "version": "BASE", "default_label": "out", "members": members})
            })
            .collect();
        let sfs: Vec<Value> = self
            .sfs
            .iter()
            .map(|s| json!({"id": s.id, "name": s.name, "outputs": s.outputs, "inputs": []}))
            .collect();
        let tasks: Vec<Value> = self
            .tasks
            .iter()
            .map(|(u, t)| json!({"unit": u, "task": t}))
            .collect();
        json!({
            "schema_version": "1.0.0",
            "project": {
                "id": self.id,
                "title": self.title,
                "summary": self.summary,
                "tier": "S",
                "vendor": "siemens",
                "holdout": false,
                "provenance": {
                    "authors": ["lp-eval corpus author (independent of the lp-diff/lp-impact/lp-slice/lp-graph authors)"],
                    "created": "2026-12-16",
                    "method": "hand_written",
                    "tool": "lp-eval renderer (SimaticML, SCL source, SIMATIC SD text)",
                    "no_vendor_code_statement": "SYNTHETIC. Written from scratch from PLC semantics; no vendor sample, library block or manual text copied; not a TIA Portal export."
                },
                "licence": "LicenseRef-LogicProof-Proprietary"
            },
            "versions": [{"id": "BASE", "artefacts": artefacts}],
            "tasks": tasks,
            "safety_functions": sfs,
            "elements": elements,
            "slice_truth": slice_truth,
            "mutations": [],
            "notes": "Mutations are generated deterministically by lp-eval from these labels (EVALUATION_PLAN §5.2 rules R1-R10) and the hand-written specials in the project source; they are written to target/ at test time, not committed, so the hold-out stays unseen.",
            "reviews": [{"by": "lp-eval corpus author", "role": "author", "date": "2026-12-16", "scope": "full", "result": "approved"}],
        })
    }
}

fn format_of(p: &str) -> &'static str {
    if p.ends_with(".xml") {
        "simaticml"
    } else if p.ends_with(".s7dcl") {
        "simatic_sd"
    } else if p.ends_with(".s7res") {
        "simatic_sd_resources"
    } else {
        "scl_source"
    }
}

/// Find the body of an element (graphical network or statement) for mutation.
pub(crate) enum BodyMut<'a> {
    Net(&'a mut NetBody, bool),
    Stmt(&'a mut SBody),
}

impl Project {
    /// Mutable access to the body of element `el`; the flag says FBD.
    pub(crate) fn body_mut(&mut self, el: &str) -> Option<BodyMut<'_>> {
        for u in &mut self.units {
            match u {
                Unit::Flg(f) => {
                    let fbd = matches!(f.lang, crate::model::Lang::FFbd);
                    if let Some(n) = f.nets.iter_mut().find(|n| n.el == el) {
                        return Some(BodyMut::Net(&mut n.body, fbd));
                    }
                }
                Unit::Scl(s) => {
                    if let Some(st) = s.stmts.iter_mut().find(|n| n.el == el) {
                        return Some(BodyMut::Stmt(&mut st.body));
                    }
                }
                Unit::Sd(s) => {
                    for n in &mut s.nets {
                        if let SdNet::Scl(st) = n
                            && st.el == el
                        {
                            return Some(BodyMut::Stmt(&mut st.body));
                        }
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// Mutable unit by path suffix.
    pub(crate) fn unit_mut(&mut self, path: &str) -> &mut Unit {
        let id = self.id;
        self.units
            .iter_mut()
            .find(|u| u.path() == path)
            .unwrap_or_else(|| panic!("{id}: no unit {path}"))
    }

    /// Replace `old` by `new` in the head (declarations) of an SCL or SD unit (exactly once).
    pub(crate) fn head_replace(&mut self, path: &str, old: &str, new: &str) {
        let head = match self.unit_mut(path) {
            Unit::Scl(u) => &mut u.head,
            Unit::Sd(u) => &mut u.head,
            _ => panic!("head_replace on {path}"),
        };
        assert_eq!(head.matches(old).count(), 1, "head_replace {path}: {old}");
        *head = head.replacen(old, new, 1);
    }

    /// Replace `old` by `new` in the rendered text of a raw unit (exactly once).
    pub(crate) fn raw_replace(&mut self, path: &str, old: &str, new: &str) {
        match self.unit_mut(path) {
            Unit::Raw { text, .. } => {
                assert_eq!(text.matches(old).count(), 1, "raw_replace {path}: {old}");
                *text = text.replacen(old, new, 1);
            }
            _ => panic!("raw_replace on a structured unit {path}"),
        }
    }
}
