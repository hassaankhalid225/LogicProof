//! Hostile and pathological inputs: the parser must never panic, overflow the stack or hang, must
//! stay lossless, and must report limit hits with a diagnostic.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::many_single_char_names,
    reason = "test code"
)]

use lp_st::{Diagnostic, DiagnosticCode, Dialect, Entry, Limits, Parse, ParseOptions, SyntaxKind};

const DIALECTS: [Dialect; 2] = [Dialect::SiemensScl, Dialect::Iec61131];

fn check(text: &str, options: &ParseOptions) -> Parse {
    for entry in [Entry::SourceFile, Entry::Statements] {
        let parse = lp_st::parse_bytes(text.as_bytes(), options, entry);
        assert!(parse.is_lossless());
        assert_eq!(
            parse.syntax().to_string(),
            text,
            "lossless round-trip ({entry:?})"
        );
        // Typed views must be total over any tree.
        for node in parse.syntax().descendants() {
            touch_ast(&node);
        }
    }
    lp_st::parse_statements(text, options)
}

/// Calls the typed accessors on every node; none may panic on broken trees.
fn touch_ast(node: &lp_st::SyntaxNode) {
    use lp_st::ast::{self, AstNode};
    if let Some(stmt) = ast::Stmt::cast(node.clone()) {
        match stmt {
            ast::Stmt::Assign(a) => drop((a.target(), a.value())),
            ast::Stmt::If(i) => drop((i.condition(), i.then_branch(), i.else_branch())),
            ast::Stmt::Case(c) => {
                for arm in c.arms() {
                    drop((arm.labels(), arm.body()));
                }
            }
            ast::Stmt::For(f) => drop((f.variable(), f.start(), f.end(), f.step(), f.body())),
            ast::Stmt::Region(r) => drop(r.title()),
            _ => {}
        }
    }
    if let Some(expr) = ast::Expr::cast(node.clone()) {
        match expr {
            ast::Expr::Binary(b) => drop((b.lhs(), b.op(), b.rhs())),
            ast::Expr::Call(c) => drop((c.callee(), c.args().count())),
            ast::Expr::Member(m) => drop((m.base(), m.member())),
            ast::Expr::Index(i) => drop(i.indices()),
            ast::Expr::Literal(l) => drop(l.kind()),
            _ => {}
        }
    }
    if let Some(ast::Item::Pou(p)) = ast::Item::cast(node.clone()) {
        drop((
            p.kind(),
            p.name().and_then(|n| n.text()),
            p.return_type(),
            p.body(),
        ));
        for section in p.var_sections() {
            for decl in section.decls() {
                drop((
                    decl.names().count(),
                    decl.ty(),
                    decl.initializer(),
                    decl.address(),
                ));
            }
        }
        for attr in p.header_attrs() {
            drop(attr.value_text());
        }
    }
    if let Some(pragma) = ast::Pragma::cast(node.clone()) {
        for entry in pragma.entries() {
            drop(entry.value_text());
        }
    }
}

fn codes(diagnostics: &[Diagnostic]) -> Vec<DiagnosticCode> {
    diagnostics.iter().map(Diagnostic::code).collect()
}

fn max_tree_depth(parse: &Parse) -> usize {
    let mut depth = 0_usize;
    let mut max = 0_usize;
    for event in parse.syntax().preorder() {
        match event {
            rowan::WalkEvent::Enter(_) => {
                depth += 1;
                max = max.max(depth);
            }
            rowan::WalkEvent::Leave(_) => depth -= 1,
        }
    }
    max
}

#[test]
fn deep_parentheses_hit_the_depth_limit() {
    for n in [200, 100_000] {
        let text = format!("x := {}1{};", "(".repeat(n), ")".repeat(n));
        for dialect in DIALECTS {
            let parse = check(&text, &ParseOptions::new(dialect));
            assert!(codes(parse.diagnostics()).contains(&DiagnosticCode::NestingTooDeep));
            assert!(max_tree_depth(&parse) < 4 * Limits::DEFAULT.max_depth());
        }
    }
}

