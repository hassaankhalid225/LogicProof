//! Small program model for the synthetic corpus and its renderers.
//!
//! The corpus is written as data (expressions, networks, statements) so that mutation
//! operators can change the structure and the renderer produces the file text. Renderers
//! write SimaticML (`FlgNet` v5 / Interface v5), SCL external sources (`.scl`, `.db`) and
//! SIMATIC SD (`.s7dcl`). The shapes follow the self-authored fixtures of `lp-simaticml`,
//! `lp-sd`, `lp-intake` and `lp-safety`; they are SYNTHETIC and not TIA Portal exports.

use std::fmt::Write as _;

/// Where an operand lives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    /// PLC tag or data-block member (`"a".b`).
    Global,
    /// Member of the unit's interface (`#a.b`).
    Local,
    /// Untyped literal (`1200`, `TRUE`).
    Lit,
    /// Typed literal (`T#4s`).
    TypedLit,
}

/// An operand: a variable path or a literal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Opd {
    pub scope: Scope,
    pub path: Vec<String>,
    pub ty: String,
}

fn split(p: &str) -> Vec<String> {
    p.split('.').map(str::to_owned).collect()
}

/// Global Bool operand, components separated by `.`.
pub(crate) fn g(p: &str) -> Opd {
    Opd {
        scope: Scope::Global,
        path: split(p),
        ty: "Bool".into(),
    }
}
/// Global operand of another type.
pub(crate) fn gt(p: &str, ty: &str) -> Opd {
    Opd {
        scope: Scope::Global,
        path: split(p),
        ty: ty.into(),
    }
}
/// Local Bool operand.
pub(crate) fn l(p: &str) -> Opd {
    Opd {
        scope: Scope::Local,
        path: split(p),
        ty: "Bool".into(),
    }
}
/// Integer literal.
pub(crate) fn int(v: i64) -> Opd {
    Opd {
        scope: Scope::Lit,
        path: vec![v.to_string()],
        ty: "Int".into(),
    }
}
/// Time literal (`T#..`).
pub(crate) fn time(v: &str) -> Opd {
    Opd {
        scope: Scope::TypedLit,
        path: vec![v.into()],
        ty: "Time".into(),
    }
}

impl Opd {
    /// SCL spelling.
    pub(crate) fn scl(&self) -> String {
        match self.scope {
            Scope::Global => {
                let mut s = format!("\"{}\"", self.path[0]);
                for c in &self.path[1..] {
                    s.push('.');
                    s.push_str(c);
                }
                s
            }
            Scope::Local => format!("#{}", self.path.join(".")),
            Scope::Lit | Scope::TypedLit => self.path[0].clone(),
        }
    }
    pub(crate) fn is_var(&self) -> bool {
        matches!(self.scope, Scope::Global | Scope::Local)
    }
}

/// Comparison kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cmp {
    Gt,
    Ge,
    Lt,
    Le,
    Eq,
    Ne,
}

impl Cmp {
    fn part(self) -> &'static str {
        match self {
            Cmp::Gt => "Gt",
            Cmp::Ge => "Ge",
            Cmp::Lt => "Lt",
            Cmp::Le => "Le",
            Cmp::Eq => "Eq",
            Cmp::Ne => "Ne",
        }
    }
    fn scl(self) -> &'static str {
        match self {
            Cmp::Gt => ">",
            Cmp::Ge => ">=",
            Cmp::Lt => "<",
            Cmp::Le => "<=",
            Cmp::Eq => "=",
            Cmp::Ne => "<>",
        }
    }
    /// The MO-04 replacement.
    pub(crate) fn mutated(self) -> Cmp {
        match self {
            Cmp::Gt => Cmp::Ge,
            Cmp::Ge => Cmp::Gt,
            Cmp::Lt => Cmp::Le,
            Cmp::Le => Cmp::Lt,
            Cmp::Eq => Cmp::Ne,
            Cmp::Ne => Cmp::Eq,
        }
    }
}

/// Boolean expression (power flow in LAD, boxes in FBD, an SCL expression).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Expr {
    /// Operand, negated if `true`.
    Leaf(Opd, bool),
    And(Vec<Expr>),
    Or(Vec<Expr>),
    Cmp(Cmp, Opd, Opd),
    /// Explicit negation of a sub-expression (SCL only; MO-18 double negation).
    Not(Box<Expr>),
}

/// Leaf constructor.
pub(crate) fn lf(o: Opd) -> Expr {
    Expr::Leaf(o, false)
}
/// Negated leaf constructor.
pub(crate) fn nlf(o: Opd) -> Expr {
    Expr::Leaf(o, true)
}

