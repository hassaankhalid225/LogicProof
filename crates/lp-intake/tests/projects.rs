//! Multi-file projects: every self-authored folder in `tests/projects/` (synthetic; no vendor,
//! customer or third-party files) is ingested twice (determinism) and compared with
//! `tests/golden/<project>.dump` (inventory, units, model, diagnostics, hashes). Set
//! `LP_INTAKE_BLESS=1` to rewrite the golden files after review.
//!
//! Also: the plant project's model (tasks, F-runtime group, multi-instances, two OBs calling
//! one FC, standard code writing an F-DB), the folder source agrees with the in-memory one,
//! and duplicate and conflicting symbols across files fail closed.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::path::{Path, PathBuf};

use lp_intake::{FsSource, IngestOptions, Ingested, MemSource, ingest};
use lp_ir::{Severity, Sik};

fn projects_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/projects")
}

fn projects() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(projects_dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    v.sort();
    v
}

fn ingest_dir(dir: &Path) -> Ingested {
    ingest(&FsSource::new(dir).unwrap(), &IngestOptions::default())
}

/// Loads a folder into memory (same relative paths).
fn load(dir: &Path) -> MemSource {
    let mut m = MemSource::new();
    let mut stack = vec![(dir.to_path_buf(), String::new())];
    while let Some((d, prefix)) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            let name = e.file_name().into_string().unwrap();
            let rel = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            if e.file_type().unwrap().is_dir() {
                stack.push((e.path(), rel));
            } else {
                m.file(&rel, std::fs::read(e.path()).unwrap());
            }
        }
    }
    m
}

fn render(p: &Ingested) -> String {
    let mut s = p.dump().unwrap();
    s.push_str("\n# hashes\n");
    s.push_str(&p.hashes().unwrap());
    s.push('\n');
    s
}

#[allow(clippy::disallowed_methods, reason = "test-only bless switch")]
fn bless() -> bool {
    std::env::var_os("LP_INTAKE_BLESS").is_some()
}

#[test]
fn projects_match_golden_files() {
    let golden_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let mut failures = Vec::new();
    let dirs = projects();
    assert!(dirs.len() >= 2, "projects missing");
    for dir in &dirs {
        let a = ingest_dir(dir);
        let first = render(&a);
        assert_eq!(
            first,
            render(&ingest_dir(dir)),
            "non-deterministic: {dir:?}"
        );
        let json = a.to_json(true).unwrap();
        assert!(lp_canon::is_canonical(json.as_bytes()).unwrap());
        assert_eq!(json, ingest_dir(dir).to_json(true).unwrap());
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let golden = golden_dir.join(format!("{name}.dump"));
        if bless() {
            std::fs::create_dir_all(&golden_dir).unwrap();
            std::fs::write(&golden, &first).unwrap();
            continue;
        }
        match std::fs::read_to_string(&golden) {
            Ok(expected) if expected == first => {}
            Ok(_) => failures.push(format!("{name}: output differs")),
            Err(_) => failures.push(format!("{name}: golden file missing")),
        }
    }
    assert!(
        failures.is_empty(),
        "golden mismatches (rerun with LP_INTAKE_BLESS=1 after review):\n{}",
        failures.join("\n")
    );
}

#[test]
fn folder_and_memory_sources_agree() {
    for dir in projects() {
        let fs = ingest_dir(&dir);
        let mem = ingest(&load(&dir), &IngestOptions::default());
        assert_eq!(fs.to_json(false).unwrap(), mem.to_json(false).unwrap());
    }
}

fn unit(name: &str) -> Sik {
    Sik::siemens_unit(&Sik::device("cpu0"), "", name)
}

fn ctx(p: &Ingested, u: &str) -> Vec<String> {
    p.model
        .tasks
        .pou_contexts
        .get(&unit(u))
        .map(|s| s.iter().map(|c| c.as_str().to_owned()).collect())
        .unwrap_or_default()
}

