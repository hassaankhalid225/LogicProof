//! Property tests of the SimaticML reader (`IR_SPEC.md` IR-32, IR-23; FR-004):
//! - renumbering `UId`s (consistently), reordering XML attributes, changing whitespace between
//!   elements and changing `DocumentInfo`/`Created`/`Engineering version`, titles and comments
//!   does not change any `unit.sem`;
//! - shuffling the order of `Parts` and of `Wires` does not change `unit.sem` (the wiring, not
//!   the document order, orders a graph network, IR-23);
//! - negating one contact changes `unit.sem`;
//! - reading arbitrary bytes never panics and is deterministic.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::collections::BTreeMap;
use std::path::Path;

use lp_simaticml::read_default;
use proptest::prelude::*;

const FIXTURES: [&str; 3] = ["s01_lad.xml", "s01_ffbd.xml", "scl_block.xml"];

fn fixture(name: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap()
}

/// `unit.sem` of every unit, keyed by SIK. Panics if the file has blocking diagnostics.
fn sems(xml: &str) -> BTreeMap<String, String> {
    let f = read_default(xml.as_bytes(), "x.xml");
    let blocking: Vec<_> = f
        .lowered
        .all_diagnostics()
        .filter(|d| d.severity == lp_ir::Severity::Blocking)
        .map(|d| format!("{}: {}", d.code, d.message))
        .collect();
    assert!(blocking.is_empty(), "blocking diagnostics: {blocking:?}");
    assert!(f.lowered.lossless);
    f.lowered
        .units
        .iter()
        .map(|u| (u.sik.as_str().to_owned(), u.sem_hash().unwrap().to_hex()))
        .collect()
}

/// Deterministic pseudo-random sequence (`SplitMix64`) from a proptest seed.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % (n.max(1) as u64)).unwrap()
    }
    fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = self.below(i + 1);
            v.swap(i, j);
        }
    }
}

