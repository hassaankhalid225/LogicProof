//! `logicproof ir`: lowers one ST/SCL file and prints its IR.
//!
//! Output is deterministic (no clock, no environment, no network): the same file bytes and
//! arguments give the same bytes on stdout.

use std::fmt::Write as _;

use lp_canon::{Object, Value, to_canonical_string};
use lp_ir::{ArtefactFormat, Form, Severity, Sik, ToCanonical, UnitKind};
use lp_lower::st::LoweredFile;
use lp_lower::{StOptions, TextOrigin};
use lp_model::scope::GlobalScope;
use lp_st::Dialect;

use crate::Outcome;

/// Usage text of the subcommand.
pub(crate) const USAGE: &str = "\
USAGE:
    logicproof ir [--dialect scl|st] [--body] [--dump | --hashes] [--pres] <file>

Lowers an ST/SCL source file into LogicProof IR and prints canonical JSON with the
semantic hash (unit.sem) of every unit.

OPTIONS:
    --dialect scl|st   Source dialect (default: from the extension; .st = IEC ST, else SCL)
    --body             The file is a bare statement list (lowered as the body of unit BODY)
    --dump             Human-readable listing instead of JSON
    --hashes           Only `<unit.sem>  <unit SIK>` lines
    --pres             Include the presentation form of every unit in the JSON

EXIT CODES:
    0  lowered without blocking diagnostics
    1  lowered, but some text was made opaque or left unparsed (blocking diagnostics)
    2  usage or I/O error";

#[derive(Debug, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Json,
    JsonWithPres,
    Dump,
    Hashes,
}

#[derive(Debug, Default)]
struct Args {
    dialect: Option<Dialect>,
    body: bool,
    mode: Mode,
    file: Option<String>,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--dialect" => {
                a.dialect = Some(match it.next().map(String::as_str) {
                    Some("scl") => Dialect::SiemensScl,
                    Some("st") => Dialect::Iec61131,
                    other => return Err(format!("--dialect needs scl or st, got {other:?}")),
                });
            }
            "--body" => a.body = true,
            "--dump" | "--hashes" | "--pres" => {
                let mode = match arg.as_str() {
                    "--dump" => Mode::Dump,
                    "--hashes" => Mode::Hashes,
                    _ => Mode::JsonWithPres,
                };
                if a.mode != Mode::Json && a.mode != mode {
                    return Err("--dump, --hashes and --pres cannot be combined".to_owned());
                }
                a.mode = mode;
            }
            s if s.starts_with('-') => return Err(format!("unknown option: {s}")),
            s => {
                if a.file.replace(s.to_owned()).is_some() {
                    return Err("only one file can be given".to_owned());
                }
            }
        }
    }
    Ok(a)
}

/// Lowers `bytes` as the file `path`.
pub(crate) fn lower(path: &str, bytes: &[u8], dialect: Dialect, body: bool) -> LoweredFile {
    let format = if dialect == Dialect::Iec61131 {
        ArtefactFormat::StSource
    } else {
        ArtefactFormat::SclSource
    };
    let origin = TextOrigin::file(path.replace('\\', "/"), bytes, format);
    let options = StOptions::new(dialect);
    if !body {
        return lp_lower::lower_st_source(bytes, &origin, &options);
    }
    let device = Sik::device(&options.device);
    let sik = Sik::siemens_unit(&device, "", "BODY");
    let mut unit = lp_ir::Unit::new(sik, UnitKind::Fb, "BODY");
    let lowered = lp_lower::lower_st_body(bytes, &origin, &options, &unit, &GlobalScope::new());
    unit.language = lowered.network.language.clone();
    unit.body = Some(lp_ir::Body::Networks(vec![lowered.network]));
    unit.diagnostics = lowered.diagnostics;
    LoweredFile {
        units: vec![unit],
        tags: std::collections::BTreeMap::new(),
        diagnostics: Vec::new(),
        unparsed: Vec::new(),
        lossless: lowered.lossless,
    }
}

