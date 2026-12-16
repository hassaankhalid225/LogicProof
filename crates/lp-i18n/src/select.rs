//! Choice of the message language of a command-line program (ADR-0048, I18N-06).
//!
//! The order is fixed and documented for operators:
//!
//! 1. the command-line option (`--lang en|de`);
//! 2. the variable `LOGICPROOF_LANG` (`en` or `de`);
//! 3. the POSIX locale variables `LC_ALL`, then `LC_MESSAGES`, then `LANG`: the first one that
//!    is set and not empty decides (as in POSIX); its language part (`de` in `de_DE.UTF-8`)
//!    gives German or English, and any other language, `C` or `POSIX` gives English;
//! 4. English.
//!
//! This crate still reads no environment itself: the caller passes a lookup function, so the
//! choice is a pure function of its inputs and can be tested without touching the process
//! environment.

use crate::Lang;

/// The variable that names the LogicProof message language.
pub const LANG_VAR: &str = "LOGICPROOF_LANG";

/// The POSIX locale variables, in the order in which they are consulted.
pub const LOCALE_VARS: [&str; 3] = ["LC_ALL", "LC_MESSAGES", "LANG"];

/// Where the chosen language came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LangSource {
    /// The command-line option.
    Option,
    /// `LOGICPROOF_LANG`.
    Variable,
    /// A locale variable (its name).
    Locale(&'static str),
    /// Nothing was set: English.
    Default,
}

/// A chosen language and where it came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    /// The language.
    pub lang: Lang,
    /// Where it came from.
    pub source: LangSource,
}

/// An explicit language setting that names no supported language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChoiceError {
    /// `--lang` with this value.
    Option(String),
    /// `LOGICPROOF_LANG` with this value.
    Variable(String),
}

