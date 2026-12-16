//! Token-aware name matching for RC-02 (RULES.md §RC-02): a name or comment is split into
//! tokens at every character that is not a letter or digit, at lower→upper case changes
//! (`BypassReq` → `bypass`, `req`) and at letter↔digit changes (`Mute2` → `mute`, `2`);
//! tokens are lower-cased (Unicode lower case of the pinned toolchain; no locale). A token
//! matches if it equals a whole-token entry or starts with a stem. Deterministic, no fuzzy
//! matching: a misspelled or abbreviated name (`BYP_1`) does not match (a documented limit).

/// The tokens of `text`, lower-cased, in order.
pub fn tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut prev: Option<char> = None;
    for c in text.chars() {
        if !c.is_alphanumeric() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            prev = None;
            continue;
        }
        if let Some(p) = prev {
            let case_break = p.is_lowercase() && c.is_uppercase();
            let digit_break = p.is_ascii_digit() != c.is_ascii_digit();
            if (case_break || digit_break) && !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        }
        cur.extend(c.to_lowercase());
        prev = Some(c);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// The first token of `text` that matches, with the entry it matched (`stem*` or `token`).
pub fn matches(text: &str, stems: &[String], whole: &[String]) -> Option<(String, String)> {
    tokens(text).into_iter().find_map(|t| {
        if let Some(w) = whole.iter().find(|w| **w == t) {
            return Some((t.clone(), w.clone()));
        }
        stems
            .iter()
            .find(|s| t.starts_with(s.as_str()))
            .map(|s| (t.clone(), format!("{s}*")))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| (*x).to_owned()).collect()
    }

    #[test]
    fn splits_words_case_and_digits() {
        assert_eq!(
            tokens("\"HMI\".BypassReq_2"),
            v(&["hmi", "bypass", "req", "2"])
        );
        assert_eq!(tokens("Mute2Active"), v(&["mute", "2", "active"]));
        assert_eq!(tokens("LC_Überbrückung"), v(&["lc", "überbrückung"]));
        assert_eq!(tokens(""), Vec::<String>::new());
    }

    #[test]
    fn positive_and_negative_matches() {
        let stems = v(&["bypass", "muting", "overrid", "ueberbr", "überbr"]);
        let whole = v(&["mute", "muted", "override"]);
        for yes in [
            "Bypass",
            "Door_Bypassed",
            "MutingActive",
            "\"HMI\".mute",
            "OverrideSpeed",
            "LC_Ueberbrueckung",
            "Tür_überbrücken",
        ] {
            assert!(matches(yes, &stems, &whole).is_some(), "{yes}");
        }
        for no in [
            "Mutex_Lock",
            "Commute",
            "Pass",
            "BYP_1",
            "Door_Closed",
            "Ride",
        ] {
            assert!(matches(no, &stems, &whole).is_none(), "{no}");
        }
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig { cases: 256, ..proptest::prelude::ProptestConfig::default() })]

        /// Tokens are non-empty, alphanumeric and lower case; tokenizing the tokens joined by
        /// a separator gives the same tokens (the split is stable).
        #[test]
        fn tokens_are_stable(text in "[A-Za-z0-9_ .\"äöüÄÖÜß-]{0,40}") {
            let t = tokens(&text);
            for x in &t {
                proptest::prop_assert!(!x.is_empty());
                proptest::prop_assert!(x.chars().all(char::is_alphanumeric));
                proptest::prop_assert_eq!(&x.to_lowercase(), x);
            }
            proptest::prop_assert_eq!(tokens(&t.join("_")), t);
        }

        /// A match never depends on the separators used between words.
        #[test]
        fn separators_do_not_change_a_match(words in proptest::collection::vec("[a-z]{1,8}", 1..5)) {
            let stems = v(&["bypass", "muting"]);
            let whole = v(&["mute"]);
            let a = matches(&words.join("_"), &stems, &whole);
            let b = matches(&words.join("."), &stems, &whole);
            let c = matches(&words.join(" "), &stems, &whole);
            proptest::prop_assert_eq!(&a, &b);
            proptest::prop_assert_eq!(&a, &c);
        }
    }
}
