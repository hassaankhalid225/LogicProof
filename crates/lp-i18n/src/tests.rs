use std::collections::BTreeSet;

use proptest::prelude::*;

use super::*;

fn locales_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales")
}

#[test]
fn every_ftl_file_is_embedded_and_current() {
    let mut on_disk = BTreeSet::new();
    for lang in Lang::ALL {
        let dir = locales_dir().join(lang.as_str());
        for e in std::fs::read_dir(&dir).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "ftl") {
                let name = p.file_name().unwrap().to_string_lossy().into_owned();
                let text = std::fs::read_to_string(&p).unwrap();
                let embedded = SOURCES
                    .iter()
                    .find(|s| s.lang == lang && s.file == name)
                    .unwrap_or_else(|| panic!("locales/{lang}/{name} is not embedded"));
                assert_eq!(embedded.text, text, "{lang}/{name}");
                on_disk.insert((lang, name));
            }
        }
    }
    assert_eq!(on_disk.len(), SOURCES.len());
}

#[test]
fn catalogue_loads_with_the_same_ids_in_every_language() {
    let c = catalog().unwrap();
    let en = c.ids(Lang::En);
    assert!(en.len() > 400, "{}", en.len());
    assert_eq!(c.ids(Lang::De), en, "NFR-070: every key in every locale");
    for file in ["web.ftl", "render.ftl", "report.ftl", "rules.ftl"] {
        let ids = |l: Lang| {
            message_ids(
                SOURCES
                    .iter()
                    .find(|s| s.lang == l && s.file == file)
                    .unwrap()
                    .text,
            )
        };
        assert_eq!(ids(Lang::En), ids(Lang::De), "{file}: same ids, same order");
    }
}

#[test]
fn messages_without_arguments_format_cleanly() {
    let c = catalog().unwrap();
    for s in SOURCES {
        for line in s.text.lines() {
            let Some(id) = message_ids(line).pop() else {
                continue;
            };
            let text = c.text(s.lang, &id);
            assert!(!text.starts_with('['), "{id}");
            assert!(!text.contains('\u{2068}') && !text.contains('\u{2069}'));
            if !line.contains('$') {
                assert_eq!(c.problems(s.lang, &Msg::new(&id)), Vec::<String>::new());
            }
        }
    }
}

#[test]
fn arguments_and_fallback() {
    let c = catalog().unwrap();
    let m = Msg::new("render-diff-title")
        .with("unit", "Main")
        .with("net", 3_i64);
    assert_eq!(
        c.format(Lang::En, &m),
        "Main, network 3: old and new version side by side"
    );
    assert_eq!(
        c.format(Lang::De, &m),
        "Main, Netzwerk 3: alte und neue Version nebeneinander"
    );
    assert_eq!(c.text(Lang::De, "no-such-message"), "[no-such-message]");
    assert!(!c.has(Lang::En, "no-such-message"));
    // A missing argument is visible in the text and reported.
    assert!(
        !c.problems(Lang::En, &Msg::new("render-diff-title"))
            .is_empty()
    );
}

#[test]
fn report_and_render_files_use_decision_support_wording() {
    // The disclaimer (PRD §8.3 H) and quoted regulation text are the only places where these
    // words may appear (FR-070).
    let allowed = ["report-disclaimer", "report-h-text"];
    for s in SOURCES.iter().filter(|s| s.file != "web.ftl") {
        for line in s.text.lines().filter(|l| !l.starts_with('#')) {
            if allowed.iter().any(|a| line.starts_with(a)) {
                continue;
            }
            let lower = line.to_lowercase();
            for banned in [
                "certif",
                "guarantee",
                "ensur",
                "compliant",
                "compliance",
                "zertifizi",
                "garantier",
                "gewährleist",
                "konform",
                "stellt sicher",
                "beweist",
            ] {
                assert!(
                    !lower.contains(banned),
                    "{}/{}: {banned} in {line}",
                    s.lang,
                    s.file
                );
            }
        }
    }
}

#[test]
fn msg_canonical_form() {
    let m = Msg::new("x").with("b", 2_i64).with("a", "t");
    assert_eq!(
        lp_canon::to_canonical_string(&m.to_value()),
        r#"{"args":{"a":"t","b":2},"id":"x"}"#
    );
    assert_eq!(Lang::parse("de"), Some(Lang::De));
    assert_eq!(Lang::parse("de-DE"), None);
    assert_eq!(Lang::De.to_string(), "de");
}

#[test]
fn integers_have_fixed_grouping() {
    assert_eq!(format_int(Lang::En, 0), "0");
    assert_eq!(format_int(Lang::En, 999), "999");
    assert_eq!(format_int(Lang::En, 1234), "1,234");
    assert_eq!(format_int(Lang::De, 1_234_567), "1.234.567");
    assert_eq!(format_int(Lang::De, -1000), "-1.000");
    assert_eq!(format_int(Lang::En, i64::MIN), "-9,223,372,036,854,775,808");
}

#[test]
fn a_broken_source_is_reported() {
    let bad = [Source {
        lang: Lang::En,
        file: "x.ftl",
        text: "a = 1\na = 2\n",
    }];
    assert!(Catalog::from_sources(&bad).is_err());
    let syntax = [Source {
        lang: Lang::De,
        file: "y.ftl",
        text: "a = { $\n",
    }];
    assert!(Catalog::from_sources(&syntax).is_err());
}

proptest! {
    #[test]
    fn grouping_only_inserts_separators(n in any::<i64>(), de in any::<bool>()) {
        let lang = if de { Lang::De } else { Lang::En };
        let sep = if de { '.' } else { ',' };
        let s = format_int(lang, n);
        prop_assert_eq!(s.replace(sep, ""), n.to_string());
        prop_assert_eq!(format_int(lang, n), s);
    }

    #[test]
    fn formatting_is_a_pure_function(unit in "[A-Za-z0-9_]{0,12}", net in 0_i64..10_000) {
        let c = catalog().unwrap();
        let m = Msg::new("render-diff-title").with("unit", unit).with("net", net);
        for lang in Lang::ALL {
            prop_assert_eq!(c.format(lang, &m), c.format(lang, &m.clone()));
        }
    }
}
