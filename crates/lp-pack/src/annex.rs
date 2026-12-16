//! EP-14 regulatory cross-reference annex (PRD §8.4): which pack element supports which
//! anchor, with **verified wording only** (PK-09). Every quote below is verbatim from
//! `docs/research/01-regulation.md` §B1 (Official Journal text, lead re-verified) or §B4 (the
//! Commission guide chapter on 1.1.9/1.2.1, IBF-hosted copy "Final version – 18 October 2026"),
//! or reused from `lp_report::regulation`. Anchors whose text we have not read are cited by
//! number only (GS-IFA-M25 items, Annex IV Part A (b)(ii)). Quotes are never translated.

use lp_report::regulation::{QUOTES, SIEMENS_SOURCE, SIEMENS_STEP_2, SIEMENS_STEP_3};

/// The Official Journal source of Regulation (EU) 2023/1230 (research/01 [S1]).
pub const MR_SOURCE: &str = "Regulation (EU) 2023/1230, OJ L 165, 29.6.2023, English text, http://publications.europa.eu/resource/cellar/51ed7804-1617-11ee-806b-01aa75ed71a1.0006.03/DOC_1 (accessed 2026-12-15)";

/// The guide chapter (research/01 [S5]). Its paragraph numbering may still change, so the
/// annex cites topics, not numbers.
pub const GUIDE_SOURCE: &str = "European Commission, Guide to Regulation (EU) 2023/1230, chapter \"Annex III, 1.1.9 and 1.2.1(a) & (f) – protection against corruption\", Final version – 18 October 2026 (endorsed by the Machinery Expert Group on 5 November 2026), copy at https://www.ibf-solutions.com/fileadmin/dateidownloads/draft-mr-protection-aginst-corruption.pdf (accessed 2026-12-15)";

/// MR Annex III 1.1.9, fourth paragraph (verbatim, research/01 §B1).
pub const MR_1_1_9_4: &str = "The machinery or related product shall identify the software installed on it that is necessary for it to operate safely, and shall be able to provide that information at all times in an easily accessible form.";

/// MR Annex III 1.2.1(f) (verbatim, research/01 §B1).
pub const MR_1_2_1_F: &str = "the tracing log of the data generated in relation to an intervention and of the versions of safety software uploaded after the machinery or related product has been placed on the market or put into service is enabled for five years after such upload, exclusively to demonstrate the conformity of the machinery or related product with this Annex further to a reasoned request from a competent national authority.";

/// MR Article 10(3), both sentences (verbatim, research/01 §B1).
pub const MR_ART_10_3: &str = "Manufacturers shall keep the technical documentation and the EU declaration of conformity at the disposal of the market surveillance authorities for at least 10 years after the machinery or the related product has been placed on the market or put into service. Where relevant, the source code or the programming logic included in the technical documentation shall, upon a reasoned request, be made available to the competent national authorities, if that source code or programming logic is necessary in order for them to be able to check compliance with the essential health and safety requirements set out in Annex III.";

/// MR Annex IV Part A (m) (verbatim, research/01 §B1).
pub const MR_A4_M: &str = "the source code or programming logic of the safety related software to demonstrate the conformity of the machinery or related product with this Regulation further to a reasoned request from a competent national authority provided that is necessary in order for those authorities to be able to check compliance with the essential health and safety requirements set out in Annex III;";

/// Guide on 1.1.9 ¶4 (verbatim, research/01 §B4).
pub const GUIDE_1_1_9_4: &str = "The information about the installed safety-relevant software and, if available, integrity/authenticity checks, must be provided in an easily accessible form according to the state-of-the-art, e.g., on the machine's display or as an exportable file. It should be ensured that the information provided is maintained at correct version and/or revision level.";

/// Guide on 1.1.9 ¶5 (verbatim, research/01 §B4).
pub const GUIDE_1_1_9_5: &str = "To this end, appropriate state-of-the-art measures should be used to ensure that all changes and safety-related interventions (authorised or unauthorised) can be traced and recorded.";

/// Guide on 1.2.1(f) (verbatim, research/01 §B4).
pub const GUIDE_1_2_1_F: &str = "Each specific event must be stored for at least five years after a change in the safety software.";

/// One quote with its anchor and source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cite {
    /// Anchor (short).
    pub anchor: &'static str,
    /// Verbatim text, or empty when the anchor is cited by number only.
    pub text: &'static str,
    /// Source with URL and access date.
    pub source: &'static str,
}

/// One annex row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Elements.
    pub elements: &'static str,
    /// Quotes and anchors.
    pub cites: Vec<Cite>,
    /// Message id: what the pack contributes.
    pub role_id: &'static str,
    /// Message id: what the machine or manufacturer must still do.
    pub still_id: &'static str,
}

fn report_quote(id: &str) -> &'static str {
    QUOTES.iter().find(|q| q.id == id).map_or("", |q| q.text)
}

const BY_NUMBER: &str = "cited by number only: wording not quoted (research/01 §B3 summary; GS-IFA-M25, Stand 07-2026, https://www.dguv.de/medien/dguv-test-medien/_pdf_zip_doc_ppt/pruefgrundsaetze/ifa/gs-ifa-m25_e_protokoll.pdf)";

