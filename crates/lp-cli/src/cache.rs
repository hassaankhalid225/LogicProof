//! The analysis cache of `logicproof diff` and `logicproof impact` (`lp-incr`, ADR-0042) and
//! `logicproof cache stats|clear|verify`.
//!
//! A cached answer is the exact output (text and exit code) of an earlier run of the same
//! executable on the same input bytes with the same options (key: `lp_pipeline::incr`). The
//! cache never changes an output; it only skips recomputing one. `record` and `verify` never
//! use it: a record is always built, and a record always re-checked, from a fresh analysis.

use std::path::PathBuf;
use std::sync::OnceLock;

use lp_canon::Value;
use lp_incr::{Key, Record, Store};
use lp_intake::Inventory;

use crate::Outcome;

/// Default size limit of the cache (MiB); least recently used entries go first.
pub(crate) const DEFAULT_MAX_MIB: u64 = 1024;

/// Usage text of `cache`.
pub(crate) const USAGE: &str = "\
USAGE:
    logicproof cache stats  [--cache <dir>]
    logicproof cache verify [--cache <dir>] [--fix]
    logicproof cache clear  [--cache <dir>]

`logicproof diff` and `logicproof impact` can keep their results in a local cache, so that a
run on the same input files with the same options and the same LogicProof build answers at
once. The cache is off unless you give `--cache <dir>` or set LOGICPROOF_CACHE (`on` for the
user's cache folder, or an absolute folder path).
A cached answer is byte-for-byte the answer the analysis computes; any change to an input
file, the register, the hints, an option or the LogicProof build is a new analysis. Every
entry is checked (SHA-256) when it is read; a damaged entry is ignored and computed again.
`record` and `verify` never use the cache.

The cache holds analysis results derived from your project files. It stays on this computer.

stats   number and size of the cached results
verify  reads and checks every entry; --fix removes damaged entries
clear   removes every cached result

OPTIONS (also on `diff` and `impact`):
    --cache <dir>         cache folder (`diff`/`impact`: turns the cache on; `cache ...`:
                          default LOGICPROOF_CACHE's folder, else the user's cache folder,
                          e.g. $XDG_CACHE_HOME/logicproof or ~/.cache/logicproof on Linux,
                          %LOCALAPPDATA%\\LogicProof\\cache on Windows)
    --no-cache            `diff`/`impact`: neither read nor write the cache
    --cache-max-mib <n>   `diff`/`impact`: size limit after a write (default 1024 MiB)

EXIT CODES:
    0  done
    1  `verify` found damaged entries
    2  usage error, or the cache folder cannot be read";

static DEFAULT_ROOT: OnceLock<Option<PathBuf>> = OnceLock::new();
static DEFAULT_ON: OnceLock<bool> = OnceLock::new();

/// Sets the default cache folder and whether `diff`/`impact` use it without `--cache`
/// (called once by `main`; tests leave both unset, so that only an explicit `--cache`
/// enables the cache there).
pub(crate) fn set_defaults(d: Defaults) {
    let _ = DEFAULT_ROOT.set(d.root);
    let _ = DEFAULT_ON.set(d.analysis_on);
}

/// The folder `cache stats|verify|clear` use without `--cache`.
fn default_root() -> Option<PathBuf> {
    DEFAULT_ROOT.get().cloned().flatten()
}

/// The folder `diff`/`impact` use without `--cache`: none unless the user opted in.
fn analysis_default_root() -> Option<PathBuf> {
    DEFAULT_ON
        .get()
        .copied()
        .unwrap_or(false)
        .then(default_root)
        .flatten()
}

/// Cache defaults of the command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Defaults {
    /// Default folder (maintenance commands; analysis commands when `analysis_on`).
    pub(crate) root: Option<PathBuf>,
    /// `diff`/`impact` use the cache without `--cache`.
    pub(crate) analysis_on: bool,
}

