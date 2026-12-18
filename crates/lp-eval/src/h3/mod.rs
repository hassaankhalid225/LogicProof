//! `holdout3`: a third independent hold-out for what `lp-analysis/5` (ADR-0054) added and no
//! earlier corpus covers (see `crates/lp-eval/RESULTS_HOLDOUT3.md`).
//!
//! Three SYNTHETIC Siemens machines, designed for this set only:
//! - `SRT` parcel sorter: variable array indices whose range the code proves (FOR bounds,
//!   AND guards, CASE labels, simple arithmetic, declared constants) and ones it does not
//!   (static index variables, calls between, GOTO, out-of-bounds ranges, OR guards,
//!   loop-carried updates, ELSE branches, inputs, variable loop bounds); variable-index reads
//!   in the safety program; RC-01 with hints `/2` entries (`complete: false`).
//! - `CNT` stacker / turntable: IEC counters `CTU`/`CTD`/`CTUD`, `TONR`, `TP`/`TON`/`TOF`
//!   instances (SD F-FB and SCL), `IEC_TIMER`/`IEC_COUNTER` data blocks, SimaticML FBD `Sr`
//!   (reset wins) and `Rs` (set wins) with the memory operand read by safety code; hints `/1`
//!   without `external_access` (RC-01 not checked).
//! - `HST` hoist with safely limited speed: `ABS`/`SQRT`/`MIN`/`MAX`/`LIMIT`/`SEL` on and off
//!   safety paths, `TONR` on and off the path, `MUX`/`SQR`/`ENO =>` (still unknown per the
//!   user guide) introduced by mutations; RC-01 with every channel and `complete: true`.
//!
//! Every expected verdict comes from PLC semantics, the vendor behaviour cited in
//! INSTRUCTION_SEMANTICS §5 and the user guide `docs/user-guide/analysis-coverage.md`; the
//! evaluator did not read lp-lower, lp-catalog, lp-diff, lp-impact, lp-slice, lp-graph or
//! lp-rules code or design notes. Label `win` ("true may-path through a widened construct")
//! is used where the index is not provable and the guarded element can really be reached:
//! unknown or affected is required there, never not affected.

// Corpus data code: templates are assembled with `push_str(&format!(..))` for readability, and
// module docs name PLC languages and block names that are not Rust items.
#![allow(clippy::format_push_string, clippy::doc_markdown)]

mod cnt;
mod hst;
mod srt;

use std::fmt::Write as _;

use crate::h2::run::SetDef;
use crate::h2::{Machine, Meta};

/// Generator seed of `holdout3` ("LPH3" 2026-12-17).
pub(crate) const SEED3: u64 = 0x4c50_4833_2026_1217;

/// `holdout3` manifest metadata.
pub(crate) const META3: Meta = Meta {
    set: "holdout3",
    author: "holdout3 evaluator (independent agent session; did not read lp-lower, lp-catalog, lp-diff, lp-impact, lp-slice, lp-graph or lp-rules code, their design notes, or ADR-0054's implementation sections)",
    created: "2026-12-17",
    tool: "lp-eval holdout3 generator (holdout2 framework)",
    reviewer: "holdout3 evaluator",
};

/// All machines of `holdout3`.
pub(crate) fn machines() -> Vec<Machine> {
    vec![srt::machine(), cnt::machine(), hst::machine()]
}

/// `holdout3` set definition (extended report: rules, critical answers, may-path pairs).
pub(crate) const H3: SetDef = SetDef {
    name: "holdout3",
    seed: SEED3,
    machines,
    extended: true,
};

/// First line of every SCL / SD file.
pub(crate) fn syn(id: &str) -> String {
    format!(
        "// SYNTHETIC: lp-eval holdout3 corpus, machine {id}. Hand-written; not a TIA Portal export; names invented.\n"
    )
}

/// SimaticML tag table; rows `(name, type, address, element)`.
pub(crate) fn tags(id: &str, rows: &[(&str, &str, &str, Option<&str>)]) -> String {
    let mut s = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- SYNTHETIC: lp-eval holdout3 corpus, machine {id}. Hand-written; not a TIA Portal export; names invented. -->\n<Document>\n  <Engineering version=\"V19\" />\n  <SW.Tags.PlcTagTable ID=\"0\">\n    <AttributeList><Name>IO</Name></AttributeList>\n    <ObjectList>\n"
    );
    for (i, (n, t, a, el)) in rows.iter().enumerate() {
        let row = format!(
            "<SW.Tags.PlcTag ID=\"{}\" CompositionName=\"Tags\"><AttributeList><DataTypeName>{t}</DataTypeName><LogicalAddress>{a}</LogicalAddress><Name>{n}</Name></AttributeList></SW.Tags.PlcTag>",
            i + 1
        );
        match el {
            Some(e) => s.push_str(&format!("      «{e}»{row}«/»\n")),
            None => s.push_str(&format!("      {row}\n")),
        }
    }
    s.push_str("    </ObjectList>\n  </SW.Tags.PlcTagTable>\n</Document>\n");
    s
}

/// SCL source block: `kind` is `FUNCTION`, `FUNCTION_BLOCK` or `ORGANIZATION_BLOCK`;
/// `decls` are the declaration sections (already indented), `body` the statements.
pub(crate) fn scl(
    id: &str,
    comment: &str,
    kind: &str,
    name: &str,
    decls: &str,
    body: &str,
) -> String {
    let head = if kind == "FUNCTION" {
        format!("FUNCTION \"{name}\" : Void")
    } else {
        format!("{kind} \"{name}\"")
    };
    let mut s = syn(id);
    let _ = writeln!(s, "// {comment}");
    let _ = writeln!(s, "{head}");
    s.push_str("{ S7_Optimized_Access := 'TRUE' }\nVERSION : 0.1\n");
    s.push_str(decls);
    s.push_str("BEGIN\n");
    s.push_str(body);
    let _ = writeln!(s, "END_{kind}");
    s
}

