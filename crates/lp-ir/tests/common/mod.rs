//! Hand-built synthetic IR used by the golden and property tests.
//!
//! The same structures are rebuilt independently, as plain JSON, by
//! `tests/golden/compute_golden.py`, which computes the expected canonical bytes and hashes
//! with Python's `hashlib` only.
#![allow(dead_code, clippy::unwrap_used, reason = "test fixtures")]

use std::collections::{BTreeMap, BTreeSet};

use lp_ir::{
    Access, AccessScope, AccessSeg, ArtefactFormat, ArtefactPath, AttrClass, Body, Callee,
    ContentStatus, Declaration, Device, EdgeKind, Endpoint, ExportMethod, Expr, ExprPool, Fact,
    FactSource, GraphL2, Language, Literal, Location, NaryOp, Network, NetworkContent, NetworkOps,
    Node, NodeKey, Op, OpKind, OpOrder, OpaqueBody, OpaqueReason, PinIn, PinOut, Project,
    RuntimeGroup, Safety, SafetyClass, Scope, Sha256Digest, Sik, Snapshot, SourceRef, Task,
    TaskClass, TaskKind, TextL2, ToolVersions, Type, Unit, UnitKind, Vendor, VendorKey,
};

pub fn dev() -> Sik {
    Sik::device("cpu0")
}

pub fn unit_sik(name: &str) -> Sik {
    Sik::siemens_unit(&dev(), "", name)
}

pub fn tag(name: &str) -> Location {
    Location::decl(Sik::tag(&dev(), name), &[])
}

pub fn artefact_hash(name: &str) -> Sha256Digest {
    lp_canon::sha256(name.as_bytes())
}

pub fn src(file: &str, unit: &str, network: Option<u32>, uid: Option<u64>) -> SourceRef {
    let mut r = SourceRef::artefact(artefact_hash(file), file, ArtefactFormat::SimaticMl);
    r.unit = Some(unit_sik(unit));
    r.network_ordinal = network;
    r.vendor_key = uid.map_or(VendorKey::None, VendorKey::Uid);
    r
}

fn bool_static(name: &str) -> Declaration {
    let mut d = Declaration::new(name, Scope::Static, Type::elementary("Bool"));
    d.retentive = Fact::exported(false);
    d.safety = Safety::new(SafetyClass::Safety, "owner:f-block");
    d
}

fn operand(uid: u64, scope: AccessScope, names: &[&str]) -> Node {
    Node::Operand {
        key: NodeKey::Uid(uid),
        access: Access {
            scope,
            path: names
                .iter()
                .map(|n| AccessSeg::Field((*n).to_owned()))
                .collect(),
            constant: None,
        },
    }
}

fn instr(uid: u64, name: &str) -> Node {
    Node::Instr {
        key: NodeKey::Uid(uid),
        vendor_name: name.to_owned(),
        version: None,
        template_values: BTreeMap::new(),
        negated_pins: BTreeSet::new(),
        instance: None,
        disabled_eno: false,
        automatic_typed: BTreeSet::new(),
    }
}

/// L2 of the research/08 Excerpt A network (abridged: only the nodes and wires needed for
/// presentation tests; L3 below is the normative content).
pub fn excerpt_a_l2(uid_base: u64) -> GraphL2 {
    let u = |n: u64| uid_base + n;
    GraphL2 {
        nodes: vec![
            operand(u(21), AccessScope::GlobalVariable, &["estop_clear"]),
            operand(u(22), AccessScope::LocalVariable, &["last_estop_clear"]),
            operand(u(23), AccessScope::LocalVariable, &["faults_clear"]),
            instr(u(30), "NBox"),
            instr(u(31), "RCoil"),
        ],
        wires: vec![
            lp_ir::Wire {
                key: Some(NodeKey::Uid(u(40))),
                driver: Endpoint::IdentCon(NodeKey::Uid(u(21))),
                sinks: vec![Endpoint::NameCon {
                    node: NodeKey::Uid(u(30)),
                    pin: "in".into(),
                }],
            },
            lp_ir::Wire {
                key: Some(NodeKey::Uid(u(41))),
                driver: Endpoint::NameCon {
                    node: NodeKey::Uid(u(30)),
                    pin: "out".into(),
                },
                sinks: vec![Endpoint::NameCon {
                    node: NodeKey::Uid(u(31)),
                    pin: "in".into(),
                }],
            },
        ],
    }
}