/// Replaces every `UId="n"` with a value from a random injective map (consistent across the
/// file, so wires still reference the same parts).
fn renumber_uids(xml: &str, rng: &mut Rng) -> String {
    let mut map: BTreeMap<String, u64> = BTreeMap::new();
    let mut used = std::collections::BTreeSet::new();
    let mut out = String::new();
    let mut rest = xml;
    while let Some(i) = rest.find("UId=\"") {
        out.push_str(&rest[..i + 5]);
        rest = &rest[i + 5..];
        let end = rest.find('"').unwrap();
        let old = &rest[..end];
        let new = *map.entry(old.to_owned()).or_insert_with(|| {
            loop {
                let candidate = 1 + rng.next() % 1_000_000;
                if used.insert(candidate) {
                    break candidate;
                }
            }
        });
        out.push_str(&new.to_string());
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// Shuffles the attributes of every start tag that has more than one.
fn shuffle_attributes(xml: &str, rng: &mut Rng) -> String {
    let mut out = String::new();
    let mut rest = xml;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.find('>').unwrap();
        let tag = &rest[..=end];
        rest = &rest[end + 1..];
        if tag.starts_with("</") || tag.starts_with("<?") || tag.starts_with("<!") {
            out.push_str(tag);
            continue;
        }
        let self_closing = tag.ends_with("/>");
        let inner = tag
            .trim_start_matches('<')
            .trim_end_matches('>')
            .trim_end_matches('/')
            .trim_end();
        let (name, attrs) = inner.split_once(' ').unwrap_or((inner, ""));
        // Attribute values in the fixtures contain no `"`; split on `" ` boundaries.
        let mut parts: Vec<String> = attrs
            .split_inclusive('"')
            .collect::<Vec<_>>()
            .chunks(2)
            .map(|c| c.concat().trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        rng.shuffle(&mut parts);
        out.push('<');
        out.push_str(name);
        for p in &parts {
            out.push(' ');
            out.push_str(p);
        }
        out.push_str(if self_closing { " />" } else { ">" });
    }
    out.push_str(rest);
    out
}

/// Adds whitespace between adjacent tags (never inside text content) and may switch to CRLF.
fn change_whitespace(xml: &str, rng: &mut Rng) -> String {
    const WS: [&str; 4] = ["", "\n", "  ", "\n\t\t  "];
    let mut out = String::new();
    let mut parts = xml.split("><").peekable();
    while let Some(p) = parts.next() {
        out.push_str(p);
        if parts.peek().is_some() {
            out.push('>');
            out.push_str(WS[rng.below(WS.len())]);
            out.push('<');
        }
    }
    if rng.below(2) == 0 {
        out = out.replace('\n', "\r\n");
    }
    out
}

/// Changes presentation-only content: `Created`, `ExportSetting`, `Engineering version`,
/// titles/comments (`<Text>` of `MultilingualTextItem`s) and `ID` attributes.
fn change_noise(xml: &str, rng: &mut Rng) -> String {
    let n = rng.next() % 1000;
    let mut s = xml
        .replace(
            "2026-12-01T10:00:00.0000000Z",
            &format!("2031-01-{:02}T08:00:00.0000000Z", 1 + n % 28),
        )
        .replace("WithDefaults", "None")
        .replace("synthetic block", &format!("changed comment {n}"))
        .replace(" title</Text>", &format!(" title {n}</Text>"));
    for v in ["V16", "V19", "V21"] {
        s = s.replace(
            &format!("<Engineering version=\"{v}\""),
            "<Engineering version=\"V20\"",
        );
    }
    // `ID` attributes (not `UId`).
    s.replace(" ID=\"", &format!(" ID=\"{n}"))
}

/// Shuffles the children of every `<Parts>` and `<Wires>` element (one line each in the
/// fixtures).
fn shuffle_parts_and_wires(xml: &str, rng: &mut Rng) -> String {
    let mut s = xml.to_owned();
    for (open, close, child) in [
        ("<Parts>", "</Parts>", "<Part"),
        ("<Wires>", "</Wires>", "<Wire "),
    ] {
        let mut out = String::new();
        let mut rest = s.as_str();
        while let Some(i) = rest.find(open) {
            out.push_str(&rest[..i + open.len()]);
            rest = &rest[i + open.len()..];
            let end = rest.find(close).unwrap();
            let body = &rest[..end];
            rest = &rest[end..];
            out.push_str(&shuffle_children(body, child, rng));
        }
        out.push_str(rest);
        s = out;
    }
    s
}

/// Splits `body` into top-level children (`<Access`, `<Part`, `<Call` for parts; `<Wire` for
/// wires) and shuffles them.
fn shuffle_children(body: &str, child: &str, rng: &mut Rng) -> String {
    let starts: &[&str] = if child == "<Part" {
        &["<Access ", "<Part ", "<Call "]
    } else {
        &["<Wire "]
    };
    let mut items: Vec<String> = Vec::new();
    let mut depth = 0usize;
    let mut cur = String::new();
    let mut rest = body;
    while !rest.is_empty() {
        let i = rest.find('<').unwrap_or(rest.len());
        cur.push_str(&rest[..i]);
        rest = &rest[i..];
        if rest.is_empty() {
            break;
        }
        let end = rest.find('>').unwrap();
        let tag = &rest[..=end];
        rest = &rest[end + 1..];
        let top_start = depth == 0 && starts.iter().any(|s| tag.starts_with(s));
        if top_start && !cur.trim().is_empty() {
            items.push(std::mem::take(&mut cur));
        }
        cur.push_str(tag);
        if tag.starts_with("</") {
            depth -= 1;
        } else if !tag.ends_with("/>") {
            depth += 1;
        }
    }
    if !cur.trim().is_empty() {
        items.push(cur);
    }
    rng.shuffle(&mut items);
    items.concat()
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

    #[test]
    fn noise_does_not_change_unit_sem(seed in any::<u64>(), which in 0usize..FIXTURES.len(), mask in 1u8..32) {
        let original = fixture(FIXTURES[which]);
        let expected = sems(&original);
        let mut rng = Rng(seed);
        // The SCL fixture has no `Parts`/`Wires`: always pick another transformation too.
        let mask = if which == 2 { (mask & !8) | 1 } else { mask };
        let mut x = original.clone();
        if mask & 1 != 0 { x = renumber_uids(&x, &mut rng); }
        if mask & 2 != 0 { x = shuffle_attributes(&x, &mut rng); }
        if mask & 4 != 0 { x = change_noise(&x, &mut rng); }
        if mask & 8 != 0 && which != 2 { x = shuffle_parts_and_wires(&x, &mut rng); }
        if mask & 16 != 0 { x = change_whitespace(&x, &mut rng); }
        prop_assert_ne!(&x, &original);
        prop_assert_eq!(sems(&x), expected);
    }

    #[test]
    fn arbitrary_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..2048)) {
        let a = read_default(&bytes, "fuzz.xml");
        let b = read_default(&bytes, "fuzz.xml");
        prop_assert_eq!(a, b);
    }

    #[test]
    fn mutated_fixture_never_panics(seed in any::<u64>(), which in 0usize..FIXTURES.len()) {
        // Byte-level damage to a valid document: truncation and single-byte changes.
        let mut bytes = fixture(FIXTURES[which]).into_bytes();
        let mut rng = Rng(seed);
        for _ in 0..4 {
            let i = rng.below(bytes.len());
            bytes[i] = u8::try_from(rng.next() % 256).unwrap();
        }
        let cut = rng.below(bytes.len() + 1);
        bytes.truncate(cut.max(bytes.len() / 2));
        let a = read_default(&bytes, "m.xml");
        let b = read_default(&bytes, "m.xml");
        prop_assert_eq!(a, b);
    }
}

