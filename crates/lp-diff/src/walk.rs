//! Localising the difference between two normalised op values (`ANALYSIS_SPEC.md` §f.3
//! Level 3 step 2, FR-033) and rendering values as text.
//!
//! A simplified GumTree-style walk (`DESIGN_NOTES.md` DF-07): both values are walked top-down;
//! equal subtrees are skipped; commutative operand lists are compared as multisets (unmatched
//! operands paired in canonical order); leaves give an [`Edit`] with a category (§f.5):
//! a literal → `parameter` (`timer-preset` at a timer's preset pin); an operand location, pin
//! or instance → `wiring`; a callee → `call-target`; an operator, op kind or tree shape →
//! `logic`.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use lp_canon::{Object, Value, to_canonical_bytes};

use crate::change::{Category, Edit};

/// Context of a walk position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ctx {
    /// Inside an expression.
    Expr,
    /// At a timer preset pin: literal changes are `timer-preset`.
    Preset,
}

fn kind(v: &Value) -> Option<&str> {
    match v {
        Value::Object(o) => match o.get("k") {
            Some(Value::String(s)) => Some(s.as_str()),
            _ => None,
        },
        _ => None,
    }
}

fn is_loc(v: &Value) -> bool {
    matches!(v, Value::Object(o) if o.get("root").is_some() && o.get("sel").is_some())
}

fn is_leaf_expr(v: &Value) -> bool {
    matches!(kind(v), Some("const" | "read"))
}

/// Collects edits between two normalised op values. `presets` are the input pins of the op
/// that are timer presets (`PT`/`PRE` of a timed catalogue entry).
pub fn op_edits(old: &Value, new: &Value, presets: &BTreeSet<String>) -> Vec<Edit> {
    let mut out = Vec::new();
    let (Value::Object(a), Value::Object(b)) = (old, new) else {
        push(&mut out, "", Category::Logic, Some(old), Some(new));
        return out;
    };
    if a.get("k") != b.get("k") {
        push(&mut out, "kind", Category::Logic, Some(old), Some(new));
        return out;
    }
    let keys: BTreeSet<&str> = a.iter().chain(b.iter()).map(|(k, _)| k).collect();
    for key in keys {
        let (x, y) = (a.get(key), b.get(key));
        if x == y {
            continue;
        }
        match key {
            "callee" => push(&mut out, key, Category::CallTarget, x, y),
            "target" | "mem" | "out" | "instance" | "state"
                if x.is_some_and(is_loc) || y.is_some_and(is_loc) =>
            {
                // A location written, or the instance: an operand changed.
                push(&mut out, key, Category::Wiring, x, y);
            }
            "in" | "inout" | "out" => pins(&mut out, key, x, y, presets),
            "reads" | "writes" => push(&mut out, key, Category::Wiring, x, y),
            "widening" => {}
            "id" | "dominance" | "edge" | "negate" | "label" | "labels" | "zone" | "reason"
            | "content" | "version" | "name" => push(&mut out, key, Category::Logic, x, y),
            _ => match (x, y) {
                (Some(p), Some(q)) => expr(&mut out, key, p, q, Ctx::Expr),
                _ => push(&mut out, key, Category::Logic, x, y),
            },
        }
    }
    if out.is_empty() && a.get("widening") != b.get("widening") {
        push(
            &mut out,
            "widening",
            Category::Logic,
            a.get("widening"),
            b.get("widening"),
        );
    }
    out
}

fn pins(
    out: &mut Vec<Edit>,
    key: &str,
    x: Option<&Value>,
    y: Option<&Value>,
    presets: &BTreeSet<String>,
) {
    let empty = Object::new();
    let a = match x {
        Some(Value::Object(o)) => o,
        _ => &empty,
    };
    let b = match y {
        Some(Value::Object(o)) => o,
        _ => &empty,
    };
    let names: BTreeSet<&str> = a.iter().chain(b.iter()).map(|(k, _)| k).collect();
    for n in names {
        let (p, q) = (a.get(n), b.get(n));
        if p == q {
            continue;
        }
        let at = format!("{key}.{n}");
        match (p, q) {
            (Some(p), Some(q)) if is_loc(p) || is_loc(q) => {
                push(out, &at, Category::Wiring, Some(p), Some(q));
            }
            (Some(p), Some(q)) => {
                let ctx = if presets.contains(n) {
                    Ctx::Preset
                } else {
                    Ctx::Expr
                };
                expr(out, &at, p, q, ctx);
            }
            _ => push(out, &at, Category::Wiring, p, q),
        }
    }
}

