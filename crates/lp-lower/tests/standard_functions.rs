//! SCL standard functions from catalogue `2026.12.5` (ADR-0058; `DESIGN_NOTES.md` L-09):
//! `SQR`, `MUX` (only with a selector that cannot be negative) and `ENO => x` on a function
//! whose `ENO` pin is documented.
//!
//! Positive tests: the call is a pure value; `ENO => x` is one extra `Assign` of `x` whose
//! value reads every argument and the old `x`. Negative tests: a selector that may be
//! negative, another output argument, or `ENO` on a function without a documented `ENO`
//! pin keep the call unresolved (`Top`, as before), never a pure value without the write.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::collections::BTreeSet;

use lp_ir::{
    ArtefactFormat, Body, Callee, Expr, ExprId, Location, Network, OpKind, Root, Sel, Unit,
};
use lp_lower::{StOptions, TextOrigin};
use lp_st::Dialect;

const DECLS: &str = "VAR_TEMP
  s : Int;
  u : UInt;
  us : USInt;
  r : Real;
  x : Real;
  ok : Bool;
  oks : Array[0..3] of Bool;
  j : Int;
END_VAR";

struct Lowered {
    unit: Unit,
}

impl Lowered {
    fn new(body: &str) -> Self {
        let src = format!("FUNCTION_BLOCK \"FB_T\"\n{DECLS}\nBEGIN\n{body}\nEND_FUNCTION_BLOCK\n");
        let origin = TextOrigin::file("t.scl", src.as_bytes(), ArtefactFormat::SclSource);
        let f = lp_lower::lower_st_source(
            src.as_bytes(),
            &origin,
            &StOptions::new(Dialect::SiemensScl),
        );
        let unit = f.units.into_iter().find(|u| u.name == "FB_T").unwrap();
        Self { unit }
    }

    fn nets(&self) -> &[Network] {
        let Some(Body::Networks(nets)) = &self.unit.body else {
            panic!("no body")
        };
        nets
    }

    /// `(net, op)` pairs of every op.
    fn ops(&self) -> Vec<(&Network, &lp_ir::Op)> {
        self.nets()
            .iter()
            .flat_map(|n| n.ops.ops.iter().map(move |o| (n, o)))
            .collect()
    }

    fn unresolved_calls(&self) -> Vec<String> {
        self.ops()
            .iter()
            .filter_map(|(_, o)| match &o.kind {
                OpKind::Call {
                    callee: Callee::Unresolved(n),
                    ..
                } => Some(n.clone()),
                _ => None,
            })
            .collect()
    }

    /// Catalogue ids of every pure call in the unit.
    fn pure_calls(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for n in self.nets() {
            for (_, e) in n.ops.exprs.iter() {
                if let Expr::PureCall { catalogue_id, .. } = e {
                    out.insert(catalogue_id.clone());
                }
            }
        }
        out
    }

    /// Assignments to local `name` (any path): (network, value).
    fn writes_of(&self, name: &str) -> Vec<(&Network, ExprId, &Location)> {
        self.ops()
            .into_iter()
            .filter_map(|(n, o)| match &o.kind {
                OpKind::Assign { target, value }
                    if matches!(&target.root, Root::Local { name: x } if x == name) =>
                {
                    Some((n, *value, target))
                }
                _ => None,
            })
            .collect()
    }

    fn diag_codes(&self) -> Vec<String> {
        self.unit
            .diagnostics
            .iter()
            .map(|d| d.code.clone())
            .collect()
    }
}

/// Locals read (transitively) by expression `e`.
fn reads(n: &Network, e: ExprId) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut stack = vec![e];
    while let Some(id) = stack.pop() {
        match n.ops.exprs.get(id) {
            Some(Expr::Read(l)) => {
                if let Root::Local { name } = &l.root {
                    out.insert(name.clone());
                }
            }
            Some(other) => stack.extend(other.children()),
            None => {}
        }
    }
    out
}

fn opaque_reason(n: &Network, e: ExprId) -> Option<String> {
    match n.ops.exprs.get(e) {
        Some(Expr::Opaque { reason, .. }) => Some(reason.clone()),
        _ => None,
    }
}

#[test]
fn sqr_is_a_pure_call() {
    let l = Lowered::new("#x := SQR(#r);\n#x := SQR((SQR(#r)) * #x);");
    assert!(
        l.unresolved_calls().is_empty(),
        "{:?}",
        l.unresolved_calls()
    );
    assert_eq!(
        l.pure_calls(),
        BTreeSet::from(["siemens.sqr:SQR".to_owned()])
    );
    let w = l.writes_of("x");
    assert_eq!(w.len(), 2);
    assert_eq!(reads(w[0].0, w[0].1), BTreeSet::from(["r".to_owned()]));
}

