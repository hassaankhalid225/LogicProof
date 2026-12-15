//! SCL `NAMESPACE` blocks (`DESIGN_NOTES.md` L-17): keys, registration and resolution across files.
//! All sources are synthetic.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use lp_ir::{ArtefactFormat, Body, Callee, OpKind, Sik, Widening};
use lp_lower::{LoweredFile, StOptions, TextOrigin};
use lp_model::scope::GlobalScope;
use lp_st::Dialect;

fn lower(name: &str, text: &str, ext: &GlobalScope) -> LoweredFile {
    let opts = StOptions::new(Dialect::SiemensScl);
    let origin = TextOrigin::file(name, text.as_bytes(), ArtefactFormat::SclSource);
    lp_lower::lower_st_source_with(text.as_bytes(), &origin, &opts, ext)
}

fn unit_sik(ns: &str, name: &str) -> Sik {
    Sik::siemens_unit(&Sik::device("cpu0"), ns, name)
}

const LIB: &str = "NAMESPACE Plant.A\nFUNCTION_BLOCK \"Valve\"\nVAR_INPUT open : Bool; END_VAR\nBEGIN\nEND_FUNCTION_BLOCK\nEND_NAMESPACE\n\
                   NAMESPACE Plant.B\nFUNCTION_BLOCK \"Valve\"\nVAR_INPUT open : Bool; shut : Bool; END_VAR\nBEGIN\nEND_FUNCTION_BLOCK\nEND_NAMESPACE\n";

fn first_call(f: &LoweredFile, unit: usize) -> (Callee, Vec<Widening>) {
    let Some(Body::Networks(nets)) = &f.units[unit].body else {
        panic!("networks expected")
    };
    let op = &nets[0].ops.ops[0];
    let OpKind::Call { callee, .. } = &op.kind else {
        panic!("call expected: {:?}", op.kind)
    };
    (callee.clone(), op.widening.iter().cloned().collect())
}

#[test]
fn same_name_in_two_namespaces_gives_two_units() {
    let f = lower("lib.scl", LIB, &GlobalScope::new());
    assert!(
        !f.has_blocking(),
        "{:#?}",
        f.all_diagnostics().collect::<Vec<_>>()
    );
    let keys: Vec<_> = f.units.iter().map(|u| u.sik.clone()).collect();
    assert_eq!(
        keys,
        [unit_sik("Plant.A", "Valve"), unit_sik("Plant.B", "Valve")]
    );
    assert_eq!(f.units[0].namespace.as_deref(), Some("Plant.A"));
    assert_eq!(f.units[1].namespace.as_deref(), Some("Plant.B"));
    assert_ne!(
        f.units[0].sem_hash().unwrap(),
        f.units[1].sem_hash().unwrap(),
        "different interfaces"
    );
    let scope = f.global_scope();
    assert_eq!(scope.blocks.len(), 2, "registered under qualified names");
    assert!(scope.blocks.lookup("Plant.A.Valve").found().is_some());
    assert!(scope.blocks.lookup("Plant.B.Valve").found().is_some());
}

#[test]
fn second_pass_resolves_plain_names_in_the_own_namespace_and_qualified_names() {
    let lib = lower("lib.scl", LIB, &GlobalScope::new()).global_scope();
    let user = "NAMESPACE Plant.B\nFUNCTION_BLOCK \"User\"\nVAR a : \"Valve\"; b : \"Plant.A.Valve\"; END_VAR\n\
                BEGIN\n#a(open := TRUE);\n#b(open := TRUE);\nEND_FUNCTION_BLOCK\nEND_NAMESPACE\n";
    let f = lower("user.scl", user, &lib);
    assert!(!f.has_blocking());
    let Some(Body::Networks(nets)) = &f.units[0].body else {
        panic!()
    };
    let callees: Vec<_> = nets[0]
        .ops
        .ops
        .iter()
        .filter_map(|op| match &op.kind {
            OpKind::Call { callee, .. } => Some(callee.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        callees,
        [
            Callee::Unit(unit_sik("Plant.B", "Valve")),
            Callee::Unit(unit_sik("Plant.A", "Valve"))
        ]
    );
}

#[test]
fn a_root_and_a_namespaced_candidate_are_never_merged() {
    let lib = lower("lib.scl", LIB, &GlobalScope::new()).global_scope();
    // A root "Valve" in the user file and "Plant.A.Valve" in the library: from Plant.A the plain
    // name could mean either, so it stays unresolved.
    let user = "FUNCTION_BLOCK \"Valve\"\nVAR_INPUT open : Bool; END_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n\
                NAMESPACE Plant.A\nFUNCTION \"Use\" : Void\nBEGIN\n\"Valve\"(open := TRUE);\nEND_FUNCTION\nEND_NAMESPACE\n";
    let f = lower("user.scl", user, &lib);
    let (callee, widening) = first_call(&f, 1);
    assert!(
        !matches!(callee, Callee::Unit(_)),
        "must not pick one of two candidates: {callee:?}"
    );
    assert!(!widening.is_empty());
    // From the root namespace the plain name is the root unit.
    let root = "FUNCTION_BLOCK \"Valve\"\nVAR_INPUT open : Bool; END_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n\
                FUNCTION \"Use\" : Void\nVAR_TEMP i : \"Valve\"; END_VAR\nBEGIN\n#i(open := TRUE);\nEND_FUNCTION\n";
    let f = lower("root.scl", root, &lib);
    assert_eq!(first_call(&f, 1).0, Callee::Unit(unit_sik("", "Valve")));
}

#[test]
fn a_dotted_root_name_and_a_qualified_name_are_never_merged() {
    // Root block literally named "Plant.A.Valve" (if a vendor allows it) and Valve in Plant.A.
    let lib = lower("lib.scl", LIB, &GlobalScope::new()).global_scope();
    let user = "FUNCTION_BLOCK \"Plant.A.Valve\"\nVAR_INPUT open : Bool; END_VAR\nBEGIN\nEND_FUNCTION_BLOCK\n\
                FUNCTION_BLOCK \"Use\"\nVAR i : \"Plant.A.Valve\"; END_VAR\nBEGIN\n#i(open := TRUE);\nEND_FUNCTION_BLOCK\n";
    let f = lower("user.scl", user, &lib);
    let (callee, _) = first_call(&f, 1);
    assert!(!matches!(callee, Callee::Unit(_)), "{callee:?}");
}

#[test]
fn namespaced_types_get_their_own_keys() {
    let text = "NAMESPACE N1\nTYPE \"T\"\nSTRUCT x : Int; END_STRUCT;\nEND_TYPE\nEND_NAMESPACE\n\
                NAMESPACE N2\nTYPE \"T\"\nSTRUCT x : Real; END_STRUCT;\nEND_TYPE\nEND_NAMESPACE\n\
                TYPE \"T\"\nSTRUCT x : Bool; END_STRUCT;\nEND_TYPE\n";
    let f = lower("types.scl", text, &GlobalScope::new());
    assert!(!f.has_blocking());
    let d = Sik::device("cpu0");
    let keys: Vec<_> = f.units.iter().map(|u| u.sik.clone()).collect();
    assert_eq!(
        keys,
        [
            Sik::namespaced_type(&d, "N1", "T"),
            Sik::namespaced_type(&d, "N2", "T"),
            Sik::type_(&d, "T"),
        ]
    );
}
