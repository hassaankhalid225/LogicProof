//! Message language and localised text of the command line (ADR-0048, `DESIGN_NOTES.md`).
//!
//! Every text that `logicproof` itself writes for people (help, usage and error messages,
//! confirmations, labels of its text output) is a Fluent message of `locales/{en,de}/cli*.ftl`,
//! formatted with [`tr!`]. Machine output (JSON, SARIF, records, packs, hashes, exit codes,
//! finding ids) never goes through this module, so it is the same in every language.
//!
//! The language is chosen once per run ([`take_lang`]): `--lang en|de` anywhere on the command
//! line, else `LOGICPROOF_LANG`, else the locale variables, else English
//! ([`lp_i18n::select`]). `main` reads the environment; tests do not, so they run in English
//! unless they pass `--lang`.

use std::cell::Cell;
use std::sync::OnceLock;

use lp_i18n::select::{self, ChoiceError};
use lp_i18n::{Arg, Lang, Msg};

use crate::Outcome;

/// Formats a message of the CLI catalogue in the current language:
/// `tr!("cli-id")` or `tr!("cli-id", name = value, …)` (values: text or integers).
macro_rules! tr {
    ($id:literal) => {
        $crate::i18n::text($id)
    };
    ($id:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::i18n::fmt($id, &[$((stringify!($name), ::lp_i18n::Arg::from($value))),+])
    };
}

/// The environment's language choice, made once by `main`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EnvLang {
    /// The chosen language, or the invalid value of `LOGICPROOF_LANG`.
    choice: Result<Lang, String>,
    /// The language for an error about the choice.
    fallback: Lang,
}

impl EnvLang {
    /// Reads the choice through `env` (a variable lookup; `main` passes the process
    /// environment).
    pub(crate) fn from_env(env: &dyn Fn(&str) -> Option<String>) -> Self {
        let choice = match select::choose(None, env) {
            Ok(c) => Ok(c.lang),
            Err(ChoiceError::Variable(v) | ChoiceError::Option(v)) => Err(v),
        };
        Self {
            choice,
            fallback: select::fallback(env),
        }
    }
}

static ENV: OnceLock<EnvLang> = OnceLock::new();

thread_local! {
    static CURRENT: Cell<Lang> = const { Cell::new(Lang::En) };
}

/// Sets the environment's choice (once, by `main`; tests leave it unset: English).
pub(crate) fn set_env(e: EnvLang) {
    let _ = ENV.set(e);
}

/// The language of this run.
pub(crate) fn lang() -> Lang {
    CURRENT.with(Cell::get)
}

fn set_lang(lang: Lang) {
    CURRENT.with(|c| c.set(lang));
}

/// Formats a message without arguments.
pub(crate) fn text(id: &str) -> String {
    fmt(id, &[])
}

/// Formats a message with arguments in the language of this run.
pub(crate) fn fmt(id: &str, args: &[(&str, Arg)]) -> String {
    let mut m = Msg::new(id);
    for (k, v) in args {
        m.args.insert((*k).to_owned(), v.clone());
    }
    match lp_i18n::catalog() {
        Ok(c) => {
            #[cfg(test)]
            {
                let p = c.problems(lang(), &m);
                assert!(p.is_empty(), "{p:?}");
            }
            c.format(lang(), &m)
        }
        Err(_) => format!("[{id}]"),
    }
}

/// Takes the language option out of the arguments (`--lang <l>` or `--lang=<l>`, anywhere on
/// the command line), chooses the language of this run and returns the other arguments and
/// the language given on the command line, if any (it also sets the document language of
/// `report` and `render`).
///
/// # Errors
/// The option has no value, is given twice, or names no supported language, or
/// `LOGICPROOF_LANG` is set to an unsupported value (exit 2: an explicit choice is never
/// ignored).
pub(crate) fn take_lang(args: &[String]) -> Result<(Vec<String>, Option<Lang>), Outcome> {
    let env = ENV.get();
    let fallback = env.map_or(Lang::En, |e| e.fallback);
    let fail = |msg: String| usage_error_top(&msg);
    let mut rest = Vec::with_capacity(args.len());
    let mut value: Option<String> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let v = if a == "--lang" {
            match it.next() {
                Some(v) => v.clone(),
                None => {
                    set_lang(fallback);
                    return Err(fail(tr!("cli-lang-needs-value")));
                }
            }
        } else if let Some(v) = a.strip_prefix("--lang=") {
            v.to_owned()
        } else {
            rest.push(a.clone());
            continue;
        };
        if value.replace(v).is_some() {
            set_lang(fallback);
            return Err(fail(tr!("cli-given-twice", option = "--lang")));
        }
    }
    let explicit = match &value {
        Some(v) => match Lang::parse(v) {
            Some(l) => Some(l),
            None => {
                set_lang(fallback);
                return Err(fail(tr!("cli-lang-invalid", value = v.as_str())));
            }
        },
        None => None,
    };
    let lang = match (explicit, env.map(|e| &e.choice)) {
        (Some(l), _) => l,
        (None, Some(Ok(l))) => *l,
        (None, None) => Lang::En,
        (None, Some(Err(v))) => {
            set_lang(fallback);
            return Err(fail(tr!(
                "cli-lang-env-invalid",
                variable = select::LANG_VAR,
                value = v.as_str()
            )));
        }
    };
    set_lang(lang);
    Ok((rest, explicit))
}

/// Text of an I/O error: a fixed localised phrase for the common kinds, else the operating
/// system's text.
pub(crate) fn io_reason(e: &std::io::Error) -> String {
    use std::io::ErrorKind as K;
    match e.kind() {
        K::NotFound => text("cli-io-not-found"),
        K::PermissionDenied => text("cli-io-permission-denied"),
        K::AlreadyExists => text("cli-io-already-exists"),
        K::IsADirectory => text("cli-io-is-a-folder"),
        K::NotADirectory => text("cli-io-not-a-folder"),
        _ => e.to_string(),
    }
}

/// `<path>: <reason>` for an I/O error.
pub(crate) fn io_error(path: &str, e: &std::io::Error) -> String {
    tr!("cli-io-error", path = path, reason = io_reason(e))
}

/// A usage error of `logicproof <cmd>`: the message and where to find the usage.
pub(crate) fn usage_error(cmd: &str, msg: &str) -> Outcome {
    let top = cmd.split(' ').next().unwrap_or(cmd);
    Outcome::Usage(format!(
        "logicproof {cmd}: {msg}\n{}",
        tr!("cli-see-help", command = format!("logicproof {top}"))
    ))
}

/// A usage error of `logicproof` itself (no command or an unknown one).
pub(crate) fn usage_error_top(msg: &str) -> Outcome {
    Outcome::Usage(format!(
        "logicproof: {msg}\n{}",
        tr!("cli-see-help", command = "logicproof")
    ))
}

/// An error of `logicproof <cmd>` that is not about the usage (input, I/O, internal).
pub(crate) fn error(cmd: &str, msg: &str) -> Outcome {
    Outcome::Usage(format!("logicproof {cmd}: {msg}"))
}

/// An internal error of `logicproof <cmd>`.
pub(crate) fn internal(cmd: &str, e: &dyn std::fmt::Display) -> Outcome {
    error(cmd, &tr!("cli-internal-error", error = e.to_string()))
}

/// Sets the language of the current thread (tests).
#[cfg(test)]
pub(crate) fn set_lang_for_test(lang: Lang) {
    set_lang(lang);
}
