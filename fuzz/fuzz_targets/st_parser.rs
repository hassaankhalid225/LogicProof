//! Fuzz target: the ST/SCL lexer and parser must never panic, hang or overflow the stack on any
//! input, must keep every byte of valid UTF-8 input in the tree (lossless), and must be
//! deterministic.
#![no_main]

use libfuzzer_sys::fuzz_target;
use lp_st::{Dialect, Entry, Limits, ParseOptions, SyntaxKind};

fuzz_target!(|data: &[u8]| {
    // Tighter limits than production so the fuzzer reaches limit paths quickly.
    let limits = Limits::default()
        .with_max_input_bytes(256 * 1024)
        .with_max_tokens(50_000)
        .with_max_depth(64)
        .with_max_errors(200);
    // The first byte picks dialect and entry point, so one corpus covers all four.
    let (selector, input) = match data.split_first() {
        Some((first, rest)) => (*first, rest),
        None => (0, data),
    };
    let dialect = if selector & 1 == 0 { Dialect::SiemensScl } else { Dialect::Iec61131 };
    let entry = if selector & 2 == 0 { Entry::SourceFile } else { Entry::Statements };
    let options = ParseOptions::new(dialect).with_limits(limits);

    let parse = lp_st::parse_bytes(input, &options, entry);
    if parse.is_lossless() {
        let text = std::str::from_utf8(input).expect("lossless parse implies UTF-8");
        assert_eq!(parse.syntax().to_string(), text, "tree text differs from input");
        assert_eq!(lp_st::parse_bytes(input, &options, entry), parse, "not deterministic");
    }
    let mut last = None;
    for d in parse.diagnostics() {
        assert!(usize::from(d.range().end()) <= input.len(), "diagnostic out of range");
        let key = (d.range().start(), d.range().end());
        assert!(last.is_none_or(|l| l <= key), "diagnostics not sorted");
        last = Some(key);
    }
    // Typed views must be total over any tree.
    let tree = parse.tree();
    for item in tree.items() {
        if let lp_st::ast::Item::Pou(pou) = item {
            let _ = (pou.kind(), pou.name().and_then(|n| n.text()), pou.body());
            for section in pou.var_sections() {
                for decl in section.decls() {
                    let _ = (decl.names().count(), decl.ty(), decl.initializer());
                }
            }
        }
    }
    if let Some(body) = tree.statements() {
        let _ = body.statements().count();
    }
    // Error nodes always come with an error diagnostic.
    if parse.syntax().descendants().any(|n| n.kind() == SyntaxKind::ERROR) {
        assert!(parse.has_errors(), "error node without diagnostic");
    }
});
