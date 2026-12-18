//! SM-17: the reader's per-file scope is a cheap copy of the caller's scope (shared base
//! layer, `lp-model` LM-24). These tests show that
//!
//! - how the caller's scope is split into layers is not observable in the read result (every
//!   fixture, read with the same symbols held in one layer, all in a top layer, or split);
//! - reading never changes the caller's scope;
//! - the file's own units shadow and clash with the caller's symbols exactly as in one flat
//!   table, in document order (exact match first, then one case-folded match, else ambiguous).
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use lp_ir::{Sik, Type, Unit};
use lp_lower::dump;
use lp_lower::graph::LpCatalog;
use lp_model::scope::{GlobalScope, GlobalSymbol};
use lp_simaticml::{ReadOptions, SimaticFile, read};

fn fixtures() -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "xml"))
        .collect();
    v.sort();
    v
}

fn read_bytes(bytes: &[u8], path: &str, scope: &GlobalScope) -> SimaticFile {
    read(
        bytes,
        path,
        &ReadOptions::default(),
        scope,
        &LpCatalog::builtin(),
    )
}

/// Everything a consumer sees of a read: the IR dump, `unit.sem` hashes, diagnostics.
fn render(f: &SimaticFile) -> String {
    let mut s = dump::file(&f.lowered);
    for u in &f.lowered.units {
        let _ = writeln!(s, "{}  {}", u.sem_hash().unwrap().to_hex(), u.sik.as_str());
    }
    for d in f.lowered.all_diagnostics() {
        let _ = writeln!(s, "{d:?}");
    }
    let _ = writeln!(s, "{:?} {:?}", f.engineering_version, f.namespaces);
    s
}

/// The symbols of every fixture (pass 1 of a two-pass read), in a fixed order.
fn symbols() -> (Vec<Unit>, Vec<(Sik, lp_ir::Declaration)>) {
    let mut units = Vec::new();
    let mut tags = Vec::new();
    for p in fixtures() {
        let f = read_bytes(
            &std::fs::read(&p).unwrap(),
            &p.file_name().unwrap().to_string_lossy(),
            &GlobalScope::new(),
        );
        units.extend(f.lowered.units);
        tags.extend(f.lowered.tags);
    }
    (units, tags)
}

/// Adds the first `n` symbols (units, then tags) to `scope`, then the rest to `rest`.
fn fill(scope: &mut GlobalScope, rest: &mut GlobalScope, n: usize) {
    let (units, tags) = symbols();
    let mut i = 0;
    for u in &units {
        let target = if i < n { &mut *scope } else { &mut *rest };
        let _ = target.add_unit(u);
        i += 1;
    }
    for (sik, d) in &tags {
        let target = if i < n { &mut *scope } else { &mut *rest };
        let _ = target.add_tag(sik.clone(), d);
        i += 1;
    }
}

#[test]
fn layers_of_the_callers_scope_are_not_observable() {
    let (units, tags) = symbols();
    let total = units.len() + tags.len();
    assert!(total > 10, "fixtures define {total} symbols");

    // One layer: a fresh scope that owns its base.
    let mut flat = GlobalScope::new();
    fill(&mut flat, &mut GlobalScope::new(), total);
    // Everything in the top layer: the base is shared with `empty`, which stays alive.
    let empty = GlobalScope::new();
    let mut top_only = empty.clone();
    fill(&mut top_only, &mut GlobalScope::new(), total);
    // Split: the first half in the base, the rest on top (the base is shared with `half`).
    let mut split = GlobalScope::new();
    fill(&mut split, &mut GlobalScope::new(), total / 2);
    let half = split.clone();
    fill(&mut GlobalScope::new(), &mut split, total / 2);
    assert_eq!(flat, top_only);
    assert_eq!(flat, split);
    assert!(empty.blocks.is_empty());
    assert_eq!(format!("{flat:?}"), format!("{split:?}"));
    assert_eq!(
        half.blocks.len() + half.types.len() + half.tags.len(),
        total / 2
    );

    for p in fixtures() {
        let bytes = std::fs::read(&p).unwrap();
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        let before = format!("{flat:?}");
        let a = render(&read_bytes(&bytes, &name, &flat));
        assert_eq!(
            format!("{flat:?}"),
            before,
            "{name}: the caller's scope changed"
        );
        assert_eq!(
            a,
            render(&read_bytes(&bytes, &name, &flat)),
            "{name}: second read"
        );
        assert_eq!(
            a,
            render(&read_bytes(&bytes, &name, &top_only)),
            "{name}: top layer"
        );
        assert_eq!(
            a,
            render(&read_bytes(&bytes, &name, &split)),
            "{name}: split"
        );
    }
}

