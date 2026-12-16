//! Fuzz target: lp-oidc's JWK set reader (`jwks_uri` document or the configured JWK file).
//! Every key it returns is then handed to ring for signature checks; neither step may panic,
//! the set is capped at `MAX_JWKS_KEYS`, and an arbitrary signature must not verify.
#![no_main]

use libfuzzer_sys::fuzz_target;
use lp_oidc::jose::{self, Alg, MAX_JWKS_KEYS};

fuzz_target!(|data: &[u8]| {
    let Ok(keys) = jose::parse_jwks(data) else {
        return;
    };
    assert!(keys.len() <= MAX_JWKS_KEYS, "JWK set over the cap");
    for k in &keys {
        for alg in Alg::ALL {
            if k.fits(alg) {
                // A fixed message and an all-zero "signature" of plausible length.
                let ok = jose::verify_signature(alg, &k.key, b"header.payload", &[0u8; 512]);
                assert!(!ok, "an all-zero signature verified");
                let _ = jose::verify_signature(alg, &k.key, b"", &[]);
            }
        }
    }
});