#[test]
fn plant_model_links_tasks_groups_and_instances() {
    let p = ingest_dir(&projects_dir().join("plant"));
    assert!(!p.has_blocking(), "{}", p.dump().unwrap());
    assert!(p.link.converged);
    // Two OBs (tasks) call the same FC.
    assert_eq!(
        ctx(&p, "Scale"),
        ["dev:cpu0/task:Cyclic", "dev:cpu0/task:Main"]
    );
    assert_eq!(ctx(&p, "Motor"), ["dev:cpu0/task:Main"]);
    // The F-runtime group is inferred (not in block exports) and called from the cyclic OB.
    let rtgs = &p.model.tasks.runtime_groups;
    assert_eq!(rtgs.len(), 1);
    let g = rtgs.values().next().unwrap();
    assert!(
        format!("{:?}", g.calling_task).contains("task:Cyclic"),
        "{g:?}"
    );
    assert!(
        p.model
            .diagnostics
            .iter()
            .any(|d| d.code == "model.rtg-inferred")
    );
    // The group main block runs in the group's own context only: the calling OB's call is
    // its activation, not a second execution context (LM-17, ADR-0025 F-4).
    assert_eq!(ctx(&p, "SafetyMain"), ["dev:cpu0/rtg:SafetyMain"]);
    assert!(
        p.model
            .diagnostics
            .iter()
            .any(|d| d.code == "model.rtg-activation")
    );
    // Multi-instances, transitively, in the task of the instance DB's caller.
    for path in ["Line_DB", "Line_DB/m1", "Line_DB/m2", "Line_DB/m1/t"] {
        let n = p
            .model
            .instances
            .nodes
            .values()
            .find(|n| n.path.join("/") == path)
            .unwrap_or_else(|| panic!("{path} missing"));
        let c: Vec<&str> = n.contexts.iter().map(Sik::as_str).collect();
        assert_eq!(c, ["dev:cpu0/task:Main"], "{path}");
    }
    // Standard code feeding the safety DB is flagged.
    let d = p
        .model
        .diagnostics
        .iter()
        .find(|d| d.code == "model.standard-writes-safety-data")
        .unwrap();
    assert!(d.message.contains("unit:::Line"), "{}", d.message);
    // The UDT from another file types the DB member and the OB's in-out actual.
    let recipe = lp_ir::Type::UserType {
        sik: Sik::type_(&Sik::device("cpu0"), "Recipe"),
    };
    let ty = p
        .model
        .types
        .member_type(&recipe, &[lp_ir::Sel::Field("speed".to_owned())])
        .unwrap();
    assert!(format!("{ty:?}").contains("Int"), "{ty:?}");
    // The .s7res texts were applied to the .s7dcl block (presentation only).
    let sm = p.units().get(&unit("SafetyMain")).unwrap();
    assert!(format!("{:?}", sm.title).contains("Synthetic safety main block"));
}

fn mem(files: &[(&str, &str)]) -> MemSource {
    let mut m = MemSource::new();
    for (p, t) in files {
        m.file(p, *t);
    }
    m
}

const FC_A: &str = "FUNCTION \"Fc\" : Void\nVAR_INPUT x : Int; END_VAR\nVAR_OUTPUT y : Int; END_VAR\nBEGIN\n  #y := #x;\nEND_FUNCTION\n";
const FB_CALLER: &str = "FUNCTION_BLOCK \"Caller\"\nVAR v : Int; END_VAR\nBEGIN\n  \"Fc\"(x := 1, y => #v);\nEND_FUNCTION_BLOCK\n";

fn codes(p: &Ingested) -> Vec<(String, Severity)> {
    p.link
        .diagnostics
        .iter()
        .map(|d| (d.code.clone(), d.severity))
        .collect()
}

#[test]
fn identical_duplicates_are_blocking_and_kept() {
    let p = ingest(
        &mem(&[("a/fc.scl", FC_A), ("b/fc.scl", FC_A), ("c.scl", FB_CALLER)]),
        &IngestOptions::default(),
    );
    assert!(p.has_blocking());
    assert!(codes(&p).contains(&("link.duplicate-unit".to_owned(), Severity::Blocking)));
    let def = p.link.definitions.get(&unit("Fc")).unwrap();
    assert_eq!(def.status(), "duplicate-identical");
    assert_eq!(def.paths(), ["a/fc.scl", "b/fc.scl"]);
    // The kept definition is resolvable: the call edge goes to the unit.
    assert!(p.model.calls.callees.contains_key(&unit("Caller")));
}

