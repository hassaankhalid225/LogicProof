//! `logicproof ir`: lowers one ST/SCL, SimaticML, SIMATIC SD or L5X file and prints its IR.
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

use crate::{Io, Outcome, project};

/// Usage text of the subcommand.
pub(crate) const USAGE: &str = "\
USAGE:
    logicproof ir [--dialect scl|st] [--body] [--dump | --hashes] [--pres] <file>
    logicproof ir [--res <file.s7res>] [--dump | --hashes] [--pres] <file.s7dcl>
    logicproof ir [--dump | --hashes] <file.s7res>
    logicproof ir [--nearest] [--dump | --hashes] [--pres] <file.xml>
    logicproof ir [--nearest] [--dump | --hashes] [--pres] <folder>

Lowers an ST/SCL source file, a SimaticML (TIA Portal Openness XML) export or a SIMATIC SD
file (.s7dcl) into LogicProof IR and prints canonical JSON with the semantic hash (unit.sem)
of every unit. SimaticML is detected by the .xml extension or by its root element (Document
or SW.*). SD LAD/FBD networks in the documented subset (contacts, coils, A/O/NOT, branches,
TON) are folded like SimaticML; any other SD LAD/FBD network is provisional: its graph is
recorded, its effects are flagged as one opaque op. For an .s7res file, prints its texts.

For a folder, every file is listed (symbolic links are never followed), hashed and detected
by content; all SimaticML, SD, SCL and ST files are linked into one project (merged global
symbols, call graph, instance tree, tasks, F-runtime groups) and the JSON carries the snapshot
id over all files read, `project.sem` and every `unit.sem`. Each .s7res file supplies the
texts of the .s7dcl file with the same name. ZIP archives and L5X files are listed, not read.

OPTIONS:
    --dialect scl|st   Source dialect (default: from the extension; .st = IEC ST, else SCL)
    --body             The file is a bare statement list (lowered as the body of unit BODY)
    --res <file>       SD only: take titles and comments from this .s7res file (never read
                       implicitly)
    --nearest          SimaticML only: read an unsupported namespace version with the nearest
                       supported one (provisional, widened) instead of making units opaque
    --dump             Human-readable listing instead of JSON
    --hashes           Only `<unit.sem>  <unit SIK>` lines (folders: snapshot and
                       project.sem first)
    --pres             Include the presentation form of every unit in the JSON

EXIT CODES:
    0  lowered without blocking diagnostics
    1  lowered, but some text was made opaque or left unparsed, or (folders) a file was
       skipped or a symbol is defined twice (blocking diagnostics)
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
    nearest: bool,
    mode: Mode,
    res: Option<String>,
    file: Option<String>,
}

/// Input kind, from the file extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    SimaticMl,
    SdDcl,
    SdRes,
    L5x,
}

fn kind_of(path: &str) -> Kind {
    let ext = std::path::Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    match ext.as_deref() {
        Some("s7dcl") => Kind::SdDcl,
        Some("s7res") => Kind::SdRes,
        Some("xml") => Kind::SimaticMl,
        Some("l5x") => Kind::L5x,
        _ => Kind::Text,
    }
}

