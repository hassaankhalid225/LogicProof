//! Canonical forms of IR elements (`IR_SPEC.md` §10) as `lp-canon` [`Value`]s.
//!
//! Two forms exist (IR-31, IR-32):
//! - the **semantic form** excludes everything listed in IR-32 (provenance, `UId`s, titles,
//!   comments, literal spelling, `doc_order`, presentation attributes, diagnostics) and the
//!   element's own identity where matching needs it (unit name/SIK, ordinals);
//! - the **presentation form** keeps everything.
//!
//! Conventions (`DESIGN_NOTES.md` D-07, D-08): tagged unions are objects with a `"k"` member;
//! absent optional fields are absent members (IR-31); sets are arrays sorted by the canonical
//! bytes of their elements, without duplicates; integers within ±(2^53−1) are JSON integers,
//! other integers decimal strings; literal integers and durations are always decimal strings
//! (IR-30).

use std::collections::BTreeMap;

use lp_canon::{Int, Object, Value, to_canonical_bytes};

use crate::attr::{Attributes, MultilingualText};
use crate::decl::{Declaration, HmiExposure, IoBinding, IoDirection, Safety};
use crate::fact::Fact;
use crate::literal::{Literal, LiteralValue};
use crate::location::{Location, Root, Sel};
use crate::provenance::{Diagnostic, SourceRef, Span, VendorKey};
use crate::types::{ArrayDim, StructField, Type};

/// Which canonical form to produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Form {
    /// Semantic form: the input of semantic hashes.
    Semantic,
    /// Presentation form: everything, for rendering and storage.
    Presentation,
}

/// Types with an infallible canonical form.
pub trait ToCanonical {
    /// The canonical value in the given form.
    fn to_canonical(&self, form: Form) -> Value;
}

// ------------------------------------------------------------------------------ helpers

/// An object from `(name, value)` members.
pub(crate) fn obj<const N: usize>(members: [(&str, Value); N]) -> Object {
    members.into_iter().collect()
}

/// An integer: JSON integer within ±(2^53−1), decimal string otherwise (IR-28).
pub(crate) fn num(v: impl Into<i128>) -> Value {
    let v: i128 = v.into();
    match i64::try_from(v).ok().and_then(|i| Int::new(i).ok()) {
        Some(i) => Value::Int(i),
        None => Value::String(v.to_string()),
    }
}

/// A set: elements sorted by their canonical bytes, duplicates removed (IR-29).
pub(crate) fn set(items: impl IntoIterator<Item = Value>) -> Value {
    let mut keyed: Vec<(Vec<u8>, Value)> = items
        .into_iter()
        .map(|v| (to_canonical_bytes(&v), v))
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    keyed.dedup_by(|a, b| a.0 == b.0);
    Value::Array(keyed.into_iter().map(|(_, v)| v).collect())
}

/// A multiset: like [`set`] but duplicates are kept.
pub(crate) fn multiset(items: impl IntoIterator<Item = Value>) -> Value {
    let mut keyed: Vec<(Vec<u8>, Value)> = items
        .into_iter()
        .map(|v| (to_canonical_bytes(&v), v))
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    Value::Array(keyed.into_iter().map(|(_, v)| v).collect())
}

/// A set of strings.
pub(crate) fn str_set<'a>(items: impl IntoIterator<Item = &'a str>) -> Value {
    set(items.into_iter().map(Value::from))
}

/// A map with string keys.
pub(crate) fn map<'a, T: 'a>(
    items: impl IntoIterator<Item = (&'a String, &'a T)>,
    f: impl Fn(&T) -> Value,
) -> Value {
    Value::Object(items.into_iter().map(|(k, v)| (k.clone(), f(v))).collect())
}

/// Canonical form of a fact: `{"src": ..., "v": ...}` or `{"unknown": reason}`. The source
/// reference is presentation.
pub(crate) fn fact<T>(f: &Fact<T>, form: Form, conv: impl Fn(&T) -> Value) -> Value {
    match f {
        Fact::Known {
            value,
            source,
            source_ref,
        } => {
            let mut o = obj([("src", source.as_str().into()), ("v", conv(value))]);
            if let (Form::Presentation, Some(r)) = (form, source_ref) {
                o.insert("ref", r.to_canonical(form));
            }
            o.into()
        }
        Fact::Unknown { reason } => obj([("unknown", reason.as_str().into())]).into(),
    }
}