fn expr(out: &mut Vec<Edit>, at: &str, a: &Value, b: &Value, ctx: Ctx) {
    if a == b {
        return;
    }
    let (ka, kb) = (kind(a), kind(b));
    if ka != kb {
        let cat = if is_leaf_expr(a) && is_leaf_expr(b) {
            Category::Wiring
        } else {
            Category::Logic
        };
        push(out, at, cat, Some(a), Some(b));
        return;
    }
    let (Value::Object(x), Value::Object(y)) = (a, b) else {
        push(out, at, Category::Logic, Some(a), Some(b));
        return;
    };
    match ka {
        Some("const") => {
            let cat = if ctx == Ctx::Preset {
                Category::TimerPreset
            } else {
                Category::Parameter
            };
            push(out, at, cat, Some(a), Some(b));
        }
        Some("read" | "result") => push(out, at, Category::Wiring, Some(a), Some(b)),
        _ => {
            if x.get("op") != y.get("op") || x.get("id") != y.get("id") {
                push(out, at, Category::Logic, Some(a), Some(b));
                return;
            }
            let keys: BTreeSet<&str> = x.iter().chain(y.iter()).map(|(k, _)| k).collect();
            for key in keys {
                let (p, q) = (x.get(key), y.get(key));
                if p == q {
                    continue;
                }
                let sub = format!("{at}.{key}");
                match (p, q) {
                    (Some(Value::Array(p)), Some(Value::Array(q))) => {
                        let commutative = matches!(ka, Some("nary" | "opaque"));
                        list(out, &sub, p, q, ctx, commutative);
                    }
                    (Some(p), Some(q)) => expr(out, &sub, p, q, ctx),
                    _ => push(out, &sub, Category::Logic, p, q),
                }
            }
        }
    }
}

fn list(out: &mut Vec<Edit>, at: &str, a: &[Value], b: &[Value], ctx: Ctx, commutative: bool) {
    if a.len() != b.len() {
        push(
            out,
            at,
            Category::Logic,
            Some(&Value::Array(a.to_vec())),
            Some(&Value::Array(b.to_vec())),
        );
        return;
    }
    if !commutative {
        for (i, (p, q)) in a.iter().zip(b).enumerate() {
            expr(out, &format!("{at}[{i}]"), p, q, ctx);
        }
        return;
    }
    // Multiset difference; unmatched operands are paired in canonical order.
    let mut rest_b: Vec<&Value> = b.iter().collect();
    let mut rest_a: Vec<&Value> = Vec::new();
    for p in a {
        if let Some(i) = rest_b.iter().position(|q| *q == p) {
            rest_b.remove(i);
        } else {
            rest_a.push(p);
        }
    }
    rest_a.sort_by_cached_key(|v| to_canonical_bytes(v));
    rest_b.sort_by_cached_key(|v| to_canonical_bytes(v));
    for (p, q) in rest_a.into_iter().zip(rest_b) {
        expr(out, at, p, q, ctx);
    }
}

fn push(out: &mut Vec<Edit>, at: &str, category: Category, a: Option<&Value>, b: Option<&Value>) {
    out.push(Edit {
        at: at.to_owned(),
        category,
        old: a.map(render),
        new: b.map(render),
    });
}

/// Display form of a SIK: the unit, tag or type name (escapes decoded).
pub fn sik_name(sik: &str) -> String {
    let tail = sik.rsplit('/').next().unwrap_or(sik);
    let name = tail.split_once(':').map_or(tail, |(_, n)| n);
    let name = name.strip_prefix("::").unwrap_or(name).replace("::", ".");
    decode(&name)
}

fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(v) = s
                .get(i + 1..i + 3)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_owned())
}

