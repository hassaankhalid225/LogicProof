//! Fuzz target: reading SimaticML must never panic on any input, must be deterministic (same
//! bytes → same IR and hashes), every unit must serialise to a canonical semantic form, every
//! op must carry provenance, and a rejected input yields no units. Graph folding and the SCL
//! rebuild run on every network the fuzzer reaches.
#![no_main]

use libfuzzer_sys::fuzz_target;
use lp_ir::Body;
use lp_lower::graph::{FoldLimits, LpCatalog};
use lp_model::scope::GlobalScope;
use lp_simaticml::{ReadOptions, read};

fuzz_target!(|data: &[u8]| {
    let catalog = LpCatalog::builtin();
    let options = ReadOptions {
        xml_limits: lp_xml::Limits::DEFAULT
            .with_max_input_bytes(1024 * 1024)
            .with_max_depth(64)
            .with_max_elements(200_000),
        fold_limits: FoldLimits {
            max_nodes: 2_000,
            max_expr_depth: 64,
            max_expr_size: 20_000,
        },
        max_subtree_nodes: 50_000,
        ..ReadOptions::default()
    };
    let scope = GlobalScope::new();
    let a = read(data, "fuzz.xml", &options, &scope, &catalog);
    let b = read(data, "fuzz.xml", &options, &scope, &catalog);
    assert_eq!(a, b, "reading is not deterministic");
    if !a.lowered.lossless {
        assert!(a.lowered.units.is_empty(), "units from a rejected input");
    }
    for u in &a.lowered.units {
        let x = u.sem_hash().expect("unit.sem must serialise");
        assert_eq!(Some(x), u.sem_hash().ok());
        assert!(u.pres_value().is_ok(), "unit.pres must serialise");
        if let Some(Body::Networks(nets)) = &u.body {
            for n in nets {
                assert!(n.sem_hash().is_ok());
                for op in &n.ops.ops {
                    assert!(!op.provenance.is_empty(), "op without provenance");
                }
            }
        }
    }
    let _ = lp_lower::dump::file(&a.lowered);
});