/// The annex rows, in element order.
pub fn rows() -> Vec<Row> {
    // The lp-report quotes are looked up by id so that there is one copy of each.
    let q3: &'static str = report_quote("mr-annex-iii-1.1.9-3");
    let q5: &'static str = report_quote("mr-annex-iii-1.1.9-5");
    let r26: &'static str = report_quote("mr-recital-26");
    let a4g: &'static str = report_quote("mr-annex-iv-a-g");
    vec![
        Row {
            elements: "EP-02, EP-11",
            cites: vec![
                Cite {
                    anchor: "Regulation (EU) 2023/1230, Annex III, 1.1.9, third paragraph",
                    text: q3,
                    source: MR_SOURCE,
                },
                Cite {
                    anchor: "Regulation (EU) 2023/1230, Annex III, 1.1.9, fourth paragraph",
                    text: MR_1_1_9_4,
                    source: MR_SOURCE,
                },
                Cite {
                    anchor: "Guide, on 1.1.9 fourth paragraph (software identification)",
                    text: GUIDE_1_1_9_4,
                    source: GUIDE_SOURCE,
                },
                Cite {
                    anchor: "GS-IFA-M25 items T03, T46, T47",
                    text: "",
                    source: BY_NUMBER,
                },
            ],
            role_id: "pack-annex-ident-role",
            still_id: "pack-annex-ident-still",
        },
        Row {
            elements: "EP-04",
            cites: vec![Cite {
                anchor: "Regulation (EU) 2023/1230, Annex IV, Part A, (b)(ii)",
                text: "",
                source: "cited by number only: the full wording is not quoted in research/01",
            }],
            role_id: "pack-annex-register-role",
            still_id: "pack-annex-register-still",
        },
        Row {
            elements: "EP-05",
            cites: vec![Cite {
                anchor: "Regulation (EU) 2023/1230, Annex III, 1.1.9, fifth paragraph",
                text: q5,
                source: MR_SOURCE,
            }],
            role_id: "pack-annex-changes-role",
            still_id: "pack-annex-changes-still",
        },
        Row {
            elements: "EP-06, EP-07",
            cites: vec![
                Cite {
                    anchor: "Regulation (EU) 2023/1230, Recital (26) (excerpt)",
                    text: r26,
                    source: MR_SOURCE,
                },
                Cite {
                    anchor: "Regulation (EU) 2023/1230, Annex IV, Part A, (g)",
                    text: a4g,
                    source: MR_SOURCE,
                },
                Cite {
                    anchor: "Siemens SIMATIC Safety V21.1, §11.10, step 2",
                    text: SIEMENS_STEP_2,
                    source: SIEMENS_SOURCE,
                },
                Cite {
                    anchor: "Siemens SIMATIC Safety V21.1, §11.10, step 3 (excerpt)",
                    text: SIEMENS_STEP_3,
                    source: SIEMENS_SOURCE,
                },
            ],
            role_id: "pack-annex-impact-role",
            still_id: "pack-annex-impact-still",
        },
        Row {
            elements: "EP-10",
            cites: vec![
                Cite {
                    anchor: "Guide, on 1.1.9 fifth paragraph (evidence of interventions)",
                    text: GUIDE_1_1_9_5,
                    source: GUIDE_SOURCE,
                },
                Cite {
                    anchor: "GS-IFA-M25 item T20",
                    text: "",
                    source: BY_NUMBER,
                },
            ],
            role_id: "pack-annex-approvals-role",
            still_id: "pack-annex-approvals-still",
        },
        Row {
            elements: "EP-12, EP-15",
            cites: vec![
                Cite {
                    anchor: "Regulation (EU) 2023/1230, Annex III, 1.2.1(f)",
                    text: MR_1_2_1_F,
                    source: MR_SOURCE,
                },
                Cite {
                    anchor: "Guide, on 1.2.1(f)",
                    text: GUIDE_1_2_1_F,
                    source: GUIDE_SOURCE,
                },
                Cite {
                    anchor: "GS-IFA-M25 items T39, T42, T43, T44, T45 (principles applied to the engineering-side record)",
                    text: "",
                    source: BY_NUMBER,
                },
            ],
            role_id: "pack-annex-ledger-role",
            still_id: "pack-annex-ledger-still",
        },
        Row {
            elements: "EP-17",
            cites: vec![
                Cite {
                    anchor: "Regulation (EU) 2023/1230, Article 10(3)",
                    text: MR_ART_10_3,
                    source: MR_SOURCE,
                },
                Cite {
                    anchor: "Regulation (EU) 2023/1230, Annex IV, Part A, (m)",
                    text: MR_A4_M,
                    source: MR_SOURCE,
                },
            ],
            role_id: "pack-annex-logic-role",
            still_id: "pack-annex-logic-still",
        },
        Row {
            elements: "EP-09, EP-13",
            cites: Vec::new(),
            role_id: "pack-annex-repro-role",
            still_id: "pack-annex-repro-still",
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_quote_is_verbatim_in_the_research_file_or_the_report() {
        let research = include_str!("../../../docs/research/01-regulation.md");
        for r in rows() {
            for c in &r.cites {
                if c.text.is_empty() {
                    assert!(c.source.contains("by number only"), "{}", c.anchor);
                    continue;
                }
                let in_report = QUOTES.iter().any(|q| q.text == c.text)
                    || c.text == SIEMENS_STEP_2
                    || c.text == SIEMENS_STEP_3;
                assert!(
                    in_report || research.contains(c.text),
                    "quote of {} is not verbatim in research/01",
                    c.anchor
                );
            }
        }
    }
}
