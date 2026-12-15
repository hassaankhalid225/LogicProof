//! Def/use precision of lowered ops (`IR_SPEC.md` IR-16, IR-19, IR-20, IR-21).
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::collections::BTreeSet;

use lp_ir::{ArtefactFormat, Body, Location, NetworkOps, PseudoKind, Root, Sel, Sik, Unit};
use lp_lower::defuse::{DefUse, op_defuse};
use lp_lower::{StOptions, TextOrigin};
use lp_st::Dialect;

const SRC: &str = r#"
TYPE "UDT_Pt"
   STRUCT
      x : Int;
      y : Int;
   END_STRUCT;
END_TYPE

FUNCTION "FC_Add" : Int
   VAR_INPUT a : Int; END_VAR
   VAR_IN_OUT acc : Int; END_VAR
   VAR_OUTPUT carry : Bool; END_VAR
BEGIN
	#acc := #acc + #a;
	"FC_Add" := #acc;
END_FUNCTION

FUNCTION_BLOCK "FB_Sub"
   VAR_INPUT i : Int; END_VAR
   VAR_OUTPUT o : Int; END_VAR
BEGIN
	#o := #i;
END_FUNCTION_BLOCK

FUNCTION_BLOCK "FB_Top"
   VAR
      p : "UDT_Pt";
      arr : Array[0..3] of Int;
      k : Int;
      total : Int;
      c : Bool;
      sub : "FB_Sub";
      tmr : TON;
      r : Int;
   END_VAR
BEGIN
	#p.x := 1;
	#arr[#k] := #p.y;
	#arr[2] := 0;
	#total += #k;
	#r := "FC_Add"(a := #k, acc := #total, carry => #c);
	#sub(i := #p.x, o => #r);
	#sub(EN := #c, i := 1, o => #r);
	#tmr(IN := #c, PT := T#1s);
	"Nobody"(x := #k);
	#p.%X0 := TRUE;
END_FUNCTION_BLOCK
"#;

fn units() -> Vec<Unit> {
    let origin = TextOrigin::file("du.scl", SRC.as_bytes(), ArtefactFormat::SclSource);
    let f = lp_lower::lower_st_source(
        SRC.as_bytes(),
        &origin,
        &StOptions::new(Dialect::SiemensScl),
    );
    assert!(!f.has_blocking(), "{f:#?}");
    f.units
}

fn ops_of<'a>(units: &'a [Unit], name: &str) -> &'a NetworkOps {
    let u = units.iter().find(|u| u.name == name).unwrap();
    let Some(Body::Networks(nets)) = &u.body else {
        panic!("no body")
    };
    &nets[0].ops
}

fn local(name: &str, path: &[Sel]) -> Location {
    Location {
        root: Root::Local {
            name: name.to_owned(),
        },
        path: path.to_vec(),
    }
}

fn field(n: &str) -> Sel {
    Sel::Field(n.to_owned())
}

fn set(locs: &[Location]) -> BTreeSet<Location> {
    locs.iter().cloned().collect()
}

fn du(ops: &NetworkOps, i: usize) -> DefUse {
    op_defuse(ops, i).unwrap()
}

#[test]
fn struct_members_are_precise() {
    let u = units();
    let ops = ops_of(&u, "FB_Top");
    let d = du(ops, 0);
    assert_eq!(d.must_defs, set(&[local("p", &[field("x")])]));
    assert!(d.uses.is_empty());
}

#[test]
fn variable_index_is_a_may_def_of_any_element_with_index_as_control() {
    let u = units();
    let ops = ops_of(&u, "FB_Top");
    let d = du(ops, 1);
    assert!(d.must_defs.is_empty());
    assert_eq!(d.may_defs, set(&[local("arr", &[Sel::AnyElem])]));
    assert_eq!(d.uses, set(&[local("p", &[field("y")])]));
    assert_eq!(d.control_uses, set(&[local("k", &[])]));
    let d = du(ops, 2);
    assert_eq!(d.must_defs, set(&[local("arr", &[Sel::Elem(vec![2])])]));
}

#[test]
fn compound_assignment_reads_and_writes() {
    let u = units();
    let ops = ops_of(&u, "FB_Top");
    let d = du(ops, 3);
    assert_eq!(d.must_defs, set(&[local("total", &[])]));
    assert_eq!(d.uses, set(&[local("total", &[]), local("k", &[])]));
}

#[test]
fn function_call_binds_in_inout_and_out_and_returns_a_value() {
    let u = units();
    let ops = ops_of(&u, "FB_Top");
    // op 4 is the hoisted call, op 5 the assignment of its result.
    let d = du(ops, 4);
    assert!(d.uses.contains(&local("k", &[])));
    // IN_OUT: read and may-written (by-reference aliasing, IR-19).
    assert!(d.uses.contains(&local("total", &[])));
    assert!(d.may_defs.contains(&local("total", &[])));
    assert!(d.must_defs.contains(&local("c", &[])));
    assert!(!d.unknown_effects);
    let d = du(ops, 5);
    assert_eq!(d.must_defs, set(&[local("r", &[])]));
}

