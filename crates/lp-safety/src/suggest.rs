//! Deterministic, rule-based mapping suggestions (PRD F-022, FR-022; ARCHITECTURE §15
//! "Mapping suggestions"; `DESIGN_NOTES.md` SB-08). No ML: every suggestion names the rule
//! that produced it, a confidence class and a rationale, and the same inputs give the same
//! suggestions in the same order. Suggestions are written as **draft** safety functions; a
//! draft is never a slicing criterion until a person confirms it (`criteria`).
//!
//! Rules:
//! - `SG-01` one candidate function per safety output (an F-I/O output, confirmed or
//!   candidate);
//! - `SG-02` outputs whose input cones are identical are one candidate (e.g. a two-channel
//!   actuator);
//! - `SG-03` inputs: F-I/O inputs, and standard data read by the safety program (§c.3), in the
//!   output's syntactic cone over safety code ([`crate::cone`], not the slice);
//! - `SG-04` name from an F-system instruction in the cone (heuristic table);
//! - `SG-05` name from a keyword in a tag name (heuristic table).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use lp_ir::{IoDirection, Location, Root, Sik};

use crate::boundary::{BKey, Boundary, FIoStatus};
use crate::cone::{Cone, ConeIndex};
use crate::refs::{Resolver, overlaps};
use crate::register::{Confidence, Register, SafetyFunction, Signal, Status, SuggestionNote};

/// Prefix of the ids of suggested functions.
pub const DRAFT_PREFIX: &str = "SF-DRAFT-";

/// `SG-04`: names for F-system instructions (catalogue ids). Heuristic labels chosen by
/// LogicProof, not vendor text.
const INSTRUCTION_NAMES: &[(&str, &str)] = &[
    ("siemens.fsys.estop1", "Emergency stop"),
    ("siemens.fsys.fdback", "Feedback monitoring"),
    ("siemens.fsys.muting", "Muting"),
    ("siemens.fsys.sfdoor", "Safety door monitoring"),
    ("siemens.fsys.two_h_en", "Two-hand control"),
];

/// `SG-05`: keywords in tag names (lowercase, separators removed; `token` = the keyword must
/// be a whole name token). Heuristic, English and German.
const KEYWORDS: &[(&str, bool, &str)] = &[
    ("estop", false, "Emergency stop"),
    ("emergency", false, "Emergency stop"),
    ("notaus", false, "Emergency stop"),
    ("nothalt", false, "Emergency stop"),
    ("twohand", false, "Two-hand control"),
    ("zweihand", false, "Two-hand control"),
    ("curtain", false, "Light curtain"),
    ("lichtgitter", false, "Light curtain"),
    ("scanner", false, "Laser scanner"),
    ("door", false, "Guard door"),
    ("tuer", false, "Guard door"),
    ("guard", false, "Guard door"),
    ("sto", true, "Safe torque off"),
];

fn tokens(name: &str) -> Vec<String> {
    name.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn keyword_name<'a>(names: &BTreeSet<&'a str>) -> Option<(&'static str, &'static str, &'a str)> {
    for (kw, token, label) in KEYWORDS {
        for n in names {
            let hit = if *token {
                tokens(n).iter().any(|t| t == kw)
            } else {
                tokens(n).concat().contains(kw)
            };
            if hit {
                return Some((kw, label, n));
            }
        }
    }
    None
}

struct Candidate {
    outputs: BTreeSet<Sik>,
    f_inputs: BTreeSet<Sik>,
    std_inputs: BTreeSet<Location>,
    cones: Vec<Cone>,
}

fn status_text(s: FIoStatus) -> &'static str {
    match s {
        FIoStatus::Export => "marked as F-I/O in the export",
        FIoStatus::User => "confirmed as F-I/O in the hints file (user)",
        FIoStatus::Agent => "named as F-I/O in the hints file (agent)",
        FIoStatus::Candidate => {
            "an I/O-addressed tag accessed by safety code (F-I/O candidate, not confirmed)"
        }
    }
}