fn s<'a>(o: &'a Object, k: &str) -> &'a str {
    match o.get(k) {
        Some(Value::String(s)) => s,
        _ => "?",
    }
}

fn render_loc(o: &Object) -> String {
    let mut out = match o.get("root") {
        Some(Value::Object(r)) => match s(r, "k") {
            "decl" | "db" => format!("\"{}\"", sik_name(s(r, "sik"))),
            "inst-type" => format!("InstT(\"{}\")", sik_name(s(r, "sik"))),
            "local" => format!("#{}", s(r, "name")),
            "inst" => match r.get("path") {
                Some(Value::Array(p)) => p.iter().map(render).collect::<Vec<_>>().join("."),
                _ => "inst".to_owned(),
            },
            "abs" => format!(
                "%{}@{}",
                s(r, "area"),
                render(r.get("bit").unwrap_or(&Value::Null))
            ),
            "pseudo" => format!("<{}:{}>", s(r, "kind"), s(r, "key")),
            other => other.to_owned(),
        },
        _ => "?".to_owned(),
    };
    if let Some(Value::Array(sel)) = o.get("sel") {
        for x in sel {
            if let Value::Object(x) = x {
                match s(x, "k") {
                    "field" => {
                        out.push('.');
                        out.push_str(s(x, "name"));
                    }
                    "elem" => {
                        let idx = match x.get("idx") {
                            Some(Value::Array(v)) => {
                                v.iter().map(render).collect::<Vec<_>>().join(",")
                            }
                            _ => String::new(),
                        };
                        let _ = write!(out, "[{idx}]");
                    }
                    "any-elem" => out.push_str("[*]"),
                    "bit" => drop(write!(
                        out,
                        ".%X{}",
                        render(x.get("n").unwrap_or(&Value::Null))
                    )),
                    _ => out.push_str(".*"),
                }
            }
        }
    }
    out
}

fn render_lit(o: &Object) -> String {
    match s(o, "k") {
        "bool" => match o.get("v") {
            Some(Value::Bool(true)) => "TRUE".to_owned(),
            _ => "FALSE".to_owned(),
        },
        "int" => s(o, "v").to_owned(),
        "duration" => {
            let ns = s(o, "ns");
            match ns.parse::<i128>() {
                Ok(n) if n % 1_000_000 == 0 => format!("T#{}ms", n / 1_000_000),
                Ok(n) => format!("T#{n}ns"),
                Err(_) => format!("T#{ns}ns"),
            }
        }
        "string" => format!("'{}'", s(o, "v")),
        "real32" | "real64" => format!("REAL({})", s(o, "bits")),
        "raw" => s(o, "text").to_owned(),
        other => other.to_owned(),
    }
}

fn join(v: Option<&Value>, sep: &str) -> String {
    match v {
        Some(Value::Array(a)) => a.iter().map(render).collect::<Vec<_>>().join(sep),
        _ => String::new(),
    }
}

fn pin_list(v: Option<&Value>, arrow: &str) -> Vec<String> {
    match v {
        Some(Value::Object(o)) => o
            .iter()
            .map(|(k, v)| format!("{k}{arrow}{}", render(v)))
            .collect(),
        _ => Vec::new(),
    }
}

fn r(o: &Object, k: &str) -> String {
    o.get(k).map_or_else(|| "?".to_owned(), render)
}

fn is_true_guard(o: &Object) -> bool {
    matches!(o.get("guard"), Some(Value::Object(g)) if s(g, "k") == "const"
        && matches!(g.get("lit"), Some(Value::Object(l)) if s(l, "k") == "bool" && l.get("v") == Some(&Value::Bool(true))))
}

