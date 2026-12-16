//! Fluent message bundles for reports, the command line, operator commands and API errors
//! (EN/DE).
//!
//! Reads the same `locales/{en,de}/*.ftl` files as the web app (ADR-0017), embedded at build
//! time: no file, environment or host-locale access at run time, so the same message, language
//! and arguments always give the same text on every machine.
//!
//! Results carry codes and parameters ([`Msg`]), never sentences. Text is produced only when a
//! report or screen is rendered, after every analysis hash has been computed, so a language
//! choice or a translation fix never changes an analysis output hash (ADR-0017, ADR-0035).
//!
//! Formatting rules (`DESIGN_NOTES.md` I18N-03):
//! - no bidi isolation marks (both languages are left-to-right; hidden U+2068/U+2069 would end
//!   up in copied ids and hashes), as in the web app;
//! - integer arguments are shown without digit grouping by Fluent; [`format_int`] gives the
//!   fixed grouped form (`1,234` / `1.234`) where a report wants it;
//! - dates are ISO 8601 strings supplied by the caller; this crate never reads a clock.
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use lp_canon::{Object, Value};
use unic_langid::LanguageIdentifier;

pub mod select;

/// A report or UI language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Lang {
    /// English.
    En,
    /// German.
    De,
}

impl Lang {
    /// Every supported language, English (the fallback) first.
    pub const ALL: [Self; 2] = [Self::En, Self::De];

    /// The language tag (`en`, `de`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::De => "de",
        }
    }

    /// Parses `en` or `de` (exactly; tags with regions are not accepted so that a record's
    /// language is one of two spellings).
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "en" => Some(Self::En),
            "de" => Some(Self::De),
            _ => None,
        }
    }
}

impl std::fmt::Display for Lang {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A message argument.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Arg {
    /// Text, inserted verbatim.
    Str(String),
    /// An integer (plural selection uses it).
    Int(i64),
}

impl From<&str> for Arg {
    fn from(s: &str) -> Self {
        Self::Str(s.to_owned())
    }
}

impl From<String> for Arg {
    fn from(s: String) -> Self {
        Self::Str(s)
    }
}

impl From<i64> for Arg {
    fn from(n: i64) -> Self {
        Self::Int(n)
    }
}

impl From<&String> for Arg {
    fn from(s: &String) -> Self {
        Self::Str(s.clone())
    }
}

impl From<u64> for Arg {
    fn from(n: u64) -> Self {
        Self::Int(i64::try_from(n).unwrap_or(i64::MAX))
    }
}

impl From<u32> for Arg {
    fn from(n: u32) -> Self {
        Self::Int(i64::from(n))
    }
}

impl From<i32> for Arg {
    fn from(n: i32) -> Self {
        Self::Int(i64::from(n))
    }
}

impl From<usize> for Arg {
    fn from(n: usize) -> Self {
        Self::Int(i64::try_from(n).unwrap_or(i64::MAX))
    }
}

/// A language-neutral message: a Fluent id and its arguments. This is what results carry;
/// [`Catalog::format`] turns it into text for one language.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Msg {
    /// Fluent message id.
    pub id: String,
    /// Arguments by name.
    pub args: BTreeMap<String, Arg>,
}

impl Msg {
    /// A message without arguments.
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            args: BTreeMap::new(),
        }
    }

    /// Adds an argument.
    #[must_use]
    pub fn with(mut self, name: impl Into<String>, value: impl Into<Arg>) -> Self {
        self.args.insert(name.into(), value.into());
        self
    }

    /// Canonical JSON form: `{"id": …, "args": {name: string | integer}}`.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("id", self.id.as_str());
        let mut a = Object::new();
        for (k, v) in &self.args {
            let value = match v {
                Arg::Str(s) => Value::from(s.as_str()),
                // Outside the canonical integer range (±2^53−1) the number is kept as text.
                Arg::Int(n) => lp_canon::Int::try_from(*n)
                    .map_or_else(|_| Value::from(n.to_string()), Value::Int),
            };
            a.insert(k.as_str(), value);
        }
        o.insert("args", Value::Object(a));
        Value::Object(o)
    }
}

/// One embedded Fluent file.
#[derive(Debug, Clone, Copy)]
pub struct Source {
    /// Language.
    pub lang: Lang,
    /// File name inside `locales/<lang>/`.
    pub file: &'static str,
    /// The file content.
    pub text: &'static str,
}