impl Expr {
    /// SCL text.
    pub(crate) fn scl(&self) -> String {
        match self {
            Expr::Leaf(o, n) => {
                if *n {
                    format!("NOT {}", o.scl())
                } else {
                    o.scl()
                }
            }
            Expr::And(v) => v
                .iter()
                .map(Expr::scl_child)
                .collect::<Vec<_>>()
                .join(" AND "),
            Expr::Or(v) => v
                .iter()
                .map(Expr::scl_child)
                .collect::<Vec<_>>()
                .join(" OR "),
            Expr::Cmp(k, a, b) => format!("{} {} {}", a.scl(), k.scl(), b.scl()),
            Expr::Not(e) => format!("NOT ({})", e.scl()),
        }
    }
    fn scl_child(&self) -> String {
        match self {
            Expr::Leaf(..) | Expr::Not(_) => self.scl(),
            _ => format!("({})", self.scl()),
        }
    }
    /// All operands read (pre-order), literals included.
    pub(crate) fn operands(&self, out: &mut Vec<Opd>) {
        match self {
            Expr::Leaf(o, _) => out.push(o.clone()),
            Expr::And(v) | Expr::Or(v) => v.iter().for_each(|c| c.operands(out)),
            Expr::Cmp(_, a, b) => {
                out.push(a.clone());
                out.push(b.clone());
            }
            Expr::Not(e) => e.operands(out),
        }
    }
}

/// Output of a logic network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Coil {
    Coil(Opd),
    Set(Opd),
    Reset(Opd),
}

/// IEC timer kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Timer {
    Ton,
    Tof,
}

impl Timer {
    fn name(self) -> &'static str {
        match self {
            Timer::Ton => "TON",
            Timer::Tof => "TOF",
        }
    }
}

/// Parameter of a graphical call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Param {
    pub name: String,
    pub output: bool,
    pub opd: Opd,
}

/// Body of a graphical (LAD/FBD) network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NetBody {
    Logic {
        expr: Expr,
        coils: Vec<Coil>,
    },
    Timer {
        kind: Timer,
        inst: String,
        input: Expr,
        pt: Opd,
        coil: Coil,
    },
    Call {
        en: Option<Expr>,
        callee: String,
        fb: bool,
        inst: Option<Opd>,
        params: Vec<Param>,
    },
}

/// One graphical network; `el` is the element id (also the `LP:` marker).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Net {
    pub el: String,
    pub title: String,
    pub comment: Option<String>,
    pub body: NetBody,
}

/// Interface member (SimaticML).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Member {
    pub name: String,
    pub ty: String,
    pub version: Option<String>,
    pub start: Option<String>,
    pub retain: Option<bool>,
}

/// Member constructor.
pub(crate) fn mem(name: &str, ty: &str) -> Member {
    let version = matches!(ty, "TON_TIME" | "TOF_TIME").then(|| "1.0".to_owned());
    Member {
        name: name.into(),
        ty: ty.into(),
        version,
        start: None,
        retain: None,
    }
}

/// Graphical language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lang {
    Lad,
    FLad,
    FFbd,
}

impl Lang {
    fn name(self) -> &'static str {
        match self {
            Lang::Lad => "LAD",
            Lang::FLad => "F_LAD",
            Lang::FFbd => "F_FBD",
        }
    }
    fn fbd(self) -> bool {
        matches!(self, Lang::FFbd)
    }
}

/// Block kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Fb,
    Fc,
    Ob,
}

/// A SimaticML code block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FlgUnit {
    pub path: String,
    pub kind: Kind,
    pub name: String,
    pub number: u32,
    pub lang: Lang,
    /// OB `SecondaryType`.
    pub ob_type: Option<String>,
    pub sections: Vec<(String, Vec<Member>)>,
    pub nets: Vec<Net>,
    pub comment: Option<String>,
}

/// SCL statement body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SBody {
    Assign(Opd, Expr),
    /// `IF cond THEN a := TRUE; b := FALSE; END_IF;`
    Latch {
        cond: Expr,
        sets: Vec<(Opd, bool)>,
    },
    /// `#inst(IN := e, PT := pt);`
    Timer {
        inst: String,
        input: Expr,
        pt: Opd,
    },
    /// Any other text (one or more lines); only text-level operators apply.
    Raw(String),
}

/// One SCL statement (element `el`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Stmt {
    pub el: String,
    pub comment: Option<String>,
    pub body: SBody,
}

