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
            let Some(v) = it.next() else {
                set_lang(fallback);
                return Err(fail(tr!("cli-lang-needs-value")));
            };
            v.clone()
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
        Some(v) => {
            let Some(l) = Lang::parse(v) else {
                set_lang(fallback);
                return Err(fail(tr!("cli-lang-invalid", value = v.as_str())));
            };
            Some(l)
        }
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

/// A pipeline error of `logicproof <cmd>`: a graph refused as too large (ADR-0059) gets its own
/// message, any other error is internal.
pub(crate) fn pipeline_error(cmd: &str, e: &lp_pipeline::PipelineError) -> Outcome {
    match &e.too_large {
        Some(g) => graph_error(cmd, g),
        None => internal(cmd, &e.message),
    }
}

/// A graph construction error of `logicproof <cmd>`: a graph refused as too large (ADR-0059)
/// gets its own message, any other error is internal.
pub(crate) fn graph_error(cmd: &str, e: &lp_graph::GraphError) -> Outcome {
    match e {
        lp_graph::GraphError::TooLarge {
            mode,
            counted,
            frames,
            limit,
        } => {
            let (counted, frames, limit) =
                (counted.to_string(), frames.to_string(), limit.to_string());
            // A refused `is` graph: ci+refine would keep the ci results. A refused `ci` graph
            // stops every mode, so only a smaller folder helps.
            let text = match mode {
                lp_graph::Mode::Is => tr!(
                    "cli-graph-too-large",
                    mode = mode.as_str(),
                    counted = counted,
                    frames = frames,
                    limit = limit
                ),
                lp_graph::Mode::Ci => tr!(
                    "cli-graph-too-large-ci",
                    counted = counted,
                    frames = frames,
                    limit = limit
                ),
            };
            error(cmd, &text)
        }
        _ => internal(cmd, e),
    }
}

