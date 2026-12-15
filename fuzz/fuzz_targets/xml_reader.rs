//! Fuzz target: the hardened XML reader must never panic, hang or exceed its limits on any
//! input; it either yields events or returns an error.
#![no_main]

use libfuzzer_sys::fuzz_target;
use lp_xml::{LineIndex, Limits, XmlReader};

fuzz_target!(|data: &[u8]| {
    // Tighter limits than production so the fuzzer reaches limit paths quickly.
    let limits = Limits::default()
        .with_max_depth(64)
        .with_max_elements(10_000)
        .with_max_text_bytes(64 * 1024)
        .with_max_attr_value_bytes(64 * 1024);
    let Ok(mut reader) = XmlReader::new(data, limits) else { return };
    let index = LineIndex::new(data);
    let mut events = 0_usize;
    loop {
        match reader.next_event() {
            Ok(Some(event)) => {
                let _ = index.line_col(event.offset);
                events += 1;
                assert!(events <= data.len() + 1, "reader made no progress");
            }
            Ok(None) => break,
            Err(e) => {
                if let Some(offset) = e.offset() {
                    let _ = index.line_col(offset);
                }
                break;
            }
        }
    }
});