impl Stmt {
    fn lines(&self, ind: &str) -> String {
        match &self.body {
            SBody::Assign(t, e) => format!("{ind}{} := {};\n", t.scl(), e.scl()),
            SBody::Latch { cond, sets } => {
                let mut s = format!("{ind}IF {} THEN\n", cond.scl());
                for (t, v) in sets {
                    let _ = writeln!(
                        s,
                        "{ind}{ind}{} := {};",
                        t.scl(),
                        if *v { "TRUE" } else { "FALSE" }
                    );
                }
                let _ = writeln!(s, "{ind}END_IF;");
                s
            }
            SBody::Timer { inst, input, pt } => {
                format!("{ind}#{inst}(IN := {}, PT := {});\n", input.scl(), pt.scl())
            }
            SBody::Raw(t) => {
                let mut s = String::new();
                for line in t.lines() {
                    let _ = writeln!(s, "{ind}{line}");
                }
                s
            }
        }
    }
}

/// An SCL external source (`.scl`): header text, statements, end keyword.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SclUnit {
    pub path: String,
    /// Everything before `BEGIN` (header comment, block keyword, VAR sections).
    pub head: String,
    pub end: String,
    pub stmts: Vec<Stmt>,
}

/// One SIMATIC SD network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SdNet {
    Scl(Stmt),
    /// Graphical network text (LAD/FBD, provisional in the analyser, IR-39).
    Graph {
        el: String,
        lang: String,
        text: String,
    },
}

/// A SIMATIC SD `.s7dcl` code block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SdUnit {
    pub path: String,
    /// Header (pragma, block keyword, VAR sections).
    pub head: String,
    pub end: String,
    pub nets: Vec<SdNet>,
}

/// SimaticML PLC tag table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TagTable {
    pub path: String,
    pub name: String,
    /// (name, type, address)
    pub tags: Vec<(String, String, String)>,
}

/// SimaticML global DB (standard or F-DB).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GlobalDb {
    pub path: String,
    pub name: String,
    pub number: u32,
    pub f_db: bool,
    pub members: Vec<Member>,
    pub comment: Option<String>,
}

/// A file of the project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Unit {
    Flg(FlgUnit),
    Scl(SclUnit),
    Sd(SdUnit),
    Tags(TagTable),
    Db(GlobalDb),
    /// Any other text file.
    Raw {
        path: String,
        text: String,
    },
}

impl Unit {
    pub(crate) fn path(&self) -> &str {
        match self {
            Unit::Flg(u) => &u.path,
            Unit::Scl(u) => &u.path,
            Unit::Sd(u) => &u.path,
            Unit::Tags(u) => &u.path,
            Unit::Db(u) => &u.path,
            Unit::Raw { path, .. } => path,
        }
    }
}

/// Layout variants (MO-16). The default is the base layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Layout {
    pub uid_base: u32,
    pub id_base: u32,
    pub reverse_sinks: bool,
    pub pretty: bool,
    pub created: String,
    pub indent: String,
    pub blank_lines: bool,
    pub trailing_ws: bool,
    /// Extra comment texts (MO-15): network/block comment in a second culture.
    pub second_culture: bool,
}

impl Default for Layout {
    fn default() -> Self {
        Layout {
            uid_base: 21,
            id_base: 1,
            reverse_sinks: false,
            pretty: false,
            created: "2026-12-16T09:00:00.0000000Z".into(),
            indent: "\t".into(),
            blank_lines: false,
            trailing_ws: false,
            second_culture: false,
        }
    }
}

const HEADER_XML: &str = "<!-- SYNTHETIC LogicProof evaluation corpus (lp-eval). Hand-written to the structure of the \
self-authored lp-simaticml fixtures; not a TIA Portal export; no vendor content; names invented. -->";
const HEADER_TEXT: &str =
    "// SYNTHETIC LogicProof evaluation corpus (lp-eval); not a vendor export; names invented.";

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn texts(id: &mut u32, comp: &str, en: &str, de: bool) -> String {
    let mt = *id;
    *id += 1;
    let mut s = format!(
        "<MultilingualText ID=\"{mt:X}\" CompositionName=\"{comp}\"><ObjectList><MultilingualTextItem ID=\"{:X}\" CompositionName=\"Items\"><AttributeList><Culture>en-US</Culture><Text>{}</Text></AttributeList></MultilingualTextItem>",
        *id,
        esc(en)
    );
    *id += 1;
    if de {
        let _ = write!(
            s,
            "<MultilingualTextItem ID=\"{:X}\" CompositionName=\"Items\"><AttributeList><Culture>de-DE</Culture><Text>{}</Text></AttributeList></MultilingualTextItem>",
            *id,
            esc(&format!("{en} (de)"))
        );
        *id += 1;
    }
    s.push_str("</ObjectList></MultilingualText>");
    s
}