/// The language of a POSIX locale name such as `de_DE.UTF-8`, `de`, `en_GB` or `de-AT`
/// (language part before `_`, `-`, `.` or `@`, compared without case). `None` for `C`,
/// `POSIX` and every language LogicProof does not have.
pub fn lang_of_locale(value: &str) -> Option<Lang> {
    let lang = value
        .split(['_', '-', '.', '@'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    Lang::parse(&lang)
}

/// Chooses the message language from the command-line option and the environment (see the
/// module documentation for the order). `env` returns the value of a variable, `None` when it
/// is not set; an empty value counts as not set.
///
/// # Errors
/// The option or `LOGICPROOF_LANG` is set to something other than `en` or `de`. An explicit
/// setting is never ignored silently; a locale variable naming another language is not an
/// error (it gives English).
pub fn choose(
    option: Option<&str>,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<Choice, ChoiceError> {
    if let Some(v) = option {
        return Lang::parse(v)
            .map(|lang| Choice {
                lang,
                source: LangSource::Option,
            })
            .ok_or_else(|| ChoiceError::Option(v.to_owned()));
    }
    let set = |name: &str| env(name).filter(|v| !v.is_empty());
    if let Some(v) = set(LANG_VAR) {
        return Lang::parse(&v)
            .map(|lang| Choice {
                lang,
                source: LangSource::Variable,
            })
            .ok_or(ChoiceError::Variable(v));
    }
    for name in LOCALE_VARS {
        if let Some(v) = set(name) {
            return Ok(Choice {
                lang: lang_of_locale(&v).unwrap_or(Lang::En),
                source: LangSource::Locale(name),
            });
        }
    }
    Ok(Choice {
        lang: Lang::En,
        source: LangSource::Default,
    })
}

/// The language to report a [`ChoiceError`] in: the environment's choice without the invalid
/// setting (an invalid `LOGICPROOF_LANG` is skipped), else English.
pub fn fallback(env: &dyn Fn(&str) -> Option<String>) -> Lang {
    let without_var = |name: &str| {
        if name == LANG_VAR { None } else { env(name) }
    };
    match choose(None, env) {
        Ok(c) => c.lang,
        Err(_) => choose(None, &without_var).map_or(Lang::En, |c| c.lang),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_of(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let vars: Vec<(String, String)> = vars
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |name| vars.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone())
    }

    fn pick(option: Option<&str>, vars: &[(&str, &str)]) -> Result<Choice, ChoiceError> {
        choose(option, &env_of(vars))
    }

    #[test]
    fn option_wins_over_everything() {
        let all = [(LANG_VAR, "en"), ("LC_ALL", "en_US.UTF-8"), ("LANG", "en")];
        assert_eq!(
            pick(Some("de"), &all),
            Ok(Choice {
                lang: Lang::De,
                source: LangSource::Option
            })
        );
        // Even an invalid LOGICPROOF_LANG is not looked at when the option is given.
        assert_eq!(
            pick(Some("en"), &[(LANG_VAR, "fr")]).unwrap().lang,
            Lang::En
        );
    }

    #[test]
    fn variable_wins_over_the_locale() {
        let c = pick(None, &[(LANG_VAR, "de"), ("LC_ALL", "en_US.UTF-8")]).unwrap();
        assert_eq!((c.lang, c.source), (Lang::De, LangSource::Variable));
    }

    #[test]
    fn locale_order_is_lc_all_lc_messages_lang() {
        let c = pick(None, &[("LC_ALL", "de_DE.UTF-8"), ("LANG", "en_US")]).unwrap();
        assert_eq!((c.lang, c.source), (Lang::De, LangSource::Locale("LC_ALL")));
        let c = pick(None, &[("LC_MESSAGES", "en_GB"), ("LANG", "de_AT.UTF-8")]).unwrap();
        assert_eq!(
            (c.lang, c.source),
            (Lang::En, LangSource::Locale("LC_MESSAGES"))
        );
        let c = pick(None, &[("LANG", "de_CH.UTF-8")]).unwrap();
        assert_eq!((c.lang, c.source), (Lang::De, LangSource::Locale("LANG")));
        // The first variable that is set decides, even for a language LogicProof lacks.
        let c = pick(None, &[("LC_ALL", "fr_FR.UTF-8"), ("LANG", "de_DE")]).unwrap();
        assert_eq!((c.lang, c.source), (Lang::En, LangSource::Locale("LC_ALL")));
    }

    #[test]
    fn empty_values_count_as_not_set() {
        let c = pick(None, &[(LANG_VAR, ""), ("LC_ALL", ""), ("LANG", "de_DE")]).unwrap();
        assert_eq!((c.lang, c.source), (Lang::De, LangSource::Locale("LANG")));
        let c = pick(None, &[]).unwrap();
        assert_eq!((c.lang, c.source), (Lang::En, LangSource::Default));
    }

    #[test]
    fn invalid_explicit_settings_are_errors() {
        assert_eq!(
            pick(Some("fr"), &[]),
            Err(ChoiceError::Option("fr".to_owned()))
        );
        assert_eq!(
            pick(Some("de_DE"), &[]),
            Err(ChoiceError::Option("de_DE".to_owned()))
        );
        assert_eq!(
            pick(None, &[(LANG_VAR, "german"), ("LANG", "de_DE")]),
            Err(ChoiceError::Variable("german".to_owned()))
        );
    }

    #[test]
    fn fallback_skips_an_invalid_variable() {
        assert_eq!(
            fallback(&env_of(&[(LANG_VAR, "xx"), ("LANG", "de_DE.UTF-8")])),
            Lang::De
        );
        assert_eq!(fallback(&env_of(&[(LANG_VAR, "xx")])), Lang::En);
        assert_eq!(fallback(&env_of(&[(LANG_VAR, "de")])), Lang::De);
    }

    #[test]
    fn locale_names() {
        for (v, want) in [
            ("de", Some(Lang::De)),
            ("de_DE.UTF-8", Some(Lang::De)),
            ("DE_de", Some(Lang::De)),
            ("de-AT", Some(Lang::De)),
            ("de@euro", Some(Lang::De)),
            ("en_US.UTF-8", Some(Lang::En)),
            ("C", None),
            ("C.UTF-8", None),
            ("POSIX", None),
            ("fr_FR", None),
            ("", None),
        ] {
            assert_eq!(lang_of_locale(v), want, "{v}");
        }
    }
}
