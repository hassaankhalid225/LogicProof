//! Parse-coverage measurement (M1 metric Q-01 for ST/SCL; results in `COVERAGE.md`).
//!
//! ```text
//! cargo run --release -p lp-st --example coverage -- [OPTIONS] DIR...
//!   --dialect ext|scl|st   dialect per file (default `ext`: .st/.iec as IEC ST,
//!                          .scl/.s7dcl/.db/.udt as Siemens SCL)
//!   --scl-path TEXT        parse files whose relative path contains TEXT as Siemens SCL
//!                          (for SCL sources saved as .st; repeatable)
//!   --exclude TEXT         skip files whose path relative to DIR contains TEXT (repeatable)
//!   --expect-invalid TEXT  files whose relative path contains TEXT are intentionally invalid
//!                          test inputs; they are counted in their own class (repeatable)
//!   --invalid TEXT         files whose relative path contains TEXT were triaged as not valid
//!                          in their own dialect (class `invalid-source`; repeatable)
//!   --diags N              print up to N error diagnostics per failing file (default 1)
//!   --quiet                print only failing files and the summary
//! ```
//!
//! Walks each directory (sorted, symlinks not followed, `.git` skipped), parses every file with a
//! known extension and prints one line per file and a summary. Output is deterministic: no clock,
//! no hash-order dependence, paths relative to the root and sorted.
//!
//! "Parses" is strict: zero error-severity diagnostics. Warnings (`ST0301`) are not failures but
//! are counted. The entry point is chosen from the first significant token: a declaration keyword,
//! `VAR*` section, pragma `{` or a recognised-but-unsupported block word (`CLASS`,
//! `CONFIGURATION`, ...) selects `parse`; anything else selects `parse_statements`. Files are read
//! as bytes; invalid UTF-8 is reported by the parser (`ST0001`). The files are never executed or
//! interpreted beyond parsing.
//!
//! Each file also gets a scope class from deterministic token probes ([`SCOPE_PROBES`]). A file
//! that uses a construct outside the M1 scope of `lp-st` (IEC 61131-3 ST POUs and Siemens SCL) is
//! counted as out of scope whether or not it parses; the first matching probe names its class.
//! Intentionally invalid inputs (`--expect-invalid`) form the class `expected-invalid`, where a
//! failure is the right result. Files triaged by hand as invalid source (`--invalid`, reasons in
//! `COVERAGE.md`) form the class `invalid-source`. The summary reports coverage per class and for
//! the in-scope set.
#![allow(clippy::print_stdout, clippy::disallowed_methods)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use lp_st::{Dialect, Entry, ParseOptions, Severity, SyntaxKind, Token};

/// Extensions measured, with the dialect used in `ext` mode.
const EXTENSIONS: &[(&str, Dialect)] = &[
    ("st", Dialect::Iec61131),
    ("iec", Dialect::Iec61131),
    ("scl", Dialect::SiemensScl),
    ("s7dcl", Dialect::SiemensScl),
    ("db", Dialect::SiemensScl),
    ("udt", Dialect::SiemensScl),
];

/// Words that select the declaration entry point although they are not keywords of `lp-st`.
const DECL_WORDS: &[&str] = &[
    "CONFIGURATION",
    "RESOURCE",
    "NAMESPACE",
    "INTERFACE",
    "CLASS",
    "METHOD",
    "PROPERTY",
    "ACTION",
    "TRANSITION",
    "STEP",
    "INITIAL_STEP",
    "USING",
];