// ------------------------------------------------------------------ FlgNet

#[derive(Clone, Debug, PartialEq, Eq)]
enum Src {
    Rail,
    Pin(u32, String),
    Ident(u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Sink {
    Pin(u32, String),
    Ident(u32),
}

struct Net2 {
    uid: u32,
    access: Vec<String>,
    parts: Vec<(u32, String)>,
    wires: Vec<(Src, Vec<Sink>)>,
}

impl Net2 {
    fn new(base: u32) -> Self {
        Net2 {
            uid: base,
            access: Vec::new(),
            parts: Vec::new(),
            wires: Vec::new(),
        }
    }
    fn next(&mut self) -> u32 {
        let u = self.uid;
        self.uid += 1;
        u
    }
    fn access(&mut self, o: &Opd) -> u32 {
        let u = self.next();
        let s = match o.scope {
            Scope::Global | Scope::Local => {
                let scope = if o.scope == Scope::Global {
                    "GlobalVariable"
                } else {
                    "LocalVariable"
                };
                let comps = components(&o.path);
                format!("<Access Scope=\"{scope}\" UId=\"{u}\"><Symbol>{comps}</Symbol></Access>")
            }
            Scope::Lit => format!(
                "<Access Scope=\"LiteralConstant\" UId=\"{u}\"><Constant><ConstantType>{}</ConstantType><ConstantValue>{}</ConstantValue></Constant></Access>",
                o.ty, o.path[0]
            ),
            Scope::TypedLit => format!(
                "<Access Scope=\"TypedConstant\" UId=\"{u}\"><Constant><ConstantType>{}</ConstantType><ConstantValue>{}</ConstantValue></Constant></Access>",
                o.ty, o.path[0]
            ),
        };
        self.access.push(s);
        u
    }
    fn connect(&mut self, src: Src, sink: Sink) {
        if !matches!(src, Src::Ident(_))
            && let Some(w) = self.wires.iter_mut().find(|(s, _)| *s == src)
        {
            w.1.push(sink);
            return;
        }
        self.wires.push((src, vec![sink]));
    }
    fn part(&mut self, uid: u32, xml: String) {
        self.parts.push((uid, xml));
    }

    fn lad(&mut self, e: &Expr, input: Src) -> Src {
        match e {
            Expr::Leaf(o, neg) => {
                let a = self.access(o);
                let p = self.next();
                let inner = if *neg {
                    "<Negated Name=\"operand\" />"
                } else {
                    ""
                };
                self.part(
                    p,
                    format!("<Part Name=\"Contact\" UId=\"{p}\">{inner}</Part>"),
                );
                self.connect(input, Sink::Pin(p, "in".into()));
                self.connect(Src::Ident(a), Sink::Pin(p, "operand".into()));
                Src::Pin(p, "out".into())
            }
            Expr::And(v) => v.iter().fold(input, |src, c| self.lad(c, src)),
            Expr::Or(v) => {
                let outs: Vec<Src> = v.iter().map(|c| self.lad(c, input.clone())).collect();
                let p = self.next();
                self.part(
                    p,
                    format!(
                        "<Part Name=\"O\" UId=\"{p}\"><TemplateValue Name=\"Card\" Type=\"Cardinality\">{}</TemplateValue></Part>",
                        v.len()
                    ),
                );
                for (i, s) in outs.into_iter().enumerate() {
                    self.connect(s, Sink::Pin(p, format!("in{}", i + 1)));
                }
                Src::Pin(p, "out".into())
            }
            Expr::Cmp(k, a, b) => {
                let ua = self.access(a);
                let ub = self.access(b);
                let p = self.next();
                self.part(
                    p,
                    format!(
                        "<Part Name=\"{}\" UId=\"{p}\"><TemplateValue Name=\"SrcType\" Type=\"Type\">{}</TemplateValue></Part>",
                        k.part(),
                        a.ty
                    ),
                );
                self.connect(input, Sink::Pin(p, "pre".into()));
                self.connect(Src::Ident(ua), Sink::Pin(p, "in1".into()));
                self.connect(Src::Ident(ub), Sink::Pin(p, "in2".into()));
                Src::Pin(p, "out".into())
            }
            Expr::Not(inner) => {
                let s = self.lad(inner, input);
                let p = self.next();
                self.part(p, format!("<Part Name=\"Not\" UId=\"{p}\" />"));
                self.connect(s, Sink::Pin(p, "in".into()));
                Src::Pin(p, "out".into())
            }
        }
    }

    /// FBD: returns the source and whether the consumer pin must be negated.
    fn fbd(&mut self, e: &Expr) -> (Src, bool) {
        match e {
            Expr::Leaf(o, neg) => (Src::Ident(self.access(o)), *neg),
            Expr::And(v) | Expr::Or(v) => {
                let name = if matches!(e, Expr::And(_)) { "A" } else { "O" };
                let p = self.next();
                let mut neg = String::new();
                for (i, c) in v.iter().enumerate() {
                    let (s, n) = self.fbd(c);
                    let pin = format!("in{}", i + 1);
                    if n {
                        let _ = write!(neg, "<Negated Name=\"{pin}\" />");
                    }
                    self.connect(s, Sink::Pin(p, pin));
                }
                self.part(
                    p,
                    format!(
                        "<Part Name=\"{name}\" UId=\"{p}\">{neg}<TemplateValue Name=\"Card\" Type=\"Cardinality\">{}</TemplateValue></Part>",
                        v.len()
                    ),
                );
                (Src::Pin(p, "out".into()), false)
            }
            Expr::Cmp(k, a, b) => {
                let ua = self.access(a);
                let ub = self.access(b);
                let p = self.next();
                self.part(
                    p,
                    format!(
                        "<Part Name=\"{}\" UId=\"{p}\"><TemplateValue Name=\"SrcType\" Type=\"Type\">{}</TemplateValue></Part>",
                        k.part(),
                        a.ty
                    ),
                );
                self.connect(Src::Ident(ua), Sink::Pin(p, "in1".into()));
                self.connect(Src::Ident(ub), Sink::Pin(p, "in2".into()));
                (Src::Pin(p, "out".into()), false)
            }
            Expr::Not(inner) => {
                let (s, n) = self.fbd(inner);
                (s, !n)
            }
        }
    }

    fn coil(&mut self, c: &Coil, input: Src, negate_in: bool) -> Src {
        let (name, o) = match c {
            Coil::Coil(o) => ("Coil", o),
            Coil::Set(o) => ("SCoil", o),
            Coil::Reset(o) => ("RCoil", o),
        };
        let a = self.access(o);
        let p = self.next();
        let inner = if negate_in {
            "<Negated Name=\"in\" />"
        } else {
            ""
        };
        self.part(
            p,
            format!("<Part Name=\"{name}\" UId=\"{p}\">{inner}</Part>"),
        );
        self.connect(input, Sink::Pin(p, "in".into()));
        self.connect(Src::Ident(a), Sink::Pin(p, "operand".into()));
        Src::Pin(p, "out".into())
    }

    fn body(&mut self, b: &NetBody, fbd: bool) {
        match b {
            NetBody::Logic { expr, coils } => {
                let (mut src, mut neg) = if fbd {
                    self.fbd(expr)
                } else {
                    (self.lad(expr, Src::Rail), false)
                };
                for c in coils {
                    src = self.coil(c, src, neg);
                    neg = false;
                }
            }
            NetBody::Timer {
                kind,
                inst,
                input,
                pt,
                coil,
            } => {
                let (src, neg) = if fbd {
                    self.fbd(input)
                } else {
                    (self.lad(input, Src::Rail), false)
                };
                let upt = self.access(pt);
                let p = self.next();
                let ui = self.next();
                let negx = if neg { "<Negated Name=\"IN\" />" } else { "" };
                self.part(
                    p,
                    format!(
                        "<Part Name=\"{}\" UId=\"{p}\" Version=\"1.0\">{negx}<TemplateValue Name=\"time_type\" Type=\"Type\">Time</TemplateValue><Instance Scope=\"LocalVariable\" UId=\"{ui}\"><Component Name=\"{}\" /></Instance></Part>",
                        kind.name(),
                        esc(inst)
                    ),
                );
                self.connect(src, Sink::Pin(p, "IN".into()));
                self.connect(Src::Ident(upt), Sink::Pin(p, "PT".into()));
                self.coil(coil, Src::Pin(p, "Q".into()), false);
            }
            NetBody::Call {
                en,
                callee,
                fb,
                inst,
                params,
            } => {
                let (src, neg) = match en {
                    None => (Src::Rail, false),
                    Some(e) if fbd => self.fbd(e),
                    Some(e) => (self.lad(e, Src::Rail), false),
                };
                let mut acc = Vec::new();
                for prm in params {
                    acc.push(self.access(&prm.opd));
                }
                let p = self.next();
                let mut info = format!(
                    "<CallInfo Name=\"{}\" BlockType=\"{}\">",
                    esc(callee),
                    if *fb { "FB" } else { "FC" }
                );
                if let Some(i) = inst {
                    let ui = self.next();
                    let scope = if i.scope == Scope::Global {
                        "GlobalVariable"
                    } else {
                        "LocalVariable"
                    };
                    let comps = components(&i.path);
                    let _ = write!(
                        info,
                        "<Instance Scope=\"{scope}\" UId=\"{ui}\">{comps}</Instance>"
                    );
                }
                for prm in params {
                    let _ = write!(
                        info,
                        "<Parameter Name=\"{}\" Section=\"{}\" Type=\"{}\" />",
                        esc(&prm.name),
                        if prm.output { "Output" } else { "Input" },
                        prm.opd.ty
                    );
                }
                info.push_str("</CallInfo>");
                let negx = if neg { "<Negated Name=\"en\" />" } else { "" };
                self.part(p, format!("<Call UId=\"{p}\">{negx}{info}</Call>"));
                self.connect(src, Sink::Pin(p, "en".into()));
                for (prm, a) in params.iter().zip(acc) {
                    if prm.output {
                        self.connect(Src::Pin(p, prm.name.clone()), Sink::Ident(a));
                    } else {
                        self.connect(Src::Ident(a), Sink::Pin(p, prm.name.clone()));
                    }
                }
            }
        }
    }

    fn xml(mut self, lay: &Layout) -> String {
        self.parts.sort_by_key(|(u, _)| *u);
        let nl = if lay.pretty { "\n" } else { "" };
        let mut s = String::from(
            "<FlgNet xmlns=\"http://www.siemens.com/automation/Openness/SW/NetworkSource/FlgNet/v5\">",
        );
        s.push_str(nl);
        s.push_str("<Parts>");
        for a in &self.access {
            s.push_str(nl);
            s.push_str(a);
        }
        for (_, p) in &self.parts {
            s.push_str(nl);
            s.push_str(p);
        }
        s.push_str(nl);
        s.push_str("</Parts>");
        s.push_str(nl);
        s.push_str("<Wires>");
        let wires = std::mem::take(&mut self.wires);
        for (src, mut sinks) in wires {
            let w = self.next();
            if lay.reverse_sinks {
                sinks.reverse();
            }
            s.push_str(nl);
            let _ = write!(s, "<Wire UId=\"{w}\">");
            match src {
                Src::Rail => s.push_str("<Powerrail />"),
                Src::Pin(u, n) => {
                    let _ = write!(s, "<NameCon UId=\"{u}\" Name=\"{n}\" />");
                }
                Src::Ident(u) => {
                    let _ = write!(s, "<IdentCon UId=\"{u}\" />");
                }
            }
            for k in sinks {
                match k {
                    Sink::Pin(u, n) => {
                        let _ = write!(s, "<NameCon UId=\"{u}\" Name=\"{n}\" />");
                    }
                    Sink::Ident(u) => {
                        let _ = write!(s, "<IdentCon UId=\"{u}\" />");
                    }
                }
            }
            s.push_str("</Wire>");
        }
        s.push_str(nl);
        s.push_str("</Wires></FlgNet>");
        s
    }
}

fn member_xml(m: &Member) -> String {
    let mut s = format!(
        "<Member Name=\"{}\" Datatype=\"{}\"",
        esc(&m.name),
        esc(&m.ty)
    );
    if let Some(v) = &m.version {
        let _ = write!(s, " Version=\"{v}\"");
    }
    match m.retain {
        Some(true) => s.push_str(" Remanence=\"Retain\""),
        Some(false) => s.push_str(" Remanence=\"NonRetain\""),
        None => {}
    }
    match &m.start {
        Some(v) => {
            let _ = write!(s, "><StartValue>{}</StartValue></Member>", esc(v));
        }
        None => s.push_str(" />"),
    }
    s
}

fn interface_xml(sections: &[(String, Vec<Member>)]) -> String {
    let mut s = String::from(
        "      <Interface>\n        <Sections xmlns=\"http://www.siemens.com/automation/Openness/SW/Interface/v5\">\n",
    );
    for (name, ms) in sections {
        if ms.is_empty() {
            let _ = writeln!(s, "          <Section Name=\"{name}\" />");
        } else {
            let _ = writeln!(s, "          <Section Name=\"{name}\">");
            for m in ms {
                let _ = writeln!(s, "            {}", member_xml(m));
            }
            let _ = writeln!(s, "          </Section>");
        }
    }
    s.push_str("        </Sections>\n      </Interface>\n");
    s
}

fn doc_head(lay: &Layout) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n{HEADER_XML}\n<Document>\n  <Engineering version=\"V19\" />\n  <DocumentInfo>\n    <Created>{}</Created>\n    <ExportSetting>WithDefaults</ExportSetting>\n  </DocumentInfo>\n",
        lay.created
    )
}

