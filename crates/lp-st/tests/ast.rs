//! Typed AST views: precedence, calls, declarations, statements.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::many_single_char_names,
    reason = "test code"
)]

use lp_st::ast::{
    Arg, AstNode, BinaryOp, CaseLabel, Expr, Initializer, Item, LiteralKind, PouKind, Stmt,
    TypeRef, UnaryOp, VarSectionKind,
};
use lp_st::{Dialect, ParseOptions};

fn scl_body(text: &str) -> Vec<Stmt> {
    let parse = lp_st::parse_statements(text, &ParseOptions::new(Dialect::SiemensScl));
    assert!(
        parse.diagnostics().is_empty(),
        "{text}: {:#?}",
        parse.diagnostics()
    );
    parse.tree().statements().unwrap().statements().collect()
}

fn assigned_value(text: &str) -> Expr {
    match scl_body(text).remove(0) {
        Stmt::Assign(a) => a.value().unwrap(),
        other => panic!("not an assignment: {other:?}"),
    }
}

/// Renders an expression fully parenthesised, to check precedence.
fn shape(e: &Expr) -> String {
    match e {
        Expr::Binary(b) => format!(
            "({} {:?} {})",
            shape(&b.lhs().unwrap()),
            b.op().unwrap(),
            shape(&b.rhs().unwrap())
        ),
        Expr::Unary(u) => format!("({:?} {})", u.op().unwrap(), shape(&u.operand().unwrap())),
        Expr::Paren(p) => shape(&p.inner().unwrap()),
        other => other.syntax().text().to_string().trim().to_owned(),
    }
}