/// Every `.ftl` file under `locales/`, embedded at build time. A test checks that the list
/// matches the folder, so a new file cannot be forgotten.
pub const SOURCES: &[Source] = &[
    Source {
        lang: Lang::En,
        file: "web.ftl",
        text: include_str!("../../../locales/en/web.ftl"),
    },
    Source {
        lang: Lang::En,
        file: "render.ftl",
        text: include_str!("../../../locales/en/render.ftl"),
    },
    Source {
        lang: Lang::En,
        file: "report.ftl",
        text: include_str!("../../../locales/en/report.ftl"),
    },
    Source {
        lang: Lang::En,
        file: "review.ftl",
        text: include_str!("../../../locales/en/review.ftl"),
    },
    Source {
        lang: Lang::En,
        file: "trace.ftl",
        text: include_str!("../../../locales/en/trace.ftl"),
    },
    Source {
        lang: Lang::En,
        file: "rules.ftl",
        text: include_str!("../../../locales/en/rules.ftl"),
    },
    Source {
        lang: Lang::En,
        file: "release.ftl",
        text: include_str!("../../../locales/en/release.ftl"),
    },
    Source {
        lang: Lang::En,
        file: "sso.ftl",
        text: include_str!("../../../locales/en/sso.ftl"),
    },
    Source {
        lang: Lang::En,
        file: "cli.ftl",
        text: include_str!("../../../locales/en/cli.ftl"),
    },
    Source {
        lang: Lang::En,
        file: "cli-help.ftl",
        text: include_str!("../../../locales/en/cli-help.ftl"),
    },
    Source {
        lang: Lang::En,
        file: "server.ftl",
        text: include_str!("../../../locales/en/server.ftl"),
    },
    Source {
        lang: Lang::De,
        file: "web.ftl",
        text: include_str!("../../../locales/de/web.ftl"),
    },
    Source {
        lang: Lang::De,
        file: "render.ftl",
        text: include_str!("../../../locales/de/render.ftl"),
    },
    Source {
        lang: Lang::De,
        file: "report.ftl",
        text: include_str!("../../../locales/de/report.ftl"),
    },
    Source {
        lang: Lang::De,
        file: "review.ftl",
        text: include_str!("../../../locales/de/review.ftl"),
    },
    Source {
        lang: Lang::De,
        file: "trace.ftl",
        text: include_str!("../../../locales/de/trace.ftl"),
    },
    Source {
        lang: Lang::De,
        file: "rules.ftl",
        text: include_str!("../../../locales/de/rules.ftl"),
    },
    Source {
        lang: Lang::De,
        file: "release.ftl",
        text: include_str!("../../../locales/de/release.ftl"),
    },
    Source {
        lang: Lang::De,
        file: "sso.ftl",
        text: include_str!("../../../locales/de/sso.ftl"),
    },
    Source {
        lang: Lang::De,
        file: "cli.ftl",
        text: include_str!("../../../locales/de/cli.ftl"),
    },
    Source {
        lang: Lang::De,
        file: "cli-help.ftl",
        text: include_str!("../../../locales/de/cli-help.ftl"),
    },
    Source {
        lang: Lang::De,
        file: "server.ftl",
        text: include_str!("../../../locales/de/server.ftl"),
    },
];

/// A Fluent file that does not load (a syntax error or a duplicate message id).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct I18nError(pub String);

impl std::fmt::Display for I18nError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for I18nError {}

/// The message bundles of both languages.
pub struct Catalog {
    bundles: Vec<(Lang, FluentBundle<FluentResource>, BTreeSet<String>)>,
}

impl std::fmt::Debug for Catalog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Catalog")
            .field(
                "messages",
                &self
                    .bundles
                    .iter()
                    .map(|(l, _, ids)| (l.as_str(), ids.len()))
                    .collect::<Vec<_>>(),
            )
            .finish()
    }
}

fn langid(lang: Lang) -> Result<LanguageIdentifier, I18nError> {
    lang.as_str()
        .parse()
        .map_err(|e| I18nError(format!("language tag {lang}: {e}")))
}

/// The message ids of a Fluent source (messages only, not terms), in file order.
pub fn message_ids(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            let first = l.chars().next()?;
            if !first.is_ascii_alphabetic() {
                return None;
            }
            let (id, _) = l.split_once('=')?;
            let id = id.trim();
            id.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                .then(|| id.to_owned())
        })
        .collect()
}

impl Catalog {
    /// Loads the embedded sources.
    ///
    /// # Errors
    /// A file has a syntax error or repeats a message id of another file.
    pub fn load() -> Result<Self, I18nError> {
        Self::from_sources(SOURCES)
    }