/// Render a SimaticML code block.
pub(crate) fn render_flg(u: &FlgUnit, lay: &Layout) -> String {
    let tag = match u.kind {
        Kind::Fb => "SW.Blocks.FB",
        Kind::Fc => "SW.Blocks.FC",
        Kind::Ob => "SW.Blocks.OB",
    };
    let mut s = doc_head(lay);
    let _ = writeln!(s, "  <{tag} ID=\"0\">\n    <AttributeList>");
    if u.kind != Kind::Ob {
        s.push_str(
            "      <AutoNumber>false</AutoNumber>\n      <HeaderVersion>0.1</HeaderVersion>\n",
        );
    }
    s.push_str(&interface_xml(&u.sections));
    let _ = writeln!(
        s,
        "      <IsKnowHowProtected>false</IsKnowHowProtected>\n      <MemoryLayout>Optimized</MemoryLayout>\n      <Name>{}</Name>\n      <Number>{}</Number>\n      <ProgrammingLanguage>{}</ProgrammingLanguage>",
        esc(&u.name),
        u.number,
        u.lang.name()
    );
    if let Some(t) = &u.ob_type {
        let _ = writeln!(s, "      <SecondaryType>{t}</SecondaryType>");
    }
    s.push_str("    </AttributeList>\n    <ObjectList>\n");
    let mut id = lay.id_base;
    if let Some(c) = &u.comment {
        let _ = writeln!(
            s,
            "      {}",
            texts(&mut id, "Comment", c, lay.second_culture)
        );
    }
    for n in &u.nets {
        let mut net = Net2::new(lay.uid_base);
        net.body(&n.body, u.lang.fbd());
        let flg = net.xml(lay);
        let cu = id;
        id += 1;
        let _ = writeln!(
            s,
            "      <SW.Blocks.CompileUnit ID=\"{cu:X}\" CompositionName=\"CompileUnits\">\n        <AttributeList>\n          <NetworkSource>{flg}</NetworkSource>\n          <ProgrammingLanguage>{}</ProgrammingLanguage>\n        </AttributeList>\n        <ObjectList>",
            u.lang.name()
        );
        if let Some(c) = &n.comment {
            let _ = writeln!(
                s,
                "          {}",
                texts(&mut id, "Comment", c, lay.second_culture)
            );
        }
        let title = format!("LP:{} {}", n.el, n.title);
        let _ = writeln!(
            s,
            "          {}",
            texts(&mut id, "Title", &title, lay.second_culture)
        );
        s.push_str("        </ObjectList>\n      </SW.Blocks.CompileUnit>\n");
    }
    let _ = writeln!(s, "      {}", texts(&mut id, "Title", &u.name, false));
    let _ = writeln!(s, "    </ObjectList>\n  </{tag}>\n</Document>");
    s
}