/// L3 of the `IR_SPEC.md` §7.2 worked example (research/08 Excerpt A, `F_FBD`).
pub fn excerpt_a_ops() -> NetworkOps {
    let mut x = ExprPool::new();
    let t = x.true_().unwrap();
    let f = x.constant(Literal::bool(false)).unwrap();
    let estop = x.read(tag("estop_clear")).unwrap();
    let reset = x.read(tag("reset")).unwrap();
    let e1 = x
        .intern(Expr::OpResult {
            op: 0,
            pin: "out".into(),
        })
        .unwrap();
    let e2 = x
        .intern(Expr::OpResult {
            op: 2,
            pin: "out".into(),
        })
        .unwrap();
    let run = x
        .read(Location::db(unit_sik("DataToSafety"), &["run"]))
        .unwrap();
    let faults = x.read(Location::local("faults_clear", &[])).unwrap();
    let and = x.nary(NaryOp::And, vec![run, faults]).unwrap();
    let ops = vec![
        Op::new(
            OpKind::Edge {
                edge: EdgeKind::Falling,
                input: estop,
                mem: Location::local("last_estop_clear", &[]),
                out: None,
            },
            t,
        ),
        Op::new(
            OpKind::Assign {
                target: Location::local("faults_clear", &[]),
                value: f,
            },
            e1,
        ),
        Op::new(
            OpKind::Edge {
                edge: EdgeKind::Rising,
                input: reset,
                mem: Location::local("last_reset", &[]),
                out: None,
            },
            t,
        ),
        Op::new(
            OpKind::Assign {
                target: Location::local("faults_clear", &[]),
                value: t,
            },
            e2,
        ),
        Op::new(
            OpKind::Assign {
                target: Location::db(unit_sik("DataFromSafety"), &["running"]),
                value: and,
            },
            t,
        ),
        Op::new(
            OpKind::Assign {
                target: tag("interlock"),
                value: and,
            },
            t,
        ),
    ];
    NetworkOps {
        exprs: x,
        ops,
        order: OpOrder::Partial {
            before: [(0, 1), (2, 3)].into_iter().collect(),
        },
    }
}

/// FB `Main_Safety` (`F_FBD`) with the Excerpt A network.
pub fn unit_main_safety() -> Unit {
    let mut u = Unit::new(unit_sik("Main_Safety"), UnitKind::Fb, "Main_Safety");
    u.number = Some(Fact::exported(1));
    u.language = Fact::exported(Language::Fbd);
    u.safety = Safety::new(SafetyClass::Safety, "language:F_FBD");
    u.protection = Fact::exported(lp_ir::Protection::None);
    u.attributes
        .insert("ProgrammingLanguage", "F_FBD", AttrClass::Semantic);
    u.attributes
        .insert("HeaderVersion", "0.1", AttrClass::Presentation);
    u.interface = vec![
        bool_static("last_estop_clear"),
        bool_static("last_reset"),
        bool_static("faults_clear"),
    ];
    let mut net = Network::new(
        1,
        Fact::exported(Language::Fbd),
        NetworkContent::Graph(excerpt_a_l2(0)),
        excerpt_a_ops(),
    );
    net.provenance = vec![src("Main_Safety.xml", "Main_Safety", Some(1), None)];
    u.body = Some(Body::Networks(vec![net]));
    u.provenance = vec![src("Main_Safety.xml", "Main_Safety", None, None)];
    u
}

