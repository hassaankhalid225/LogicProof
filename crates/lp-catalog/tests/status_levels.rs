//! The catalogue never claims more evidence than `docs/architecture/INSTRUCTION_SEMANTICS.md`.
//!
//! `SPEC` below is transcribed by hand from the spec's §3 tables (catalogue `2026.12.1-draft`,
//! 2026-12-16): one row per catalogue entry with the encoding and semantics status levels and
//! the `Equiv` column. `None` means the spec states no level for that row. Changing a row here
//! needs a matching change in the spec (and a new catalogue version, IR-35).
#![allow(clippy::expect_used, clippy::panic, reason = "test code")]

use lp_catalog::{Catalogue, EncodingStatus as E, SemanticsStatus as S};

const OBS: Option<E> = Some(E::EObs);
const E3P: Option<E> = Some(E::E3p);
const EUNV: Option<E> = Some(E::EUnv);
const RES: Option<S> = Some(S::SRes);
const SUNV: Option<S> = Some(S::SUnv);
const EVEN: Option<E> = Some(E::EVen);
const SVEN: Option<S> = Some(S::SVen);

/// (entry id, spec section, encoding, semantics, equiv) as stated in the spec.
type Row = (&'static str, &'static str, Option<E>, Option<S>, bool);

#[rustfmt::skip]
const SPEC: &[Row] = &[
    // §3.1 bit logic
    ("siemens.contact", "§3.1", OBS, RES, true),
    ("siemens.contact.negated", "§3.1", OBS, RES, true),
    ("siemens.coil", "§3.1", OBS, RES, true),
    ("siemens.coil.set", "§3.1", OBS, RES, true),
    ("siemens.coil.reset", "§3.1", OBS, RES, true),
    ("siemens.and", "§3.1", OBS, RES, true),
    ("siemens.or", "§3.1", OBS, RES, true),
    ("siemens.sd.and", "§3.1", OBS, RES, true),
    ("siemens.not", "§3.1", OBS, RES, true),
    ("siemens.pin-negation", "§3.1", OBS, RES, true),
    ("siemens.xor", "§3.1", EUNV, SUNV, false),
    ("rockwell.xic", "§3.1", OBS, RES, true),
    ("rockwell.xio", "§3.1", OBS, RES, true),
    ("rockwell.ote", "§3.1", OBS, RES, true),
    ("rockwell.otl", "§3.1", OBS, RES, true),
    ("rockwell.otu", "§3.1", OBS, RES, true),
    // §3.2 edge detection
    ("siemens.pbox", "§3.2", OBS, RES, false),
    ("siemens.nbox", "§3.2", OBS, RES, false),
    ("siemens.pcontact", "§3.2", OBS, SUNV, false),
    ("siemens.ncontact", "§3.2", OBS, SUNV, false),
    ("siemens.r_trig", "§3.2", OBS, RES, false),
    ("siemens.f_trig", "§3.2", OBS, RES, false),
    ("rockwell.ons", "§3.2", OBS, SUNV, false),
    ("rockwell.osr", "§3.2", OBS, SUNV, false),
    ("rockwell.osf", "§3.2", OBS, SUNV, false),
    // §3.3 flip-flops
    // Catalogue 2026.12.4 (ADR-0054): behaviour and dominance from the vendor FBD help page.
    ("siemens.sr", "§3.3", OBS, SVEN, false),
    ("siemens.rs", "§3.3", OBS, SVEN, false),
    // §3.4 timers
    ("siemens.ton", "§3.4", OBS, RES, false),
    ("siemens.tof", "§3.4", OBS, RES, false),
    ("siemens.tp", "§3.4", OBS, RES, false),
    // Catalogue 2026.12.4 (ADR-0054): instance type names documented in the vendor help.
    ("siemens.ton.iec-instance", "§3.4", EVEN, RES, false),
    ("siemens.tof.iec-instance", "§3.4", EVEN, SVEN, false),
    ("siemens.tp.iec-instance", "§3.4", EVEN, RES, false),
    ("siemens.iec-timer", "§3.4", EVEN, SVEN, false),
    ("siemens.sd.ton-coil", "§3.4", OBS, SUNV, false),
    ("siemens.sd.tp-coil", "§3.4", OBS, SUNV, false),
    ("siemens.sd.rt-coil", "§3.4", OBS, SUNV, false),
    ("siemens.sd.pt-coil", "§3.4", OBS, SUNV, false),
    ("siemens.tonr", "§3.4", EVEN, SVEN, false),
    // "E-OBS / S-RES (IEC-like) / Logix specifics S-UNV": upper bound S-RES (see LOWERED).
    ("rockwell.ton", "§3.4", OBS, RES, false),
    ("rockwell.tof", "§3.4", OBS, RES, false),
    ("rockwell.rto", "§3.4", OBS, RES, false),
    ("rockwell.res", "§3.4", OBS, SUNV, false),
    // §3.5 counters
    ("siemens.ctu", "§3.5", OBS, SVEN, false),
    // Catalogue 2026.12.4 (ADR-0054): replace the nameless `siemens.ctd-ctud` row.
    ("siemens.ctd", "§3.5", EVEN, SVEN, false),
    ("siemens.ctud", "§3.5", EVEN, SVEN, false),
    ("siemens.iec-counter", "§3.5", EVEN, SVEN, false),
    ("rockwell.ctu", "§3.5", OBS, SUNV, false),
    ("rockwell.ctd", "§3.5", OBS, SUNV, false),
    // §3.6 move, compare, arithmetic, conversion (all equiv: no)
    ("siemens.move", "§3.6", OBS, RES, false),
    ("siemens.s_move", "§3.6", OBS, SUNV, false),
    ("siemens.cmp.eq", "§3.6", OBS, RES, false),
    ("siemens.cmp.ne", "§3.6", OBS, RES, false),
    ("siemens.cmp.gt", "§3.6", OBS, RES, false),
    ("siemens.cmp.ge", "§3.6", OBS, RES, false),
    ("siemens.cmp.lt", "§3.6", OBS, RES, false),
    ("siemens.cmp.le", "§3.6", OBS, RES, false),
    ("siemens.add", "§3.6", OBS, RES, false),
    ("siemens.mul", "§3.6", OBS, RES, false),
    ("siemens.sin", "§3.6", OBS, RES, false),
    ("siemens.dec", "§3.6", OBS, SUNV, false),
    ("siemens.convert", "§3.6", OBS, RES, false),
    // Catalogue 2026.12.4 (ADR-0054): documented SCL standard functions.
    ("siemens.abs", "§3.6", EVEN, SVEN, false),
    ("siemens.sqrt", "§3.6", EVEN, SVEN, false),
    ("siemens.min", "§3.6", EVEN, SVEN, false),
    ("siemens.max", "§3.6", EVEN, SVEN, false),
    ("siemens.limit", "§3.6", EVEN, SVEN, false),
    ("siemens.sel", "§3.6", EVEN, SVEN, false),
    // Catalogue 2026.12.5 (ADR-0058).
    ("siemens.sqr", "§3.6", EVEN, SVEN, false),
    ("siemens.mux", "§3.6", EVEN, SVEN, false),
    ("siemens.type-template", "§3.6", OBS, None, false),
    ("rockwell.mov", "§3.6", OBS, RES, false),
    ("rockwell.move", "§3.6", OBS, SUNV, false),
    ("rockwell.cop", "§3.6", OBS, SUNV, false),
    ("rockwell.cpt", "§3.6", OBS, RES, false),
    ("rockwell.cmp.equ", "§3.6", OBS, RES, false),
    ("rockwell.cmp.eq", "§3.6", OBS, RES, false),
    ("rockwell.cmp.ne", "§3.6", OBS, RES, false),
    ("rockwell.cmp.lt", "§3.6", OBS, RES, false),
    ("rockwell.cmp.gt", "§3.6", OBS, RES, false),
    ("rockwell.cmp.le", "§3.6", OBS, RES, false),
    ("rockwell.cmp.ge", "§3.6", OBS, RES, false),
    ("rockwell.cmp.geq", "§3.6", OBS, RES, false),
    ("rockwell.cmp.grt", "§3.6", OBS, RES, false),
    ("rockwell.cmp.les", "§3.6", OBS, RES, false),
    ("rockwell.cmp.leq", "§3.6", OBS, RES, false),
    ("rockwell.cmp.lim", "§3.6", OBS, SUNV, false),
    ("rockwell.cmp.limit", "§3.6", OBS, SUNV, false),
    ("rockwell.cmp.meq", "§3.6", OBS, SUNV, false),
    ("rockwell.cmp.cmp", "§3.6", OBS, SUNV, false),
    // Catalogue 2026.12.2 (M3, lp-l5x): proposed §3.6 rows, encoding observed in public MIT
    // samples (see the entries' sources), semantics UNVERIFIED; the spec rows are pending.
    ("rockwell.cmp.neq", "§3.6", OBS, SUNV, false),
    ("rockwell.add", "§3.6", OBS, SUNV, false),
    ("rockwell.sub", "§3.6", OBS, SUNV, false),
    ("rockwell.mul", "§3.6", OBS, SUNV, false),
    ("rockwell.div", "§3.6", OBS, SUNV, false),
    // §3.7 program control
    ("siemens.jump", "§3.7", OBS, RES, false),
    ("siemens.sd.jump-if-not", "§3.7", OBS, SUNV, false),
    ("siemens.jmplist", "§3.7", OBS, RES, false),
    ("siemens.sd.switch", "§3.7", OBS, SUNV, false),
    ("siemens.label", "§3.7", OBS, None, false),
    ("siemens.sd.return", "§3.7", OBS, RES, false),
    ("rockwell.jmp", "§3.7", OBS, RES, false),
    ("rockwell.lbl", "§3.7", OBS, None, false),
    // `RET` is in the Return row (S-RES) and the L5X subroutine row (S-UNV); see LOWERED.
    ("rockwell.ret", "§3.7", OBS, RES, false),
    ("rockwell.jsr", "§3.7", OBS, SUNV, false),
    ("rockwell.sbr", "§3.7", OBS, SUNV, false),
    ("rockwell.mcr", "§3.7", OBS, SUNV, false),
    ("rockwell.afi", "§3.7", OBS, SUNV, false),
    ("rockwell.tnd", "§3.7", OBS, SUNV, false),
    ("rockwell.for", "§3.7", OBS, SUNV, false),
    ("rockwell.brk", "§3.7", OBS, SUNV, false),
    ("rockwell.nop", "§3.7", OBS, RES, false),
    // §3.8 calls: no status levels in the spec
    ("siemens.call.graphical", "§3.8", None, None, false),
    ("siemens.call.scl", "§3.8", None, None, false),
    ("siemens.call.sd", "§3.8", None, None, false),
    ("siemens.call.en-eno", "§3.8", None, None, false),
    ("rockwell.call.aoi", "§3.8", None, None, false),
    // §3.9 Siemens F-system instructions
    ("siemens.fsys.estop1", "§3.9", OBS, SUNV, false),
    ("siemens.fsys.fdback", "§3.9", OBS, SUNV, false),
    ("siemens.fsys.ack_gl", "§3.9", OBS, SUNV, false),
    ("siemens.fsys.ack_op", "§3.9", OBS, SUNV, false),
    ("siemens.fsys.two_h_en", "§3.9", OBS, SUNV, false),
    ("siemens.fsys.sfdoor", "§3.9", E3P, SUNV, false),
    ("siemens.fsys.muting", "§3.9", EUNV, SUNV, false),
    // §3.9 introduction: template values "observed; their meaning is UNVERIFIED".
    ("siemens.fsys.template-values", "§3.9", OBS, SUNV, false),
    // §3.10 Rockwell safety instructions
    ("rockwell.safety.estop", "§3.10", OBS, SUNV, false),
    ("rockwell.safety.rin", "§3.10", OBS, SUNV, false),
    ("rockwell.safety.dcs", "§3.10", OBS, SUNV, false),
    ("rockwell.safety.lc", "§3.10", OBS, SUNV, false),
    ("rockwell.safety.rout", "§3.10", OBS, SUNV, false),
    ("rockwell.safety.crout", "§3.10", OBS, SUNV, false),
    // §3.11 SCL/ST operators and statements
    ("st.assign", "§3.11", OBS, RES, true),
    ("st.and", "§3.11", EUNV, RES, true),
    ("st.or", "§3.11", EUNV, RES, true),
    ("st.xor", "§3.11", EUNV, RES, true),
    ("st.not", "§3.11", EUNV, RES, true),
    ("st.add", "§3.11", OBS, RES, false),
    ("st.sub", "§3.11", EUNV, RES, false),
    ("st.mul", "§3.11", EUNV, RES, false),
    ("st.div", "§3.11", EUNV, RES, false),
    ("st.mod", "§3.11", EUNV, RES, false),
    ("st.pow", "§3.11", EUNV, RES, false),
    ("st.cmp.eq", "§3.11", EUNV, RES, false),
    ("st.cmp.ne", "§3.11", EUNV, RES, false),
    ("st.cmp.lt", "§3.11", EUNV, RES, false),
    ("st.cmp.le", "§3.11", EUNV, RES, false),
    ("st.cmp.gt", "§3.11", EUNV, RES, false),
    ("st.cmp.ge", "§3.11", EUNV, RES, false),
    ("st.control-flow", "§3.11", None, RES, false),
    ("st.call", "§3.11", OBS, None, false),
    // §3.12 fallbacks
    ("unknown", "§3.12", None, None, false),
    ("known-name-unverified", "§3.12", None, None, false),
];