/// Render a SimaticML global DB.
pub(crate) fn render_db(u: &GlobalDb, lay: &Layout) -> String {
    let mut s = doc_head(lay);
    s.push_str("  <SW.Blocks.GlobalDB ID=\"0\">\n    <AttributeList>\n      <AutoNumber>false</AutoNumber>\n      <HeaderVersion>0.1</HeaderVersion>\n");
    s.push_str(&interface_xml(&[("Static".to_owned(), u.members.clone())]));
    let _ = writeln!(
        s,
        "      <MemoryLayout>Optimized</MemoryLayout>\n      <Name>{}</Name>\n      <Number>{}</Number>\n      <ProgrammingLanguage>{}</ProgrammingLanguage>\n    </AttributeList>\n    <ObjectList>",
        esc(&u.name),
        u.number,
        if u.f_db { "F_DB" } else { "DB" }
    );
    let mut id = lay.id_base;
    if let Some(c) = &u.comment {
        let _ = writeln!(
            s,
            "      {}",
            texts(&mut id, "Comment", c, lay.second_culture)
        );
    }
    let _ = writeln!(s, "      {}", texts(&mut id, "Title", &u.name, false));
    s.push_str("    </ObjectList>\n  </SW.Blocks.GlobalDB>\n</Document>\n");
    s
}