/// The defaults from `LOGICPROOF_CACHE` (lead decision Q-IN-1, ADR-0042): the cache holds
/// results derived from customer code, so `diff`/`impact` keep no copy outside the folders the
/// user names unless they opt in. Unset, empty, `0` or `off`: off (maintenance commands still
/// default to the user cache folder, so an older cache can be inspected and cleared). `1` or
/// `on`: the user cache folder. An absolute path: that folder. Anything else: off.
pub(crate) fn defaults_from(env: Option<&std::ffi::OsStr>, user: Option<PathBuf>) -> Defaults {
    let off = Defaults {
        root: user.clone(),
        analysis_on: false,
    };
    let Some(v) = env else { return off };
    match v.to_str() {
        Some("1" | "on") => Defaults {
            root: user,
            analysis_on: true,
        },
        Some("" | "0" | "off") => off,
        _ => {
            let p = PathBuf::from(v);
            if p.is_absolute() {
                Defaults {
                    root: Some(p),
                    analysis_on: true,
                }
            } else {
                off
            }
        }
    }
}

/// The user's cache folder for LogicProof, from the environment of `main`.
pub(crate) fn user_cache_root() -> Option<PathBuf> {
    let abs = |v: Option<std::ffi::OsString>| v.map(PathBuf::from).filter(|p| p.is_absolute());
    if cfg!(windows) {
        return abs(std::env::var_os("LOCALAPPDATA")).map(|p| p.join("LogicProof").join("cache"));
    }
    if cfg!(target_os = "macos") {
        return abs(std::env::var_os("HOME"))
            .map(|h| h.join("Library").join("Caches").join("LogicProof"));
    }
    abs(std::env::var_os("XDG_CACHE_HOME"))
        .or_else(|| abs(std::env::var_os("HOME")).map(|h| h.join(".cache")))
        .map(|p| p.join("logicproof"))
}

/// Cache options of an analysis command.
#[derive(Debug, Clone, Default)]
pub(crate) struct Flags {
    dir: Option<String>,
    off: bool,
    max_mib: Option<u64>,
}