/// Provenance list: a set of source references (IR-24).
pub(crate) fn provenance(list: &[SourceRef]) -> Value {
    set(list.iter().map(|r| r.to_canonical(Form::Presentation)))
}

/// Diagnostics: a set.
pub(crate) fn diagnostics(list: &[Diagnostic]) -> Value {
    set(list.iter().map(|d| d.to_canonical(Form::Presentation)))
}

fn opt_insert(o: &mut Object, name: &str, v: Option<Value>) {
    if let Some(v) = v {
        o.insert(name, v);
    }
}

// ------------------------------------------------------------------------------ leaves

impl ToCanonical for Literal {
    fn to_canonical(&self, form: Form) -> Value {
        let mut o = match &self.value {
            LiteralValue::Bool(b) => obj([("k", "bool".into()), ("v", (*b).into())]),
            LiteralValue::Int(i) => obj([("k", "int".into()), ("v", i.to_string().into())]),
            LiteralValue::Real32(bits) => obj([
                ("k", "real32".into()),
                ("bits", format!("0x{bits:08x}").into()),
            ]),
            LiteralValue::Real64(bits) => obj([
                ("k", "real64".into()),
                ("bits", format!("0x{bits:016x}").into()),
            ]),
            LiteralValue::Duration(ns) => {
                obj([("k", "duration".into()), ("ns", ns.to_string().into())])
            }
            LiteralValue::Str(s) => obj([("k", "string".into()), ("v", s.as_str().into())]),
            LiteralValue::Raw(s) => obj([("k", "raw".into()), ("text", s.as_str().into())]),
        };
        opt_insert(&mut o, "ty", self.ty.as_deref().map(Value::from));
        if form == Form::Presentation {
            opt_insert(
                &mut o,
                "spelling",
                self.spelling.as_deref().map(Value::from),
            );
        }
        o.into()
    }
}

impl ToCanonical for Sel {
    fn to_canonical(&self, _form: Form) -> Value {
        match self {
            Self::Field(name) => obj([("k", "field".into()), ("name", name.as_str().into())]),
            Self::Elem(idx) => obj([
                ("k", "elem".into()),
                ("idx", Value::Array(idx.iter().map(|i| num(*i)).collect())),
            ]),
            Self::AnyElem => obj([("k", "any-elem".into())]),
            Self::Bit(n) => obj([("k", "bit".into()), ("n", num(*n))]),
            Self::Whole => obj([("k", "whole".into())]),
        }
        .into()
    }
}

impl ToCanonical for Root {
    fn to_canonical(&self, _form: Form) -> Value {
        match self {
            Self::Decl { sik } => obj([("k", "decl".into()), ("sik", sik.as_str().into())]),
            Self::Db { sik } => obj([("k", "db".into()), ("sik", sik.as_str().into())]),
            Self::Inst { path } => obj([
                ("k", "inst".into()),
                (
                    "path",
                    Value::Array(path.iter().map(|s| s.as_str().into()).collect()),
                ),
            ]),
            Self::InstT { fb } => obj([("k", "inst-type".into()), ("sik", fb.as_str().into())]),
            Self::Local { name } => obj([("k", "local".into()), ("name", name.as_str().into())]),
            Self::Abs {
                device,
                area,
                bit_offset,
                bit_width,
            } => obj([
                ("k", "abs".into()),
                ("device", device.as_str().into()),
                ("area", area.as_str().into()),
                ("bit", num(*bit_offset)),
                ("width", num(*bit_width)),
            ]),
            Self::Pseudo { kind, key } => obj([
                ("k", "pseudo".into()),
                ("kind", kind.as_str().into()),
                ("key", key.as_str().into()),
            ]),
        }
        .into()
    }
}

impl ToCanonical for Location {
    fn to_canonical(&self, form: Form) -> Value {
        obj([
            ("root", self.root.to_canonical(form)),
            (
                "sel",
                Value::Array(self.path.iter().map(|s| s.to_canonical(form)).collect()),
            ),
        ])
        .into()
    }
}