/// FC `Scale` (SCL): `#out := #in1 * 0.5; #count := #count + 1; #delay := T#500ms;`
pub fn unit_scale() -> Unit {
    let mut u = Unit::new(unit_sik("Scale"), UnitKind::Fc, "Scale");
    u.number = Some(Fact::exported(2));
    u.language = Fact::exported(Language::Scl);
    u.safety = Safety::new(SafetyClass::Standard, "language:SCL");
    u.protection = Fact::exported(lp_ir::Protection::None);
    let mut out = Declaration::new("out", Scope::Output, Type::elementary("Real"));
    out.retentive = Fact::exported(false);
    let mut count = Declaration::new("count", Scope::InOut, Type::elementary("Int"));
    count.retentive = Fact::known(true, FactSource::Inferred);
    let mut delay = Declaration::new("delay", Scope::Temp, Type::elementary("Time"));
    delay.start_value = Some(Fact::exported(Literal::duration_ns(0, Some("Time"))));
    u.interface = vec![
        Declaration::new("in1", Scope::Input, Type::elementary("Real")),
        out,
        count,
        delay,
    ];
    let mut x = ExprPool::new();
    let t = x.true_().unwrap();
    let in1 = x.read(Location::local("in1", &[])).unwrap();
    let half = x
        .constant(Literal::real32_from_decimal("0.5", Some("Real")).unwrap())
        .unwrap();
    let mul = x
        .intern(Expr::Binary {
            op: lp_ir::BinaryOp::Mul,
            lhs: in1,
            rhs: half,
        })
        .unwrap();
    let cnt = x.read(Location::local("count", &[])).unwrap();
    let one = x
        .constant(Literal::int(1, Some("Int")).with_spelling("16#1"))
        .unwrap();
    let add = x.nary(NaryOp::Add, vec![cnt, one]).unwrap();
    let ms = x
        .constant(Literal::duration_ns(500_000_000, Some("Time")).with_spelling("T#500ms"))
        .unwrap();
    let ops = vec![
        Op::new(
            OpKind::Assign {
                target: Location::local("out", &[]),
                value: mul,
            },
            t,
        ),
        Op::new(
            OpKind::Assign {
                target: Location::local("count", &[]),
                value: add,
            },
            t,
        ),
        Op::new(
            OpKind::Assign {
                target: Location::local("delay", &[]),
                value: ms,
            },
            t,
        ),
    ];
    let text = "#out := #in1 * 0.5;\n#count := #count + 16#1;\n#delay := T#500ms;\n";
    let net = Network::new(
        1,
        Fact::exported(Language::Scl),
        NetworkContent::Text(TextL2 {
            text: text.into(),
            tokens: Vec::new(),
        }),
        NetworkOps {
            exprs: x,
            ops,
            order: OpOrder::Sequential,
        },
    );
    u.body = Some(Body::Networks(vec![net]));
    u
}

/// FB `Vendor_Lib` (know-how protected): interface visible, body invisible.
pub fn unit_khp() -> Unit {
    let mut u = Unit::new(unit_sik("Vendor_Lib"), UnitKind::Fb, "Vendor_Lib");
    u.number = Some(Fact::exported(100));
    u.language = Fact::unknown("know-how-protected");
    u.safety = Safety::new(SafetyClass::Unknown, "know-how-protected");
    u.protection = Fact::exported(lp_ir::Protection::KnowHowProtected);
    u.interface = vec![Declaration::new(
        "enable",
        Scope::Input,
        Type::elementary("Bool"),
    )];
    u.body = Some(Body::Opaque(OpaqueBody {
        reason: OpaqueReason::KnowHowProtected,
        operand_set: Fact::unknown("invisible"),
        content_status: ContentStatus::Invisible,
        content_digest: None,
    }));
    u
}

/// Global DB `DataToSafety` (no body).
pub fn unit_db() -> Unit {
    let mut u = Unit::new(unit_sik("DataToSafety"), UnitKind::GlobalDb, "DataToSafety");
    u.number = Some(Fact::exported(5));
    u.language = Fact::exported(Language::Data);
    u.safety = Safety::new(SafetyClass::Standard, "language:DB");
    u.protection = Fact::exported(lp_ir::Protection::None);
    let mut run = Declaration::new("run", Scope::DbMember, Type::elementary("Bool"));
    run.start_value = Some(Fact::exported(Literal::bool(false).with_spelling("false")));
    run.retentive = Fact::exported(false);
    u.interface = vec![run];
    u
}