impl Flags {
    /// Takes `arg` if it is a cache option; `value` reads the option's value.
    ///
    /// # Errors
    /// The value is missing or invalid (the usage message).
    pub(crate) fn take(
        &mut self,
        arg: &str,
        value: &mut dyn FnMut(&str) -> Result<String, String>,
    ) -> Result<bool, String> {
        match arg {
            "--cache" => self.dir = Some(value("--cache")?),
            "--no-cache" => self.off = true,
            "--cache-max-mib" => {
                let v = value("--cache-max-mib")?;
                self.max_mib = Some(
                    v.parse::<u64>()
                        .ok()
                        .filter(|n| (1..=1024 * 1024).contains(n))
                        .ok_or_else(|| format!("--cache-max-mib: not a size in MiB: {v}"))?,
                );
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// `--no-cache` together with `--cache`.
    pub(crate) fn conflict(&self) -> Option<&'static str> {
        (self.off && self.dir.is_some()).then_some("--cache and --no-cache exclude each other")
    }
}

/// An open cache for one command.
pub(crate) struct Cache {
    store: Store,
    build: lp_canon::Sha256Digest,
    max_bytes: u64,
}

/// Opens the cache an analysis command uses: `--cache <dir>`, else the default folder; none
/// with `--no-cache`. Any problem (no folder, no build id) means: run without a cache.
pub(crate) fn open(flags: &Flags) -> Option<Cache> {
    if flags.off {
        return None;
    }
    let root = flags
        .dir
        .as_ref()
        .map(PathBuf::from)
        .or_else(analysis_default_root)?;
    let build = lp_incr::executable_id().ok()?;
    let store = Store::create(&root, lp_incr::Options::default()).ok()?;
    Some(Cache {
        store,
        build,
        max_bytes: flags
            .max_mib
            .unwrap_or(DEFAULT_MAX_MIB)
            .saturating_mul(1024 * 1024),
    })
}

/// The key of a two-folder query: every version, both inventories and the given inputs.
pub(crate) fn pair_key(
    cache: Option<&Cache>,
    query: &str,
    old: &Inventory,
    new: &Inventory,
    inputs: Vec<(&str, Value)>,
) -> Option<Key> {
    let c = cache?;
    let mut k = lp_pipeline::incr::key(query, &c.build)
        .ok()?
        .input("old", lp_pipeline::incr::inventory_hash(old).to_hex())
        .input("new", lp_pipeline::incr::inventory_hash(new).to_hex());
    for (name, v) in inputs {
        k = k.input(name, v);
    }
    k.build().ok()
}

/// Answers a command from the cache, or runs it and stores a successful outcome (text and
/// exit code; usage and internal errors are never stored).
pub(crate) fn outcome(
    cache: Option<&Cache>,
    key: Option<&Key>,
    compute: impl FnOnce() -> Outcome,
) -> Outcome {
    let (Some(c), Some(key)) = (cache, key) else {
        return compute();
    };
    let decode = |r: &Record| {
        let text = r.text("out")?.to_owned();
        match r.text("findings")? {
            "0" => Some(Outcome::Stdout(text)),
            "1" => Some(Outcome::Findings(text)),
            _ => None,
        }
    };
    let run = || match compute() {
        o @ (Outcome::Stdout(_) | Outcome::Findings(_)) => {
            let rec = record(&o);
            Ok((o, rec))
        }
        o => Err(o),
    };
    match lp_incr::memo(Some(&c.store), key, decode, run) {
        Ok((o, source)) => {
            if source != lp_incr::Source::Hit {
                let _ = c.store.evict(c.max_bytes);
            }
            o
        }
        Err(o) => o,
    }
}

fn record(o: &Outcome) -> Record {
    let (text, findings) = match o {
        Outcome::Stdout(t) => (t.as_str(), "0"),
        Outcome::Findings(t) => (t.as_str(), "1"),
        _ => ("", ""),
    };
    Record::new()
        .with("out", text.as_bytes().to_vec())
        .with("findings", findings)
}

fn mib(bytes: u64) -> String {
    let tenths = bytes.saturating_mul(10) / (1024 * 1024);
    format!("{}.{} MiB", tenths / 10, tenths % 10)
}

/// `logicproof cache …`.
pub(crate) fn run(args: &[String]) -> Outcome {
    let usage = |m: &str| Outcome::Usage(format!("logicproof cache: {m}\n\n{USAGE}"));
    let Some(cmd) = args.first().map(String::as_str) else {
        return usage("expected stats, verify or clear");
    };
    if matches!(cmd, "--help" | "-h") {
        return Outcome::Stdout(USAGE.to_owned());
    }
    let mut dir: Option<String> = None;
    let mut fix = false;
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--cache" => match it.next() {
                Some(v) => dir = Some(v.clone()),
                None => return usage("--cache needs a value"),
            },
            "--fix" if cmd == "verify" => fix = true,
            other => return usage(&format!("unknown argument: {other}")),
        }
    }
    let Some(root) = dir.map(PathBuf::from).or_else(default_root) else {
        return usage("no cache folder (give --cache <dir>)");
    };
    let shown = root.display().to_string();
    let Ok(store) = Store::open(&root, lp_incr::Options::default()) else {
        return match cmd {
            "stats" | "verify" | "clear" => Outcome::Stdout(format!(
                "cache folder {shown}\nno cache here yet (nothing stored)"
            )),
            other => usage(&format!("unknown command: {other}")),
        };
    };
    let io_err = |e: std::io::Error| Outcome::Usage(format!("logicproof cache: {shown}: {e}"));
    match cmd {
        "stats" => match store.stats() {
            Ok(s) => Outcome::Stdout(format!(
                "cache folder {shown}\nentries {} ({})\ntemporary files {} ({})",
                s.entries,
                mib(s.bytes),
                s.tmp_files,
                mib(s.tmp_bytes)
            )),
            Err(e) => io_err(e),
        },
        "verify" => match store.verify(fix) {
            Ok(v) => verify_text(&shown, &v, fix),
            Err(e) => io_err(e),
        },
        "clear" => match store.clear() {
            Ok(n) => Outcome::Stdout(format!("cache folder {shown}\nremoved {n} file(s)")),
            Err(e) => io_err(e),
        },
        other => usage(&format!("unknown command: {other}")),
    }
}