/// Suggests draft safety functions for the safety outputs not already in `existing` (any
/// status), and returns `existing` with the drafts appended.
pub fn suggest(
    boundary: &Boundary,
    resolver: &Resolver<'_>,
    existing: Option<&Register>,
) -> Register {
    let model = resolver.model();
    let index = ConeIndex::build(model, boundary);
    let mut out = existing.cloned().unwrap_or_default();
    let mapped: Vec<Location> = out
        .safety_functions
        .iter()
        .flat_map(|sf| sf.outputs.iter())
        .filter_map(|s| resolver.resolve_text(&s.reference).ok())
        .map(|r| r.location)
        .collect();

    // SG-01, SG-03: one cone per unmapped safety output.
    let mut groups: BTreeMap<(BTreeSet<Sik>, BTreeSet<Location>), Candidate> = BTreeMap::new();
    for (tag, _) in boundary.outputs() {
        let loc = Location::decl(tag.clone(), &[]);
        if mapped.iter().any(|m| overlaps(m, &loc)) {
            continue;
        }
        let cone = index.cone(&loc);
        let f_inputs: BTreeSet<Sik> = cone
            .keys
            .iter()
            .filter_map(|(frame, l)| match (&l.root, frame) {
                (Root::Decl { sik }, None)
                    if boundary
                        .f_io
                        .get(sik)
                        .is_some_and(|f| f.direction == Some(IoDirection::In)) =>
                {
                    Some(sik.clone())
                }
                _ => None,
            })
            .collect();
        let std_inputs: BTreeSet<Location> = cone
            .keys
            .iter()
            .filter(|(frame, l)| {
                frame.is_none()
                    && !matches!(&l.root, Root::Decl { sik } if f_inputs.contains(sik))
                    && boundary.standard_reads.contains_key(&BKey {
                        location: l.clone(),
                        frame: None,
                    })
            })
            .map(|(_, l)| l.clone())
            .collect();
        // SG-02: identical input cones form one candidate.
        let c = groups
            .entry((f_inputs.clone(), std_inputs.clone()))
            .or_insert_with(|| Candidate {
                outputs: BTreeSet::new(),
                f_inputs,
                std_inputs,
                cones: Vec::new(),
            });
        c.outputs.insert(tag.clone());
        c.cones.push(cone);
    }

    let mut cands: Vec<Candidate> = groups.into_values().collect();
    cands.sort_by(|a, b| a.outputs.cmp(&b.outputs));
    let used: BTreeSet<String> = out
        .safety_functions
        .iter()
        .map(|s| s.id.to_ascii_lowercase())
        .collect();
    let mut n = 0usize;
    for c in cands {
        let id = loop {
            n += 1;
            let id = format!("{DRAFT_PREFIX}{n:03}");
            if !used.contains(&id.to_ascii_lowercase()) {
                break id;
            }
        };
        out.safety_functions.push(draft(boundary, resolver, &c, id));
    }
    out
}

fn tag_ref(resolver: &Resolver<'_>, sik: &Sik) -> String {
    resolver
        .display(&Location::decl(sik.clone(), &[]))
        .unwrap_or_else(|| sik.as_str().to_owned())
}

fn draft(
    boundary: &Boundary,
    resolver: &Resolver<'_>,
    c: &Candidate,
    id: String,
) -> SafetyFunction {
    let fio = |s: &Sik| boundary.f_io.get(s);
    let incomplete: BTreeSet<&String> = c.cones.iter().flat_map(|k| &k.incomplete).collect();
    let provisional = c.cones.iter().any(|k| k.provisional);
    let units: BTreeSet<&Sik> = c.cones.iter().flat_map(|k| &k.units).collect();
    let groups: BTreeSet<&str> = units
        .iter()
        .filter_map(|u| boundary.f_units.get(*u))
        .flat_map(|f| &f.groups)
        .filter_map(|g| boundary.runtime_groups.get(g).map(|g| g.id.as_str()))
        .collect();
    let all_confirmed = c
        .outputs
        .iter()
        .chain(&c.f_inputs)
        .all(|s| fio(s).is_some_and(|f| f.status.confirmed()));
    let confidence = if !incomplete.is_empty() || c.f_inputs.is_empty() {
        Confidence::Low
    } else if all_confirmed && !provisional {
        Confidence::High
    } else {
        Confidence::Medium
    };

    let mut notes = Vec::new();
    for o in &c.outputs {
        let f = fio(o);
        notes.push(SuggestionNote {
            rule: "SG-01".to_owned(),
            confidence,
            rationale: format!(
                "{} ({}) is a safety output: {}; written by safety code{}",
                tag_ref(resolver, o),
                f.and_then(|f| f.address.as_deref()).unwrap_or("no address"),
                f.map_or("unknown", |f| status_text(f.status)),
                if groups.is_empty() {
                    String::new()
                } else {
                    format!(
                        " in F-runtime group(s) {}",
                        groups.iter().copied().collect::<Vec<_>>().join(", ")
                    )
                }
            ),
        });
    }
    cone_notes(
        resolver,
        c,
        confidence,
        &incomplete,
        provisional,
        &mut notes,
    );
    let name = suggest_name(boundary, resolver, c, &mut notes);

    let (inputs, outputs) = signals(boundary, resolver, c);
    SafetyFunction {
        id,
        name,
        description: None,
        plr: None,
        sil: None,
        inputs,
        outputs,
        tests: Vec::new(),
        owner: None,
        status: Status::Draft,
        confirmed_by: None,
        confirmed_at: None,
        suggested_by: notes,
    }
}