#[test]
fn fb_instance_call_reads_and_writes_instance_state() {
    let u = units();
    let ops = ops_of(&u, "FB_Top");
    let d = du(ops, 6);
    assert!(d.uses.contains(&local("sub", &[])));
    assert!(d.may_defs.contains(&local("sub", &[])));
    assert!(d.uses.contains(&local("p", &[field("x")])));
    assert!(d.must_defs.contains(&local("r", &[])));
    // With EN the output is only a may-definition (IR-20).
    let d = du(ops, 7);
    assert!(d.control_uses.contains(&local("c", &[])));
    assert!(d.may_defs.contains(&local("r", &[])));
    assert!(!d.must_defs.contains(&local("r", &[])));
}

#[test]
fn system_timer_is_stateful() {
    let u = units();
    let ops = ops_of(&u, "FB_Top");
    let d = du(ops, 8);
    assert!(d.uses.contains(&local("tmr", &[])));
    assert!(d.may_defs.contains(&local("tmr", &[])));
    assert!(d.uses.contains(&local("c", &[])));
}

#[test]
fn unresolved_callee_has_unknown_effects() {
    let u = units();
    let ops = ops_of(&u, "FB_Top");
    let d = du(ops, 9);
    assert!(d.unknown_effects);
    assert!(d.may_defs.contains(&Location::top()));
    assert!(
        d.may_defs.contains(&local("k", &[])),
        "location actual of unknown pin may be written"
    );
}

#[test]
fn bit_slice_is_a_bit_selector() {
    let u = units();
    let ops = ops_of(&u, "FB_Top");
    let d = du(ops, 10);
    assert_eq!(d.must_defs, set(&[local("p", &[Sel::Bit(0)])]));
}

#[test]
fn function_name_assignment_is_the_return_value() {
    let u = units();
    let ops = ops_of(&u, "FC_Add");
    let d = du(ops, 1);
    assert_eq!(d.must_defs, set(&[local("Ret_Val", &[])]));
}

#[test]
fn unresolved_names_are_pseudo_locations() {
    let text = "FUNCTION_BLOCK \"F\"\nBEGIN\n\"G\".x := #y;\nEND_FUNCTION_BLOCK\n";
    let origin = TextOrigin::file("u.scl", text.as_bytes(), ArtefactFormat::SclSource);
    let f = lp_lower::lower_st_source(
        text.as_bytes(),
        &origin,
        &StOptions::new(Dialect::SiemensScl),
    );
    let Some(Body::Networks(nets)) = &f.units[0].body else {
        panic!()
    };
    let d = du(&nets[0].ops, 0);
    let target = d.may_defs.iter().next().unwrap();
    assert!(matches!(
        &target.root,
        Root::Pseudo { kind: PseudoKind::Unresolved, key } if key == "\"G\""
    ));
    assert!(
        nets[0].ops.ops[0]
            .widening
            .contains(&lp_ir::Widening::UnresolvedSymbol)
    );
}

#[test]
fn external_symbols_resolve_in_a_second_pass() {
    let lib = "FUNCTION_BLOCK \"Lib\"\nVAR_INPUT a : Bool; END_VAR\nVAR_OUTPUT q : Bool; END_VAR\nBEGIN\n#q := #a;\nEND_FUNCTION_BLOCK\n";
    let user = "FUNCTION_BLOCK \"User\"\nVAR i : \"Lib\"; o : Bool; END_VAR\nBEGIN\n#i(a := TRUE, q => #o);\nEND_FUNCTION_BLOCK\n";
    let opts = StOptions::new(Dialect::SiemensScl);
    let lo = TextOrigin::file("lib.scl", lib.as_bytes(), ArtefactFormat::SclSource);
    let scope = lp_lower::lower_st_source(lib.as_bytes(), &lo, &opts).global_scope();
    let uo = TextOrigin::file("user.scl", user.as_bytes(), ArtefactFormat::SclSource);
    let f = lp_lower::lower_st_source_with(user.as_bytes(), &uo, &opts, &scope);
    assert!(!f.has_blocking());
    let Some(Body::Networks(nets)) = &f.units[0].body else {
        panic!()
    };
    let lp_ir::OpKind::Call { callee, .. } = &nets[0].ops.ops[0].kind else {
        panic!("expected a call")
    };
    let lib_sik = Sik::siemens_unit(&Sik::device("cpu0"), "", "Lib");
    assert_eq!(callee, &lp_ir::Callee::Unit(lib_sik));
    assert!(nets[0].ops.ops[0].widening.is_empty());
}