#[test]
fn deep_statement_nesting_hits_the_depth_limit() {
    let n = 50_000;
    let text = format!("{}x := 1;{}", "IF a THEN ".repeat(n), "END_IF; ".repeat(n));
    let parse = check(&text, &ParseOptions::new(Dialect::SiemensScl));
    assert!(codes(parse.diagnostics()).contains(&DiagnosticCode::NestingTooDeep));
    assert!(max_tree_depth(&parse) < 4 * Limits::DEFAULT.max_depth());
}

#[test]
fn moderate_nesting_is_fine() {
    let text = format!(
        "{}x := 1;{}",
        "WHILE a DO ".repeat(40),
        "END_WHILE; ".repeat(40)
    );
    let parse = check(&text, &ParseOptions::new(Dialect::SiemensScl));
    assert!(parse.diagnostics().is_empty(), "{:#?}", parse.diagnostics());
}

#[test]
fn long_operator_and_member_chains_are_bounded() {
    let chains = [
        format!("x := a{};", " + a".repeat(200_000)),
        format!("x := a{};", ".b".repeat(200_000)),
        format!("x := a{};", "[1]".repeat(100_000)),
        format!("x := a{};", "^".repeat(100_000)),
        format!("x := {}a;", "NOT ".repeat(100_000)),
        format!("x := {}a;", "- ".repeat(100_000)),
        format!("x := f{};", "(a)".repeat(100_000)),
    ];
    for text in &chains {
        let parse = check(text, &ParseOptions::new(Dialect::SiemensScl));
        assert!(codes(parse.diagnostics()).contains(&DiagnosticCode::NestingTooDeep));
        assert!(max_tree_depth(&parse) < 4 * Limits::DEFAULT.max_depth());
    }
    // A realistic chain stays well inside the limit.
    let text = format!("x := a{};", " OR a".repeat(100));
    assert!(
        check(&text, &ParseOptions::new(Dialect::SiemensScl))
            .diagnostics()
            .is_empty()
    );
}

#[test]
fn deep_types_and_initialisers_are_bounded() {
    let texts = [
        format!(
            "TYPE T : {}INT; END_TYPE",
            "ARRAY [0..1] OF ".repeat(10_000)
        ),
        format!("TYPE T : {}INT; END_TYPE", "POINTER TO ".repeat(10_000)),
        format!(
            "VAR_GLOBAL x : {}INT;{} END_VAR",
            "STRUCT a : ".repeat(10_000),
            " END_STRUCT;".repeat(10_000)
        ),
        format!(
            "VAR_GLOBAL x : INT := {}1{}; END_VAR",
            "[".repeat(10_000),
            "]".repeat(10_000)
        ),
    ];
    for text in &texts {
        let parse = lp_st::parse(text, &ParseOptions::new(Dialect::Iec61131));
        assert_eq!(parse.syntax().to_string(), *text);
        assert!(codes(parse.diagnostics()).contains(&DiagnosticCode::NestingTooDeep));
        assert!(max_tree_depth(&parse) < 4 * Limits::DEFAULT.max_depth());
    }
}

#[test]
fn huge_literals_and_unterminated_tokens() {
    let big = "9".repeat(4 * 1024 * 1024);
    let texts = [
        format!("x := {big};"),
        format!("x := '{}';", "a".repeat(4 * 1024 * 1024)),
        format!("x := 16#{};", "F".repeat(1024 * 1024)),
        format!("x := T#{}s;", "1".repeat(1024 * 1024)),
        format!("(* {}", "x".repeat(1024 * 1024)),
        format!("/* {}", "x".repeat(1024 * 1024)),
        format!("x := '{}", "a".repeat(1024 * 1024)),
        format!("\"{}", "a".repeat(1024 * 1024)),
        format!("{{ {}", "a := 1; ".repeat(100_000)),
        "(*".to_owned(),
        "'".to_owned(),
        "\"".to_owned(),
        "{".to_owned(),
        "#".to_owned(),
        "%".to_owned(),
        "T#".to_owned(),
        "16#".to_owned(),
    ];
    for text in &texts {
        for dialect in DIALECTS {
            check(text, &ParseOptions::new(dialect));
        }
    }
}