/// The input kind: by extension, then XML content for other names (no `--dialect`/`--body`).
fn detect_kind(path: &str, bytes: &[u8], a: &Args) -> Kind {
    let kind = kind_of(path);
    if kind != Kind::Text || a.dialect.is_some() || a.body {
        kind
    } else if lp_simaticml::looks_like_simaticml(bytes) {
        Kind::SimaticMl
    } else if lp_l5x::looks_like_l5x(bytes) {
        Kind::L5x
    } else {
        kind
    }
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
            "--nearest" => a.nearest = true,
            "--res" => match it.next() {
                Some(f) if a.res.is_none() => a.res = Some(f.clone()),
                Some(_) => return Err("--res can be given once".to_owned()),
                None => return Err("--res needs a file".to_owned()),
            },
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

fn json(file: &LoweredFile, path: &str, pres: bool, sd: Option<Value>) -> Result<String, String> {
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
    if let Some(sd) = sd {
        root.insert("sd", sd);
    }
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

/// SD network summary for the JSON output.
fn sd_value(f: &lp_sd::SdFile, res: Option<&lp_sd::ResFile>) -> Value {
    let nets: Vec<Value> = f
        .networks
        .iter()
        .map(|n| {
            let mut o = Object::new();
            o.insert("unit", n.unit.as_str());
            o.insert("ordinal", n.ordinal);
            o.insert("kind", n.kind.as_str());
            o.insert("language", n.language.as_str());
            if let Some(d) = &n.digest {
                o.insert("digest", d.as_str());
            }
            Value::Object(o)
        })
        .collect();
    let mut o = Object::new();
    o.insert("networks", Value::Array(nets));
    if let Some(r) = res {
        let mut ro = Object::new();
        ro.insert("file", r.path.as_str());
        ro.insert("variant", r.variant.as_str());
        ro.insert(
            "diagnostics",
            Value::Array(
                r.diagnostics
                    .iter()
                    .map(|d| d.to_canonical(Form::Presentation))
                    .collect(),
            ),
        );
        o.insert("res", Value::Object(ro));
    }
    Value::Object(o)
}

/// `logicproof ir <file.s7res>`.
fn run_res(path: &str, bytes: &[u8], mode: &Mode) -> Outcome {
    let r = lp_sd::read_s7res(bytes, &path.replace('\\', "/"), lp_sd::SdLimits::default());
    let text = match mode {
        Mode::Dump => {
            let mut s = format!("s7res {}\n", r.variant.as_str());
            for (id, t) in &r.texts {
                for (c, v) in &t.0 {
                    let _ = writeln!(s, "text {id} [{c}] {}", v.replace('\n', "\\n"));
                }
            }
            for d in &r.diagnostics {
                let at = d
                    .source
                    .as_ref()
                    .and_then(|x| x.span.as_ref())
                    .map(|sp| format!("@{}:{}", sp.line, sp.col))
                    .unwrap_or_default();
                let _ = writeln!(
                    s,
                    "diag {} {} {at} {}",
                    d.severity.as_str(),
                    d.code,
                    d.message
                );
            }
            s.trim_end().to_owned()
        }
        Mode::Hashes => format!(
            "{}  {} (texts, sha256 of canonical JSON)",
            lp_canon::sha256(to_canonical_string(&r.to_canonical()).as_bytes()).to_hex(),
            path
        ),
        Mode::Json | Mode::JsonWithPres => {
            let mut root = Object::new();
            root.insert("file", path);
            root.insert("res", r.to_canonical());
            root.insert(
                "diagnostics",
                Value::Array(
                    r.diagnostics
                        .iter()
                        .map(|d| d.to_canonical(Form::Presentation))
                        .collect(),
                ),
            );
            to_canonical_string(&Value::Object(root))
        }
    };
    if r.has_blocking() {
        Outcome::Findings(text)
    } else {
        Outcome::Stdout(text)
    }
}

/// Reads a SimaticML file with the built-in instruction catalogue and no external names.
fn read_simaticml(path: &str, bytes: &[u8], nearest: bool) -> LoweredFile {
    let options = lp_simaticml::ReadOptions {
        try_nearest_version: nearest,
        ..lp_simaticml::ReadOptions::default()
    };
    let catalog = lp_lower::graph::LpCatalog::builtin();
    lp_simaticml::read(bytes, path, &options, &GlobalScope::new(), &catalog).lowered
}

/// The dialect of a text file from its extension: `.st` is IEC ST, anything else SCL.
fn default_dialect(path: &str) -> Dialect {
    if std::path::Path::new(path)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("st"))
    {
        Dialect::Iec61131
    } else {
        Dialect::SiemensScl
    }
}

/// `logicproof ir <folder>`.
fn run_folder(a: &Args, path: &str, folder: crate::FolderResult) -> Outcome {
    if a.dialect.is_some() || a.body || a.res.is_some() {
        return Outcome::Usage(format!(
            "logicproof ir: --dialect, --body and --res apply to single files only\n\n{USAGE}"
        ));
    }
    let source = match folder {
        Ok(s) => s,
        Err(e) => return Outcome::Usage(format!("logicproof ir: {path}: {e}")),
    };
    let mode = match a.mode {
        Mode::Json => project::Mode::Json,
        Mode::JsonWithPres => project::Mode::JsonWithPres,
        Mode::Dump => project::Mode::Dump,
        Mode::Hashes => project::Mode::Hashes,
    };
    project::ir(source.as_ref(), mode, a.nearest)
}

/// `logicproof ir …` with `io` supplying file bytes and folders (injected for tests).
pub(crate) fn run(args: &[String], io: &Io<'_>) -> Outcome {
    let read = io.read;
    let a = match parse_args(args) {
        Ok(a) => a,
        Err(e) => return Outcome::Usage(format!("logicproof ir: {e}\n\n{USAGE}")),
    };
    let Some(path) = a.file.clone() else {
        return Outcome::Usage(format!("logicproof ir: no file given\n\n{USAGE}"));
    };
    if let Some(folder) = (io.folder)(&path) {
        return run_folder(&a, &path, folder);
    }
    let bytes = match read(&path) {
        Ok(b) => b,
        Err(e) => return Outcome::Usage(format!("logicproof ir: cannot read {path}: {e}")),
    };
    let kind = detect_kind(&path, &bytes, &a);
    if kind != Kind::SimaticMl && a.nearest {
        return Outcome::Usage(format!(
            "logicproof ir: --nearest applies to SimaticML files only\n\n{USAGE}"
        ));
    }
    if kind != Kind::Text && (a.dialect.is_some() || a.body) {
        return Outcome::Usage(format!(
            "logicproof ir: --dialect and --body apply to ST/SCL files only\n\n{USAGE}"
        ));
    }
    if kind != Kind::SdDcl && a.res.is_some() {
        return Outcome::Usage(format!(
            "logicproof ir: --res applies to .s7dcl files only\n\n{USAGE}"
        ));
    }
    if kind == Kind::SdRes {
        return run_res(&path, &bytes, &a.mode);
    }
    let (file, sd) = if kind == Kind::SdDcl {
        let mut f = lp_sd::read_s7dcl(
            &bytes,
            &path.replace('\\', "/"),
            &lp_sd::SdOptions::default(),
        );
        let res = match &a.res {
            Some(rp) => match read(rp) {
                Ok(rb) => {
                    let r =
                        lp_sd::read_s7res(&rb, &rp.replace('\\', "/"), lp_sd::SdLimits::default());
                    lp_sd::apply_texts(&mut f, &r);
                    Some(r)
                }
                Err(e) => {
                    return Outcome::Usage(format!("logicproof ir: cannot read {rp}: {e}"));
                }
            },
            None => None,
        };
        (Some(f), res)
    } else {
        (None, None)
    };
    let dialect = a.dialect.unwrap_or_else(|| default_dialect(&path));
    let sd_extra = file.as_ref().map(|f| sd_value(f, sd.as_ref()));
    let res_blocking = sd.as_ref().is_some_and(lp_sd::ResFile::has_blocking);
    let (lowered, sd_file) = match file {
        Some(f) => (f.lowered.clone(), Some(f)),
        None if kind == Kind::SimaticMl => (read_simaticml(&path, &bytes, a.nearest), None),
        None if kind == Kind::L5x => (
            lp_l5x::read_default(&bytes, &path.replace('\\', "/")).lowered,
            None,
        ),
        None => (lower(&path, &bytes, dialect, a.body), None),
    };
    let text = match a.mode {
        Mode::Dump => Ok(match &sd_file {
            Some(f) => lp_sd::dump::file(f).trim_end().to_owned(),
            None => lp_lower::dump::file(&lowered).trim_end().to_owned(),
        }),
        Mode::Hashes => hashes(&lowered),
        Mode::Json => json(&lowered, &path, false, sd_extra),
        Mode::JsonWithPres => json(&lowered, &path, true, sd_extra),
    };
    let text = match text {
        Ok(t) => t,
        Err(e) => return Outcome::Usage(format!("logicproof ir: internal error: {e}")),
    };
    let blocking = res_blocking
        || lowered
            .all_diagnostics()
            .any(|d| d.severity == Severity::Blocking);
    if blocking {
        Outcome::Findings(text)
    } else {
        Outcome::Stdout(text)
    }
}