/// `<Component Name=".."/>` elements of a symbol path.
fn components(path: &[String]) -> String {
    path.iter().fold(String::new(), |mut s, c| {
        let _ = write!(s, "<Component Name=\"{}\" />", esc(c));
        s
    })
}

/// Render a SimaticML tag table.
pub(crate) fn render_tags(u: &TagTable, lay: &Layout) -> String {
    let mut s = doc_head(lay);
    let _ = writeln!(
        s,
        "  <SW.Tags.PlcTagTable ID=\"0\">\n    <AttributeList><Name>{}</Name></AttributeList>\n    <ObjectList>",
        esc(&u.name)
    );
    for (i, (n, t, a)) in u.tags.iter().enumerate() {
        let id = lay.id_base + u32::try_from(i).unwrap_or(0);
        let _ = writeln!(
            s,
            "      <SW.Tags.PlcTag ID=\"{id:X}\" CompositionName=\"Tags\"><AttributeList><DataTypeName>{t}</DataTypeName><LogicalAddress>{a}</LogicalAddress><Name>{}</Name></AttributeList></SW.Tags.PlcTag>",
            esc(n)
        );
    }
    s.push_str("    </ObjectList>\n  </SW.Tags.PlcTagTable>\n</Document>\n");
    s
}

fn finish_text(s: &str, lay: &Layout) -> String {
    if !lay.trailing_ws {
        return s.to_owned();
    }
    let mut out = String::new();
    for line in s.lines() {
        out.push_str(line);
        if !line.is_empty() {
            out.push_str("  ");
        }
        out.push('\n');
    }
    out
}

