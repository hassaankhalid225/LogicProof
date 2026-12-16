//! Synthetic Siemens-like project generator with seeded ground truth (spike S-03, in-repo
//! stand-in for `tools/corpus-gen` v0). Everything here is self-authored SCL and SIMATIC SD
//! text; nothing is copied from vendor samples.
//!
//! Shape (all sizes from [`Params`]):
//! - `modules` FCs `Mod_m`, each called from one of three cyclic OBs (`Main`, `Cyc1`,
//!   `Cyc2`; `m % 3`), with its own global DB `GM_m` and FB instance `Inst_m`;
//! - `fb_types` shared FB types `FB_Tk` (latch + TON), instantiated by decoys and chains;
//! - one shared FC `FC_Util`, called from every module (call-site merging in `ci`);
//! - one F-runtime group: OB `CycF` calls `F_Main_DB` (F-FB `F_Main`, SIMATIC SD) which
//!   writes `Q_SF_i` from the standard chain value `"CH".c{i}_3`;
//! - seeded safety chains, one per SF `i`: input → module in `Main` → FB instance in `Cyc1` →
//!   `FC_Util` and a latch (next scan) in `Cyc2` → F-FB → `Q_SF_i`; every tenth chain also
//!   goes through `"ARR".a[k]`;
//! - decoy logic in every module that shares FB types, `FC_Util`, OBs and DBs with the
//!   chains but has no true dependence on any `Q_SF_i`;
//! - widening sources: variable-index writes to `"ARR".a[..]` (index starts at 100, never
//!   written: closed-world ground truth) and calls of a missing block.
//!
//! Ground truth: a statement is *on path* for SF `i` iff it is on chain `i`, in the body of
//! the FB type chain `i` instantiates, in `FC_Util`, or the F network of `i`. Decoys are
//! neutral for every SF. Variable-index writes and missing-block calls are classed
//! `widening_induced` (`EVALUATION_PLAN.md`, mutation classes): not counted as false positives.
#![allow(
    dead_code,
    clippy::many_single_char_names,
    clippy::needless_range_loop,
    reason = "each test file uses a subset; the template indexes modules by number"
)]

use std::fmt::Write as _;

/// Generator parameters.
#[derive(Debug, Clone, Copy)]
pub struct Params {
    pub modules: usize,
    pub fb_types: usize,
    pub sfs: usize,
    /// Decoy blocks per module (each about seven statements).
    pub reps: usize,
    /// Every `opaque_every`-th module calls a missing block (0 = never).
    pub opaque_every: usize,
    /// Every `varidx_every`-th module writes `"ARR".a[<variable>]` (0 = never).
    pub varidx_every: usize,
}

impl Params {
    /// Code blocks (OBs, FBs, FCs; DBs are not POUs).
    pub const fn pous(&self) -> usize {
        // modules + FB types + FC_Util + F_Main + OBs Main, Cyc1, Cyc2, CycF
        self.modules + self.fb_types + 6
    }
}

/// Class of a labelled statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// On the seeded path of the listed SFs.
    OnPath,
    /// No dependence on any SF.
    Neutral,
    /// No true dependence, but a sound analysis must widen (variable index, missing block).
    WideningInduced,
}

/// A labelled statement: where it is and for which SFs it is on path.
#[derive(Debug, Clone)]
pub struct Element {
    pub file: String,
    pub line: usize,
    pub class: Class,
    /// SF indices it is on path for (empty unless `OnPath`).
    pub sfs: Vec<usize>,
    pub what: &'static str,
}

/// A generated project.
#[derive(Debug)]
pub struct Project {
    pub files: Vec<(String, String)>,
    pub elements: Vec<Element>,
    pub params: Params,
}

struct Writer {
    text: String,
    line: usize,
}

impl Writer {
    fn new(header: &str) -> Self {
        let mut w = Self {
            text: String::new(),
            line: 0,
        };
        w.push(header);
        w
    }
    /// Appends one line; returns its 1-based number.
    fn push(&mut self, s: &str) -> usize {
        let first = self.line + 1;
        self.text.push_str(s);
        self.text.push('\n');
        self.line += s.matches('\n').count() + 1;
        first
    }
}