#[test]
fn mux_with_unsigned_or_constant_selector_is_pure() {
    for body in [
        "#x := MUX(K := #u, IN0 := #r, IN1 := 2.0, INELSE := #x);",
        "#x := MUX(K := #us, IN0 := #r, IN1 := 2.0, INELSE := 0.0);",
        "#x := MUX(K := 1, IN0 := #r, IN1 := 2.0, INELSE := 0.0);",
        "#x := MUX(K := 0, IN0 := #r, IN1 := 2.0, INELSE := 0.0);",
        "#x := mux(k := (#u), IN0 := #r, IN1 := 2.0, inelse := 0.0);",
    ] {
        let l = Lowered::new(body);
        assert!(l.unresolved_calls().is_empty(), "{body}");
        assert!(
            l.pure_calls()
                .iter()
                .all(|c| c.starts_with("siemens.mux:MUX(")),
            "{body}: {:?}",
            l.pure_calls()
        );
        let w = l.writes_of("x");
        assert_eq!(w.len(), 1, "{body}");
        assert!(reads(w[0].0, w[0].1).contains("r"), "{body}");
    }
}

/// Lead decision 2 (ADR-0058): without `INELSE` the vendor page calls the function value
/// "invalid" for a `K` outside the inputs and does not say what the target then holds, so a
/// pure value (which would kill the target's old value) is not used.
#[test]
fn mux_without_inelse_stays_unresolved() {
    for body in [
        "#x := MUX(K := #u, IN0 := #r, IN1 := 2.0);",
        "#x := MUX(K := 1, IN0 := #r, IN1 := 2.0);",
        "#x := MUX(K := 0, IN0 := #r, IN1 := #x);",
    ] {
        let l = Lowered::new(body);
        assert_eq!(l.unresolved_calls(), vec!["MUX".to_owned()], "{body}");
        assert!(l.pure_calls().is_empty(), "{body}");
        assert!(
            l.diag_codes()
                .iter()
                .any(|c| c == "lower.pure-call-unresolved"),
            "{body}"
        );
    }
}

#[test]
fn mux_with_a_selector_that_may_be_negative_stays_unresolved() {
    for body in [
        // signed operand: the vendor note says a negative K changes an input tag
        "#x := MUX(K := #s, IN0 := #r, IN1 := 2.0);",
        "#x := MUX(K := -1, IN0 := #r, IN1 := 2.0);",
        // an expression, a variable index, an unknown name: not proven
        "#x := MUX(K := #u + 1, IN0 := #r, IN1 := 2.0);",
        "#x := MUX(K := #u - #u, IN0 := #r, IN1 := 2.0);",
        "#x := MUX(K := \"nowhere\", IN0 := #r, IN1 := 2.0);",
        // no selector at all
        "#x := MUX(IN0 := #r, IN1 := 2.0);",
    ] {
        let l = Lowered::new(body);
        assert_eq!(l.unresolved_calls(), vec!["MUX".to_owned()], "{body}");
        assert!(l.pure_calls().is_empty(), "{body}");
        assert!(
            l.diag_codes()
                .iter()
                .any(|c| c == "lower.pure-call-unresolved"),
            "{body}: the reason is stated"
        );
    }
}

#[test]
fn eno_output_is_a_write_that_reads_every_argument_and_the_old_value() {
    let l = Lowered::new("#x := LIMIT(MN := 0.0, IN := #r, MX := #x, ENO => #ok);");
    assert!(l.unresolved_calls().is_empty());
    assert_eq!(
        l.pure_calls(),
        BTreeSet::from(["siemens.limit:LIMIT(IN,MN,MX)".to_owned()])
    );
    let eno = l.writes_of("ok");
    assert_eq!(eno.len(), 1, "one write of the ENO target");
    let (n, v, target) = eno[0];
    assert_eq!(
        opaque_reason(n, v).as_deref(),
        Some("eno:siemens.limit:LIMIT(IN,MN,MX)")
    );
    assert_eq!(
        reads(n, v),
        BTreeSet::from(["ok".to_owned(), "r".to_owned(), "x".to_owned()]),
        "every argument and the old ENO target"
    );
    assert!(target.path.is_empty());
    // The function value is unchanged by the ENO argument.
    let x = l.writes_of("x");
    assert_eq!(x.len(), 1);
    assert_eq!(
        reads(x[0].0, x[0].1),
        BTreeSet::from(["r".to_owned(), "x".to_owned()])
    );
    // The ENO write comes first (hoisted, like a call inside an expression).
    let ops = l.ops();
    let pos = |name: &str| {
        ops.iter()
            .position(|(_, o)| {
                matches!(&o.kind, OpKind::Assign { target, .. }
                    if matches!(&target.root, Root::Local { name: x } if x == name))
            })
            .unwrap()
    };
    assert!(pos("ok") < pos("x"));
}