#[test]
fn operator_precedence_follows_iec_table() {
    let cases = [
        ("#x := a OR b AND c;", "(a Or (b And c))"),
        ("#x := a XOR b OR c;", "((a Xor b) Or c)"),
        ("#x := a AND b XOR c AND d;", "((a And b) Xor (c And d))"),
        ("#x := a & b OR c;", "((a And b) Or c)"),
        ("#x := a = b AND c <> d;", "((a Eq b) And (c Ne d))"),
        ("#x := a < b = c > d;", "((a Lt b) Eq (c Gt d))"),
        ("#x := a + b * c - d;", "((a Add (b Mul c)) Sub d)"),
        ("#x := a - b - c;", "((a Sub b) Sub c)"),
        ("#x := a / b MOD c * d;", "(((a Div b) Mod c) Mul d)"),
        ("#x := a * b ** c;", "(a Mul (b Pow c))"),
        ("#x := a ** b ** c;", "((a Pow b) Pow c)"),
        ("#x := -a ** 2;", "((Neg a) Pow 2)"),
        ("#x := NOT a AND b;", "((Not a) And b)"),
        ("#x := NOT (a AND b);", "(Not (a And b))"),
        ("#x := a + -b;", "(a Add (Neg b))"),
        ("#x := (a + b) * c;", "((a Add b) Mul c)"),
        (
            "#x := a OR b > c + d * e ** f;",
            "(a Or (b Gt (c Add (d Mul (e Pow f)))))",
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(shape(&assigned_value(text)), expected, "{text}");
    }
}

#[test]
fn binary_op_kinds() {
    let Expr::Binary(b) = assigned_value("#x := a <= b;") else {
        panic!()
    };
    assert_eq!(b.op(), Some(BinaryOp::Le));
    let Expr::Unary(u) = assigned_value("#x := +a;") else {
        panic!()
    };
    assert_eq!(u.op(), Some(UnaryOp::Plus));
}

#[test]
fn literals() {
    let cases = [
        ("#x := 1_000;", LiteralKind::Int),
        ("#x := 16#FF;", LiteralKind::Int),
        ("#x := 1.5E-3;", LiteralKind::Real),
        ("#x := 'abc';", LiteralKind::String),
        ("#x := INT#-5;", LiteralKind::Typed),
        ("#x := T#1h2m;", LiteralKind::Duration),
        ("#x := D#2024-02-29;", LiteralKind::Date),
        ("#x := TOD#23:59:59.999;", LiteralKind::TimeOfDay),
        ("#x := DT#2024-02-29-23:59:59;", LiteralKind::DateAndTime),
        ("#x := FALSE;", LiteralKind::Bool),
    ];
    for (text, kind) in cases {
        let Expr::Literal(l) = assigned_value(text) else {
            panic!("{text}")
        };
        assert_eq!(l.kind(), Some(kind), "{text}");
    }
}

#[test]
fn names_locals_and_member_paths() {
    let stmts = scl_body(r#"#motor.speed := "DB_Line"."motor 1".speed[#i, 2];"#);
    let Stmt::Assign(a) = &stmts[0] else { panic!() };
    let Expr::Member(target) = a.target().unwrap() else {
        panic!()
    };
    let Expr::LocalRef(base) = target.base().unwrap() else {
        panic!()
    };
    assert_eq!(base.text().as_deref(), Some("motor"));
    let Expr::Index(index) = a.value().unwrap() else {
        panic!()
    };
    assert_eq!(index.indices().len(), 2);
    let Expr::Member(m) = index.base().unwrap() else {
        panic!()
    };
    let Expr::NameRef(speed) = m.member().unwrap() else {
        panic!()
    };
    assert_eq!(speed.text().as_deref(), Some("speed"));
    let Expr::Member(inner) = m.base().unwrap() else {
        panic!()
    };
    let Expr::NameRef(db) = inner.base().unwrap() else {
        panic!()
    };
    assert!(db.is_quoted());
    assert_eq!(db.text().as_deref(), Some("DB_Line"));
    let Expr::NameRef(motor) = inner.member().unwrap() else {
        panic!()
    };
    assert_eq!(motor.text().as_deref(), Some("motor 1"));
}

#[test]
fn keywords_are_member_names_after_dot() {
    // Seen in SIMATIC SD exports (`#Settings.Scaling.Type`); self-authored snippet.
    for (text, name) in [
        ("#x := #Settings.Scaling.Type;", "Type"),
        ("#Cfg.Return := 1;", "Return"),
        ("#y := \"DB\".Data.End_If;", "End_If"),
    ] {
        let stmts = scl_body(text);
        let Stmt::Assign(a) = &stmts[0] else { panic!() };
        let member = match (a.target().unwrap(), a.value().unwrap()) {
            (Expr::Member(m), _) if name == "Return" => m,
            (_, Expr::Member(m)) => m,
            other => panic!("{text}: {other:?}"),
        };
        let Expr::NameRef(n) = member.member().unwrap() else {
            panic!("{text}")
        };
        assert_eq!(n.text().as_deref(), Some(name), "{text}");
    }
}

#[test]
fn calls_with_formal_informal_and_output_args() {
    let stmts = scl_body("#t(IN := #a, T#5s, Q => #q, NOT ENO => #nok, ET => );");
    let Stmt::Expr(call_stmt) = &stmts[0] else {
        panic!()
    };
    let Expr::Call(call) = call_stmt.expr().unwrap() else {
        panic!()
    };
    let args: Vec<Arg> = call.args().collect();
    assert_eq!(args.len(), 5);
    let Arg::Named(a0) = &args[0] else { panic!() };
    assert_eq!(a0.name().unwrap().text().as_deref(), Some("IN"));
    assert!(a0.value().is_some());
    assert!(matches!(&args[1], Arg::Positional(p) if p.value().is_some()));
    let Arg::Output(a2) = &args[2] else { panic!() };
    assert!(!a2.is_negated());
    assert!(a2.target().is_some());
    let Arg::Output(a3) = &args[3] else { panic!() };
    assert!(a3.is_negated());
    let Arg::Output(a4) = &args[4] else { panic!() };
    assert!(a4.target().is_none(), "unconnected output");
}

#[test]
fn control_flow_statements() {
    let stmts = scl_body(
        "IF a THEN x := 1; ELSIF b THEN x := 2; ELSIF c THEN ; ELSE x := 3; END_IF;\n\
         CASE n OF 1, 3..5: y := 1; Color#Red: y := 2; ELSE y := 0; END_CASE;\n\
         FOR #i := 0 TO 9 BY 3 DO EXIT; END_FOR;\n\
         WHILE w DO CONTINUE; END_WHILE;\n\
         REPEAT RETURN; UNTIL r END_REPEAT;\n\
         REGION Motor control (main)\n GOTO lbl; lbl: ; END_REGION\n",
    );
    assert_eq!(stmts.len(), 6);
    let Stmt::If(i) = &stmts[0] else { panic!() };
    assert!(i.condition().is_some());
    assert_eq!(i.elsif_branches().count(), 2);
    assert_eq!(i.else_branch().unwrap().statements().count(), 1);

    let Stmt::Case(c) = &stmts[1] else { panic!() };
    let arms: Vec<_> = c.arms().collect();
    assert_eq!(arms.len(), 2);
    let labels = arms[0].labels();
    assert_eq!(labels.len(), 2);
    assert!(
        matches!(&labels[1], CaseLabel::Range(r) if r.lower().is_some() && r.upper().is_some())
    );
    assert!(matches!(
        &arms[1].labels()[0],
        CaseLabel::Value(Expr::EnumValue(_))
    ));
    assert!(c.else_branch().is_some());

    let Stmt::For(f) = &stmts[2] else { panic!() };
    assert_eq!(shape(&f.start().unwrap()), "0");
    assert_eq!(shape(&f.end().unwrap()), "9");
    assert_eq!(shape(&f.step().unwrap()), "3");
    assert!(matches!(
        f.body().unwrap().statements().next(),
        Some(Stmt::Exit(_))
    ));

    let Stmt::While(w) = &stmts[3] else { panic!() };
    assert!(matches!(
        w.body().unwrap().statements().next(),
        Some(Stmt::Continue(_))
    ));
    let Stmt::Repeat(r) = &stmts[4] else { panic!() };
    assert_eq!(shape(&r.condition().unwrap()), "r");
    assert!(matches!(
        r.body().unwrap().statements().next(),
        Some(Stmt::Return(_))
    ));

    let Stmt::Region(region) = &stmts[5] else {
        panic!()
    };
    assert_eq!(region.title(), "Motor control (main)");
    let body: Vec<_> = region.body().unwrap().statements().collect();
    assert!(matches!(&body[0], Stmt::Goto(g) if g.label().is_some()));
    assert!(
        matches!(&body[1], Stmt::Label(l) if l.name().unwrap().text().as_deref() == Some("lbl"))
    );
    assert!(matches!(&body[2], Stmt::Empty(_)));
}

#[test]
fn pou_declarations_and_attributes() {
    let text = "FUNCTION_BLOCK \"FB_X\"\n{ S7_Optimized_Access := 'TRUE' }\nVERSION : 0.1\n\
                VAR_INPUT a { ExternalWritable := 'False' } : Bool; END_VAR\n\
                VAR_OUTPUT b, c : Int := 5; END_VAR\nVAR_IN_OUT d : \"UDT\"; END_VAR\n\
                VAR t : TON; arr : Array[0..3, *] of Real; s : String[10]; END_VAR\n\
                VAR_TEMP tmp : Word; END_VAR\nVAR CONSTANT K : Int := 3; END_VAR\n\
                VAR RETAIN r : DInt; END_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    let parse = lp_st::parse(text, &ParseOptions::new(Dialect::SiemensScl));
    assert!(parse.diagnostics().is_empty(), "{:#?}", parse.diagnostics());
    let Some(Item::Pou(fb)) = parse.tree().items().next() else {
        panic!()
    };
    assert_eq!(fb.kind(), PouKind::FunctionBlock);
    assert_eq!(fb.name().unwrap().text().as_deref(), Some("FB_X"));
    let pragma = fb.pragmas().next().unwrap();
    let entry = pragma.entries().next().unwrap();
    assert_eq!(
        entry.name().unwrap().text().as_deref(),
        Some("S7_Optimized_Access")
    );
    assert_eq!(entry.value_text(), "'TRUE'");
    let version = fb.header_attrs().next().unwrap();
    assert_eq!(version.key().unwrap().text(), "VERSION");
    assert_eq!(version.value_text(), "0.1");

    let sections: Vec<_> = fb.var_sections().collect();
    let kinds: Vec<_> = sections.iter().map(|s| s.kind().unwrap()).collect();
    assert_eq!(
        kinds,
        [
            VarSectionKind::Input,
            VarSectionKind::Output,
            VarSectionKind::InOut,
            VarSectionKind::Var,
            VarSectionKind::Temp,
            VarSectionKind::Var,
            VarSectionKind::Var,
        ]
    );
    assert!(sections[5].is_constant());
    assert!(sections[6].is_retain());
    let a = sections[0].decls().next().unwrap();
    assert_eq!(a.pragmas().count(), 1);
    let bc = sections[1].decls().next().unwrap();
    assert_eq!(bc.names().count(), 2);
    assert!(matches!(
        bc.initializer(),
        Some(Initializer::Expr(Expr::Literal(_)))
    ));
    let Some(TypeRef::Named(udt)) = sections[2].decls().next().unwrap().ty() else {
        panic!()
    };
    assert!(udt.is_quoted());
    assert_eq!(udt.text(), "UDT");
    let decls: Vec<_> = sections[3].decls().collect();
    let Some(TypeRef::Array(arr)) = decls[1].ty() else {
        panic!()
    };
    let dims: Vec<_> = arr.dims().collect();
    assert_eq!(dims.len(), 2);
    assert!(!dims[0].is_star() && dims[0].upper().is_some());
    assert!(dims[1].is_star());
    assert!(matches!(decls[2].ty(), Some(TypeRef::String(s)) if s.length().is_some()));
    assert!(fb.body().is_some());
}

#[test]
fn data_block_and_function_return_type() {
    let text = "DATA_BLOCK \"IDB\"\nNON_RETAIN\n\"FB_X\"\nBEGIN\nEND_DATA_BLOCK\n\
                FUNCTION \"FC\" : Int\nBEGIN\n#FC := 1;\nEND_FUNCTION\n";
    let parse = lp_st::parse(text, &ParseOptions::new(Dialect::SiemensScl));
    assert!(parse.diagnostics().is_empty(), "{:#?}", parse.diagnostics());
    let items: Vec<_> = parse.tree().items().collect();
    let Item::Pou(db) = &items[0] else { panic!() };
    assert_eq!(db.kind(), PouKind::DataBlock);
    assert_eq!(db.header_flags().count(), 1);
    let Some(TypeRef::Named(fb)) = db.data_block_type() else {
        panic!()
    };
    assert_eq!(fb.text(), "FB_X");
    let Item::Pou(fc) = &items[1] else { panic!() };
    assert_eq!(fc.kind(), PouKind::Function);
    assert!(matches!(fc.return_type(), Some(TypeRef::Named(t)) if t.text() == "Int"));
}

#[test]
fn iec_types_and_initialisers() {
    let text = "TYPE E : (A, B := 2); R : INT (0..10); END_TYPE\n\
                PROGRAM P\nVAR\n x AT %IX0.1 : BOOL;\n p : POINTER TO INT;\n q : REF_TO BOOL;\n\
                 a : ARRAY [0..4] OF INT := [2(1), 3];\n s : S := (m := 1, n := [TRUE]);\nEND_VAR\n\
                q^ := x;\nEND_PROGRAM\n";
    let parse = lp_st::parse(text, &ParseOptions::new(Dialect::Iec61131));
    assert!(parse.diagnostics().is_empty(), "{:#?}", parse.diagnostics());
    let items: Vec<_> = parse.tree().items().collect();
    let Item::TypeDecl(types) = &items[0] else {
        panic!()
    };
    let defs: Vec<_> = types.defs().collect();
    let Some(TypeRef::Enum(e)) = defs[0].ty() else {
        panic!()
    };
    assert_eq!(e.variants().count(), 2);
    assert!(e.variants().nth(1).unwrap().value().is_some());
    let Some(TypeRef::Subrange(r)) = defs[1].ty() else {
        panic!()
    };
    assert_eq!(r.base().unwrap().text(), "INT");
    assert!(r.upper().is_some());

    let Item::Pou(program) = &items[1] else {
        panic!()
    };
    let decls: Vec<_> = program.var_sections().next().unwrap().decls().collect();
    assert_eq!(decls[0].address().unwrap().text(), "%IX0.1");
    assert!(matches!(decls[1].ty(), Some(TypeRef::Pointer(p)) if p.target().is_some()));
    assert!(matches!(decls[2].ty(), Some(TypeRef::Ref(_))));
    let Some(Initializer::Array(init)) = decls[3].initializer() else {
        panic!()
    };
    assert_eq!(init.elements().count(), 2);
    let Some(Initializer::Struct(init)) = decls[4].initializer() else {
        panic!()
    };
    assert_eq!(init.fields().count(), 2);
    let body: Vec<_> = program.body().unwrap().statements().collect();
    let Stmt::Assign(a) = &body[0] else { panic!() };
    assert!(matches!(a.target(), Some(Expr::Deref(_))));
}

#[test]
fn keywords_are_case_insensitive() {
    let stmts = scl_body("if a then x := 1; Elsif b THEN x := 2; end_if\nwhile c do ; END_while;");
    assert!(matches!(stmts[0], Stmt::If(_)));
    assert!(matches!(stmts[1], Stmt::While(_)));
}

#[test]
fn scl_combined_assignments() {
    let body = scl_body("#a += 1; #b -= #a; #c *= 2; #d /= 4; #e := 5;");
    let ops: Vec<_> = body
        .iter()
        .map(|s| {
            let Stmt::Assign(a) = s else { panic!() };
            (a.compound_op(), a.value().is_some(), a.rhs().is_some())
        })
        .collect();
    assert_eq!(
        ops,
        [
            (Some(BinaryOp::Add), false, true),
            (Some(BinaryOp::Sub), false, true),
            (Some(BinaryOp::Mul), false, true),
            (Some(BinaryOp::Div), false, true),
            (None, true, true),
        ]
    );
    let Stmt::Assign(a) = &body[1] else { panic!() };
    assert_eq!(a.op_token().unwrap().text(), "-=");
    assert!(matches!(a.target(), Some(Expr::LocalRef(_))));
}

#[test]
fn region_end_title_and_paren_comment() {
    let body = scl_body("REGION Inputs\n(/* note */)\n#x := 1;\nEND_REGION Inputs\n#y := 2;\n");
    assert_eq!(body.len(), 2);
    let Stmt::Region(r) = &body[0] else { panic!() };
    assert_eq!(r.title(), "Inputs");
    assert_eq!(r.end_title(), "Inputs");
    assert_eq!(r.body().unwrap().statements().count(), 1);
}

#[test]
fn sd_and_tia_declaration_forms() {
    let text = "DATA_BLOCK \"DB_S\" : \"UDT_S\"\nEND_DATA_BLOCK\n\
                FUNCTION_BLOCK \"FB\"\nVAR DB_SPECIFIC\n a : Array[0..1] of Int := 1, 2;\nEND_VAR\n\
                VAR_OUTPUT\n persistent : Bool;\nEND_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n";
    let parse = lp_st::parse(text, &ParseOptions::new(Dialect::SiemensScl));
    assert!(parse.diagnostics().is_empty(), "{:#?}", parse.diagnostics());
    let items: Vec<_> = parse.tree().items().collect();
    let Item::Pou(db) = &items[0] else { panic!() };
    assert!(matches!(db.data_block_type(), Some(TypeRef::Named(t)) if t.text() == "UDT_S"));
    let Item::Pou(fb) = &items[1] else { panic!() };
    let sections: Vec<_> = fb.var_sections().collect();
    assert_eq!(sections[0].word_qualifiers(), ["DB_SPECIFIC"]);
    let decl = sections[0].decls().next().unwrap();
    let Some(Initializer::Array(init)) = decl.initializer() else {
        panic!()
    };
    assert_eq!(init.elements().count(), 2);
    assert!(sections[1].word_qualifiers().is_empty());
    assert_eq!(sections[1].decls().count(), 1);
}

#[test]
fn iec_unnamed_located_variables_and_struct_repeat() {
    let text = "TYPE P : STRUCT a : INT; END_STRUCT END_TYPE\n\
                PROGRAM M\nVAR\n AT %IX0.1 : BOOL;\n v : ARRAY[0..1] OF P := [2(a := 3)];\nEND_VAR\n\
                END_PROGRAM\n";
    let parse = lp_st::parse(text, &ParseOptions::new(Dialect::Iec61131));
    assert!(parse.diagnostics().is_empty(), "{:#?}", parse.diagnostics());
    let items: Vec<_> = parse.tree().items().collect();
    let Item::Pou(program) = &items[1] else {
        panic!()
    };
    let decls: Vec<_> = program.var_sections().next().unwrap().decls().collect();
    assert_eq!(decls[0].names().count(), 0);
    assert_eq!(decls[0].address().unwrap().text(), "%IX0.1");
    let Some(Initializer::Array(init)) = decls[1].initializer() else {
        panic!()
    };
    assert_eq!(init.elements().count(), 1);
}

#[test]
fn namespace_blocks_hold_items_and_a_dotted_path() {
    let text = "NAMESPACE Unit_A.Part\nFUNCTION \"F\" : Void\nBEGIN\nEND_FUNCTION\n\
                TYPE \"T\"\nSTRUCT\n x : Bool;\nEND_STRUCT;\nEND_TYPE\nEND_NAMESPACE\n\
                FUNCTION \"G\" : Void\nBEGIN\nEND_FUNCTION\n";
    let parse = lp_st::parse(text, &ParseOptions::new(Dialect::SiemensScl));
    assert!(parse.diagnostics().is_empty(), "{:#?}", parse.diagnostics());
    let items: Vec<_> = parse.tree().items().collect();
    assert_eq!(items.len(), 2);
    let Item::Namespace(ns) = &items[0] else {
        panic!("namespace expected")
    };
    assert!(ns.is_terminated());
    let name = ns.name().unwrap();
    assert_eq!(name.segments().unwrap(), ["Unit_A", "Part"]);
    assert_eq!(name.path().as_deref(), Some("Unit_A.Part"));
    let inner: Vec<_> = ns.items().collect();
    assert!(matches!(&inner[0], Item::Pou(p) if p.kind() == PouKind::Function));
    assert!(matches!(&inner[1], Item::TypeDecl(_)));
    assert!(matches!(&items[1], Item::Pou(_)));
}

#[test]
fn malformed_namespace_paths_have_no_path() {
    for (text, terminated) in [
        ("NAMESPACE A.\nEND_NAMESPACE\n", true),
        ("NAMESPACE A\n", false),
    ] {
        let parse = lp_st::parse(text, &ParseOptions::new(Dialect::SiemensScl));
        assert!(!parse.diagnostics().is_empty(), "{text}");
        let Some(Item::Namespace(ns)) = parse.tree().items().next() else {
            panic!("{text}: namespace expected")
        };
        assert_eq!(ns.is_terminated(), terminated, "{text}");
        if terminated {
            assert_eq!(ns.name().and_then(|n| n.path()), None, "{text}");
        }
    }
    // IEC ST: not a namespace item, an unsupported construct.
    let parse = lp_st::parse(
        "NAMESPACE A\nEND_NAMESPACE\n",
        &ParseOptions::new(Dialect::Iec61131),
    );
    assert_eq!(parse.diagnostics()[0].code().as_str(), "ST0202");
    assert_eq!(parse.tree().items().count(), 0);
}