impl ToCanonical for Span {
    fn to_canonical(&self, _form: Form) -> Value {
        obj([
            ("line", num(self.line)),
            ("col", num(self.col)),
            ("end_line", num(self.end_line)),
            ("end_col", num(self.end_col)),
        ])
        .into()
    }
}

impl ToCanonical for VendorKey {
    fn to_canonical(&self, _form: Form) -> Value {
        match self {
            Self::Uid(u) => obj([("k", "uid".into()), ("v", num(*u))]),
            Self::Rung(Some(n)) => obj([("k", "rung".into()), ("v", num(*n))]),
            Self::Rung(None) => obj([("k", "rung".into())]),
            Self::FbdId(s) => obj([("k", "fbd".into()), ("v", s.as_str().into())]),
            Self::Line(n) => obj([("k", "line".into()), ("v", num(*n))]),
            Self::None => obj([("k", "none".into())]),
        }
        .into()
    }
}

impl ToCanonical for SourceRef {
    fn to_canonical(&self, form: Form) -> Value {
        let mut o = obj([
            ("artefact", self.artefact_sha256.to_hex().into()),
            ("path", self.path.as_str().into()),
            ("format", self.format.as_str().into()),
            ("key", self.vendor_key.to_canonical(form)),
        ]);
        opt_insert(
            &mut o,
            "unit",
            self.unit.as_ref().map(|s| s.as_str().into()),
        );
        opt_insert(&mut o, "network", self.network_ordinal.map(num));
        opt_insert(&mut o, "xpath", self.xpath.as_deref().map(Value::from));
        opt_insert(&mut o, "span", self.span.map(|s| s.to_canonical(form)));
        opt_insert(&mut o, "xml_line", self.xml_line.map(num));
        o.into()
    }
}

impl ToCanonical for Diagnostic {
    fn to_canonical(&self, form: Form) -> Value {
        let mut o = obj([
            ("code", self.code.as_str().into()),
            ("severity", self.severity.as_str().into()),
            ("message", self.message.as_str().into()),
        ]);
        opt_insert(
            &mut o,
            "source",
            self.source.as_ref().map(|s| s.to_canonical(form)),
        );
        o.into()
    }
}

impl ToCanonical for MultilingualText {
    fn to_canonical(&self, _form: Form) -> Value {
        map(&self.0, |t| t.as_str().into())
    }
}

impl ToCanonical for Attributes {
    /// Semantic form: only `semantic` and `unknown` attributes (IR-08). Presentation: all.
    fn to_canonical(&self, form: Form) -> Value {
        Value::Object(
            self.0
                .iter()
                .filter(|(_, a)| form == Form::Presentation || a.class.is_hashed())
                .map(|(k, a)| {
                    (
                        k.clone(),
                        Value::from(obj([
                            ("class", a.class.as_str().into()),
                            ("v", a.value.as_str().into()),
                        ])),
                    )
                })
                .collect(),
        )
    }
}

impl ToCanonical for Safety {
    fn to_canonical(&self, _form: Form) -> Value {
        obj([
            ("class", self.class.as_str().into()),
            ("reason", self.reason.as_str().into()),
        ])
        .into()
    }
}

// ------------------------------------------------------------------------------ types

impl ToCanonical for StructField {
    fn to_canonical(&self, form: Form) -> Value {
        let mut o = obj([
            ("name", self.name.as_str().into()),
            ("type", self.ty.to_canonical(form)),
            ("attributes", self.attributes.to_canonical(form)),
        ]);
        opt_insert(
            &mut o,
            "start",
            self.start_value
                .as_ref()
                .map(|f| fact(f, form, |l| l.to_canonical(form))),
        );
        if form == Form::Presentation {
            o.insert("comment", self.comment.to_canonical(form));
        }
        o.into()
    }
}

impl ToCanonical for ArrayDim {
    fn to_canonical(&self, _form: Form) -> Value {
        match self {
            Self::Fixed { lo, hi } => {
                obj([("k", "fixed".into()), ("lo", num(*lo)), ("hi", num(*hi))])
            }
            Self::Variable => obj([("k", "variable".into())]),
        }
        .into()
    }
}