#[test]
fn negating_one_contact_changes_unit_sem() {
    let original = fixture("s01_lad.xml");
    // The first plain contact of network 1 (`#start`) becomes a normally-closed contact.
    let marker = "<Part Name=\"Contact\" UId=\"25\" />";
    assert!(original.contains(marker));
    let changed = original.replacen(
        marker,
        "<Part Name=\"Contact\" UId=\"25\"><Negated Name=\"operand\" /></Part>",
        1,
    );
    assert_ne!(sems(&original), sems(&changed));
}

#[test]
fn swapping_two_operands_changes_unit_sem() {
    // Same graph, `#start` and `#stop` exchanged: a different equation.
    let original = fixture("s01_lad.xml");
    let changed = original
        .replacen(
            "<Component Name=\"start\" />",
            "<Component Name=\"@@\" />",
            1,
        )
        .replacen(
            "<Component Name=\"stop\" />",
            "<Component Name=\"start\" />",
            1,
        )
        .replacen(
            "<Component Name=\"@@\" />",
            "<Component Name=\"stop\" />",
            1,
        );
    assert_ne!(sems(&original), sems(&changed));
}

#[test]
fn changing_a_start_value_changes_unit_sem() {
    let original = fixture("s01_lad.xml");
    let changed = original.replacen(
        "<StartValue>7</StartValue>",
        "<StartValue>8</StartValue>",
        1,
    );
    assert_ne!(original, changed);
    assert_ne!(sems(&original), sems(&changed));
}

#[test]
fn constant_index_of_an_unresolved_global_is_kept() {
    // `"Err".Bit[700]` with `Err` unknown: the index stays a selector, so 700 → 701 is a change.
    let net = |ix: u32| {
        format!(
            "<SW.Blocks.CompileUnit ID=\"1\"><AttributeList><NetworkSource>\
             <FlgNet xmlns=\"http://www.siemens.com/automation/Openness/SW/NetworkSource/FlgNet/v5\"><Parts>\
             <Access Scope=\"GlobalVariable\" UId=\"21\"><Symbol><Component Name=\"Err\"/>\
             <Component Name=\"Bit\" AccessModifier=\"Array\"><Access Scope=\"LiteralConstant\"><Constant>\
             <ConstantType>DInt</ConstantType><ConstantValue>{ix}</ConstantValue></Constant></Access>\
             </Component></Symbol></Access><Part Name=\"Coil\" UId=\"22\"/></Parts><Wires>\
             <Wire UId=\"23\"><Powerrail/><NameCon UId=\"22\" Name=\"in\"/></Wire>\
             <Wire UId=\"24\"><IdentCon UId=\"21\"/><NameCon UId=\"22\" Name=\"operand\"/></Wire>\
             </Wires></FlgNet></NetworkSource><ProgrammingLanguage>LAD</ProgrammingLanguage>\
             </AttributeList></SW.Blocks.CompileUnit>"
        )
    };
    let a = read_default(net(700).as_bytes(), "n.xml");
    let b = read_default(net(701).as_bytes(), "n.xml");
    let dump = lp_lower::dump::file(&a.lowered);
    assert!(
        dump.contains("<unresolved:Err>.Bit[700] := BOOL#TRUE"),
        "{dump}"
    );
    assert_ne!(
        a.lowered.units[0].sem_hash().unwrap(),
        b.lowered.units[0].sem_hash().unwrap()
    );
}
