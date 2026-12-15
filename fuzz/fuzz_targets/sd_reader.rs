//! Fuzz target: reading SIMATIC SD `.s7dcl` and `.s7res` must never panic on any input, must be
//! deterministic (same bytes → same IR and hashes), every unit must serialise to a canonical
//! semantic form, and every op must carry provenance.
#![no_main]

use libfuzzer_sys::fuzz_target;
use lp_ir::Body;
use lp_sd::{SdLimits, SdOptions};
use lp_st::Limits;

fuzz_target!(|data: &[u8]| {
    // Tighter limits than production so the fuzzer reaches limit paths quickly.
    let st_limits = Limits::default()
        .with_max_input_bytes(256 * 1024)
        .with_max_tokens(50_000)
        .with_max_depth(64)
        .with_max_errors(200);
    let limits = SdLimits::default()
        .with_max_input_bytes(256 * 1024)
        .with_max_networks(500)
        .with_max_network_elements(5_000)
        .with_max_res_entries(1_000);
    let options = SdOptions {
        limits,
        st_limits,
        ..SdOptions::default()
    };
    // The first byte picks the reader; with bit 1 set, the input after the first NUL byte is a
    // resource file applied to the declaration file before it.
    let (selector, input) = match data.split_first() {
        Some((first, rest)) => (*first, rest),
        None => (0, data),
    };
    if selector & 1 == 1 {
        let a = lp_sd::read_s7res(input, "fuzz.s7res", limits);
        let b = lp_sd::read_s7res(input, "fuzz.s7res", limits);
        assert_eq!(a, b, "s7res reading is not deterministic");
        if a.has_blocking() {
            assert!(a.texts.is_empty(), "a rejected resource file must yield no texts");
        }
        let _ = lp_canon::to_canonical_string(&a.to_canonical());
        return;
    }
    let (dcl, res) = if selector & 2 == 2 {
        match input.iter().position(|b| *b == 0) {
            Some(p) => (&input[..p], Some(&input[p + 1..])),
            None => (input, None),
        }
    } else {
        (input, None)
    };
    let mut a = lp_sd::read_s7dcl(dcl, "fuzz.s7dcl", &options);
    let b = lp_sd::read_s7dcl(dcl, "fuzz.s7dcl", &options);
    assert_eq!(a.lowered, b.lowered, "s7dcl reading is not deterministic");
    assert_eq!(a.networks, b.networks, "network summary is not deterministic");
    for u in &a.lowered.units {
        let h1 = u.sem_hash().expect("unit.sem must serialise");
        let h2 = u.sem_hash().expect("unit.sem must serialise");
        assert_eq!(h1, h2);
        assert!(u.pres_value().is_ok(), "unit.pres must serialise");
        if let Some(Body::Networks(nets)) = &u.body {
            for n in nets {
                for op in &n.ops.ops {
                    assert!(!op.provenance.is_empty(), "op without provenance");
                }
            }
        }
    }
    let _ = lp_sd::dump::file(&a);
    if let Some(res) = res {
        let r = lp_sd::read_s7res(res, "fuzz.s7res", limits);
        let _ = lp_sd::apply_texts(&mut a, &r);
        for u in &a.lowered.units {
            assert!(u.sem_hash().is_ok());
        }
    }
});