#[test]
fn many_errors_stop_at_the_error_limit() {
    let text = ") ".repeat(100_000);
    let parse = check(&text, &ParseOptions::new(Dialect::SiemensScl));
    assert!(parse.diagnostics().len() < 100_000);
    let text = "x := ;\n".repeat(5_000);
    let parse = check(&text, &ParseOptions::new(Dialect::SiemensScl));
    assert!(codes(parse.diagnostics()).contains(&DiagnosticCode::TooManyErrors));
    let errors = parse
        .diagnostics()
        .iter()
        .filter(|d| d.code() == DiagnosticCode::Expected)
        .count();
    assert!(errors <= Limits::DEFAULT.max_errors());
}

#[test]
fn limits_are_enforced() {
    let options = ParseOptions::new(Dialect::SiemensScl).with_limits(
        Limits::default()
            .with_max_input_bytes(64)
            .with_max_tokens(10)
            .with_max_depth(4)
            .with_max_errors(2),
    );
    let too_large = "x := 1;".repeat(20);
    let parse = lp_st::parse(&too_large, &options);
    assert!(!parse.is_lossless());
    assert_eq!(codes(parse.diagnostics()), [DiagnosticCode::InputTooLarge]);

    let parse = lp_st::parse_statements("x := 1; y := 2; z := 3;", &options);
    assert_eq!(parse.syntax().to_string(), "x := 1; y := 2; z := 3;");
    assert!(codes(parse.diagnostics()).contains(&DiagnosticCode::TooManyTokens));

    let parse = lp_st::parse_statements("x:=((((1))));", &options);
    assert!(codes(parse.diagnostics()).contains(&DiagnosticCode::NestingTooDeep));

    let parse = lp_st::parse_statements("a:=;\nb:=;\nc:=;", &options);
    assert!(codes(parse.diagnostics()).contains(&DiagnosticCode::TooManyErrors));
}

#[test]
fn invalid_utf8_is_rejected_cleanly() {
    let parse = lp_st::parse_bytes(
        b"x := 1;\xff\xfe",
        &ParseOptions::new(Dialect::SiemensScl),
        Entry::Statements,
    );
    assert!(!parse.is_lossless());
    assert_eq!(codes(parse.diagnostics()), [DiagnosticCode::InvalidUtf8]);
    assert_eq!(u32::from(parse.diagnostics()[0].range().start()), 7);
}

#[test]
fn bom_and_unusual_characters_are_kept() {
    let text = "\u{feff}FUNCTION_BLOCK \"Bä\"\nBEGIN\n #ü := 1; € @ $ ` ~ ?\nEND_FUNCTION_BLOCK\n";
    let parse = check(text, &ParseOptions::new(Dialect::SiemensScl));
    let full = lp_st::parse(text, &ParseOptions::new(Dialect::SiemensScl));
    assert!(
        full.syntax()
            .first_token()
            .is_some_and(|t| t.kind() == SyntaxKind::WHITESPACE)
    );
    assert!(full.has_errors());
    drop(parse);
}

#[test]
fn parsing_is_deterministic() {
    let text = "IF a THEN x := ; ELSE\n y := (1 + ; END_IF\n END_WHILE 'open\n#z := 16#XYZ;";
    for dialect in DIALECTS {
        let options = ParseOptions::new(dialect);
        let first = lp_st::parse_statements(text, &options);
        for _ in 0..10 {
            let again = lp_st::parse_statements(text, &options);
            assert_eq!(again, first);
            assert_eq!(again.debug_dump(), first.debug_dump());
        }
        let ranges: Vec<_> = first
            .diagnostics()
            .iter()
            .map(|d| (d.range().start(), d.range().end()))
            .collect();
        let mut sorted = ranges.clone();
        sorted.sort();
        assert_eq!(ranges, sorted, "diagnostics are sorted by range");
    }
}
