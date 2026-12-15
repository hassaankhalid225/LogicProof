//! Fuzz target: parsing and lowering ST/SCL must never panic on any input, must be
//! deterministic (same bytes → same IR and hashes), and every lowered unit must serialise to a
//! canonical semantic form. Every op must carry provenance.
#![no_main]

use libfuzzer_sys::fuzz_target;
use lp_ir::{ArtefactFormat, Body, Sik, Unit, UnitKind};
use lp_lower::{StOptions, TextOrigin};
use lp_st::{Dialect, Limits};

fn check_units(units: &[Unit]) {
    for u in units {
        let a = u.sem_hash().expect("unit.sem must serialise");
        let b = u.sem_hash().expect("unit.sem must serialise");
        assert_eq!(a, b);
        assert!(u.pres_value().is_ok(), "unit.pres must serialise");
        if let Some(Body::Networks(nets)) = &u.body {
            for n in nets {
                for op in &n.ops.ops {
                    assert!(!op.provenance.is_empty(), "op without provenance");
                }
            }
        }
    }
}

fuzz_target!(|data: &[u8]| {
    let limits = Limits::default()
        .with_max_input_bytes(256 * 1024)
        .with_max_tokens(50_000)
        .with_max_depth(64)
        .with_max_errors(200);
    // The first byte picks dialect and entry point.
    let (selector, input) = match data.split_first() {
        Some((first, rest)) => (*first, rest),
        None => (0, data),
    };
    let dialect = if selector & 1 == 0 { Dialect::SiemensScl } else { Dialect::Iec61131 };
    let mut options = StOptions::new(dialect);
    options.limits = limits;
    let origin = TextOrigin::file("fuzz.scl", input, ArtefactFormat::SclSource);
    if selector & 2 == 0 {
        let a = lp_lower::lower_st_source(input, &origin, &options);
        let b = lp_lower::lower_st_source(input, &origin, &options);
        assert_eq!(a, b, "lowering is not deterministic");
        check_units(&a.units);
        // A second pass with the file's own symbols as externals must also be total.
        let scope = a.global_scope();
        let c = lp_lower::lower_st_source_with(input, &origin, &options, &scope);
        check_units(&c.units);
        let _ = lp_lower::dump::file(&a);
    } else {
        let unit = Unit::new(Sik::siemens_unit(&Sik::device("cpu0"), "", "F"), UnitKind::Fb, "F");
        let scope = lp_model_scope();
        let a = lp_lower::lower_st_body(input, &origin, &options, &unit, &scope);
        let b = lp_lower::lower_st_body(input, &origin, &options, &unit, &scope);
        assert_eq!(a, b, "body lowering is not deterministic");
        assert!(a.network.sem_hash().is_ok());
    }
});

fn lp_model_scope() -> lp_model::scope::GlobalScope {
    lp_model::scope::GlobalScope::new()
}