/// Sets the language of the current thread (tests).
#[cfg(test)]
pub(crate) fn set_lang_for_test(lang: Lang) {
    set_lang(lang);
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use lp_i18n::{Arg, Lang, Msg, SOURCES, catalog, message_ids};

    use super::*;

    /// Every `tr!("id", name = …)` and `text("id")` in the sources of this crate: id → the
    /// argument names (the union over all calls).
    fn calls() -> BTreeMap<String, BTreeSet<String>> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for e in std::fs::read_dir(dir).unwrap() {
            let src = std::fs::read_to_string(e.unwrap().path()).unwrap();
            for (start, _) in src.match_indices("tr!(") {
                let line_start = src[..start].rfind('\n').map_or(0, |i| i + 1);
                if src[line_start..start].trim_start().starts_with("//") {
                    continue; // documentation
                }
                let rest = src[start + 4..].trim_start();
                let Some(rest) = rest.strip_prefix('"') else {
                    continue;
                };
                let id_end = rest.find('"').unwrap();
                let id = &rest[..id_end];
                if !id.starts_with("cli-")
                    || !id
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
                {
                    continue; // not a call (this scanner's own text)
                }
                // The arguments: top-level `name = value` pieces up to the closing parenthesis.
                let mut names = BTreeSet::new();
                let (mut depth, mut in_str, mut piece) = (0_i32, false, String::new());
                let mut prev = ' ';
                for ch in rest[id_end + 1..].chars() {
                    if in_str {
                        if ch == '"' && prev != '\\' {
                            in_str = false;
                        }
                    } else {
                        let at_top = depth == 0;
                        match ch {
                            '"' => in_str = true,
                            '(' | '[' | '{' => depth += 1,
                            ')' | ']' | '}' if depth > 0 => depth -= 1,
                            _ => {}
                        }
                        if at_top && (ch == ',' || ch == ')') {
                            if let Some((name, _)) = piece.split_once('=') {
                                names.insert(name.trim().to_owned());
                            }
                            piece.clear();
                            if ch == ')' {
                                break;
                            }
                            prev = ch;
                            continue;
                        }
                    }
                    piece.push(ch);
                    prev = ch;
                }
                out.entry(id.to_owned()).or_default().extend(names);
            }
            for (start, _) in src.match_indices("text(\"cli-") {
                let rest = &src[start + 6..];
                let id = &rest[..rest.find('"').unwrap()];
                out.entry(id.to_owned()).or_default();
            }
        }
        out
    }

    /// The variables a message of the CLI files uses, per language.
    fn variables(lang: Lang, id: &str) -> BTreeSet<String> {
        let mut vars = BTreeSet::new();
        for s in SOURCES
            .iter()
            .filter(|s| s.lang == lang && s.file.starts_with("cli"))
        {
            let mut inside = false;
            for line in s.text.lines() {
                if let Some(first) = message_ids(line).pop() {
                    inside = first == id;
                } else if !line.starts_with(' ') {
                    inside = false;
                }
                if inside {
                    for (i, _) in line.match_indices('$') {
                        let name: String = line[i + 1..]
                            .chars()
                            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                            .collect();
                        vars.insert(name);
                    }
                }
            }
        }
        vars
    }

    #[test]
    fn every_message_used_exists_in_both_languages_with_its_arguments() {
        let calls = calls();
        assert!(calls.len() > 150, "{}", calls.len());
        let c = catalog().unwrap();
        for (id, names) in &calls {
            for lang in Lang::ALL {
                assert!(c.has(lang, id), "{lang}: {id} is missing");
                assert_eq!(
                    &variables(lang, id),
                    names,
                    "{lang}: {id}: the variables of the message and the arguments of the code"
                );
                let mut m = Msg::new(id);
                for n in names {
                    m.args.insert(n.clone(), Arg::Int(2));
                }
                assert_eq!(c.problems(lang, &m), Vec::<String>::new(), "{lang}: {id}");
            }
        }
    }

    #[test]
    fn every_cli_message_is_used() {
        let calls = calls();
        let c = catalog().unwrap();
        let unused: Vec<String> = c
            .ids(Lang::En)
            .into_iter()
            .filter(|id| id.starts_with("cli-") && !calls.contains_key(id))
            .collect();
        assert_eq!(unused, Vec::<String>::new());
    }

    #[test]
    fn the_record_notice_is_the_one_of_lp_evidence() {
        set_lang_for_test(Lang::En);
        assert_eq!(text("cli-record-notice"), lp_evidence::NOTICE);
    }

    #[test]
    fn plurals_and_numbers() {
        set_lang_for_test(Lang::En);
        assert_eq!(
            tr!("cli-cache-verify-removed", entries = 1_u64),
            "removed 1 damaged entry; it is computed again when needed"
        );
        assert_eq!(
            tr!("cli-cache-verify-removed", entries = 3_u64),
            "removed 3 damaged entries; they are computed again when needed"
        );
        set_lang_for_test(Lang::De);
        assert_eq!(
            tr!("cli-cache-verify-removed", entries = 1_u64),
            "1 beschädigter Eintrag entfernt; er wird bei Bedarf neu berechnet"
        );
        assert_eq!(
            tr!("cli-cache-mib", whole = "1.234", tenth = 5_u32),
            "1.234,5 MiB"
        );
        set_lang_for_test(Lang::En);
    }

    #[test]
    fn a_graph_over_the_size_limit_is_not_an_internal_error() {
        let e = lp_graph::GraphError::TooLarge {
            mode: lp_graph::Mode::Is,
            counted: 5_000_474,
            frames: 8_001,
            limit: 5_000_000,
        };
        let text = |o: Outcome| match o {
            Outcome::Usage(t) => t,
            other => panic!("{other:?}"),
        };
        set_lang_for_test(Lang::En);
        let en = text(graph_error("impact", &e));
        assert!(
            en.starts_with(
                "logicproof impact: the is graph of this project would have more than 5000000 \
                 op and call-linkage nodes (at least 5000474; 8001 analysed copies of blocks; \
                 analysis.max_counted_nodes); nothing was analysed."
            ),
            "{en}"
        );
        assert!(!en.contains("internal"), "{en}");
        let p = lp_pipeline::PipelineError {
            message: e.to_string(),
            too_large: Some(e.clone()),
        };
        assert_eq!(text(pipeline_error("impact", &p)), en);
        assert!(
            text(pipeline_error(
                "impact",
                &lp_pipeline::PipelineError::new("x")
            ))
            .contains("internal error: x")
        );
        set_lang_for_test(Lang::De);
        let de = text(graph_error("impact", &e));
        assert!(
            de.contains(
                "hätte mehr als 5000000 Operations- und Aufrufverknüpfungsknoten (mindestens \
                 5000474; 8001 analysierte Kopien von Bausteinen"
            ),
            "{de}"
        );
        let ci = lp_graph::GraphError::TooLarge {
            mode: lp_graph::Mode::Ci,
            counted: 5_001_779,
            frames: 1_501,
            limit: 5_000_000,
        };
        let de = text(graph_error("impact", &ci));
        assert!(de.contains("der ci-Graph"), "{de}");
        assert!(!de.contains("ci+refine"), "{de}");
        set_lang_for_test(Lang::En);
        let en = text(graph_error("impact", &ci));
        assert!(
            en.starts_with(
                "logicproof impact: the ci graph of this project would have more than 5000000 \
                 op and call-linkage nodes (at least 5001779; 1501 analysed blocks; \
                 analysis.max_counted_nodes); nothing was analysed. Analyse a smaller folder"
            ),
            "{en}"
        );
        assert!(!en.contains("ci+refine"), "{en}");
    }

    #[test]
    fn lang_option_is_taken_anywhere() {
        let a = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (rest, l) = take_lang(&a(&["diff", "--lang", "de", "--json", "x", "y"])).unwrap();
        assert_eq!(
            (rest, l),
            (a(&["diff", "--json", "x", "y"]), Some(Lang::De))
        );
        assert_eq!(lang(), Lang::De);
        let (rest, l) = take_lang(&a(&["--lang=en", "--help"])).unwrap();
        assert_eq!((rest, l), (a(&["--help"]), Some(Lang::En)));
        assert_eq!(lang(), Lang::En);
        let (rest, l) = take_lang(&a(&["inventory", "x"])).unwrap();
        assert_eq!((rest, l), (a(&["inventory", "x"]), None));
        for bad in [
            a(&["--lang"]),
            a(&["--lang", "fr"]),
            a(&["--lang=", "x"]),
            a(&["--lang", "de", "--lang", "de"]),
        ] {
            assert!(matches!(take_lang(&bad), Err(Outcome::Usage(_))), "{bad:?}");
        }
        set_lang_for_test(Lang::En);
    }

    #[test]
    fn io_errors_name_the_path_and_the_reason() {
        set_lang_for_test(Lang::En);
        let e = std::io::Error::new(std::io::ErrorKind::NotFound, "x");
        assert_eq!(io_error("a.json", &e), "a.json: no such file or folder");
        set_lang_for_test(Lang::De);
        assert_eq!(
            io_error("a.json", &e),
            "a.json: Datei oder Ordner nicht gefunden"
        );
        set_lang_for_test(Lang::En);
    }
}