fn verify_text(shown: &str, v: &lp_incr::Verified, fix: bool) -> Outcome {
    use std::fmt::Write as _;
    let mut t = format!("cache folder {shown}\n");
    let ok: u64 = v.ok.values().map(|x| x.0).sum();
    let _ = writeln!(t, "entries checked and intact {ok}");
    for (q, (n, b)) in &v.ok {
        let _ = writeln!(t, "  {q}: {n} ({})", mib(*b));
    }
    let _ = write!(t, "damaged entries {}", v.corrupt.len());
    for (name, why) in &v.corrupt {
        let _ = write!(t, "\n  {name}: {why}");
    }
    if v.corrupt.is_empty() {
        Outcome::Stdout(t)
    } else if fix {
        let _ = write!(
            t,
            "\nremoved {} damaged entr(y/ies); they are computed again when needed",
            v.removed
        );
        if v.removed == u64::try_from(v.corrupt.len()).unwrap_or(u64::MAX) {
            Outcome::Stdout(t)
        } else {
            Outcome::Findings(t)
        }
    } else {
        t.push_str("\nDamaged entries are never used (each read is checked). Run `logicproof cache verify --fix` to remove them.");
        Outcome::Findings(t)
    }
}

/// The cache folder of a store opened with [`open`] (tests).
#[cfg(test)]
pub(crate) fn root_of(c: &Cache) -> &std::path::Path {
    c.store.root()
}