/// Out-of-scope classes and the identifier words (case-insensitive, outside comments and
/// strings) that mark them; `A B` means word `A` followed by the significant token `B`. Checked
/// in this order; the first match names the class.
const SCOPE_PROBES: &[(&str, &[&str])] = &[
    // SIMATIC SD graphical networks (LAD/FBD as text); the target of `lp-sd`, not `lp-st`.
    ("sd-graphical", &["END_RUNG", "END_NETWORK"]),
    // IEC 61131-3 edition 3 object-oriented extensions and namespaces, CODESYS/TwinCAT OOP.
    (
        "oop-namespace",
        &[
            "USING",
            "END_METHOD",
            "END_CLASS",
            "END_INTERFACE",
            "END_PROPERTY",
            "END_NAMESPACE",
            "EXTENDS",
            "IMPLEMENTS",
        ],
    ),
    // IEC 61131-3 configuration elements.
    (
        "iec-config",
        &[
            "END_CONFIGURATION",
            "END_RESOURCE",
            "VAR_ACCESS",
            "VAR_CONFIG",
        ],
    ),
    // Textual SFC.
    (
        "sfc",
        &["END_STEP", "END_TRANSITION", "END_ACTION", "INITIAL_STEP"],
    ),
    // CODESYS/TwinCAT references and operators.
    (
        "codesys-ext",
        &[
            "REFERENCE TO",
            "__NEW",
            "__DELETE",
            "__QUERYINTERFACE",
            "__QUERYPOINTER",
            "__ISVALIDREF",
            "__TRY",
            "AND_THEN",
            "OR_ELSE",
        ],
    ),
    // truST test harness blocks.
    (
        "trust-test",
        &["END_TEST_PROGRAM", "END_TEST_FUNCTION_BLOCK"],
    ),
];

/// Out-of-scope class marked by a block comment that starts with the given text.
const COMMENT_PROBES: &[(&str, &str)] = &[
    // CODESYS V2 / OSCAT `.EXP` export layout: free description text between
    // `(*@KEY@:DESCRIPTION*)` and `(*@KEY@:END_DESCRIPTION*)` outside any comment.
    ("codesys-exp", "(*@KEY@:DESCRIPTION*)"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum DialectMode {
    Ext,
    Fixed(Dialect),
}

struct Options {
    dialect: DialectMode,
    excludes: Vec<String>,
    scl_paths: Vec<String>,
    expect_invalid: Vec<String>,
    invalid: Vec<String>,
    diags: usize,
    quiet: bool,
    roots: Vec<PathBuf>,
}

fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut opts = Options {
        dialect: DialectMode::Ext,
        excludes: Vec::new(),
        scl_paths: Vec::new(),
        expect_invalid: Vec::new(),
        invalid: Vec::new(),
        diags: 1,
        quiet: false,
        roots: Vec::new(),
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--dialect" => {
                opts.dialect = match it.next().map(String::as_str) {
                    Some("ext") => DialectMode::Ext,
                    Some("scl") => DialectMode::Fixed(Dialect::SiemensScl),
                    Some("st") => DialectMode::Fixed(Dialect::Iec61131),
                    other => return Err(format!("bad --dialect value {other:?}")),
                };
            }
            "--exclude" => {
                let v = it.next().ok_or("--exclude needs a value")?;
                opts.excludes.push(v.clone());
            }
            "--scl-path" => {
                let v = it.next().ok_or("--scl-path needs a value")?;
                opts.scl_paths.push(v.clone());
            }
            "--expect-invalid" => {
                let v = it.next().ok_or("--expect-invalid needs a value")?;
                opts.expect_invalid.push(v.clone());
            }
            "--invalid" => {
                let v = it.next().ok_or("--invalid needs a value")?;
                opts.invalid.push(v.clone());
            }
            "--diags" => {
                let v = it.next().ok_or("--diags needs a value")?;
                opts.diags = v.parse().map_err(|_| format!("bad --diags value {v:?}"))?;
            }
            "--quiet" => opts.quiet = true,
            _ if arg.starts_with("--") => return Err(format!("unknown option {arg}")),
            _ => opts.roots.push(PathBuf::from(arg)),
        }
    }
    if opts.roots.is_empty() {
        return Err("no directory given".to_owned());
    }
    Ok(opts)
}

/// All files below `dir`, sorted by path; symlinks are not followed.
fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let ty = entry.file_type()?;
        let path = entry.path();
        if ty.is_dir() {
            if entry.file_name() != ".git" {
                walk(&path, out)?;
            }
        } else if ty.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

fn ext_dialect(path: &Path) -> Option<Dialect> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    EXTENSIONS.iter().find(|(e, _)| *e == ext).map(|(_, d)| *d)
}

