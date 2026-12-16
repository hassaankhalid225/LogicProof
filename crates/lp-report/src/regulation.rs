//! Verbatim quotes the report cites (RP-07). Each quote was verified against its source by the
//! research lead (`docs/research/01-regulation.md` §B1, `docs/research/04-competition.md` [S28]; accessed
//! 2026-12-15). Quotes are not translated: the report shows them in English with `lang="en"`.
//! Adding a quote here needs the same verification; never paraphrase inside quotation marks.

/// One quoted source and what the record contributes to it (PRD §8.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quote {
    /// Stable id, listed in the report JSON.
    pub id: &'static str,
    /// Where the quote is from (short anchor).
    pub anchor: &'static str,
    /// The quote, verbatim.
    pub text: &'static str,
    /// The source as plain text with URL and access date (never a hyperlink: the report loads
    /// nothing and links nowhere, RP-03).
    pub source: &'static str,
    /// Message id: what this record contributes.
    pub role_id: &'static str,
    /// Message id: what is still required of the machine or manufacturer.
    pub still_id: &'static str,
}

const MR_EN: &str = "Regulation (EU) 2023/1230, OJ L 165, 29.6.2023, English text, http://publications.europa.eu/resource/cellar/51ed7804-1617-11ee-806b-01aa75ed71a1.0006.03/DOC_1 (accessed 2026-12-15)";

/// Siemens manual the acceptance-of-changes steps are quoted from.
pub const SIEMENS_SOURCE: &str = "Siemens, SIMATIC Safety V21.1 - Configuring and Programming, Programming and Operating Manual 11/2026, A5E02714440-AS, §11.10 \"Acceptance of Changes\", https://support.industry.siemens.com/dl/files/126/54110126/att_915537/v7/ProgFAILenUS_en-US.pdf (accessed 2026-12-15)";

/// Siemens §11.10 step 2 (verbatim, research/04 lead re-verification).
pub const SIEMENS_STEP_2: &str = "From these changes, determine the safety-related project data affected by them (impact analysis). This can also be safety-related project data that has not been changed.";

/// Siemens §11.10 step 3 (verbatim excerpt, PRD §8.3).
pub const SIEMENS_STEP_3: &str = "carry out a validation and acceptance of the safety-related project data affected by the changes";

/// The regulation annex, in report order.
pub const QUOTES: &[Quote] = &[
    Quote {
        id: "mr-annex-iii-1.1.9-5",
        anchor: "Regulation (EU) 2023/1230, Annex III, 1.1.9, fifth paragraph",
        text: "The machinery or related product shall collect evidence of a legitimate or illegitimate intervention in the software or a modification of the software installed on the machinery or related product or its configuration.",
        source: MR_EN,
        role_id: "report-reg-mr-5-role",
        still_id: "report-reg-mr-5-still",
    },
    Quote {
        id: "mr-annex-iii-1.1.9-3",
        anchor: "Regulation (EU) 2023/1230, Annex III, 1.1.9, third paragraph",
        text: "Software and data that are critical for the compliance of the machinery or related product with the relevant essential health and safety requirements shall be identified as such and shall be adequately protected against accidental or intentional corruption.",
        source: MR_EN,
        role_id: "report-reg-mr-3-role",
        still_id: "report-reg-mr-3-still",
    },
    Quote {
        id: "mr-recital-26",
        anchor: "Regulation (EU) 2023/1230, Recital (26) (excerpt)",
        text: "should not be required to repeat tests and produce new documentation in relation to machinery or related products that are part of an assembly of machinery, and that are not affected by the modification",
        source: MR_EN,
        role_id: "report-reg-rec-26-role",
        still_id: "report-reg-rec-26-still",
    },
    Quote {
        id: "mr-annex-iv-a-g",
        anchor: "Regulation (EU) 2023/1230, Annex IV, Part A, (g)",
        text: "reports and/or results of the design calculations, tests, inspections and examinations carried out to verify the conformity of the machinery or related product with the applicable essential health and safety requirements;",
        source: MR_EN,
        role_id: "report-reg-a4-g-role",
        still_id: "report-reg-a4-g-still",
    },
    Quote {
        id: "siemens-11.10-2-3",
        anchor: "Siemens SIMATIC Safety V21.1, §11.10, steps 2 and 3",
        text: SIEMENS_STEP_2,
        source: SIEMENS_SOURCE,
        role_id: "report-reg-sie-role",
        still_id: "report-reg-sie-still",
    },
];
