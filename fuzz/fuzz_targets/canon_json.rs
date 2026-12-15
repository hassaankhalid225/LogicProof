//! Fuzz target: the canonical-JSON check used by verifiers (FZ-1) must never panic on any
//! input. Acceptance already means "re-serialises to exactly these bytes".
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = lp_canon::is_canonical(data);
});
