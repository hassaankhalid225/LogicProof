//! Automatic operators of `holdout2` (`EVALUATION_PLAN` §5.3), applied per labelled element:
//! MO-01 negation, MO-02 operand swap, MO-03 drop/insert an AND term, MO-04 comparison,
//! MO-05 literal, MO-06 timer preset / kind, MO-07 set/reset, MO-08 HMI bypass.
//! Every variant is a behaviour change of the element, so the truth rule is `Truth::Beh`.

use super::{El, Hand, Kind, Machine, Truth, chunk_text, hand};
use crate::model::{Coil, Expr, NetBody, Opd, Scope, Timer, g, l};
use crate::rng::Rng;

fn word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

const KEYWORDS: &[&str] = &[
    "IF", "THEN", "ELSE", "ELSIF", "END_IF", "AND", "OR", "XOR", "NOT", "MOD", "TRUE", "FALSE",
];

/// Operand spans of `s[a..b]`. Siemens SCL: `"x".y`, `#x.y`. Rockwell ST: identifiers with
/// `.member` / `:` parts, no keywords, no calls, no numbers.
fn operands(s: &str, a: usize, b: usize, rockwell: bool) -> Vec<(usize, usize)> {
    let by = s.as_bytes();
    let mut out = Vec::new();
    let mut i = a;
    while i < b {
        let c = by[i];
        if !rockwell && c == b'"' {
            let mut j = i + 1;
            while j < b && by[j] != b'"' {
                j += 1;
            }
            j += 1;
            while j + 1 < b && by[j] == b'.' && (word(by[j + 1]) || by[j + 1] == b'"') {
                j += 1;
                if by[j] == b'"' {
                    j += 1;
                    while j < b && by[j] != b'"' {
                        j += 1;
                    }
                    j += 1;
                } else {
                    while j < b && word(by[j]) {
                        j += 1;
                    }
                }
            }
            out.push((i, j.min(b)));
            i = j;
        } else if !rockwell && c == b'#' {
            let mut j = i + 1;
            while j < b && (word(by[j]) || (by[j] == b'.' && j + 1 < b && word(by[j + 1]))) {
                j += 1;
            }
            out.push((i, j));
            i = j;
        } else if rockwell && (c.is_ascii_alphabetic() || c == b'_') && (i == 0 || !word(by[i - 1]))
        {
            let mut j = i + 1;
            while j < b
                && (word(by[j])
                    || ((by[j] == b'.' || by[j] == b':') && j + 1 < b && word(by[j + 1])))
            {
                j += 1;
            }
            let w = &s[i..j];
            let mut k = j;
            while k < b && by[k] == b' ' {
                k += 1;
            }
            let call = k < b && by[k] == b'(';
            if !KEYWORDS.contains(&w) && !call {
                out.push((i, j));
            }
            i = j;
        } else if c.is_ascii_digit() {
            let mut j = i;
            while j < b && (word(by[j]) || by[j] == b'#' || by[j] == b'.') {
                j += 1;
            }
            i = j;
        } else if (c == b'T' || c == b't') && i + 1 < b && by[i + 1] == b'#' {
            let mut j = i + 2;
            while j < b && word(by[j]) {
                j += 1;
            }
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

/// Expression span of a statement chunk: the IF condition, or the right-hand side of the
/// first `:=` up to `;`, `,` or a closing `)` at depth 0.
fn expr_span(s: &str) -> Option<(usize, usize)> {
    let t = s.trim_start();
    let off = s.len() - t.len();
    if t.starts_with("IF ") {
        let a = off + 3;
        let b = s.find(" THEN")?;
        return Some((a, b));
    }
    let p = s.find(":=")? + 2;
    let by = s.as_bytes();
    let mut a = p;
    while a < by.len() && by[a] == b' ' {
        a += 1;
    }
    let mut depth = 0i32;
    let mut q = false;
    for (i, &c) in by.iter().enumerate().skip(a) {
        match c {
            b'"' => q = !q,
            b'(' if !q => depth += 1,
            b')' if !q => {
                if depth == 0 {
                    return Some((a, i));
                }
                depth -= 1;
            }
            b';' | b',' if !q && depth == 0 => return Some((a, i)),
            _ => {}
        }
    }
    None
}

fn splice(s: &str, a: usize, b: usize, new: &str) -> String {
    format!("{}{new}{}", &s[..a], &s[b..])
}

/// Change of a number: doubled (or 1 for 0).
fn bump(n: u64) -> u64 {
    if n == 0 { 1 } else { n * 2 }
}

fn text_ops(m: &Machine, e: &El, s: &str) -> Vec<Hand> {
    let rock = e.kind == Kind::St;
    let mut out = Vec::new();
    let mut add = |op: &'static str, variant: &'static str, new: String, desc: String| {
        out.push(hand(
            op,
            variant,
            &e.id,
            &desc,
            Truth::Beh,
            vec![super::Edit::ChunkSet(e.id.clone(), new)],
            "",
        ));
    };
    let Some((a, b)) = expr_span(s) else {
        return out;
    };
    let opds = operands(s, a, b, rock);
    let pool: Vec<&str> = e.pool.map(|p| m.pool(p).to_vec()).unwrap_or_default();
    let mut rng = Rng::new(super::SEED2, &format!("{}/{}/text", m.id, e.id));
    for op in &e.ops {
        match *op {
            "01" => {
                for (i, (x, _)) in opds.iter().enumerate() {
                    if s[..*x].ends_with("NOT ") {
                        let new = splice(s, x - 4, *x, "");
                        add(
                            "MO-01",
                            "b",
                            new,
                            format!("remove NOT before operand {}", i + 1),
                        );
                    } else {
                        let new = splice(s, *x, *x, "NOT ");
                        add(
                            "MO-01",
                            "a",
                            new,
                            format!("negate operand {} (`{}`)", i + 1, &s[*x..opds[i].1]),
                        );
                    }
                }
            }
            "02" => {
                for (x, y) in &opds {
                    let cur = &s[*x..*y];
                    let alts: Vec<&&str> = pool
                        .iter()
                        .filter(|p| **p != cur && !s.contains(**p))
                        .collect();
                    if alts.is_empty() {
                        continue;
                    }
                    let alt = alts[rng.below(alts.len())];
                    add(
                        "MO-02",
                        "a",
                        splice(s, *x, *y, alt),
                        format!("operand `{cur}` replaced by `{alt}`"),
                    );
                }
            }
            "03" => {
                // Drop an ` AND <operand>` term.
                for (x, y) in &opds {
                    let pre = if s[..*x].ends_with(" AND NOT ") {
                        9
                    } else if s[..*x].ends_with(" AND ") {
                        5
                    } else {
                        continue;
                    };
                    let new = splice(s, x - pre, *y, "");
                    add(
                        "MO-03",
                        "a",
                        new,
                        format!("remove AND term `{}`", &s[x - pre + 1..*y]),
                    );
                }
                // Insert an AND term.
                let alts: Vec<&&str> = pool.iter().filter(|p| !s.contains(**p)).collect();
                if !alts.is_empty() {
                    let alt = alts[rng.below(alts.len())];
                    let new = splice(s, a, b, &format!("{alt} AND ({})", &s[a..b]));
                    add("MO-03", "b", new, format!("insert AND term `{alt}`"));
                }
            }
            "04" => {
                let sub = &s[a..b];
                let cands = [
                    (">=", ">"),
                    ("<=", "<"),
                    ("<>", "="),
                    (">", ">="),
                    ("<", "<="),
                ];
                if let Some((p, (o, n))) = cands
                    .iter()
                    .filter_map(|(o, n)| sub.find(o).map(|p| (p, (*o, *n))))
                    .min_by_key(|(p, (o, _))| (*p, usize::MAX - o.len()))
                {
                    let new = splice(s, a + p, a + p + o.len(), n);
                    add("MO-04", "a", new, format!("comparison `{o}` -> `{n}`"));
                }
            }
            "05" => {
                let by = s.as_bytes();
                let mut i = 0;
                while i < by.len() {
                    if by[i].is_ascii_digit()
                        && (i == 0
                            || !(word(by[i - 1])
                                || by[i - 1] == b'#'
                                || by[i - 1] == b'.'
                                || by[i - 1] == b'%'))
                    {
                        let mut j = i;
                        while j < by.len() && by[j].is_ascii_digit() {
                            j += 1;
                        }
                        if j < by.len() && (word(by[j]) || by[j] == b'#' || by[j] == b'.') {
                            i = j;
                            continue;
                        }
                        let n: u64 = s[i..j].parse().expect("number");
                        let new = splice(s, i, j, &bump(n).to_string());
                        add("MO-05", "a", new, format!("literal {n} -> {}", bump(n)));
                    }
                    i += 1;
                    while i < by.len() && by[i - 1].is_ascii_digit() && by[i].is_ascii_digit() {
                        i += 1;
                    }
                }
            }
            "06" => {
                if let Some(p) = s.find("T#") {
                    let by = s.as_bytes();
                    let mut j = p + 2;
                    while j < by.len() && by[j].is_ascii_digit() {
                        j += 1;
                    }
                    let mut k = j;
                    while k < by.len() && word(by[k]) {
                        k += 1;
                    }
                    let n: u64 = s[p + 2..j].parse().expect("time value");
                    let new = splice(s, p + 2, j, &bump(n).to_string());
                    add(
                        "MO-06",
                        "a",
                        new,
                        format!("timer preset {} -> T#{}{}", &s[p..k], bump(n), &s[j..k]),
                    );
                }
            }
            "08" => {
                let new = splice(s, a, b, &format!("({}) OR {}", &s[a..b], m.bypass));
                add(
                    "MO-08",
                    "a",
                    new,
                    format!("bypass `OR {}` (HMI-writable)", m.bypass),
                );
            }
            _ => {}
        }
    }
    out
}

// ------------------------------------------------------------------ RLL

#[derive(Debug)]
struct Ins {
    name: String,
    start: usize,
    end: usize,
    /// (start, end) of each argument.
    args: Vec<(usize, usize)>,
    depth: usize,
}

fn rll(s: &str) -> Vec<Ins> {
    let by = s.as_bytes();
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut i = 0;
    while i < by.len() {
        let c = by[i];
        if c == b'[' {
            depth += 1;
            i += 1;
        } else if c == b']' {
            depth = depth.saturating_sub(1);
            i += 1;
        } else if c.is_ascii_alphabetic() {
            let st = i;
            while i < by.len() && word(by[i]) {
                i += 1;
            }
            let name = s[st..i].to_owned();
            assert!(i < by.len() && by[i] == b'(', "rung syntax at {st}: {s}");
            let mut args = Vec::new();
            let mut a = i + 1;
            let mut pd = 0i32;
            let mut j = i + 1;
            while j < by.len() {
                match by[j] {
                    b'(' | b'[' => pd += 1,
                    b')' if pd == 0 => break,
                    b')' | b']' => pd -= 1,
                    b',' if pd == 0 => {
                        args.push((a, j));
                        a = j + 1;
                    }
                    _ => {}
                }
                j += 1;
            }
            args.push((a, j));
            out.push(Ins {
                name,
                start: st,
                end: j + 1,
                args,
                depth,
            });
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}

const CONDS: &[&str] = &[
    "XIC", "XIO", "GRT", "GEQ", "LES", "LEQ", "EQU", "NEQ", "ONS",
];

fn rll_ops(m: &Machine, e: &El, s: &str) -> Vec<Hand> {
    let mut out = Vec::new();
    let mut add = |op: &'static str, variant: &'static str, new: String, desc: String| {
        out.push(hand(
            op,
            variant,
            &e.id,
            &desc,
            Truth::Beh,
            vec![super::Edit::ChunkSet(e.id.clone(), new)],
            "",
        ));
    };
    let ins = rll(s);
    let pool: Vec<&str> = e.pool.map(|p| m.pool(p).to_vec()).unwrap_or_default();
    let mut rng = Rng::new(super::SEED2, &format!("{}/{}/rll", m.id, e.id));
    let contacts: Vec<&Ins> = ins
        .iter()
        .filter(|i| i.name == "XIC" || i.name == "XIO")
        .collect();
    for op in &e.ops {
        match *op {
            "01" => {
                for c in &contacts {
                    let n = if c.name == "XIC" { "XIO" } else { "XIC" };
                    add(
                        "MO-01",
                        "a",
                        splice(s, c.start, c.start + 3, n),
                        format!("{} -> {n} on `{}`", c.name, &s[c.args[0].0..c.args[0].1]),
                    );
                }
            }
            "02" => {
                for c in &contacts {
                    let (x, y) = c.args[0];
                    let cur = &s[x..y];
                    let alts: Vec<&&str> = pool
                        .iter()
                        .filter(|p| **p != cur && !s.contains(&format!("({p})")))
                        .collect();
                    if alts.is_empty() {
                        continue;
                    }
                    let alt = alts[rng.below(alts.len())];
                    add(
                        "MO-02",
                        "a",
                        splice(s, x, y, alt),
                        format!("operand `{cur}` replaced by `{alt}`"),
                    );
                }
            }
            "03" => {
                let top: Vec<&&Ins> = contacts.iter().filter(|c| c.depth == 0).collect();
                let conds0 = ins
                    .iter()
                    .filter(|i| i.depth == 0 && CONDS.contains(&i.name.as_str()))
                    .count();
                if conds0 >= 2 {
                    for c in &top {
                        add(
                            "MO-03",
                            "a",
                            splice(s, c.start, c.end, ""),
                            format!("remove series contact `{}`", &s[c.start..c.end]),
                        );
                    }
                }
                let alts: Vec<&&str> = pool
                    .iter()
                    .filter(|p| !s.contains(&format!("({p})")))
                    .collect();
                if !alts.is_empty() {
                    let alt = alts[rng.below(alts.len())];
                    add(
                        "MO-03",
                        "b",
                        format!("XIC({alt}){s}"),
                        format!("insert series contact XIC({alt})"),
                    );
                }
            }
            "04" => {
                for c in &ins {
                    let n = match c.name.as_str() {
                        "GRT" => "GEQ",
                        "GEQ" => "GRT",
                        "LES" => "LEQ",
                        "LEQ" => "LES",
                        "EQU" => "NEQ",
                        "NEQ" => "EQU",
                        _ => continue,
                    };
                    add(
                        "MO-04",
                        "a",
                        splice(s, c.start, c.start + 3, n),
                        format!("{} -> {n}", c.name),
                    );
                }
            }
            "05" => {
                for c in &ins {
                    for (x, y) in &c.args {
                        let a = s[*x..*y].trim();
                        if let Ok(n) = a.parse::<u64>() {
                            add(
                                "MO-05",
                                "a",
                                splice(s, *x, *y, &bump(n).to_string()),
                                format!("{} literal {n} -> {}", c.name, bump(n)),
                            );
                        }
                    }
                }
            }
            "07" => {
                for c in &ins {
                    let (n, v) = match c.name.as_str() {
                        "OTL" => ("OTU", "a"),
                        "OTU" => ("OTL", "a"),
                        "OTE" => ("OTL", "b"),
                        _ => continue,
                    };
                    add(
                        "MO-07",
                        v,
                        splice(s, c.start, c.start + 3, n),
                        format!("{} -> {n}", c.name),
                    );
                }
            }
            "08" => {
                if let Some(c) = ins
                    .iter()
                    .find(|i| i.depth == 0 && CONDS.contains(&i.name.as_str()))
                {
                    let t = &s[c.start..c.end];
                    let new = splice(s, c.start, c.end, &format!("[{t} ,XIC({}) ]", m.bypass));
                    add(
                        "MO-08",
                        "a",
                        new,
                        format!("bypass branch around `{t}` with XIC({})", m.bypass),
                    );
                }
            }
            _ => {}
        }
    }
    out
}

// ------------------------------------------------------------------ SimaticML model

/// Model operand from `g:path` / `l:path` / `gi:path` (Int).
pub(crate) fn mo(s: &str) -> Opd {
    if let Some(p) = s.strip_prefix("gi:") {
        crate::model::gt(p, "Int")
    } else if let Some(p) = s.strip_prefix("g:") {
        g(p)
    } else if let Some(p) = s.strip_prefix("l:") {
        l(p)
    } else {
        panic!("model operand {s}")
    }
}

fn leaf_paths(e: &Expr, at: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
    match e {
        Expr::Leaf(..) => out.push(at.clone()),
        Expr::And(v) | Expr::Or(v) => {
            for (i, c) in v.iter().enumerate() {
                at.push(i);
                leaf_paths(c, at, out);
                at.pop();
            }
        }
        Expr::Not(c) => {
            at.push(0);
            leaf_paths(c, at, out);
            at.pop();
        }
        Expr::Cmp(..) => {}
    }
}

fn at_mut<'a>(e: &'a mut Expr, p: &[usize]) -> &'a mut Expr {
    match p.split_first() {
        None => e,
        Some((i, rest)) => match e {
            Expr::And(v) | Expr::Or(v) => at_mut(&mut v[*i], rest),
            Expr::Not(c) => at_mut(c, rest),
            _ => panic!("bad path"),
        },
    }
}

fn opd_name(o: &Opd) -> String {
    o.scl()
}

fn expr_of(b: &mut NetBody) -> Option<&mut Expr> {
    match b {
        NetBody::Logic { expr, .. } => Some(expr),
        NetBody::Timer { input, .. } => Some(input),
        NetBody::Call { en, .. } => en.as_mut(),
    }
}

fn cmp_paths(e: &Expr, at: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
    match e {
        Expr::Cmp(..) => out.push(at.clone()),
        Expr::And(v) | Expr::Or(v) => {
            for (i, c) in v.iter().enumerate() {
                at.push(i);
                cmp_paths(c, at, out);
                at.pop();
            }
        }
        Expr::Not(c) => {
            at.push(0);
            cmp_paths(c, at, out);
            at.pop();
        }
        Expr::Leaf(..) => {}
    }
}

fn flg_ops(m: &Machine, e: &El) -> Vec<Hand> {
    let net = m.net(&e.id);
    let mut out = Vec::new();
    let mut add = |op: &'static str, variant: &'static str, n: crate::model::Net, desc: String| {
        out.push(hand(
            op,
            variant,
            &e.id,
            &desc,
            Truth::Beh,
            vec![super::Edit::Net(e.id.clone(), n)],
            "",
        ));
    };
    let pool: Vec<Opd> = e
        .pool
        .map(|p| m.pool(p).iter().map(|s| mo(s)).collect())
        .unwrap_or_default();
    let mut rng = Rng::new(super::SEED2, &format!("{}/{}/flg", m.id, e.id));
    let mut probe = net.clone();
    let Some(expr) = expr_of(&mut probe.body).cloned() else {
        return out;
    };
    let mut leaves = Vec::new();
    leaf_paths(&expr, &mut Vec::new(), &mut leaves);
    let mut used = Vec::new();
    expr.operands(&mut used);
    for op in &e.ops {
        match *op {
            "01" => {
                for p in &leaves {
                    let mut n = net.clone();
                    let x = at_mut(expr_of(&mut n.body).expect("expr"), p);
                    let name = if let Expr::Leaf(o, neg) = x {
                        *neg = !*neg;
                        opd_name(o)
                    } else {
                        unreachable!()
                    };
                    add("MO-01", "a", n, format!("flip negation of `{name}`"));
                }
            }
            "02" => {
                for p in &leaves {
                    let alts: Vec<&Opd> = pool.iter().filter(|o| !used.contains(o)).collect();
                    if alts.is_empty() {
                        continue;
                    }
                    let alt = alts[rng.below(alts.len())].clone();
                    let mut n = net.clone();
                    let x = at_mut(expr_of(&mut n.body).expect("expr"), p);
                    let old = if let Expr::Leaf(o, _) = x {
                        let old = opd_name(o);
                        *o = alt.clone();
                        old
                    } else {
                        unreachable!()
                    };
                    add(
                        "MO-02",
                        "a",
                        n,
                        format!("operand `{old}` replaced by `{}`", opd_name(&alt)),
                    );
                }
            }
            "03" => {
                // Drop a term of an AND with at least two terms.
                fn ands(e: &Expr, at: &mut Vec<usize>, out: &mut Vec<(Vec<usize>, usize)>) {
                    match e {
                        Expr::And(v) => {
                            if v.len() >= 2 {
                                for i in 0..v.len() {
                                    out.push((at.clone(), i));
                                }
                            }
                            for (i, c) in v.iter().enumerate() {
                                at.push(i);
                                ands(c, at, out);
                                at.pop();
                            }
                        }
                        Expr::Or(v) => {
                            for (i, c) in v.iter().enumerate() {
                                at.push(i);
                                ands(c, at, out);
                                at.pop();
                            }
                        }
                        Expr::Not(c) => {
                            at.push(0);
                            ands(c, at, out);
                            at.pop();
                        }
                        _ => {}
                    }
                }
                let mut sites = Vec::new();
                ands(&expr, &mut Vec::new(), &mut sites);
                for (p, i) in sites {
                    let mut n = net.clone();
                    let x = at_mut(expr_of(&mut n.body).expect("expr"), &p);
                    let Expr::And(v) = x else { unreachable!() };
                    let gone = v.remove(i);
                    if v.len() == 1 {
                        let only = v.remove(0);
                        *x = only;
                    }
                    let mut ops = Vec::new();
                    gone.operands(&mut ops);
                    let names: Vec<String> = ops.iter().map(opd_name).collect();
                    add(
                        "MO-03",
                        "a",
                        n,
                        format!("remove AND term ({})", names.join(", ")),
                    );
                }
                let alts: Vec<&Opd> = pool.iter().filter(|o| !used.contains(o)).collect();
                if !alts.is_empty() {
                    let alt = alts[rng.below(alts.len())].clone();
                    let mut n = net.clone();
                    let x = expr_of(&mut n.body).expect("expr");
                    let old = x.clone();
                    *x = match old {
                        Expr::And(mut v) => {
                            v.push(crate::model::lf(alt.clone()));
                            Expr::And(v)
                        }
                        other => Expr::And(vec![other, crate::model::lf(alt.clone())]),
                    };
                    add(
                        "MO-03",
                        "b",
                        n,
                        format!("insert series term `{}`", opd_name(&alt)),
                    );
                }
            }
            "04" | "05" => {
                let mut cps = Vec::new();
                cmp_paths(&expr, &mut Vec::new(), &mut cps);
                for p in cps {
                    let mut n = net.clone();
                    let x = at_mut(expr_of(&mut n.body).expect("expr"), &p);
                    let Expr::Cmp(k, _, b) = x else {
                        unreachable!()
                    };
                    let done = if *op == "04" {
                        let old = *k;
                        *k = k.mutated();
                        Some(("MO-04", format!("comparison {old:?} -> {k:?}")))
                    } else if b.scope == Scope::Lit {
                        let v: u64 = b.path[0].parse().expect("int literal");
                        b.path[0] = bump(v).to_string();
                        Some(("MO-05", format!("comparison constant {v} -> {}", bump(v))))
                    } else {
                        None
                    };
                    if let Some((o, d)) = done {
                        add(o, "a", n, d);
                    }
                }
            }
            "06" => {
                if let NetBody::Timer { kind, pt, .. } = &net.body {
                    let mut n = net.clone();
                    if let NetBody::Timer { pt: p2, .. } = &mut n.body {
                        let v = &pt.path[0];
                        let digits: String = v.chars().filter(char::is_ascii_digit).collect();
                        let unit: String = v
                            .trim_start_matches("T#")
                            .chars()
                            .filter(|c| !c.is_ascii_digit())
                            .collect();
                        let num: u64 = digits.parse().expect("time");
                        p2.path[0] = format!("T#{}{unit}", bump(num) * 2);
                    }
                    add(
                        "MO-06",
                        "a",
                        n,
                        format!("timer preset {} -> x4", pt.path[0]),
                    );
                    let mut n2 = net.clone();
                    if let NetBody::Timer { kind: k2, .. } = &mut n2.body {
                        *k2 = if *kind == Timer::Ton {
                            Timer::Tof
                        } else {
                            Timer::Ton
                        };
                    }
                    add("MO-06", "b", n2, format!("timer kind {kind:?} swapped"));
                }
            }
            "07" => {
                if let NetBody::Logic { coils, .. } = &net.body {
                    for (i, c) in coils.iter().enumerate() {
                        let mut n = net.clone();
                        let NetBody::Logic { coils: c2, .. } = &mut n.body else {
                            unreachable!()
                        };
                        let (new, v, d) = match c {
                            Coil::Coil(o) => (Coil::Set(o.clone()), "b", "coil -> set coil"),
                            Coil::Set(o) => (Coil::Reset(o.clone()), "a", "set coil -> reset coil"),
                            Coil::Reset(o) => (Coil::Set(o.clone()), "a", "reset coil -> set coil"),
                        };
                        c2[i] = new;
                        add("MO-07", v, n, d.to_owned());
                    }
                }
            }
            "08" => {
                let mut n = net.clone();
                let x = expr_of(&mut n.body).expect("expr");
                let old = x.clone();
                // Text spelling `"DB".member` is accepted for machines that mix languages.
                let b = if m.bypass.starts_with('"') {
                    g(&m.bypass.replace('"', ""))
                } else {
                    mo(m.bypass)
                };
                *x = Expr::Or(vec![old, crate::model::lf(b)]);
                add(
                    "MO-08",
                    "a",
                    n,
                    format!("bypass OR `{}` (HMI-writable)", m.bypass),
                );
            }
            _ => {}
        }
    }
    out
}

/// Automatic operators for one element.
pub(crate) fn auto(m: &Machine, e: &El) -> Vec<Hand> {
    if e.ops.is_empty() {
        return Vec::new();
    }
    match e.kind {
        Kind::Flg => flg_ops(m, e),
        Kind::Rll => rll_ops(m, e, &chunk_text(m, &e.id).expect("chunk")),
        Kind::Scl | Kind::St => text_ops(m, e, &chunk_text(m, &e.id).expect("chunk")),
        Kind::Other => Vec::new(),
    }
}