#[test]
fn eno_with_en_reads_en_and_a_variable_index_target_is_wide() {
    let l = Lowered::new("#x := SQRT(EN := #ok, #r, ENO => #oks[#j]);");
    assert!(l.unresolved_calls().is_empty());
    let w = l.writes_of("oks");
    assert_eq!(w.len(), 1);
    let (n, v, target) = w[0];
    assert_eq!(
        target.path,
        vec![Sel::AnyElem],
        "variable index: every element"
    );
    let read = reads(n, v);
    assert!(
        read.contains("ok") && read.contains("r") && read.contains("oks"),
        "{read:?}"
    );
}

#[test]
fn eno_on_every_documented_function() {
    for (call, id) in [
        ("ABS(#r, ENO => #ok)", "siemens.abs:ABS"),
        ("SQRT(#r, ENO => #ok)", "siemens.sqrt:SQRT"),
        ("SQR(#r, ENO => #ok)", "siemens.sqr:SQR"),
        (
            "MIN(IN1 := #r, IN2 := #x, ENO => #ok)",
            "siemens.min:MIN(IN1,IN2)",
        ),
        (
            "MAX(IN1 := #r, IN2 := #x, ENO => #ok)",
            "siemens.max:MAX(IN1,IN2)",
        ),
        (
            "SEL(G := #ok, IN0 := #r, IN1 := #x, ENO => #ok)",
            "siemens.sel:SEL(G,IN0,IN1)",
        ),
        (
            "MUX(K := #u, IN0 := #r, IN1 := #x, INELSE := #r, ENO => #ok)",
            "siemens.mux:MUX(IN0,IN1,INELSE,K)",
        ),
    ] {
        let l = Lowered::new(&format!("#x := {call};"));
        assert!(l.unresolved_calls().is_empty(), "{call}");
        let w = l.writes_of("ok");
        assert_eq!(w.len(), 1, "{call}");
        assert_eq!(
            opaque_reason(w[0].0, w[0].1),
            Some(format!("eno:{id}")),
            "{call}"
        );
    }
}

#[test]
fn other_outputs_and_undocumented_eno_stay_unresolved() {
    for (body, callee) in [
        // an output argument that is not ENO
        (
            "#x := LIMIT(MN := 0.0, IN := #r, MX := 1.0, OUT => #x);",
            "LIMIT",
        ),
        // a conversion has no documented ENO pin in the catalogue
        ("#x := INT_TO_REAL(#s, ENO => #ok);", "INT_TO_REAL"),
        // ENO documented, but MUX's selector may be negative
        (
            "#x := MUX(K := #s, IN0 := #r, IN1 := #x, ENO => #ok);",
            "MUX",
        ),
    ] {
        let l = Lowered::new(body);
        assert_eq!(l.unresolved_calls(), vec![callee.to_owned()], "{body}");
        assert!(l.writes_of("ok").is_empty(), "{body}: no extra write");
    }
}

#[test]
fn a_discarded_call_with_eno_keeps_the_write() {
    let l = Lowered::new("LIMIT(MN := 0.0, IN := #r, MX := 1.0, ENO => #ok);");
    assert!(l.unresolved_calls().is_empty());
    assert_eq!(l.writes_of("ok").len(), 1);
}

#[test]
fn demux_is_not_catalogued() {
    let l = Lowered::new("DEMUX(K := #u, IN := #r, OUT0 => #x);");
    assert_eq!(l.unresolved_calls(), vec!["DEMUX".to_owned()]);
}

/// The range analysis (L-19) never trusts a `MUX` call not to write its arguments: an index
/// passed to `MUX` loses its fact, so the following access stays wide.
#[test]
fn mux_arguments_count_as_written_for_range_facts() {
    let src = "FUNCTION_BLOCK \"FB_T\"\nVAR_TEMP\n  i : Int;\n  y : Int;\n  arr : Array[0..7] of Bool;\nEND_VAR\nBEGIN\n#i := 2;\n#y := MUX(K := #i, IN0 := 1, IN1 := 2);\n#arr[#i] := TRUE;\nEND_FUNCTION_BLOCK\n";
    let origin = TextOrigin::file("t.scl", src.as_bytes(), ArtefactFormat::SclSource);
    let f = lp_lower::lower_st_source(
        src.as_bytes(),
        &origin,
        &StOptions::new(Dialect::SiemensScl),
    );
    let unit = f.units.into_iter().find(|u| u.name == "FB_T").unwrap();
    let Some(Body::Networks(nets)) = &unit.body else {
        panic!("no body")
    };
    let arr_writes: Vec<&Location> = nets
        .iter()
        .flat_map(|n| n.ops.ops.iter())
        .filter_map(|o| match &o.kind {
            OpKind::Assign { target, .. }
                if matches!(&target.root, Root::Local { name } if name == "arr") =>
            {
                Some(target)
            }
            _ => None,
        })
        .collect();
    assert_eq!(arr_writes.len(), 1);
    assert_eq!(arr_writes[0].path, vec![Sel::AnyElem], "fact dropped: wide");
}