fn choose_entry(text: &str, tokens: &[Token]) -> Entry {
    let Some(first) = tokens.iter().find(|t| !t.kind.is_trivia()) else {
        return Entry::SourceFile;
    };
    let word = &text[first.range];
    let decl = matches!(
        first.kind,
        SyntaxKind::FUNCTION_KW
            | SyntaxKind::FUNCTION_BLOCK_KW
            | SyntaxKind::PROGRAM_KW
            | SyntaxKind::ORGANIZATION_BLOCK_KW
            | SyntaxKind::DATA_BLOCK_KW
            | SyntaxKind::TYPE_KW
            | SyntaxKind::VAR_KW
            | SyntaxKind::VAR_INPUT_KW
            | SyntaxKind::VAR_OUTPUT_KW
            | SyntaxKind::VAR_IN_OUT_KW
            | SyntaxKind::VAR_TEMP_KW
            | SyntaxKind::VAR_STAT_KW
            | SyntaxKind::VAR_GLOBAL_KW
            | SyntaxKind::VAR_EXTERNAL_KW
            | SyntaxKind::LBRACE
    ) || (first.kind == SyntaxKind::IDENT
        && DECL_WORDS.iter().any(|w| word.eq_ignore_ascii_case(w)));
    if decl {
        Entry::SourceFile
    } else {
        Entry::Statements
    }
}

/// Scope class from the token probes; `None` means in scope.
fn probe_class(text: &str, tokens: &[Token]) -> Option<&'static str> {
    let significant: Vec<&Token> = tokens.iter().filter(|t| !t.kind.is_trivia()).collect();
    let matches = |i: usize, probe: &str| {
        let mut parts = probe.split(' ');
        let first = parts.next().unwrap_or_default();
        let t = significant[i];
        t.kind == SyntaxKind::IDENT
            && text[t.range].eq_ignore_ascii_case(first)
            && parts.enumerate().all(|(k, p)| {
                significant
                    .get(i + 1 + k)
                    .is_some_and(|n| text[n.range].eq_ignore_ascii_case(p))
            })
    };
    SCOPE_PROBES
        .iter()
        .find_map(|(class, probes)| {
            (0..significant.len())
                .any(|i| probes.iter().any(|p| matches(i, p)))
                .then_some(*class)
        })
        .or_else(|| {
            COMMENT_PROBES.iter().find_map(|(class, start)| {
                tokens
                    .iter()
                    .any(|t| {
                        t.kind == SyntaxKind::BLOCK_COMMENT && text[t.range].starts_with(start)
                    })
                    .then_some(*class)
            })
        })
}

#[derive(Default)]
struct Tally {
    files: usize,
    ok: usize,
}

impl Tally {
    fn add(&mut self, ok: bool) {
        self.files += 1;
        self.ok += usize::from(ok);
    }

    fn line(&self) -> String {
        format!(
            "{} / {} ({})",
            self.ok,
            self.files,
            percent(self.ok, self.files)
        )
    }
}

fn percent(ok: usize, files: usize) -> String {
    if files == 0 {
        return "n/a".to_owned();
    }
    // Integer arithmetic, truncated (never rounded up) to one decimal.
    let permille = ok * 1000 / files;
    format!("{}.{}%", permille / 10, permille % 10)
}

#[derive(Default)]
struct Report {
    total: Tally,
    in_scope: Tally,
    per_class: BTreeMap<&'static str, Tally>,
    per_dialect: BTreeMap<&'static str, Tally>,
    per_entry: BTreeMap<&'static str, Tally>,
    per_ext: BTreeMap<String, Tally>,
    /// Number of failing in-scope files in which each error code occurs.
    code_files: BTreeMap<&'static str, usize>,
    warnings: usize,
    excluded: usize,
    lines: String,
}