fn chain_modules(p: &Params, i: usize) -> (usize, usize, usize) {
    let third = p.modules / 3;
    let a = 3 * ((i * 7) % third);
    let b = 3 * ((i * 11 + 5) % third) + 1;
    let c = 3 * ((i * 13 + 9) % third) + 2;
    (a, b, c)
}

/// Generates a project.
#[allow(clippy::too_many_lines, reason = "one linear template")]
pub fn generate(p: Params) -> Project {
    assert!(p.modules >= 6 && p.fb_types >= 1 && p.sfs >= 1);
    let mut files = Vec::new();
    let mut elements = Vec::new();
    let header =
        "// SYNTHETIC LogicProof test fixture (lp-slice S-03 generator). Not a vendor export.";
    // Chain statements per module.
    let mut chain_at: Vec<Vec<(usize, char)>> = vec![Vec::new(); p.modules];
    for i in 0..p.sfs {
        let (a, b, c) = chain_modules(&p, i);
        chain_at[a].push((i, 'A'));
        chain_at[b].push((i, 'B'));
        chain_at[c].push((i, 'C'));
    }
    // Modules.
    for m in 0..p.modules {
        let file = format!("src/Mod_{m}.scl");
        let mut w = Writer::new(header);
        let mut el = |line: usize, class: Class, sfs: Vec<usize>, what: &'static str| {
            elements.push(Element {
                file: file.clone(),
                line,
                class,
                sfs,
                what,
            });
        };
        w.push(&format!("FUNCTION \"Mod_{m}\" : Void"));
        w.push("BEGIN");
        let din = m % 64;
        // Decoys read a neighbour's decoy inside groups of five modules (a bounded ring).
        let next = if m / 5 * 5 + 5 <= p.modules {
            m / 5 * 5 + (m + 1) % 5
        } else {
            m
        };
        for r in 0..p.reps {
            let l = w.push(&format!(
                "  \"GM_{m}\".r{r}_d0 := \"din_{din}\" AND NOT \"GM_{m}\".r{r}_d3;"
            ));
            el(l, Class::Neutral, vec![], "decoy assign");
            let l = w.push(&format!(
                "  IF \"GM_{m}\".r{r}_d0 THEN \"GM_{m}\".r{r}_d1 := \"GM_{next}\".r{r}_d2; END_IF;"
            ));
            el(l, Class::Neutral, vec![], "decoy guarded cross-module read");
            let l = w.push(&format!(
                "  \"Inst_{m}_{r}\"(a := \"GM_{m}\".r{r}_d1, b := \"GM_{m}\".r{r}_d0, en := TRUE);"
            ));
            el(l, Class::Neutral, vec![], "decoy FB instance call");
            let l = w.push(&format!("  \"GM_{m}\".r{r}_d2 := \"Inst_{m}_{r}\".q;"));
            el(l, Class::Neutral, vec![], "decoy FB output read");
            let l = w.push(&format!(
                "  \"FC_Util\"(x := \"GM_{m}\".r{r}_d2, y := \"GM_{m}\".r{r}_d1, r => \"GM_{m}\".r{r}_d3);"
            ));
            el(l, Class::Neutral, vec![], "decoy shared FC call");
            let l = w.push(&format!(
                "  \"GM_{m}\".r{r}_d4 := \"GM_{m}\".r{r}_d3 OR \"GM_{m}\".r{r}_d4;"
            ));
            el(l, Class::Neutral, vec![], "decoy latch");
            let l = w.push(&format!("  \"lamp_{din}\" := \"GM_{m}\".r{r}_d4;"));
            el(l, Class::Neutral, vec![], "decoy output");
        }
        if p.varidx_every > 0 && m % p.varidx_every == p.varidx_every - 1 {
            let l = w.push(&format!("  \"ARR\".a[\"GM_{m}\".idx] := \"GM_{m}\".r0_d4;"));
            el(l, Class::WideningInduced, vec![], "variable-index write");
        }
        if p.opaque_every > 0 && m % p.opaque_every == p.opaque_every - 1 {
            let l = w.push(&format!(
                "  \"Vendor_DB\"(inp := \"GM_{m}\".r0_d0, outp => \"GM_{m}\".r0_d5);"
            ));
            el(l, Class::WideningInduced, vec![], "missing-block call");
        }
        for &(i, part) in &chain_at[m] {
            match part {
                'A' => {
                    let l = w.push(&format!(
                        "  \"CH\".c{i}_0 := \"sfin_{i}\" AND NOT \"rst_{i}\";"
                    ));
                    el(l, Class::OnPath, vec![i], "chain input");
                }
                'B' => {
                    let l = w.push(&format!(
                        "  \"ChInst_{i}\"(a := \"CH\".c{i}_0, b := \"CH\".c{i}_3, en := TRUE);"
                    ));
                    el(l, Class::OnPath, vec![i], "chain FB instance call");
                    let l = w.push(&format!("  \"CH\".c{i}_1 := \"ChInst_{i}\".q;"));
                    el(l, Class::OnPath, vec![i], "chain FB output read");
                }
                _ => {
                    let l = w.push(&format!(
                        "  \"FC_Util\"(x := \"CH\".c{i}_1, y := \"rst_{i}\", r => \"CH\".c{i}_2);"
                    ));
                    el(l, Class::OnPath, vec![i], "chain shared FC call");
                    let l = w.push(&format!(
                        "  \"CH\".c{i}_3 := (\"CH\".c{i}_2 OR \"CH\".c{i}_3) AND NOT \"rst_{i}\";"
                    ));
                    el(l, Class::OnPath, vec![i], "chain latch (next scan)");
                    if i % 10 == 0 {
                        let k = i / 10;
                        let l = w.push(&format!("  \"ARR\".a[{k}] := \"CH\".c{i}_3;"));
                        el(
                            l,
                            Class::OnPath,
                            vec![i],
                            "chain constant-index array write",
                        );
                    }
                }
            }
        }
        w.push("END_FUNCTION");
        let mut db = format!("DATA_BLOCK \"GM_{m}\"\nVAR idx : Int := 100;");
        for r in 0..p.reps {
            for k in 0..6 {
                let _ = write!(db, " r{r}_d{k} : Bool;");
            }
        }
        db.push_str(" END_VAR\nBEGIN\nEND_DATA_BLOCK");
        w.push(&db);
        for r in 0..p.reps {
            w.push(&format!(
                "DATA_BLOCK \"Inst_{m}_{r}\"\n\"FB_T{}\"\nBEGIN\nEND_DATA_BLOCK",
                (m + r) % p.fb_types
            ));
        }
        files.push((file, w.text));
    }
    // FB types and the shared FC.
    {
        let file = "src/Library.scl".to_owned();
        let mut w = Writer::new(header);
        for k in 0..p.fb_types {
            let sfs: Vec<usize> = (0..p.sfs).filter(|i| i % p.fb_types == k).collect();
            w.push(&format!("FUNCTION_BLOCK \"FB_T{k}\""));
            w.push("VAR_INPUT a : Bool; b : Bool; en : Bool; END_VAR");
            w.push("VAR_OUTPUT q : Bool; END_VAR");
            w.push("VAR st : Bool; tm : TON; END_VAR");
            w.push("BEGIN");
            let class = if sfs.is_empty() {
                Class::Neutral
            } else {
                Class::OnPath
            };
            for (text, what) in [
                (
                    "  #st := (#a OR #st) AND NOT #b;".to_owned(),
                    "FB type latch",
                ),
                (
                    format!("  #tm(IN := #st AND #en, PT := T#{}ms);", 100 + k),
                    "FB type timer",
                ),
                ("  #q := #tm.Q;".to_owned(), "FB type output"),
            ] {
                let l = w.push(&text);
                elements.push(Element {
                    file: file.clone(),
                    line: l,
                    class,
                    sfs: sfs.clone(),
                    what,
                });
            }
            w.push("END_FUNCTION_BLOCK");
        }
        w.push("FUNCTION \"FC_Util\" : Void");
        w.push("VAR_INPUT x : Bool; y : Bool; END_VAR");
        w.push("VAR_OUTPUT r : Bool; END_VAR");
        w.push("BEGIN");
        let l = w.push("  #r := #x AND NOT #y;");
        elements.push(Element {
            file: file.clone(),
            line: l,
            class: Class::OnPath,
            sfs: (0..p.sfs).collect(),
            what: "shared FC body",
        });
        w.push("END_FUNCTION");
        w.push("DATA_BLOCK \"CH\"\nVAR");
        for i in 0..p.sfs {
            w.push(&format!(
                "  c{i}_0 : Bool; c{i}_1 : Bool; c{i}_2 : Bool; c{i}_3 : Bool;"
            ));
        }
        w.push("END_VAR\nBEGIN\nEND_DATA_BLOCK");
        // `idx` starts at 100 and is never written by the program, so the variable-index
        // writes hit an element no chain reads (closed world: no HMI writes).
        assert!(p.sfs <= 1_000);
        w.push("DATA_BLOCK \"ARR\"\nVAR a : Array[0..127] of Bool; END_VAR\nBEGIN\nEND_DATA_BLOCK");
        for i in 0..p.sfs {
            w.push(&format!(
                "DATA_BLOCK \"ChInst_{i}\"\n\"FB_T{}\"\nBEGIN\nEND_DATA_BLOCK",
                i % p.fb_types
            ));
        }
        files.push((file, w.text));
    }
    // OBs.
    {
        let mut w = Writer::new(header);
        for (o, name) in ["Main", "Cyc1", "Cyc2"].iter().enumerate() {
            w.push(&format!("ORGANIZATION_BLOCK \"{name}\""));
            w.push("BEGIN");
            for m in (o..p.modules).step_by(3) {
                w.push(&format!("  \"Mod_{m}\"();"));
            }
            w.push("END_ORGANIZATION_BLOCK");
        }
        w.push("ORGANIZATION_BLOCK \"CycF\"\nBEGIN\n  \"F_Main_DB\"();\nEND_ORGANIZATION_BLOCK");
        files.push(("src/OBs.scl".to_owned(), w.text));
    }
    // Safety program (SIMATIC SD text, as in the lp-slice `cell` fixture).
    {
        let file = "safety/F_Main.s7dcl".to_owned();
        let mut w = Writer::new(
            "{ S7_Optimized := \"TRUE\"; S7_Safety := \"TRUE\" }\nFUNCTION_BLOCK \"F_Main\"\n    VAR\n        x : Bool;\n    END_VAR\n",
        );
        for i in 0..p.sfs {
            w.push("    { S7_Language := \"SCL\" }\n    NETWORK");
            let arr = if i % 10 == 0 {
                format!(" AND \"ARR\".a[{}]", i / 10)
            } else {
                String::new()
            };
            let l = w.push(&format!(
                "        \"Q_SF_{i}\" := \"CH\".c{i}_3 AND \"fin_{i}\"{arr};"
            ));
            elements.push(Element {
                file: file.clone(),
                line: l,
                class: Class::OnPath,
                sfs: vec![i],
                what: "F network",
            });
            w.push("    END_NETWORK");
        }
        w.push("END_FUNCTION_BLOCK");
        files.push((file, w.text));
        files.push((
            "safety/F_Main_DB.db".to_owned(),
            "DATA_BLOCK \"F_Main_DB\"\nVERSION : 0.1\n\"F_Main\"\nBEGIN\nEND_DATA_BLOCK\n"
                .to_owned(),
        ));
    }
    // Tags.
    let mut tags: Vec<(String, String)> = Vec::new();
    let bit =
        |prefix: &str, n: usize, area: char, base: usize, tags: &mut Vec<(String, String)>| {
            for j in 0..n {
                let a = base + j;
                tags.push((
                    format!("{prefix}{j}"),
                    format!("%{area}{}.{}", a / 8, a % 8),
                ));
            }
        };
    bit("sfin_", p.sfs, 'I', 0, &mut tags);
    bit("rst_", p.sfs, 'I', 1000, &mut tags);
    bit("fin_", p.sfs, 'I', 2000, &mut tags);
    bit("din_", 64, 'I', 3000, &mut tags);
    bit("Q_SF_", p.sfs, 'Q', 0, &mut tags);
    bit("lamp_", 64, 'Q', 3000, &mut tags);
    let pairs: Vec<(&str, &str)> = tags.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    files.push((
        "PLC tags/IO.xml".to_owned(),
        crate::common::tags_xml(&pairs),
    ));
    Project {
        files,
        elements,
        params: p,
    }
}
