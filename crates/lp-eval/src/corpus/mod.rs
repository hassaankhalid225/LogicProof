//! The synthetic safety corpus (SYNTHETIC; self-authored; no vendor code).
//!
//! Three small machines, each in a different mix of input formats:
//! - `RC` robot cell: light curtain with muting, E-stop cat 0/1, guard door through an F-FC
//!   (SimaticML `F_LAD` + `F_FBD`, standard LAD and SCL sources);
//! - `PK` packaging station: two-hand control and infeed conveyor (SIMATIC SD text: F-blocks
//!   with SCL networks, provisional SD LAD/FBD networks, SD data blocks, `.s7res` texts);
//! - `PR` press: guard locking with standstill delay, standard-code feeder into an F-DB,
//!   timer preset from a parameter DB (SimaticML `F_FBD`, SCL sources, DBs with start values).
//!
//! Vendor behaviour the programs rely on is listed as UNVERIFIED in `RESULTS.md`.

pub(crate) mod pk;
pub(crate) mod pr;
pub(crate) mod rc;

use crate::model::{
    Coil, Expr, FlgUnit, GlobalDb, Kind, Lang, Member, Net, NetBody, Opd, Param, SBody, Stmt,
    TagTable, Timer,
};
use crate::project::{Apply, ETag, ElDef, Project, Special, SpecialExpect, labels};

/// All projects of the open corpus.
pub(crate) fn all() -> Vec<Project> {
    vec![rc::project(), pk::project(), pr::project()]
}

pub(crate) fn net(el: &str, title: &str, body: NetBody) -> Net {
    Net {
        el: el.into(),
        title: title.into(),
        comment: None,
        body,
    }
}

pub(crate) fn logic(expr: Expr, coil: Coil) -> NetBody {
    NetBody::Logic {
        expr,
        coils: vec![coil],
    }
}

pub(crate) fn timer(kind: Timer, inst: &str, input: Expr, pt: Opd, coil: Coil) -> NetBody {
    NetBody::Timer {
        kind,
        inst: inst.into(),
        input,
        pt,
        coil,
    }
}

pub(crate) fn call(callee: &str, fb: bool, inst: Option<Opd>, params: Vec<Param>) -> NetBody {
    NetBody::Call {
        en: None,
        callee: callee.into(),
        fb,
        inst,
        params,
    }
}

pub(crate) fn pin(name: &str, opd: Opd) -> Param {
    Param {
        name: name.into(),
        output: false,
        opd,
    }
}

pub(crate) fn pout(name: &str, opd: Opd) -> Param {
    Param {
        name: name.into(),
        output: true,
        opd,
    }
}

pub(crate) fn st(el: &str, body: SBody) -> Stmt {
    Stmt {
        el: el.into(),
        comment: None,
        body,
    }
}

pub(crate) fn mems(spec: &[(&str, &str)]) -> Vec<Member> {
    spec.iter().map(|(n, t)| crate::model::mem(n, t)).collect()
}