impl ToCanonical for Type {
    fn to_canonical(&self, form: Form) -> Value {
        match self {
            Self::Elementary { name, kind, bits } => obj([
                ("k", "elementary".into()),
                ("name", name.as_str().into()),
                ("kind", kind.as_str().into()),
                ("bits", fact(bits, form, |b| num(*b))),
            ]),
            Self::Struct { fields } => obj([
                ("k", "struct".into()),
                (
                    "fields",
                    Value::Array(fields.iter().map(|f| f.to_canonical(form)).collect()),
                ),
            ]),
            Self::Array { dims, elem } => obj([
                ("k", "array".into()),
                (
                    "dims",
                    Value::Array(dims.iter().map(|d| d.to_canonical(form)).collect()),
                ),
                ("elem", elem.to_canonical(form)),
            ]),
            Self::UserType { sik } => obj([("k", "user".into()), ("sik", sik.as_str().into())]),
            Self::FbInstance { fb } => obj([("k", "fb".into()), ("sik", fb.as_str().into())]),
            Self::SysInstance {
                catalogue_id,
                version,
                members,
                member_list_incomplete,
            } => obj([
                ("k", "sys".into()),
                ("id", catalogue_id.as_str().into()),
                ("version", fact(version, form, |v| v.as_str().into())),
                (
                    "members",
                    Value::Array(
                        members
                            .iter()
                            .map(|m| {
                                obj([
                                    ("name", m.name.as_str().into()),
                                    ("dir", m.dir.as_str().into()),
                                    ("type", m.ty.to_canonical(form)),
                                ])
                                .into()
                            })
                            .collect(),
                    ),
                ),
                ("incomplete", (*member_list_incomplete).into()),
            ]),
            Self::Pointer { kind } => {
                obj([("k", "pointer".into()), ("kind", kind.as_str().into())])
            }
            Self::Opaque { reason } => {
                obj([("k", "opaque".into()), ("reason", reason.as_str().into())])
            }
        }
        .into()
    }
}

// ------------------------------------------------------------------------------ declarations

impl ToCanonical for HmiExposure {
    fn to_canonical(&self, form: Form) -> Value {
        obj([
            ("readable", fact(&self.readable, form, |b| (*b).into())),
            ("writable", fact(&self.writable, form, |b| (*b).into())),
        ])
        .into()
    }
}

impl ToCanonical for IoBinding {
    fn to_canonical(&self, form: Form) -> Value {
        obj([
            (
                "dir",
                match self.direction {
                    IoDirection::In => "in",
                    IoDirection::Out => "out",
                }
                .into(),
            ),
            ("area", self.area.as_str().into()),
            ("address", self.address.as_str().into()),
            ("is_f_io", fact(&self.is_f_io, form, |b| (*b).into())),
            (
                "f_channel",
                fact(&self.f_channel, form, |s| s.as_str().into()),
            ),
        ])
        .into()
    }
}

impl ToCanonical for Declaration {
    fn to_canonical(&self, form: Form) -> Value {
        let mut o = obj([
            ("name", self.name.as_str().into()),
            ("scope", self.scope.as_str().into()),
            ("type", self.ty.to_canonical(form)),
            ("retentive", fact(&self.retentive, form, |b| (*b).into())),
            ("safety", self.safety.to_canonical(form)),
            ("hmi", self.hmi.to_canonical(form)),
            ("constant", self.constant.into()),
            ("attributes", self.attributes.to_canonical(form)),
        ]);
        opt_insert(
            &mut o,
            "address",
            self.address.as_ref().map(|f| {
                fact(f, form, |a| {
                    obj([
                        ("area", a.area.as_str().into()),
                        ("bit", num(a.bit_offset)),
                        ("width", num(a.bit_width)),
                    ])
                    .into()
                })
            }),
        );
        opt_insert(
            &mut o,
            "start",
            self.start_value
                .as_ref()
                .map(|f| fact(f, form, |l| l.to_canonical(form))),
        );
        opt_insert(
            &mut o,
            "io",
            self.io_binding
                .as_ref()
                .map(|f| fact(f, form, |b| b.to_canonical(form))),
        );
        opt_insert(
            &mut o,
            "alias",
            self.alias_of
                .as_ref()
                .map(|f| fact(f, form, |l| l.to_canonical(form))),
        );
        if form == Form::Presentation {
            o.insert("comment", self.comment.to_canonical(form));
            o.insert("provenance", provenance(&self.provenance));
        }
        o.into()
    }
}

