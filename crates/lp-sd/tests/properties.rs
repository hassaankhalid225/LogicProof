//! Property tests of the SD reader (`IR_SPEC.md` IR-23, IR-32, IR-38, IR-39):
//! - whitespace, line breaks and comments do not change `unit.sem`;
//! - the textual order of rungs (and so of `wire#` definitions) does not change `unit.sem`;
//! - changing an operand or an instruction on a path to a coil changes `unit.sem` (the
//!   generated LAD networks are inside the documented subset and folded precisely, SD-19);
//! - reading is deterministic and never panics on arbitrary input.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::fmt::Write as _;

use lp_ir::Sha256Digest;
use lp_sd::{SdLimits, SdOptions, read_s7dcl, read_s7res};
use proptest::prelude::*;

const VARS: [&str; 5] = ["a", "b", "c", "d", "e"];

/// One rung: start (`None` = powerrail, `Some(j)` = wire#wj), contacts, end junction `wi`.
#[derive(Debug, Clone)]
struct Rung {
    start: Option<usize>,
    contacts: Vec<(bool, usize)>,
    coil: Option<usize>,
}

fn rungs() -> impl Strategy<Value = Vec<Rung>> {
    prop::collection::vec(
        (
            any::<prop::sample::Index>(),
            any::<bool>(),
            prop::collection::vec((any::<bool>(), 0..VARS.len()), 1..4),
            prop::option::of(0..VARS.len()),
        ),
        1..6,
    )
    .prop_map(|raw| {
        raw.into_iter()
            .enumerate()
            .map(|(i, (idx, from_wire, contacts, coil))| Rung {
                // Only earlier junctions: the junction graph stays acyclic.
                start: (from_wire && i > 0).then(|| idx.index(i)),
                contacts,
                coil,
            })
            .collect()
    })
}

/// Token separators: plain space, line breaks with indentation, comments.
const SEPS: [&str; 5] = [" ", "\n        ", " // note\n  ", " (* c *) ", "\n\n\t"];

fn render(rs: &[Rung], order: &[usize], seps: &[usize]) -> String {
    let mut toks: Vec<String> = Vec::new();
    for &i in order {
        let r = &rs[i];
        toks.push("RUNG".into());
        toks.push(match r.start {
            None => "wire#powerrail".into(),
            Some(j) => format!("wire#w{j}"),
        });
        for (neg, v) in &r.contacts {
            let instr = if *neg { "I_Contact" } else { "Contact" };
            toks.push(format!("{instr}("));
            toks.push(format!("#{}", VARS[*v]));
            toks.push(")".into());
        }
        if let Some(c) = r.coil {
            toks.push("Coil(".into());
            toks.push(format!("#{}", VARS[c]));
            toks.push(")".into());
        }
        toks.push("END_RUNG".into());
        toks.push(format!("wire#w{i}"));
    }
    let mut body = String::new();
    for (k, t) in toks.iter().enumerate() {
        body.push_str(t);
        body.push_str(SEPS[seps.get(k % seps.len().max(1)).copied().unwrap_or(0) % SEPS.len()]);
    }
    let mut decl = String::from("FUNCTION_BLOCK \"P\"\n    VAR\n");
    for v in VARS {
        let _ = writeln!(decl, "        {v} : Bool;");
    }
    decl.push_str("    END_VAR\n");
    format!(
        "{{ S7_Optimized := \"TRUE\"; S7_PreferredLanguage := \"LAD\" }}\n{decl}    {{ S7_Language := \"LAD\" }}\n    NETWORK\n{body}\n    END_NETWORK\nEND_FUNCTION_BLOCK\n"
    )
}

fn sem(text: &str) -> (Sha256Digest, bool) {
    let f = read_s7dcl(text.as_bytes(), "p.s7dcl", &SdOptions::default());
    assert_eq!(f.lowered.units.len(), 1, "{text}");
    (f.lowered.units[0].sem_hash().unwrap(), f.has_blocking())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn layout_and_rung_order_do_not_change_sem(
        rs in rungs(),
        seps in prop::collection::vec(0..SEPS.len(), 1..8),
        perm in any::<prop::sample::Index>(),
    ) {
        let order: Vec<usize> = (0..rs.len()).collect();
        let base = render(&rs, &order, &[0]);
        let (h0, blocking) = sem(&base);
        prop_assert!(!blocking, "{base}");
        // Layout.
        let (h1, _) = sem(&render(&rs, &order, &seps));
        prop_assert_eq!(h0, h1);
        // Rung order: rotate, which moves junction definitions after their uses.
        let mut rotated = order.clone();
        rotated.rotate_left(perm.index(rs.len()));
        let (h2, _) = sem(&render(&rs, &rotated, &seps));
        prop_assert_eq!(h0, h2);
        let mut rev = order;
        rev.reverse();
        let (h3, _) = sem(&render(&rs, &rev, &[1]));
        prop_assert_eq!(h0, h3);
    }

    #[test]
    fn changing_an_operand_or_instruction_changes_sem(rs in rungs(), coil in 0..VARS.len()) {
        // These LAD networks are inside the documented subset and are folded precisely
        // (SD-19): a contact only matters if its flow reaches a coil, so rung 0 gets one.
        let mut rs = rs;
        rs[0].coil = Some(coil);
        let order: Vec<usize> = (0..rs.len()).collect();
        let (h0, _) = sem(&render(&rs, &order, &[0]));
        let mut other = rs.clone();
        let (neg, v) = other[0].contacts[0];
        other[0].contacts[0] = (neg, (v + 1) % VARS.len());
        let (h1, _) = sem(&render(&other, &order, &[0]));
        prop_assert_ne!(h0, h1);
        let mut flipped = rs;
        flipped[0].contacts[0].0 = !neg;
        let (h2, _) = sem(&render(&flipped, &order, &[0]));
        prop_assert_ne!(h0, h2);
    }

    #[test]
    fn arbitrary_bytes_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..512)) {
        let a = read_s7dcl(&bytes, "x.s7dcl", &SdOptions::default());
        let b = read_s7dcl(&bytes, "x.s7dcl", &SdOptions::default());
        prop_assert_eq!(format!("{:?}", a.lowered), format!("{:?}", b.lowered));
        for u in &a.lowered.units {
            prop_assert!(u.sem_hash().is_ok());
        }
        let r = read_s7res(&bytes, "x.s7res", SdLimits::default());
        prop_assert_eq!(&r, &read_s7res(&bytes, "x.s7res", SdLimits::default()));
    }

    #[test]
    fn sd_token_soup_never_panics(words in prop::collection::vec(prop::sample::select(vec![
        "RUNG", "END_RUNG", "NETWORK", "END_NETWORK", "wire#w1", "wire#powerrail", "(", ")",
        ",", ":=", "=>", "NOT", "#a", "\"g\"", "Contact", "{", "}", "S7_Language", "\"LAD\"",
        ";", "1", "T#1s", ".", "[", "]", "%I0.0", "FUNCTION_BLOCK", "\"F\"", "END_FUNCTION_BLOCK",
        "VAR", "a : Bool;", "END_VAR", "\n",
    ]), 0..80)) {
        let text = words.join(" ");
        let a = read_s7dcl(text.as_bytes(), "s.s7dcl", &SdOptions::default());
        let b = read_s7dcl(text.as_bytes(), "s.s7dcl", &SdOptions::default());
        prop_assert_eq!(format!("{:?}", a.lowered), format!("{:?}", b.lowered));
        for u in &a.lowered.units {
            prop_assert!(u.sem_hash().is_ok());
        }
    }
}