fn json(file: &LoweredFile, path: &str, pres: bool) -> Result<String, String> {
    let mut units = Vec::new();
    for u in &file.units {
        let mut o = Object::new();
        o.insert("name", u.name.as_str());
        o.insert("sik", u.sik.as_str());
        o.insert("kind", u.kind.as_str());
        o.insert(
            "unit.sem",
            u.sem_hash().map_err(|e| e.to_string())?.to_hex(),
        );
        o.insert("sem", u.sem_value().map_err(|e| e.to_string())?);
        if pres {
            o.insert("pres", u.pres_value().map_err(|e| e.to_string())?);
        }
        let diags: Vec<Value> = u
            .diagnostics
            .iter()
            .map(|d| d.to_canonical(Form::Presentation))
            .collect();
        o.insert("diagnostics", Value::Array(diags));
        units.push(Value::Object(o));
    }
    let mut tags = Object::new();
    for (sik, d) in &file.tags {
        tags.insert(sik.as_str(), d.to_canonical(Form::Semantic));
    }
    let mut root = Object::new();
    root.insert("file", path);
    root.insert("units", Value::Array(units));
    root.insert("tags", Value::Object(tags));
    root.insert(
        "diagnostics",
        Value::Array(
            file.diagnostics
                .iter()
                .map(|d| d.to_canonical(Form::Presentation))
                .collect(),
        ),
    );
    root.insert(
        "unparsed",
        Value::Array(
            file.unparsed
                .iter()
                .map(|r| {
                    let mut o = Object::new();
                    o.insert("reason", r.reason.as_str());
                    o.insert("digest", r.digest.as_str());
                    o.insert("source", r.source.to_canonical(Form::Presentation));
                    Value::Object(o)
                })
                .collect(),
        ),
    );
    root.insert("lossless", file.lossless);
    Ok(to_canonical_string(&Value::Object(root)))
}

fn hashes(file: &LoweredFile) -> Result<String, String> {
    let mut out = String::new();
    for u in &file.units {
        let h = u.sem_hash().map_err(|e| e.to_string())?;
        let _ = writeln!(out, "{}  {}", h.to_hex(), u.sik.as_str());
    }
    for (sik, d) in &file.tags {
        let v = d.to_canonical(Form::Semantic);
        let h = lp_canon::sha256(to_canonical_string(&v).as_bytes());
        let _ = writeln!(
            out,
            "{}  {} (tag declaration, sha256 of canonical JSON)",
            h.to_hex(),
            sik.as_str()
        );
    }
    Ok(out.trim_end().to_owned())
}

/// `logicproof ir …` with `read` supplying file bytes (injected for tests).
pub(crate) fn run(args: &[String], read: &dyn Fn(&str) -> std::io::Result<Vec<u8>>) -> Outcome {
    let a = match parse_args(args) {
        Ok(a) => a,
        Err(e) => return Outcome::Usage(format!("logicproof ir: {e}\n\n{USAGE}")),
    };
    let Some(path) = a.file else {
        return Outcome::Usage(format!("logicproof ir: no file given\n\n{USAGE}"));
    };
    let bytes = match read(&path) {
        Ok(b) => b,
        Err(e) => return Outcome::Usage(format!("logicproof ir: cannot read {path}: {e}")),
    };
    let dialect = a.dialect.unwrap_or_else(|| {
        if std::path::Path::new(&path)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("st"))
        {
            Dialect::Iec61131
        } else {
            Dialect::SiemensScl
        }
    });
    let file = lower(&path, &bytes, dialect, a.body);
    let text = match a.mode {
        Mode::Dump => Ok(lp_lower::dump::file(&file).trim_end().to_owned()),
        Mode::Hashes => hashes(&file),
        Mode::Json => json(&file, &path, false),
        Mode::JsonWithPres => json(&file, &path, true),
    };
    let text = match text {
        Ok(t) => t,
        Err(e) => return Outcome::Usage(format!("logicproof ir: internal error: {e}")),
    };
    let blocking = file
        .all_diagnostics()
        .any(|d| d.severity == Severity::Blocking);
    if blocking {
        Outcome::Findings(text)
    } else {
        Outcome::Stdout(text)
    }
}