fn cone_notes(
    resolver: &Resolver<'_>,
    c: &Candidate,
    confidence: Confidence,
    incomplete: &BTreeSet<&String>,
    provisional: bool,
    notes: &mut Vec<SuggestionNote>,
) {
    if c.outputs.len() > 1 {
        notes.push(SuggestionNote {
            rule: "SG-02".to_owned(),
            confidence: Confidence::Medium,
            rationale: format!(
                "outputs {} have the same input cone; suggested as one function (for example a \
                 two-channel actuator)",
                c.outputs
                    .iter()
                    .map(|o| tag_ref(resolver, o))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        });
    }
    let mut cone_text = format!(
        "inputs are the F-I/O inputs{} in the output's syntactic cone over safety code \
         (flow-insensitive, not the slice)",
        if c.std_inputs.is_empty() {
            ""
        } else {
            " and standard data read by the safety program"
        }
    );
    if c.f_inputs.is_empty() {
        cone_text.push_str("; no F-I/O input found in the cone");
    }
    if provisional {
        cone_text.push_str("; the cone passes provisional SD graphical networks (IR-39)");
    }
    if !incomplete.is_empty() {
        let _ = write!(
            cone_text,
            "; the cone is incomplete ({})",
            incomplete
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    notes.push(SuggestionNote {
        rule: "SG-03".to_owned(),
        confidence,
        rationale: cone_text,
    });
}

fn signals(
    boundary: &Boundary,
    resolver: &Resolver<'_>,
    c: &Candidate,
) -> (Vec<Signal>, Vec<Signal>) {
    let tag = |s: &Sik| Signal {
        reference: tag_ref(resolver, s),
        note: boundary
            .f_io
            .get(s)
            .filter(|f| f.status == FIoStatus::Candidate)
            .map(|_| "F-I/O candidate: confirm in the hints file".to_owned()),
    };
    let mut inputs: Vec<Signal> = c.f_inputs.iter().map(tag).collect();
    inputs.extend(c.std_inputs.iter().map(|l| Signal {
        reference: resolver.display_or_fmt(l),
        note: Some("standard data read by the safety program (ANALYSIS_SPEC c.3)".to_owned()),
    }));
    (inputs, c.outputs.iter().map(tag).collect())
}

/// `SG-04`, then `SG-05`, then a neutral default.
fn suggest_name(
    boundary: &Boundary,
    resolver: &Resolver<'_>,
    c: &Candidate,
    notes: &mut Vec<SuggestionNote>,
) -> String {
    let ops: BTreeSet<&String> = c.cones.iter().flat_map(|k| &k.safety_ops).collect();
    let op_names: Vec<&str> = INSTRUCTION_NAMES
        .iter()
        .filter(|(id, _)| ops.iter().any(|o| o.as_str() == *id))
        .map(|(_, n)| *n)
        .collect();
    if !op_names.is_empty() {
        notes.push(SuggestionNote {
            rule: "SG-04".to_owned(),
            confidence: Confidence::Low,
            rationale: format!(
                "name from F-system instruction(s) in the cone: {} (heuristic table)",
                ops.iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        });
        return op_names.join(" / ");
    }
    let tag_names: BTreeSet<&str> = c
        .f_inputs
        .iter()
        .chain(&c.outputs)
        .filter_map(|s| boundary.f_io.get(s).map(|f| f.name.as_str()))
        .collect();
    if let Some((kw, label, tag)) = keyword_name(&tag_names) {
        notes.push(SuggestionNote {
            rule: "SG-05".to_owned(),
            confidence: Confidence::Low,
            rationale: format!(
                "name from keyword \"{kw}\" in tag name \"{tag}\" (heuristic keyword table)"
            ),
        });
        return label.to_owned();
    }
    format!(
        "Safety function for {}",
        c.outputs
            .iter()
            .map(|o| tag_ref(resolver, o))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyword_table_is_token_aware() {
        let names: BTreeSet<&str> = ["stop_btn"].into();
        assert_eq!(keyword_name(&names), None);
        let names: BTreeSet<&str> = ["Drive_STO_1"].into();
        assert_eq!(keyword_name(&names).map(|k| k.1), Some("Safe torque off"));
        let names: BTreeSet<&str> = ["E_Stop_Ch1", "door_closed"].into();
        assert_eq!(keyword_name(&names).map(|k| k.1), Some("Emergency stop"));
    }
}