impl Report {
    fn file(&mut self, opts: &Options, root: &Path, path: &Path) -> Result<(), String> {
        let Some(ext_d) = ext_dialect(path) else {
            return Ok(());
        };
        let rel = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        if opts.excludes.iter().any(|x| rel.contains(x.as_str())) {
            self.excluded += 1;
            return Ok(());
        }
        let dialect = match opts.dialect {
            _ if opts.scl_paths.iter().any(|x| rel.contains(x.as_str())) => Dialect::SiemensScl,
            DialectMode::Ext => ext_d,
            DialectMode::Fixed(d) => d,
        };
        let bytes = std::fs::read(path).map_err(|e| format!("cannot read {rel}: {e}"))?;
        let (entry, class) = match std::str::from_utf8(&bytes) {
            Ok(text) => {
                let lexed = lp_st::lex(text, dialect, &lp_st::Limits::DEFAULT);
                (
                    choose_entry(text, &lexed.tokens),
                    probe_class(text, &lexed.tokens),
                )
            }
            Err(_) => (Entry::SourceFile, None),
        };
        let class = if opts.expect_invalid.iter().any(|x| rel.contains(x.as_str())) {
            "expected-invalid"
        } else if opts.invalid.iter().any(|x| rel.contains(x.as_str())) {
            "invalid-source"
        } else {
            class.unwrap_or("in-scope")
        };
        let parse = lp_st::parse_bytes(&bytes, &ParseOptions::new(dialect), entry);
        let errors: Vec<_> = parse
            .diagnostics()
            .iter()
            .filter(|d| d.severity() == Severity::Error)
            .collect();
        self.warnings += parse.diagnostics().len() - errors.len();
        let ok = errors.is_empty();
        let dname = if dialect == Dialect::SiemensScl {
            "scl"
        } else {
            "st"
        };
        let ename = match entry {
            Entry::SourceFile => "file",
            Entry::Statements => "body",
        };
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        self.total.add(ok);
        self.per_class.entry(class).or_default().add(ok);
        if class == "in-scope" {
            self.in_scope.add(ok);
            self.per_dialect.entry(dname).or_default().add(ok);
            self.per_entry.entry(ename).or_default().add(ok);
            self.per_ext.entry(ext).or_default().add(ok);
        }
        if ok {
            if !opts.quiet {
                let _ = writeln!(self.lines, "ok   {dname} {ename} {class} {rel}");
            }
            return Ok(());
        }
        let mut codes: Vec<&'static str> = errors.iter().map(|d| d.code().as_str()).collect();
        codes.sort_unstable();
        codes.dedup();
        if class == "in-scope" {
            for c in &codes {
                *self.code_files.entry(c).or_default() += 1;
            }
        }
        let _ = writeln!(
            self.lines,
            "FAIL {dname} {ename} {class} {rel} errors={} [{}]",
            errors.len(),
            codes.join(",")
        );
        for d in errors.iter().take(opts.diags) {
            let start = usize::from(d.range().start()).min(bytes.len());
            let line = bytes[..start].split(|&c| c == b'\n').count();
            let _ = writeln!(self.lines, "       line {line}: {d}");
        }
        Ok(())
    }

    fn print(&self) {
        print!("{}", self.lines);
        println!("---");
        println!(
            "files {} ok {} fail {} coverage {} (excluded by --exclude: {}; warnings: {})",
            self.total.files,
            self.total.ok,
            self.total.files - self.total.ok,
            percent(self.total.ok, self.total.files),
            self.excluded,
            self.warnings
        );
        println!("in-scope: {}", self.in_scope.line());
        for (name, t) in &self.per_class {
            println!("class {name}: {}", t.line());
        }
        for (name, t) in &self.per_dialect {
            println!("in-scope dialect {name}: {}", t.line());
        }
        for (name, t) in &self.per_entry {
            println!("in-scope entry {name}: {}", t.line());
        }
        for (name, t) in &self.per_ext {
            println!("in-scope ext .{name}: {}", t.line());
        }
        for (code, n) in &self.code_files {
            println!("in-scope code {code}: in {n} failing files");
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opts = match parse_args(&args) {
        Ok(o) => o,
        Err(e) => {
            println!("error: {e}");
            println!(
                "usage: coverage [--dialect ext|scl|st] [--scl-path TEXT]... [--exclude TEXT]... \
                 [--expect-invalid TEXT]... [--invalid TEXT]... [--diags N] [--quiet] DIR..."
            );
            std::process::exit(2);
        }
    };
    let mut report = Report::default();
    for root in &opts.roots {
        let mut files = Vec::new();
        if let Err(e) = walk(root, &mut files) {
            println!("error: cannot read {}: {e}", root.display());
            std::process::exit(2);
        }
        for path in files {
            if let Err(e) = report.file(&opts, root, &path) {
                println!("error: {e}");
                std::process::exit(2);
            }
        }
    }
    report.print();
}