const IF: &str = "http://www.siemens.com/automation/Openness/SW/Interface/v5";

fn udt(name: &str) -> String {
    format!(
        r#"<SW.Types.PlcStruct ID="0"><AttributeList><Interface><Sections xmlns="{IF}"><Section Name="None"><Member Name="x" Datatype="Bool" /></Section></Sections></Interface><Name>{name}</Name></AttributeList></SW.Types.PlcStruct>"#
    )
}

/// An FB whose members `m_<i>` have the quoted types `types[i]`.
fn fb(name: &str, types: &[&str]) -> String {
    let mut members = String::new();
    for (i, t) in types.iter().enumerate() {
        let _ = write!(
            members,
            r#"<Member Name="m_{i}" Datatype="&quot;{t}&quot;" />"#
        );
    }
    format!(
        r#"<SW.Blocks.FB ID="1"><AttributeList><Interface><Sections xmlns="{IF}"><Section Name="Input" /><Section Name="Output" /><Section Name="InOut" /><Section Name="Static">{members}</Section><Section Name="Temp" /><Section Name="Constant" /></Sections></Interface><MemoryLayout>Optimized</MemoryLayout><Name>{name}</Name><Number>1</Number><ProgrammingLanguage>LAD</ProgrammingLanguage></AttributeList><ObjectList /></SW.Blocks.FB>"#
    )
}

fn doc(parts: &[String]) -> Vec<u8> {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- SYNTHETIC test input. -->\n<Document><Engineering version=\"V19\" />{}</Document>\n",
        parts.concat()
    )
    .into_bytes()
}

fn sik_of(name: &str) -> Sik {
    Sik::siemens_unit(&Sik::device("cpu0"), "", name)
}

fn member_types(f: &SimaticFile, unit: &str) -> Vec<Type> {
    let u = f
        .lowered
        .units
        .iter()
        .find(|u| u.name == unit)
        .unwrap_or_else(|| panic!("unit {unit}"));
    u.interface.iter().map(|d| d.ty.clone()).collect()
}

fn user(name: &str) -> Type {
    Type::UserType { sik: sik_of(name) }
}

fn unresolved(name: &str) -> Type {
    Type::Opaque {
        reason: format!("unresolved-type:\"{name}\""),
    }
}

/// The caller's scope: UDTs `Recipe` and `Gear` from another file.
fn callers_scope() -> GlobalScope {
    let f = read_bytes(
        &doc(&[udt("Recipe"), udt("Gear")]),
        "types.xml",
        &GlobalScope::new(),
    );
    let mut g = GlobalScope::new();
    for u in &f.lowered.units {
        let _ = g.add_unit(u);
    }
    g
}

#[test]
fn own_types_shadow_and_clash_as_in_one_table() {
    let ext = callers_scope();
    let keep = ext.clone();
    let types = ["Recipe", "recipe", "RECIPE", "GEAR", "Nothing"];
    // The file's own `recipe` comes before the FB: it is visible to the FB's interface.
    let f = read_bytes(
        &doc(&[udt("recipe"), fb("User", &types)]),
        "own_first.xml",
        &ext,
    );
    assert_eq!(
        member_types(&f, "User"),
        [
            user("Recipe"),        // exact: the caller's type
            user("recipe"),        // exact: the file's own type
            unresolved("RECIPE"),  // two spellings equal after folding: ambiguous
            user("Gear"),          // one folded match in the caller's scope
            unresolved("Nothing"), // missing
        ]
    );
    // The file's own `recipe` comes after the FB: not yet visible, `RECIPE` folds to `Recipe`.
    let g = read_bytes(
        &doc(&[fb("User", &types), udt("recipe")]),
        "own_after.xml",
        &ext,
    );
    assert_eq!(
        member_types(&g, "User"),
        [
            user("Recipe"),
            user("Recipe"),
            user("Recipe"),
            user("Gear"),
            unresolved("Nothing"),
        ]
    );
    // A file that defines `Recipe` again: a duplicate; the caller's (first) entry answers.
    let h = read_bytes(
        &doc(&[udt("Recipe"), fb("User", &["Recipe", "RECIPE"])]),
        "dup.xml",
        &ext,
    );
    assert_eq!(member_types(&h, "User"), [user("Recipe"), user("Recipe")]);
    // Reading changed nothing in the caller's scope.
    assert_eq!(ext, keep);
    assert_eq!(format!("{ext:?}"), format!("{:?}", callers_scope()));
    let names: Vec<&str> = ext
        .types
        .iter()
        .map(|s: &GlobalSymbol| s.name.as_str())
        .collect();
    assert_eq!(names, ["Recipe", "Gear"]);
}