/// Render an SCL external source.
pub(crate) fn render_scl(u: &SclUnit, lay: &Layout) -> String {
    let mut s = format!("{HEADER_TEXT}\n{}BEGIN\n", u.head);
    for st in &u.stmts {
        if lay.blank_lines {
            s.push('\n');
        }
        let _ = writeln!(s, "{}// LP:{}", lay.indent, st.el);
        if let Some(c) = &st.comment {
            let _ = writeln!(s, "{}// {c}", lay.indent);
        }
        s.push_str(&st.lines(&lay.indent));
    }
    let _ = writeln!(s, "{}", u.end);
    finish_text(&s, lay)
}

/// Render an SD `.s7dcl` code block.
pub(crate) fn render_sd(u: &SdUnit, lay: &Layout) -> String {
    let ind = if lay.indent == "\t" {
        "    ".to_owned()
    } else {
        lay.indent.clone()
    };
    let mut s = format!("{HEADER_TEXT}\n{}", u.head);
    for n in &u.nets {
        s.push('\n');
        if lay.blank_lines {
            s.push('\n');
        }
        match n {
            SdNet::Scl(st) => {
                let _ = writeln!(s, "{ind}{{ S7_Language := \"SCL\" }}\n{ind}NETWORK");
                let _ = writeln!(s, "{ind}{ind}// LP:{}", st.el);
                if let Some(c) = &st.comment {
                    let _ = writeln!(s, "{ind}{ind}// {c}");
                }
                s.push_str(&st.lines(&format!("{ind}{ind}")));
                let _ = writeln!(s, "{ind}END_NETWORK");
            }
            SdNet::Graph { el, lang, text } => {
                let _ = writeln!(s, "{ind}{{ S7_Language := \"{lang}\" }}\n{ind}NETWORK");
                let _ = writeln!(s, "{ind}{ind}// LP:{el}");
                for line in text.lines() {
                    let _ = writeln!(s, "{ind}{ind}{line}");
                }
                let _ = writeln!(s, "{ind}END_NETWORK");
            }
        }
    }
    let _ = writeln!(s, "{}", u.end);
    finish_text(&s, lay)
}

/// Render any unit with a layout.
pub(crate) fn render(u: &Unit, lay: &Layout) -> String {
    match u {
        Unit::Flg(x) => render_flg(x, lay),
        Unit::Scl(x) => render_scl(x, lay),
        Unit::Sd(x) => render_sd(x, lay),
        Unit::Tags(x) => render_tags(x, lay),
        Unit::Db(x) => render_db(x, lay),
        Unit::Raw { text, .. } => text.clone(),
    }
}