/// Renders a normalised value (op, expression, location, literal) as short text.
#[allow(clippy::too_many_lines, reason = "one arm per value shape")]
pub fn render(v: &Value) -> String {
    match v {
        Value::Null => "null".to_owned(),
        Value::Bool(b) => b.to_string(),
        Value::Int(i) => i.get().to_string(),
        Value::String(s) => s.clone(),
        Value::Array(a) => format!("[{}]", a.iter().map(render).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => {
            if is_loc(v) {
                return render_loc(o);
            }
            if o.get("lit").is_none() && o.get("v").is_some() && o.get("src").is_some() {
                return r(o, "v");
            }
            let text = match s(o, "k") {
                "const" => match o.get("lit") {
                    Some(Value::Object(l)) => render_lit(l),
                    _ => "?".to_owned(),
                },
                "bool" | "int" | "duration" | "string" | "real32" | "real64" | "raw" => {
                    render_lit(o)
                }
                "read" => r(o, "loc"),
                "unary" => match s(o, "op") {
                    "not" => format!("NOT {}", r(o, "arg")),
                    _ => format!("-{}", r(o, "arg")),
                },
                "binary" | "cmp" => format!(
                    "({} {} {})",
                    r(o, "l"),
                    s(o, "op").to_uppercase(),
                    r(o, "r")
                ),
                "nary" => format!(
                    "({})",
                    join(o.get("args"), &format!(" {} ", s(o, "op").to_uppercase()))
                ),
                "ite" => format!("(IF {} THEN {} ELSE {})", r(o, "c"), r(o, "t"), r(o, "e")),
                "call" if o.get("callee").is_none() => {
                    format!("{}({})", s(o, "id"), join(o.get("args"), ", "))
                }
                "opaque" if o.get("inputs").is_some() => {
                    format!(
                        "opaque[{}]({})",
                        s(o, "reason"),
                        join(o.get("inputs"), ", ")
                    )
                }
                "result" => format!("result.{}", s(o, "pin")),
                "not-supplied" => "(not supplied)".to_owned(),
                "unit" => format!("\"{}\"", sik_name(s(o, "sik"))),
                "unresolved" => format!("{} (unresolved)", s(o, "name")),
                "assign" => format!("{} := {}", r(o, "target"), r(o, "value")),
                "set-reset" => format!(
                    "{}: SET {} RESET {} (dominance {})",
                    r(o, "target"),
                    r(o, "set"),
                    r(o, "reset"),
                    s(o, "dominance")
                ),
                "edge" => {
                    let mut t = format!(
                        "{} edge of {} (memory {})",
                        s(o, "edge"),
                        r(o, "input"),
                        r(o, "mem")
                    );
                    if o.get("out").is_some() {
                        let _ = write!(t, " => {}", r(o, "out"));
                    }
                    t
                }
                "stateful" => {
                    let mut pins = pin_list(o.get("in"), " := ");
                    pins.extend(pin_list(o.get("out"), " => "));
                    format!("{}: {}({})", r(o, "instance"), s(o, "id"), pins.join(", "))
                }
                "jump" => format!(
                    "JMP {} IF {}{}",
                    s(o, "label"),
                    if o.get("negate") == Some(&Value::Bool(true)) {
                        "NOT "
                    } else {
                        ""
                    },
                    r(o, "cond")
                ),
                "jump-list" => format!(
                    "JMP_LIST {} [{}]",
                    r(o, "index"),
                    join(o.get("labels"), ", ")
                ),
                "return" => format!("RETURN IF {}", r(o, "cond")),
                "zone-begin" | "zone-end" => {
                    format!("{} {} IF {}", s(o, "k"), s(o, "zone"), r(o, "cond"))
                }
                "label" => format!("{}:", s(o, "name")),
                "opaque" => format!("opaque op ({})", s(o, "reason")),
                _ => {
                    if o.get("callee").is_some() {
                        let mut pins = pin_list(o.get("in"), " := ");
                        pins.extend(pin_list(o.get("inout"), " <=> "));
                        pins.extend(pin_list(o.get("out"), " => "));
                        let inst = o
                            .get("instance")
                            .map(|i| format!("{} ", render(i)))
                            .unwrap_or_default();
                        format!("CALL {inst}{}({})", r(o, "callee"), pins.join(", "))
                    } else {
                        let inner: Vec<String> = o
                            .iter()
                            .map(|(k, v)| format!("{k}={}", render(v)))
                            .collect();
                        format!("{{{}}}", inner.join(", "))
                    }
                }
            };
            if o.get("guard").is_some() && !is_true_guard(o) {
                format!("IF {} THEN {text}", r(o, "guard"))
            } else {
                text
            }
        }
    }
}