/// A `BTreeMap<String, String>` as an object.
pub(crate) fn string_map(m: &BTreeMap<String, String>) -> Value {
    map(m, |v| v.as_str().into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attr::AttrClass;
    use crate::decl::Scope;
    use lp_canon::to_canonical_string;

    #[test]
    fn number_helper_switches_to_strings_out_of_range() {
        assert_eq!(num(5_u32), Value::Int(Int::new(5).unwrap()));
        assert_eq!(num(Int::MAX), Value::Int(Int::new(Int::MAX).unwrap()));
        assert_eq!(num(Int::MAX + 1), Value::String("9007199254740992".into()));
        assert_eq!(num(u64::MAX), Value::String("18446744073709551615".into()));
    }

    #[test]
    fn set_sorts_and_dedups() {
        let v = set(["b", "a", "b"].map(Value::from));
        assert_eq!(to_canonical_string(&v), r#"["a","b"]"#);
        let v = multiset(["b", "a", "b"].map(Value::from));
        assert_eq!(to_canonical_string(&v), r#"["a","b","b"]"#);
    }

    #[test]
    fn literal_forms() {
        let l = Literal::int(255, Some("Byte")).with_spelling("16#FF");
        assert_eq!(
            to_canonical_string(&l.to_canonical(Form::Semantic)),
            r#"{"k":"int","ty":"Byte","v":"255"}"#
        );
        assert_eq!(
            to_canonical_string(&l.to_canonical(Form::Presentation)),
            r#"{"k":"int","spelling":"16#FF","ty":"Byte","v":"255"}"#
        );
        let r = Literal::real32_from_decimal("0.5", Some("Real")).unwrap();
        assert_eq!(
            to_canonical_string(&r.to_canonical(Form::Semantic)),
            r#"{"bits":"0x3f000000","k":"real32","ty":"Real"}"#
        );
        let d = Literal::duration_ns(500_000_000, Some("Time"));
        assert_eq!(
            to_canonical_string(&d.to_canonical(Form::Semantic)),
            r#"{"k":"duration","ns":"500000000","ty":"Time"}"#
        );
    }

    #[test]
    fn attributes_filtered_by_class() {
        let mut a = Attributes::new();
        a.insert("HeaderVersion", "0.1", AttrClass::Presentation);
        a.insert("SetENOAutomatically", "false", AttrClass::Semantic);
        a.insert("Brand_New", "x", AttrClass::Unknown);
        assert_eq!(
            to_canonical_string(&a.to_canonical(Form::Semantic)),
            r#"{"Brand_New":{"class":"unknown","v":"x"},"SetENOAutomatically":{"class":"semantic","v":"false"}}"#
        );
        assert_eq!(a.to_canonical(Form::Presentation).as_object_len(), 3);
        assert!(AttrClass::Unknown.is_hashed() && !AttrClass::Presentation.is_hashed());
    }

    #[test]
    fn declaration_unknowns_are_explicit() {
        let d = Declaration::new("x", Scope::Static, Type::elementary("Bool"));
        assert_eq!(
            to_canonical_string(&d.to_canonical(Form::Semantic)),
            concat!(
                r#"{"attributes":{},"constant":false,"hmi":{"readable":{"unknown":"not-recorded"},"#,
                r#""writable":{"unknown":"not-recorded"}},"name":"x","retentive":{"unknown":"not-recorded"},"#,
                r#""safety":{"class":"unknown","reason":"not-recorded"},"scope":"static","#,
                r#""type":{"bits":{"unknown":"not-recorded"},"k":"elementary","kind":"bool","name":"Bool"}}"#
            )
        );
    }

    trait ObjLen {
        fn as_object_len(&self) -> usize;
    }
    impl ObjLen for Value {
        fn as_object_len(&self) -> usize {
            match self {
                Value::Object(o) => o.len(),
                _ => 0,
            }
        }
    }
}