/// Interface sections of a block kind.
pub(crate) fn sections(
    kind: Kind,
    input: Vec<Member>,
    output: Vec<Member>,
    stat: Vec<Member>,
) -> Vec<(String, Vec<Member>)> {
    let s = |n: &str, v: Vec<Member>| (n.to_owned(), v);
    match kind {
        Kind::Fb => vec![
            s("Input", input),
            s("Output", output),
            s("InOut", vec![]),
            s("Static", stat),
            s("Temp", vec![]),
            s("Constant", vec![]),
        ],
        Kind::Fc => vec![
            s("Input", input),
            s("Output", output),
            s("InOut", vec![]),
            s("Temp", vec![]),
            s("Constant", vec![]),
            s("Return", vec![crate::model::mem("Ret_Val", "Void")]),
        ],
        Kind::Ob => vec![s("Input", vec![]), s("Temp", vec![]), s("Constant", vec![])],
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn flg(
    path: &str,
    kind: Kind,
    name: &str,
    number: u32,
    lang: Lang,
    ob_type: Option<&str>,
    sections: Vec<(String, Vec<Member>)>,
    nets: Vec<Net>,
) -> FlgUnit {
    FlgUnit {
        path: path.into(),
        kind,
        name: name.into(),
        number,
        lang,
        ob_type: ob_type.map(str::to_owned),
        sections,
        nets,
        comment: Some(format!("{name}: synthetic lp-eval block")),
    }
}

pub(crate) fn tags(path: &str, spec: &[(&str, &str, &str)]) -> TagTable {
    TagTable {
        path: path.into(),
        name: "IO".into(),
        tags: spec
            .iter()
            .map(|(n, t, a)| ((*n).to_owned(), (*t).to_owned(), (*a).to_owned()))
            .collect(),
    }
}

pub(crate) fn gdb(
    path: &str,
    name: &str,
    number: u32,
    f_db: bool,
    members: Vec<Member>,
) -> GlobalDb {
    GlobalDb {
        path: path.into(),
        name: name.into(),
        number,
        f_db,
        members,
        comment: None,
    }
}

/// Member with a start value.
pub(crate) fn mstart(name: &str, ty: &str, start: &str) -> Member {
    let mut m = crate::model::mem(name, ty);
    m.start = Some(start.into());
    m
}

/// Element definition.
pub(crate) fn el(
    id: &str,
    unit: &str,
    kind: &'static str,
    desc: &str,
    lab: &str,
    why: &str,
) -> ElDef {
    ElDef {
        id: id.into(),
        unit: unit.into(),
        kind,
        desc: desc.into(),
        labels: labels(lab),
        rationale: why.into(),
        tags: Vec::new(),
    }
}

pub(crate) fn tagged(mut e: ElDef, t: ETag) -> ElDef {
    e.tags.push(t);
    e
}

/// Special with a model edit.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sp_model(
    op: &'static str,
    variant: &'static str,
    element: &str,
    desc: &str,
    expect: SpecialExpect,
    why: &str,
    f: impl Fn(&mut Project) + Send + Sync + 'static,
) -> Special {
    Special {
        op,
        variant,
        element: element.into(),
        desc: desc.into(),
        rationale: why.into(),
        expect,
        qualifier: None,
        hop: None,
        apply: Apply::Model(Box::new(f)),
    }
}

/// Special with a rendered-file edit.
pub(crate) fn sp_files(
    op: &'static str,
    variant: &'static str,
    element: &str,
    desc: &str,
    expect: SpecialExpect,
    why: &str,
    f: impl Fn(&mut std::collections::BTreeMap<String, String>) + Send + Sync + 'static,
) -> Special {
    Special {
        op,
        variant,
        element: element.into(),
        desc: desc.into(),
        rationale: why.into(),
        expect,
        qualifier: None,
        hop: None,
        apply: Apply::Files(Box::new(f)),
    }
}

pub(crate) fn like(v: &[&str]) -> SpecialExpect {
    SpecialExpect::Like(v.iter().map(|s| (*s).to_owned()).collect())
}

pub(crate) fn with_q(mut s: Special, q: &'static str) -> Special {
    s.qualifier = Some(q);
    s
}

pub(crate) fn with_hop(mut s: Special, h: &'static str) -> Special {
    s.hop = Some(h);
    s
}

/// Move element `el` (a network) from unit `from` to the end of unit `to` (both SimaticML).
pub(crate) fn move_net(p: &mut Project, from: &str, to: &str, el: &str) {
    let n = match p.unit_mut(from) {
        crate::model::Unit::Flg(f) => {
            let i = f.nets.iter().position(|n| n.el == el).expect("net");
            f.nets.remove(i)
        }
        _ => panic!("move_net from {from}"),
    };
    match p.unit_mut(to) {
        crate::model::Unit::Flg(f) => f.nets.push(n),
        _ => panic!("move_net to {to}"),
    }
}

/// Swap two adjacent networks/statements identified by element ids in one unit.
pub(crate) fn swap_els(p: &mut Project, unit: &str, a: &str, b: &str) {
    match p.unit_mut(unit) {
        crate::model::Unit::Flg(f) => {
            let i = f.nets.iter().position(|n| n.el == a).expect("a");
            let j = f.nets.iter().position(|n| n.el == b).expect("b");
            f.nets.swap(i, j);
        }
        crate::model::Unit::Scl(s) => {
            let i = s.stmts.iter().position(|n| n.el == a).expect("a");
            let j = s.stmts.iter().position(|n| n.el == b).expect("b");
            s.stmts.swap(i, j);
        }
        crate::model::Unit::Sd(s) => {
            let pos = |e: &str| {
                s.nets
                    .iter()
                    .position(|n| match n {
                        crate::model::SdNet::Scl(x) => x.el == e,
                        crate::model::SdNet::Graph { el, .. } => el == e,
                    })
                    .expect("el")
            };
            let (i, j) = (pos(a), pos(b));
            s.nets.swap(i, j);
        }
        _ => panic!("swap_els {unit}"),
    }
}

/// Remove element `el` from its unit.
pub(crate) fn remove_el(p: &mut Project, unit: &str, el: &str) {
    match p.unit_mut(unit) {
        crate::model::Unit::Flg(f) => f.nets.retain(|n| n.el != el),
        crate::model::Unit::Scl(s) => s.stmts.retain(|n| n.el != el),
        crate::model::Unit::Sd(s) => s.nets.retain(|n| match n {
            crate::model::SdNet::Scl(x) => x.el != el,
            crate::model::SdNet::Graph { el: e, .. } => e != el,
        }),
        _ => panic!("remove_el {unit}"),
    }
}
