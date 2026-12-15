//! Member pragmas written on their own line before a declaration (SIMATIC SD layout) are kept as
//! declaration attributes, never dropped (IR-08).
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use lp_ir::{ArtefactFormat, Type};
use lp_lower::{StOptions, TextOrigin};
use lp_st::Dialect;

const SRC: &str = r#"
FUNCTION_BLOCK "FB_P"
   VAR
      { S7_SetPoint := "True" }
      a : Bool;
      b { S7_X := '1' } : Bool;
      {
         S7_A := "1";
         S7_B := "2"
      }
      c : STRUCT
         { S7_C := "3" }
         m : Int;
      END_STRUCT;
   END_VAR
BEGIN
END_FUNCTION_BLOCK
"#;

#[test]
fn leading_member_pragmas_become_declaration_attributes() {
    let origin = TextOrigin::file("p.scl", SRC.as_bytes(), ArtefactFormat::SclSource);
    let file = lp_lower::lower_st_source(
        SRC.as_bytes(),
        &origin,
        &StOptions::new(Dialect::SiemensScl),
    );
    let unit = file.units.first().expect("one unit");
    let attr = |i: usize, name: &str| {
        unit.interface
            .get(i)
            .and_then(|d| d.attributes.get(name))
            .map(|a| a.value.clone())
    };
    assert_eq!(attr(0, "S7_SetPoint").as_deref(), Some("True"));
    assert_eq!(
        attr(1, "S7_SetPoint"),
        None,
        "a pragma belongs to one declaration"
    );
    assert_eq!(attr(1, "S7_X").as_deref(), Some("1"));
    assert_eq!(attr(2, "S7_A").as_deref(), Some("1"));
    assert_eq!(attr(2, "S7_B").as_deref(), Some("2"));
    let Some(Type::Struct { fields }) = unit.interface.get(2).map(|d| &d.ty) else {
        panic!("c is a struct");
    };
    let m = fields.first().expect("member m");
    assert_eq!(
        m.attributes.get("S7_C").map(|a| a.value.as_str()),
        Some("3")
    );
}