/// Instance DB of an FB (SCL source).
pub(crate) fn inst_db(id: &str, name: &str, fb: &str) -> String {
    format!(
        "{}DATA_BLOCK \"{name}\"\nVERSION : 0.1\n\"{fb}\"\nBEGIN\nEND_DATA_BLOCK\n",
        syn(id)
    )
}

/// DB of a system type (`IEC_TIMER`, `IEC_COUNTER`), SCL source.
pub(crate) fn sys_db(id: &str, name: &str, ty: &str) -> String {
    format!(
        "{}DATA_BLOCK \"{name}\"\n{{ S7_Optimized_Access := 'TRUE' }}\nVERSION : 0.1\n{ty}\nBEGIN\nEND_DATA_BLOCK\n",
        syn(id)
    )
}

/// Global DB (SCL source); `members` are `name : Type;` lines without indentation.
pub(crate) fn global_db(id: &str, name: &str, comment: &str, members: &[&str]) -> String {
    let mut s = syn(id);
    let _ = writeln!(s, "// {comment}");
    let _ = writeln!(
        s,
        "DATA_BLOCK \"{name}\"\n{{ S7_Optimized_Access := 'TRUE' }}\nVERSION : 0.1\n   VAR"
    );
    for m in members {
        let _ = writeln!(s, "      {m}");
    }
    s.push_str("   END_VAR\nBEGIN\nEND_DATA_BLOCK\n");
    s
}

/// SimaticML F-DB (global, `F_DB`) with `(name, type)` members.
pub(crate) fn f_db(name: &str, number: u32, comment: &str, members: &[(&str, &str)]) -> String {
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- SYNTHETIC LogicProof evaluation corpus (lp-eval holdout3). Hand-written to the structure of the self-authored lp-simaticml fixtures; not a TIA Portal export; no vendor content; names invented. -->\n<Document>\n  <Engineering version=\"V19\" />\n  <DocumentInfo>\n    <Created>2026-12-17T09:00:00.0000000Z</Created>\n    <ExportSetting>WithDefaults</ExportSetting>\n  </DocumentInfo>\n  <SW.Blocks.GlobalDB ID=\"0\">\n    <AttributeList>\n      <AutoNumber>false</AutoNumber>\n      <HeaderVersion>0.1</HeaderVersion>\n      <Interface>\n        <Sections xmlns=\"http://www.siemens.com/automation/Openness/SW/Interface/v5\">\n          <Section Name=\"Static\">\n",
    );
    for (n, t) in members {
        let _ = writeln!(s, "            <Member Name=\"{n}\" Datatype=\"{t}\" />");
    }
    let _ = write!(
        s,
        "          </Section>\n        </Sections>\n      </Interface>\n      <MemoryLayout>Optimized</MemoryLayout>\n      <Name>{name}</Name>\n      <Number>{number}</Number>\n      <ProgrammingLanguage>F_DB</ProgrammingLanguage>\n    </AttributeList>\n    <ObjectList>\n      <MultilingualText ID=\"1\" CompositionName=\"Comment\"><ObjectList><MultilingualTextItem ID=\"2\" CompositionName=\"Items\"><AttributeList><Culture>en-US</Culture><Text>SYNTHETIC {comment}</Text></AttributeList></MultilingualTextItem></ObjectList></MultilingualText>\n      <MultilingualText ID=\"3\" CompositionName=\"Title\"><ObjectList><MultilingualTextItem ID=\"4\" CompositionName=\"Items\"><AttributeList><Culture>en-US</Culture><Text>{name}</Text></AttributeList></MultilingualTextItem></ObjectList></MultilingualText>\n    </ObjectList>\n  </SW.Blocks.GlobalDB>\n</Document>\n"
    );
    s
}

/// SIMATIC SD safety F-FB: `vars` are the declaration sections (already indented), `nets` the
/// SCL networks (statement lines without indentation; one string per network).
pub(crate) fn sd_ffb(id: &str, name: &str, vars: &str, nets: &[(&str, &str)]) -> String {
    let mut s = syn(id);
    s.push_str(
        "{ S7_Optimized := \"TRUE\"; S7_PreferredLanguage := \"SCL\"; S7_Safety := \"TRUE\" }\n",
    );
    let _ = writeln!(s, "FUNCTION_BLOCK \"{name}\"");
    s.push_str(vars);
    for (comment, body) in nets {
        s.push_str("\n    { S7_Language := \"SCL\" }\n    NETWORK\n");
        let _ = writeln!(s, "        // {comment}");
        for line in body.lines() {
            let _ = writeln!(s, "        {line}");
        }
        s.push_str("    END_NETWORK\n");
    }
    s.push_str("END_FUNCTION_BLOCK\n");
    s
}

/// OB in an SCL source calling `calls` (each line one statement, element-marked by caller).
pub(crate) fn ob(id: &str, name: &str, body: &str) -> String {
    format!(
        "{}ORGANIZATION_BLOCK \"{name}\"\n{{ S7_Optimized_Access := 'TRUE' }}\nVERSION : 0.1\nBEGIN\n{body}END_ORGANIZATION_BLOCK\n",
        syn(id)
    )
}