/// OB `Main` (LAD) calling the protected FB and `Scale`, guarded by a jump.
pub fn unit_main_ob() -> Unit {
    let mut u = Unit::new(unit_sik("Main"), UnitKind::Ob, "Main");
    u.number = Some(Fact::exported(1));
    u.language = Fact::exported(Language::Lad);
    u.safety = Safety::new(SafetyClass::Standard, "language:LAD");
    u.protection = Fact::exported(lp_ir::Protection::None);
    let mut x = ExprPool::new();
    let t = x.true_().unwrap();
    let en = x.read(tag("enable")).unwrap();
    let ops = vec![
        Op::new(
            OpKind::Call {
                callee: Callee::Unit(unit_sik("Vendor_Lib")),
                instance: Some(Location::db(unit_sik("Vendor_Lib_DB"), &[])),
                in_bind: [("enable".to_owned(), PinIn::Expr(en))]
                    .into_iter()
                    .collect(),
                inout_bind: BTreeMap::new(),
                out_bind: [("done".to_owned(), PinOut::NotSupplied)]
                    .into_iter()
                    .collect(),
                en: t,
            },
            t,
        ),
        Op::new(
            OpKind::Opaque {
                reason: OpaqueReason::UnknownInstruction,
                reads: [tag("enable"), Location::top()].into_iter().collect(),
                writes: [tag("lamp")].into_iter().collect(),
                state: Location::pseudo(lp_ir::PseudoKind::State, "n1.o1"),
                content_status: ContentStatus::Visible,
            },
            t,
        ),
    ];
    let mut op1 = ops;
    op1[1].widening.insert(lp_ir::Widening::CatalogueDefault);
    let net = Network::new(
        1,
        Fact::exported(Language::Lad),
        NetworkContent::Graph(GraphL2::default()),
        NetworkOps {
            exprs: x,
            ops: op1,
            order: OpOrder::Partial {
                before: BTreeSet::new(),
            },
        },
    );
    let empty = Network::new(
        2,
        Fact::exported(Language::Lad),
        NetworkContent::Empty,
        NetworkOps::empty_graph(),
    );
    u.body = Some(Body::Networks(vec![net, empty]));
    u
}

pub fn project() -> Project {
    let mut p = Project::new(Vendor::Siemens);
    p.engineering_version = Fact::exported("V19".into());
    let mut d = Device::new("cpu0");
    for u in [
        unit_main_safety(),
        unit_scale(),
        unit_khp(),
        unit_db(),
        unit_main_ob(),
    ] {
        d.units.insert(u.sik.clone(), u);
    }
    for name in ["estop_clear", "reset", "interlock", "enable", "lamp"] {
        let mut decl = Declaration::new(name, Scope::GlobalTag, Type::elementary("Bool"));
        decl.attributes
            .insert("TagTable", "Default tag table", AttrClass::Presentation);
        d.tags.insert(Sik::tag(&dev(), name), decl);
    }
    let mut ob1 = Task::new("Main");
    ob1.kind = Fact::known(TaskKind::ProgramCycle, FactSource::Inferred);
    ob1.roots = Fact::exported([unit_sik("Main")].into_iter().collect());
    ob1.class = Fact::exported(TaskClass::Standard);
    d.tasks.insert(Sik::task(&dev(), "Main"), ob1);
    let mut rtg = RuntimeGroup::new("RTG1");
    rtg.main_block = Fact::known(unit_sik("Main_Safety"), FactSource::User);
    rtg.members = [unit_sik("Main_Safety")].into_iter().collect();
    d.runtime_groups
        .insert(Sik::runtime_group(&dev(), "RTG1"), rtg);
    p.devices.insert(dev(), d);
    p
}

pub fn snapshot() -> Snapshot {
    let art = |path: &str| lp_ir::Artefact {
        path: ArtefactPath::new(path).unwrap(),
        sha256: artefact_hash(path),
        size: 1,
        format: ArtefactFormat::SimaticMl,
        format_keys: BTreeMap::new(),
        diagnostics: Vec::new(),
    };
    Snapshot {
        artefacts: vec![art("blocks/Main_Safety.xml"), art("blocks/Main.xml")],
        export_method: Fact::exported(ExportMethod::UserExport),
        tool_versions: ToolVersions::current("2026.12.0", "attr/2026.12.0"),
        project: project(),
        diagnostics: Vec::new(),
    }
}
