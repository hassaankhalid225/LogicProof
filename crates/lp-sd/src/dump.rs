//! Deterministic, line-oriented text dump of a read `.s7dcl` file (`logicproof ir --dump`,
//! golden tests): the `lp-lower` dump, then every SD network with its kind, texts and graph.

use std::fmt::Write as _;

use lp_ir::{Access, AccessSeg, Body, Endpoint, NetworkContent, Node, NodeKey};

use crate::SdFile;

fn key(k: &NodeKey) -> String {
    match k {
        NodeKey::Uid(u) => format!("u{u}"),
        NodeKey::Element { rung, index } => format!("r{rung}.{index}"),
    }
}

fn endpoint(e: &Endpoint) -> String {
    match e {
        Endpoint::Powerrail => "powerrail".to_owned(),
        Endpoint::IdentCon(node) => key(node),
        Endpoint::NameCon { node, pin } => format!("{}.{pin}", key(node)),
        Endpoint::OpenCon(node) => format!("open({})", key(node)),
    }
}

fn access(a: &Access) -> String {
    let mut s = String::new();
    for seg in &a.path {
        match seg {
            AccessSeg::Field(f) => {
                if !s.is_empty() {
                    s.push('.');
                }
                s.push_str(f);
            }
            AccessSeg::Index(ix) => {
                let inner: Vec<String> = ix.iter().map(access).collect();
                let _ = write!(s, "[{}]", inner.join(","));
            }
        }
    }
    if let Some(c) = &a.constant {
        s = lp_lower::dump::literal(c);
    }
    format!("{}:{s}", a.scope.as_str())
}

fn node(n: &Node) -> String {
    match n {
        Node::Operand { key: k, access: a } => format!("{} operand {}", key(k), access(a)),
        Node::Instr {
            key: k,
            vendor_name,
            template_values,
            negated_pins,
            instance,
            ..
        } => {
            let mut s = format!("{} instr {vendor_name}", key(k));
            if let Some(i) = instance {
                let _ = write!(s, " instance={}", access(i));
            }
            for (t, v) in template_values {
                let _ = write!(s, " {t}={v}");
            }
            for p in negated_pins {
                let _ = write!(s, " not:{p}");
            }
            s
        }
        Node::Call {
            key: k,
            callee_name,
            instance,
            params,
            ..
        } => {
            let mut s = format!("{} call {callee_name}", key(k));
            if let Some(i) = instance {
                let _ = write!(s, " instance={}", access(i));
            }
            let ps: Vec<String> = params
                .iter()
                .map(|p| format!("{}{}", p.name, p.section))
                .collect();
            let _ = write!(s, " ({})", ps.join(", "));
            s
        }
        Node::Rail { key: k } => format!("{} rail", key(k)),
        Node::Label { key: k, name } => format!("{} label {name}", key(k)),
    }
}

/// Renders the file.
pub fn file(f: &SdFile) -> String {
    let mut s = lp_lower::dump::file(&f.lowered);
    for u in &f.lowered.units {
        let _ = writeln!(
            s,
            "sd-unit {} safety={} ({})",
            u.sik.as_str(),
            u.safety.class.as_str(),
            u.safety.reason
        );
        for (c, t) in &u.comment.0 {
            let _ = writeln!(s, "  comment[{c}] {}", t.replace('\n', "\\n"));
        }
    }
    for info in &f.networks {
        let _ = writeln!(
            s,
            "sd-network {} {} {} lang={} digest={}",
            info.unit.as_str(),
            info.ordinal,
            info.kind.as_str(),
            info.language,
            info.digest
                .as_deref()
                .map_or("-", |d| d.get(..16).unwrap_or(d))
        );
        let Some(u) = f.lowered.units.iter().find(|u| u.sik == info.unit) else {
            continue;
        };
        let Some(Body::Networks(nets)) = &u.body else {
            continue;
        };
        let Some(n) = nets.iter().find(|n| n.ordinal == info.ordinal) else {
            continue;
        };
        for (c, t) in &n.title.0 {
            let _ = writeln!(s, "  title[{c}] {}", t.replace('\n', "\\n"));
        }
        for (c, t) in &n.comment.0 {
            let _ = writeln!(s, "  comment[{c}] {}", t.replace('\n', "\\n"));
        }
        if let NetworkContent::Graph(g) = &n.content {
            for nd in &g.nodes {
                let _ = writeln!(s, "  node {}", node(nd));
            }
            for w in &g.wires {
                let sinks: Vec<String> = w.sinks.iter().map(endpoint).collect();
                let _ = writeln!(s, "  wire {} -> {}", endpoint(&w.driver), sinks.join(", "));
            }
        }
    }
    s
}