#[test]
fn conflicting_definitions_fail_closed() {
    let other = FC_A.replace("#y := #x;", "#y := #x + 1;");
    let p = ingest(
        &mem(&[
            ("a/fc.scl", FC_A),
            ("b/fc.scl", &other),
            ("c.scl", FB_CALLER),
        ]),
        &IngestOptions::default(),
    );
    assert!(p.has_blocking());
    assert!(codes(&p).contains(&(
        "link.conflicting-definitions".to_owned(),
        Severity::Blocking
    )));
    let u = p.units().get(&unit("Fc")).unwrap();
    assert!(matches!(u.body, Some(lp_ir::Body::Opaque(_))));
    // A caller of the conflicting FC may reach unknown code.
    let reach = p.model.calls.reach([&unit("Caller")]);
    assert!(reach.1, "a conflicting callee must count as unknown code");
    // The conflict is stable whatever the order of the two files.
    let q = ingest(
        &mem(&[
            ("a/fc.scl", &other),
            ("b/fc.scl", FC_A),
            ("c.scl", FB_CALLER),
        ]),
        &IngestOptions::default(),
    );
    assert_eq!(p.project_sem(), q.project_sem());
}

#[test]
fn duplicate_tags_and_case_clashes() {
    let tags = |name: &str, addr: &str| {
        format!(
            "<Document><SW.Tags.PlcTagTable ID=\"0\"><AttributeList><Name>{name}</Name></AttributeList><ObjectList>\
             <SW.Tags.PlcTag ID=\"1\" CompositionName=\"Tags\"><AttributeList><DataTypeName>Bool</DataTypeName>\
             <LogicalAddress>{addr}</LogicalAddress><Name>start</Name></AttributeList></SW.Tags.PlcTag>\
             </ObjectList></SW.Tags.PlcTagTable></Document>"
        )
    };
    let p = ingest(
        &mem(&[
            ("t1.xml", &tags("T1", "%I0.0")),
            ("t2.xml", &tags("T2", "%I0.1")),
        ]),
        &IngestOptions::default(),
    );
    assert!(p.has_blocking());
    let c = codes(&p);
    assert!(
        c.iter()
            .any(|(k, s)| k.starts_with("link.") && *s == Severity::Blocking),
        "{c:?}"
    );
    let clash = ingest(
        &mem(&[
            ("a.scl", FC_A),
            ("b.scl", &FC_A.replace("\"Fc\"", "\"FC\"")),
        ]),
        &IngestOptions::default(),
    );
    assert!(
        codes(&clash).iter().any(|(k, _)| k == "link.case-clash"),
        "{:?}",
        codes(&clash)
    );
}

#[test]
fn skipped_files_block_but_the_rest_is_linked() {
    let mut m = mem(&[("fc.scl", FC_A), ("caller.scl", FB_CALLER)]);
    m.insert(&["link.scl"], lp_intake::MemNode::Symlink);
    m.file("big.scl", vec![b' '; 300]);
    let options = IngestOptions {
        limits: lp_intake::IntakeLimits::DEFAULT.with_max_file_bytes(299),
        ..IngestOptions::default()
    };
    let p = ingest(&m, &options);
    assert!(p.has_blocking());
    assert!(p.inventory.has_blocking());
    assert_eq!(p.units().len(), 2);
    let empty = ingest(&mem(&[("README.md", "x")]), &IngestOptions::default());
    assert!(
        empty
            .diagnostics
            .iter()
            .any(|d| d.code == "intake.no-artefacts")
    );
}

#[cfg(unix)]
#[test]
fn real_symlinks_are_never_followed() {
    let base = Path::new(env!("CARGO_TARGET_TMPDIR")).join("intake-symlinks");
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("root");
    let outside = base.join("outside");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secret.scl"), FC_A).unwrap();
    std::fs::write(root.join("fc.scl"), FB_CALLER).unwrap();
    std::os::unix::fs::symlink(outside.join("secret.scl"), root.join("file-link.scl")).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("dir-link")).unwrap();
    std::os::unix::fs::symlink("../outside", root.join("rel-link")).unwrap();
    let p = ingest_dir(&root);
    let skipped: Vec<&str> = p
        .inventory
        .entries
        .iter()
        .filter(|e| e.reason.starts_with("symlink-not-followed"))
        .map(|e| e.path.as_str())
        .collect();
    assert_eq!(skipped, ["dir-link", "file-link.scl", "rel-link"]);
    assert!(!p.units().contains_key(&unit("Fc")));
    assert!(p.has_blocking());
    // A root that is itself a link is refused.
    std::os::unix::fs::symlink(&root, base.join("root-link")).unwrap();
    assert!(FsSource::new(base.join("root-link")).is_err());
}