#[cfg(test)]
#[allow(
    clippy::many_single_char_names,
    clippy::duration_suboptimal_units,
    reason = "short names for scratch folders, stores and keys in tests"
)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lp-cli-cache-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn text(o: &Outcome) -> &str {
        match o {
            Outcome::Stdout(t) | Outcome::Findings(t) | Outcome::Usage(t) => t,
            Outcome::Written { .. } => "",
        }
    }

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn flags_parse() {
        let mut f = Flags::default();
        let mut vals = vec!["d".to_owned(), "64".to_owned()].into_iter();
        let mut value = |_: &str| vals.next().ok_or_else(|| "missing".to_owned());
        assert_eq!(f.take("--cache", &mut value), Ok(true));
        assert_eq!(f.take("--cache-max-mib", &mut value), Ok(true));
        assert_eq!(f.take("--json", &mut value), Ok(false));
        assert_eq!(f.dir.as_deref(), Some("d"));
        assert_eq!(f.max_mib, Some(64));
        assert!(f.conflict().is_none());
        assert_eq!(f.take("--no-cache", &mut value), Ok(true));
        assert!(f.conflict().is_some());
        let mut bad = |_: &str| Ok("0".to_owned());
        assert!(Flags::default().take("--cache-max-mib", &mut bad).is_err());
    }

    #[test]
    fn cache_is_opt_in() {
        let user = Some(PathBuf::from("/home/u/.cache/logicproof"));
        let os = |v: &str| std::ffi::OsString::from(v);
        let off = Defaults {
            root: user.clone(),
            analysis_on: false,
        };
        assert_eq!(defaults_from(None, user.clone()), off);
        for v in ["", "0", "off", "relative/dir", "yes"] {
            assert_eq!(defaults_from(Some(&os(v)), user.clone()), off, "{v:?}");
        }
        for v in ["1", "on"] {
            assert_eq!(
                defaults_from(Some(&os(v)), user.clone()),
                Defaults {
                    root: user.clone(),
                    analysis_on: true
                }
            );
        }
        let abs = if cfg!(windows) { "C:\\c" } else { "/srv/c" };
        assert_eq!(
            defaults_from(Some(&os(abs)), user),
            Defaults {
                root: Some(PathBuf::from(abs)),
                analysis_on: true
            }
        );
    }

    #[test]
    fn no_cache_without_a_folder_or_with_no_cache() {
        assert!(
            open(&Flags::default()).is_none(),
            "tests have no default folder"
        );
        let d = scratch("off");
        let f = Flags {
            dir: Some(d.display().to_string()),
            off: true,
            max_mib: None,
        };
        assert!(open(&f).is_none());
        assert!(!d.exists());
    }

    #[test]
    fn outcomes_are_cached_errors_are_not() {
        let d = scratch("outcome");
        let f = Flags {
            dir: Some(d.display().to_string()),
            ..Flags::default()
        };
        let c = open(&f).unwrap();
        assert_eq!(root_of(&c), d.as_path());
        let key = |x: &str| {
            lp_pipeline::incr::key("cli.test/1", &c.build)
                .unwrap()
                .input("x", x)
                .build()
                .unwrap()
        };
        let n = std::cell::Cell::new(0);
        let run = |k: &Key, o: Outcome| {
            outcome(Some(&c), Some(k), || {
                n.set(n.get() + 1);
                o
            })
        };
        let a = run(&key("a"), Outcome::Findings("A".into()));
        assert_eq!(a, Outcome::Findings("A".into()));
        assert_eq!(run(&key("a"), Outcome::Stdout("other".into())), a);
        let u = run(&key("u"), Outcome::Usage("bad".into()));
        assert_eq!(u, Outcome::Usage("bad".into()));
        assert_eq!(
            run(&key("u"), Outcome::Stdout("fine".into())),
            Outcome::Stdout("fine".into())
        );
        assert_eq!(n.get(), 3);
        let s = run_cache(&["stats", "--cache", &d.display().to_string()]);
        assert!(text(&s).contains("entries 2"), "{}", text(&s));
        let v = run_cache(&["verify", "--cache", &d.display().to_string()]);
        assert!(matches!(v, Outcome::Stdout(_)), "{v:?}");
        assert!(text(&v).contains("cli.test/1: 2"), "{}", text(&v));
        // Damage one entry: verify reports it (exit 1); --fix removes it.
        let p = c.store.objects_dir().join(key("a").id().to_hex());
        let b = std::fs::read(&p).unwrap();
        std::fs::write(&p, &b[..b.len() / 2]).unwrap();
        let v = run_cache(&["verify", "--cache", &d.display().to_string()]);
        assert!(matches!(v, Outcome::Findings(_)), "{v:?}");
        assert!(text(&v).contains("damaged entries 1"), "{}", text(&v));
        let v = run_cache(&["verify", "--fix", "--cache", &d.display().to_string()]);
        assert!(matches!(v, Outcome::Stdout(_)), "{v:?}");
        assert!(!p.exists());
        // A damaged entry is recomputed.
        std::fs::write(&p, b"junk").unwrap();
        assert_eq!(
            run(&key("a"), Outcome::Stdout("again".into())),
            Outcome::Stdout("again".into())
        );
        let cl = run_cache(&["clear", "--cache", &d.display().to_string()]);
        assert!(text(&cl).contains("removed 2 file(s)"), "{}", text(&cl));
        let _ = std::fs::remove_dir_all(&d);
    }

    fn run_cache(a: &[&str]) -> Outcome {
        run(&args(a))
    }

    #[test]
    fn cache_command_usage() {
        assert!(matches!(run_cache(&[]), Outcome::Usage(_)));
        assert!(matches!(run_cache(&["--help"]), Outcome::Stdout(_)));
        assert!(
            matches!(run_cache(&["stats"]), Outcome::Usage(_)),
            "no default folder in tests"
        );
        assert!(matches!(
            run_cache(&["stats", "--fix", "--cache", "x"]),
            Outcome::Usage(_)
        ));
        assert!(matches!(
            run_cache(&["frob", "--cache", "x"]),
            Outcome::Usage(_)
        ));
        let d = scratch("none");
        let o = run_cache(&["stats", "--cache", &d.display().to_string()]);
        assert!(text(&o).contains("no cache here yet"), "{}", text(&o));
        assert!(!d.exists(), "stats creates nothing");
    }
}