/// Entries whose spec row gives a mixed or duplicated semantics status; the catalogue records
/// the lower level S-UNV (never an upgrade).
const LOWERED: &[&str] = &[
    "rockwell.ton",
    "rockwell.tof",
    "rockwell.rto",
    "rockwell.ret",
];

fn catalogue() -> &'static Catalogue {
    Catalogue::builtin().expect("builtin catalogue loads")
}

#[test]
fn table_and_catalogue_list_the_same_entries() {
    let c = catalogue();
    let ids: Vec<&str> = c.entries().iter().map(|e| e.id.as_str()).collect();
    let mut spec: Vec<&str> = SPEC.iter().map(|r| r.0).collect();
    spec.sort_unstable();
    let before = spec.len();
    spec.dedup();
    assert_eq!(before, spec.len(), "duplicate id in SPEC");
    assert_eq!(ids, spec, "catalogue entries and the spec table differ");
}

#[test]
fn no_status_level_is_higher_than_the_spec() {
    let c = catalogue();
    for &(id, _, enc, sem, equiv) in SPEC {
        let e = c.entry(id).expect("entry exists");
        // `None` in the spec: the catalogue may not claim any level.
        match (e.encoding_status, enc) {
            (Some(have), Some(max)) => assert!(have <= max, "{id}: encoding {have:?} > {max:?}"),
            (Some(have), None) => panic!("{id}: encoding {have:?} but the spec states none"),
            (None, _) => {}
        }
        match (e.semantics_status, sem) {
            (Some(have), Some(max)) => assert!(have <= max, "{id}: semantics {have:?} > {max:?}"),
            (Some(have), None) => panic!("{id}: semantics {have:?} but the spec states none"),
            (None, _) => {}
        }
        assert!(!e.equiv || equiv, "{id}: equiv yes, spec says no");
    }
}