const NS_A: &str = "NAMESPACE Plant.A\nFUNCTION_BLOCK \"Valve\"\nVAR_INPUT open : Bool; END_VAR\nBEGIN\nEND_FUNCTION_BLOCK\nEND_NAMESPACE\n";
const NS_B: &str = "NAMESPACE Plant.B\nFUNCTION_BLOCK \"Valve\"\nVAR_INPUT open : Bool; shut : Bool; END_VAR\nBEGIN\nEND_FUNCTION_BLOCK\nEND_NAMESPACE\n";
const NS_USE: &str = "NAMESPACE Plant.B\nFUNCTION_BLOCK \"User\"\nVAR v : \"Valve\"; END_VAR\nBEGIN\n#v(open := TRUE);\nEND_FUNCTION_BLOCK\nEND_NAMESPACE\n\
                      FUNCTION_BLOCK \"Root\"\nVAR x : \"Plant.A.Valve\"; END_VAR\nBEGIN\n#x(open := TRUE);\nEND_FUNCTION_BLOCK\n";

const NS_DB: &str =
    "NAMESPACE Plant.B\nDATA_BLOCK \"Valve_DB\"\n\"Valve\"\nBEGIN\nEND_DATA_BLOCK\nEND_NAMESPACE\n";

#[test]
fn same_block_name_in_two_namespaces_in_two_files_stays_apart() {
    let p = ingest(
        &mem(&[
            ("a.scl", NS_A),
            ("b.scl", NS_B),
            ("use.scl", NS_USE),
            ("db.scl", NS_DB),
        ]),
        &IngestOptions::default(),
    );
    assert!(p.link.diagnostics.is_empty(), "{:?}", codes(&p));
    assert!(!p.has_blocking(), "{}", p.dump().unwrap());
    let dev = Sik::device("cpu0");
    let a = Sik::siemens_unit(&dev, "Plant.A", "Valve");
    let b = Sik::siemens_unit(&dev, "Plant.B", "Valve");
    assert_ne!(a, b);
    assert!(p.units().contains_key(&a) && p.units().contains_key(&b));
    let callees = |u: &Sik| p.model.calls.callees.get(u).cloned().unwrap_or_default();
    let user = Sik::siemens_unit(&dev, "Plant.B", "User");
    assert_eq!(
        callees(&user).into_iter().collect::<Vec<_>>(),
        std::slice::from_ref(&b)
    );
    assert_eq!(callees(&unit("Root")).into_iter().collect::<Vec<_>>(), [a]);
    // The instance DB inside Plant.B is an instance of Plant.B's Valve, not Plant.A's.
    let db = p
        .model
        .instances
        .nodes
        .values()
        .find(|n| n.path == ["Valve_DB"])
        .unwrap();
    assert_eq!(db.ty, lp_model::instances::InstanceType::Fb(b));
}

#[test]
fn link_registration_matches_lp_lower_namespace_rule() {
    let p = ingest(
        &mem(&[("a.scl", NS_A), ("b.scl", NS_B), ("use.scl", NS_USE)]),
        &IngestOptions::default(),
    );
    let mut ours = lp_model::scope::GlobalScope::new();
    let mut theirs = lp_model::scope::GlobalScope::new();
    // The merged units (each held once after linking, LM-21) registered with both rules.
    let lowered = lp_model::LoweredArtefact {
        units: p.units().values().cloned().collect(),
        tags: p.tags().clone(),
        ..lp_model::LoweredArtefact::default()
    };
    lowered.register(&mut ours);
    for u in &lowered.units {
        let _ = lp_lower::namespace::register_unit(&mut theirs, u);
    }
    for (sik, d) in &lowered.tags {
        let _ = theirs.add_tag(sik.clone(), d);
    }
    assert!(lowered.units.len() >= 3, "{:?}", p.units().keys());
    assert_eq!(ours, theirs);
}