    /// Loads the given sources (tests).
    ///
    /// # Errors
    /// See [`Catalog::load`].
    pub fn from_sources(sources: &[Source]) -> Result<Self, I18nError> {
        let mut bundles = Vec::new();
        for lang in Lang::ALL {
            let mut bundle = FluentBundle::new_concurrent(vec![langid(lang)?]);
            // No bidi isolation marks, as in the web app (I18N-03).
            bundle.set_use_isolating(false);
            let mut ids = BTreeSet::new();
            for s in sources.iter().filter(|s| s.lang == lang) {
                let res = FluentResource::try_new(s.text.to_owned()).map_err(|(_, errs)| {
                    I18nError(format!(
                        "locales/{lang}/{}: {} syntax error(s), first: {:?}",
                        s.file,
                        errs.len(),
                        errs.first()
                    ))
                })?;
                bundle.add_resource(res).map_err(|errs| {
                    I18nError(format!(
                        "locales/{lang}/{}: {} error(s), first: {:?}",
                        s.file,
                        errs.len(),
                        errs.first()
                    ))
                })?;
                ids.extend(message_ids(s.text));
            }
            bundles.push((lang, bundle, ids));
        }
        Ok(Self { bundles })
    }

    fn bundle(&self, lang: Lang) -> Option<&FluentBundle<FluentResource>> {
        self.bundles
            .iter()
            .find(|(l, _, _)| *l == lang)
            .map(|(_, b, _)| b)
    }

    /// The message ids of a language (all files).
    pub fn ids(&self, lang: Lang) -> BTreeSet<String> {
        self.bundles
            .iter()
            .find(|(l, _, _)| *l == lang)
            .map(|(_, _, ids)| ids.clone())
            .unwrap_or_default()
    }

    /// `true` if the language has the message.
    pub fn has(&self, lang: Lang, id: &str) -> bool {
        self.bundle(lang).is_some_and(|b| b.has_message(id))
    }

    /// Formats a message in one language. A message missing in German falls back to English;
    /// a message missing everywhere is shown as its id in brackets (tests forbid both).
    pub fn format(&self, lang: Lang, msg: &Msg) -> String {
        let mut args = FluentArgs::new();
        for (k, v) in &msg.args {
            match v {
                Arg::Str(s) => args.set(k.clone(), FluentValue::from(s.clone())),
                Arg::Int(n) => args.set(k.clone(), FluentValue::from(*n)),
            }
        }
        for l in [lang, Lang::En] {
            let Some(bundle) = self.bundle(l) else {
                continue;
            };
            let Some(pattern) = bundle.get_message(&msg.id).and_then(|m| m.value()) else {
                continue;
            };
            let mut errors = Vec::new();
            let text = bundle.format_pattern(pattern, Some(&args), &mut errors);
            return text.into_owned();
        }
        format!("[{}]", msg.id)
    }

    /// Formats a message without arguments.
    pub fn text(&self, lang: Lang, id: &str) -> String {
        self.format(lang, &Msg::new(id))
    }

    /// Formats a message with arguments.
    pub fn fmt(&self, lang: Lang, id: &str, args: &[(&str, Arg)]) -> String {
        let mut m = Msg::new(id);
        for (k, v) in args {
            m.args.insert((*k).to_owned(), v.clone());
        }
        self.format(lang, &m)
    }

    /// Formatting problems of a message in a language (missing message or argument), for
    /// tests: empty when the message formats cleanly.
    pub fn problems(&self, lang: Lang, msg: &Msg) -> Vec<String> {
        let Some(bundle) = self.bundle(lang) else {
            return vec![format!("no bundle for {lang}")];
        };
        let Some(pattern) = bundle.get_message(&msg.id).and_then(|m| m.value()) else {
            return vec![format!("{lang}: no message {}", msg.id)];
        };
        let mut args = FluentArgs::new();
        for (k, v) in &msg.args {
            match v {
                Arg::Str(s) => args.set(k.clone(), FluentValue::from(s.clone())),
                Arg::Int(n) => args.set(k.clone(), FluentValue::from(*n)),
            }
        }
        let mut errors = Vec::new();
        let _ = bundle.format_pattern(pattern, Some(&args), &mut errors);
        errors
            .iter()
            .map(|e| format!("{lang} {}: {e:?}", msg.id))
            .collect()
    }
}

static CATALOG: OnceLock<Result<Catalog, I18nError>> = OnceLock::new();

/// The embedded catalogue, loaded once.
///
/// # Errors
/// The embedded files do not load (a build defect that the tests catch).
pub fn catalog() -> Result<&'static Catalog, I18nError> {
    match CATALOG.get_or_init(Catalog::load) {
        Ok(c) => Ok(c),
        Err(e) => Err(e.clone()),
    }
}

/// An integer with the fixed digit grouping of the language: `1,234,567` (EN) or
/// `1.234.567` (DE). Never reads the host locale.
pub fn format_int(lang: Lang, n: i64) -> String {
    let sep = match lang {
        Lang::En => ',',
        Lang::De => '.',
    };
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    if n < 0 {
        out.push('-');
    }
    let len = digits.len();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests;