#[test]
fn status_levels_are_transcribed_exactly() {
    let c = catalogue();
    for &(id, section, enc, sem, equiv) in SPEC {
        let e = c.entry(id).expect("entry exists");
        assert_eq!(e.spec_ref, section, "{id}: section");
        assert_eq!(e.encoding_status, enc, "{id}: encoding");
        let expected_sem = if LOWERED.contains(&id) {
            Some(S::SUnv)
        } else {
            sem
        };
        assert_eq!(e.semantics_status, expected_sem, "{id}: semantics");
        assert_eq!(e.equiv, equiv, "{id}: equiv");
    }
}

#[test]
fn vendor_documented_levels_cite_a_vendor_page() {
    // ADR-0054: S-VEN / E-VEN mean "read in a public vendor help page", never "tested". Every
    // such entry cites that page by URL and access date, and is listed in the SPEC table above
    // (which mirrors INSTRUCTION_SEMANTICS §3).
    let c = catalogue();
    for e in c.entries() {
        let ven = e.semantics_status == Some(S::SVen) || e.encoding_status == Some(E::EVen);
        if ven {
            assert!(
                e.sources.iter().any(|s| s
                    .url
                    .as_deref()
                    .is_some_and(|u| u.starts_with("https://docs.tia.siemens.cloud/"))
                    && s.accessed.is_some()),
                "{}: vendor page source",
                e.id
            );
        }
    }
    assert!(
        c.entries()
            .iter()
            .all(|e| e.vendor != lp_catalog::Vendor::Rockwell
                || e.semantics_status.is_none_or(|s| s <= S::SRes)),
        "no Rockwell page read"
    );
}
