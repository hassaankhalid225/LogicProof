//! `logicproof pack` and `logicproof verify-pack`: the release evidence pack (PRD J5,
//! FR-061..FR-069; `lp-pack`; ADR-0040).
//!
//! `pack` reads a release specification (JSON naming the release data and the files of each
//! change), checks the release preconditions (FR-062), builds the programming-logic archive
//! from the final version (`--program`: SCL/ST text as exported, LAD/FBD networks drawn by
//! `lp-render`, the other export files as they are) and writes the signed pack as a folder or
//! a `.tar` archive. `verify-pack` checks a pack folder or archive offline against a trusted
//! public key and names every file that was changed, removed or added (FR-063).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use lp_canon::sha256;
use lp_evidence::pack::{MANIFEST_DSSE, MANIFEST_JSON, PACK_NOTICE, verify_pack};
use lp_evidence::{FileSigner, PublicKey, Signer as _, Status};
use lp_i18n::Lang;
use lp_ir::{Body, NetworkContent};
use lp_pack::{
    ChangeInput, LogicFile, LogicKind, LogicSource, PackError, PackInput, ReleaseDef, SerialEvent,
    TestRecord, model::Person,
};

use crate::report::{hints_of, ingest};
use crate::{Io, Outcome, i18n};

/// `schema` of a release specification file.
pub(crate) const SPEC_SCHEMA: &str = "logicproof.release-spec/1";

fn usage(cmd: &str, msg: &str) -> Outcome {
    i18n::usage_error(cmd, msg)
}

type Parsed<'a> = (Vec<(&'a str, &'a str)>, Vec<&'a str>, Vec<&'a str>);

fn opts<'a>(
    cmd: &str,
    args: &'a [String],
    with_value: &[&str],
    flags: &[&str],
) -> Result<Parsed<'a>, Outcome> {
    let (mut values, mut set, mut positional) = (Vec::new(), Vec::new(), Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if with_value.contains(&a.as_str()) {
            let Some(v) = it.next() else {
                return Err(usage(cmd, &tr!("cli-needs-value", option = a.as_str())));
            };
            if values.iter().any(|(k, _)| k == a) {
                return Err(usage(cmd, &tr!("cli-given-twice", option = a.as_str())));
            }
            values.push((a.as_str(), v.as_str()));
        } else if flags.contains(&a.as_str()) {
            set.push(a.as_str());
        } else if a.starts_with('-') {
            return Err(usage(cmd, &tr!("cli-unknown-option", option = a.as_str())));
        } else {
            positional.push(a.as_str());
        }
    }
    Ok((values, set, positional))
}

fn get<'a>(values: &[(&str, &'a str)], name: &str) -> Option<&'a str> {
    values.iter().find(|(k, _)| *k == name).map(|(_, v)| *v)
}

/// Reads a private key file; on Unix it must not be accessible by group or others.
fn read_key(io: &Io<'_>, path: &str) -> Result<FileSigner, String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if let Ok(m) = std::fs::metadata(path) {
            let mode = m.permissions().mode() & 0o777;
            if mode & 0o077 != 0 {
                return Err(tr!(
                    "cli-key-permissions",
                    path = path,
                    mode = format!("{mode:o}")
                ));
            }
        }
    }
    let b = zeroize::Zeroizing::new((io.read)(path).map_err(|e| i18n::io_error(path, &e))?);
    let t = std::str::from_utf8(&b).map_err(|_| tr!("cli-not-utf8", path = path))?;
    FileSigner::from_pem(t).map_err(|e| tr!("cli-key-invalid", path = path, error = e.to_string()))
}

fn read_pubkey(io: &Io<'_>, path: &str) -> Result<PublicKey, String> {
    let b = (io.read)(path).map_err(|e| i18n::io_error(path, &e))?;
    let t = std::str::from_utf8(&b).map_err(|_| tr!("cli-not-utf8", path = path))?;
    PublicKey::from_pem(t)
        .map_err(|e| tr!("cli-pubkey-invalid", path = path, error = e.to_string()))
}

// ---------------------------------------------------------------- pack folders and archives

/// Largest pack read by `verify-pack` (all files together).
const MAX_PACK_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Reads a pack folder: every regular file below it. Links and special files are refused,
/// never followed.
fn read_folder(root: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    fn go(
        dir: &Path,
        rel: &str,
        out: &mut BTreeMap<String, Vec<u8>>,
        total: &mut u64,
    ) -> Result<(), String> {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .collect::<Result<_, _>>()
            .map_err(|e| format!("{}: {e}", dir.display()))?;
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for e in entries {
            let name = e
                .file_name()
                .into_string()
                .map_err(|n| format!("{}: name is not UTF-8: {}", dir.display(), n.display()))?;
            let path = if rel.is_empty() {
                name
            } else {
                format!("{rel}/{name}")
            };
            let meta =
                std::fs::symlink_metadata(e.path()).map_err(|err| format!("{path}: {err}"))?;
            let t = meta.file_type();
            if t.is_dir() {
                go(&e.path(), &path, out, total)?;
            } else if t.is_file() {
                *total += meta.len();
                if *total > MAX_PACK_BYTES || out.len() >= lp_evidence::pack::MAX_PACK_FILES + 2 {
                    return Err("the pack is too large".to_owned());
                }
                let bytes = std::fs::read(e.path()).map_err(|err| format!("{path}: {err}"))?;
                out.insert(path, bytes);
            } else {
                return Err(format!(
                    "{path}: not a regular file or folder (links are not allowed in a pack)"
                ));
            }
        }
        Ok(())
    }
    let meta = std::fs::symlink_metadata(root).map_err(|e| format!("{}: {e}", root.display()))?;
    if !meta.is_dir() {
        return Err(format!("{}: not a folder", root.display()));
    }
    let mut out = BTreeMap::new();
    let mut total = 0;
    go(root, "", &mut out, &mut total)?;
    Ok(out)
}

/// Reads a pack from a folder or a `.tar` archive.
fn read_pack(path: &str) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| format!("{path}: {e}"))?;
    if meta.is_dir() {
        return read_folder(Path::new(path));
    }
    if !meta.is_file() {
        return Err(format!("{path}: not a regular file or folder"));
    }
    if meta.len() > MAX_PACK_BYTES {
        return Err(format!("{path}: the pack is too large"));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    lp_pack::tar::read_tar(&bytes)
        .map(|(_, files)| files)
        .map_err(|e| format!("{path}: {e}"))
}

// ---------------------------------------------------------------- verify-pack

/// `logicproof verify-pack …`.
pub(crate) fn verify(args: &[String], io: &Io<'_>) -> Outcome {
    let cmd = "verify-pack";
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        return Outcome::Stdout(tr!("cli-help-verify-pack"));
    }
    let (values, _, positional) = match opts(cmd, args, &["--pubkey"], &[]) {
        Ok(x) => x,
        Err(e) => return e,
    };
    let pack = match positional.as_slice() {
        [p] => *p,
        [] => return usage(cmd, &tr!("cli-pack-required")),
        _ => return usage(cmd, &tr!("cli-pack-one")),
    };
    let Some(pub_path) = get(&values, "--pubkey") else {
        return usage(cmd, &tr!("cli-required", option = "--pubkey <file>"));
    };
    let trusted = match read_pubkey(io, pub_path) {
        Ok(k) => k,
        Err(e) => return usage(cmd, &e),
    };
    let files = match read_pack(pack) {
        Ok(f) => f,
        // A link, special file or malformed archive is itself a failed check.
        Err(e) => {
            return Outcome::Findings(format!(
                "FAILED   pack.files  {e}\n\nResult: FAILED. The pack is not as generated."
            ));
        }
    };
    let (v, m) = verify_pack(&files, &trusted);
    let width = v.checks.iter().map(|c| c.name.len()).max().unwrap_or(0);
    let mut s = String::new();
    if let Some(m) = &m {
        let _ = writeln!(s, "pack     {} (release {})", m.pack_id, m.release_id);
    }
    let _ = writeln!(s, "key id   {}\n", trusted.key_id());
    for c in &v.checks {
        let _ = writeln!(s, "{}  {:<width$}  {}", c.status.label(), c.name, c.detail);
    }
    let failed: Vec<&str> = v
        .checks
        .iter()
        .filter(|c| c.status == Status::Failed)
        .map(|c| c.name.as_str())
        .collect();
    if v.passed() {
        let _ = write!(
            s,
            "\nResult: all {} checks passed.\n\n{PACK_NOTICE}",
            v.checks.len()
        );
        Outcome::Stdout(s)
    } else {
        let _ = write!(
            s,
            "\nResult: FAILED ({} of {} checks): {}.\nThe pack is not as generated.",
            failed.len(),
            v.checks.len(),
            failed.join(", ")
        );
        Outcome::Findings(s)
    }
}

// ---------------------------------------------------------------- pack

/// A change as named in the specification.
#[derive(Debug)]
struct SpecChange {
    id: String,
    title: String,
    record: String,
    approval: Option<String>,
    result: String,
    tests: Option<String>,
}

fn str_field(v: &serde_json::Value, k: &str, ctx: &str) -> Result<String, String> {
    v.get(k)
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| tr!("cli-pack-spec-string", context = ctx, field = k))
}

fn opt_str(v: &serde_json::Value, k: &str, ctx: &str) -> Result<Option<String>, String> {
    match v.get(k) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(tr!(
            "cli-pack-spec-string-or-null",
            context = ctx,
            field = k
        )),
    }
}

fn only_keys(v: &serde_json::Value, keys: &[&str], ctx: &str) -> Result<(), String> {
    let o = v
        .as_object()
        .ok_or_else(|| tr!("cli-pack-spec-object", context = ctx))?;
    if let Some(k) = o.keys().find(|k| !keys.contains(&k.as_str())) {
        return Err(tr!(
            "cli-pack-spec-unknown-field",
            context = ctx,
            field = k.as_str()
        ));
    }
    Ok(())
}

/// Everything the specification names, read.
struct Spec {
    input: PackInput,
    previous_pack: Option<String>,
}

/// Resolves a path of the specification relative to its folder.
fn rel(base: &Path, p: &str) -> String {
    let path = Path::new(p);
    if path.is_absolute() {
        p.to_owned()
    } else {
        base.join(path).to_string_lossy().into_owned()
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "one block per part of the specification"
)]
fn read_spec(io: &Io<'_>, path: &str, tool: &str) -> Result<Spec, String> {
    let base: PathBuf = Path::new(path)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let bytes = (io.read)(path).map_err(|e| i18n::io_error(path, &e))?;
    let v: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|e| tr!("cli-not-json", path = path, error = e.to_string()))?;
    only_keys(
        &v,
        &[
            "schema",
            "release",
            "changes",
            "register",
            "serials",
            "record_keys",
            "previous_pack",
        ],
        path,
    )?;
    if v.get("schema").and_then(serde_json::Value::as_str) != Some(SPEC_SCHEMA) {
        return Err(tr!(
            "cli-pack-spec-schema",
            path = path,
            schema = SPEC_SCHEMA
        ));
    }
    let release: ReleaseDef = serde_json::from_value(v.get("release").cloned().unwrap_or_default())
        .map_err(|e| {
            tr!(
                "cli-pack-spec-invalid",
                context = path,
                field = "release",
                error = e.to_string()
            )
        })?;
    let read = |p: &str| -> Result<Vec<u8>, String> {
        let full = rel(&base, p);
        (io.read)(&full).map_err(|e| i18n::io_error(&full, &e))
    };
    let mut changes = Vec::new();
    for (i, c) in v
        .get("changes")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| tr!("cli-pack-spec-list", context = path, field = "changes"))?
        .iter()
        .enumerate()
    {
        let ctx = format!("{path}: changes[{i}]");
        only_keys(
            c,
            &["id", "title", "record", "approval", "result", "tests"],
            &ctx,
        )?;
        let sc = SpecChange {
            id: str_field(c, "id", &ctx)?,
            title: str_field(c, "title", &ctx)?,
            record: str_field(c, "record", &ctx)?,
            approval: opt_str(c, "approval", &ctx)?,
            result: str_field(c, "result", &ctx)?,
            tests: opt_str(c, "tests", &ctx)?,
        };
        let tests = match &sc.tests {
            None => None,
            Some(t) => Some(
                serde_json::from_slice::<TestRecord>(&read(t)?).map_err(|e| {
                    tr!(
                        "cli-pack-spec-invalid",
                        context = ctx.as_str(),
                        field = format!("tests {t}"),
                        error = e.to_string()
                    )
                })?,
            ),
        };
        changes.push(ChangeInput {
            id: sc.id,
            title: sc.title,
            record: read(&sc.record)?,
            approval: sc.approval.as_deref().map(read).transpose()?,
            result: read(&sc.result)?,
            tests,
            workflow: None,
        });
    }
    let register = opt_str(&v, "register", path)?
        .map(|r| read(&r))
        .transpose()?;
    let mut serial_events = Vec::new();
    if let Some(list) = v.get("serials") {
        for (i, s) in list
            .as_array()
            .ok_or_else(|| tr!("cli-pack-spec-list", context = path, field = "serials"))?
            .iter()
            .enumerate()
        {
            let ctx = format!("{path}: serials[{i}]");
            only_keys(
                s,
                &["spec", "release_id", "date", "at", "by", "reason"],
                &ctx,
            )?;
            let spec = str_field(s, "spec", &ctx)?;
            let serials = lp_pack::serials::parse_serials(&spec).map_err(|e| {
                tr!(
                    "cli-pack-spec-invalid",
                    context = ctx.as_str(),
                    field = "spec",
                    error = e.to_string()
                )
            })?;
            let by: Person = serde_json::from_value(s.get("by").cloned().unwrap_or_default())
                .map_err(|e| {
                    tr!(
                        "cli-pack-spec-invalid",
                        context = ctx.as_str(),
                        field = "by",
                        error = e.to_string()
                    )
                })?;
            serial_events.push(SerialEvent {
                seq: i as u64 + 1,
                serials,
                spec,
                release_id: opt_str(s, "release_id", &ctx)?
                    .unwrap_or_else(|| release.release_id.clone()),
                date: str_field(s, "date", &ctx)?,
                at: str_field(s, "at", &ctx)?,
                by,
                reason: opt_str(s, "reason", &ctx)?,
            });
        }
    }
    let mut record_keys = Vec::new();
    if let Some(list) = v.get("record_keys") {
        for k in list
            .as_array()
            .ok_or_else(|| tr!("cli-pack-spec-list", context = path, field = "record_keys"))?
        {
            let p = k
                .as_str()
                .ok_or_else(|| tr!("cli-pack-spec-record-keys", context = path))?;
            record_keys.push(read_pubkey(io, &rel(&base, p))?);
        }
    }
    Ok(Spec {
        input: PackInput {
            release,
            changes,
            register,
            serial_events,
            logic: Vec::new(),
            logic_source: LogicSource::CliRendered,
            record_keys,
            tool: tool.to_owned(),
        },
        previous_pack: opt_str(&v, "previous_pack", path)?.map(|p| rel(&base, &p)),
    })
}

/// The programming-logic archive of the final version (FR-069), after checking that the
/// folder is exactly the new version of the last change record.
fn logic_of(
    io: &Io<'_>,
    folder: &str,
    hints_path: Option<&str>,
    input: &PackInput,
    lang: Lang,
) -> Result<Vec<LogicFile>, String> {
    let hints = hints_of(io, hints_path)?;
    let ing = ingest(io, folder, &hints)?;
    let mut have: Vec<(String, lp_canon::Sha256Digest)> = ing
        .inventory
        .entries
        .iter()
        .filter_map(|e| e.sha256.map(|h| (e.path.clone(), h)))
        .collect();
    have.sort();
    if let Some(last) = input.changes.last() {
        // Read without a key: only the binding's file list is used here; the signature is
        // checked with the preconditions.
        let want = lp_report::RecordInput::read(&last.record, None)
            .ok()
            .map(|r| r.record.binding.new.files);
        if let Some(mut want) = want {
            want.sort();
            if want != have {
                return Err(tr!(
                    "cli-pack-not-final",
                    folder = folder,
                    change = last.id.as_str()
                ));
            }
        }
    }
    let mut out = Vec::new();
    for e in &ing.inventory.entries {
        let (Some(want), Some(format)) = (e.sha256, e.format) else {
            continue;
        };
        let full = Path::new(folder)
            .join(&e.path)
            .to_string_lossy()
            .into_owned();
        let bytes = (io.read)(&full).map_err(|err| i18n::io_error(&full, &err))?;
        if sha256(&bytes) != want {
            return Err(tr!("cli-pack-changed-while-building", path = full));
        }
        let kind = match format {
            lp_ir::ArtefactFormat::SclSource | lp_ir::ArtefactFormat::StSource => LogicKind::Source,
            _ => LogicKind::Export,
        };
        out.push(LogicFile {
            origin: e.path.clone(),
            kind,
            bytes,
        });
    }
    for u in ing.linked.units.values() {
        let Some(Body::Networks(ns)) = &u.body else {
            continue;
        };
        for n in ns {
            if !matches!(n.content, NetworkContent::Graph(_)) {
                continue;
            }
            let view = lp_render::render_network(n, &u.name, lang, &format!("n{}", n.ordinal))
                .map_err(|e| {
                    tr!(
                        "cli-pack-render-failed",
                        unit = u.name.as_str(),
                        network = n.ordinal,
                        error = e.0
                    )
                })?;
            out.push(LogicFile {
                origin: format!("{} network {}", u.name, n.ordinal),
                kind: LogicKind::Svg,
                bytes: view.svg.into_bytes(),
            });
        }
    }
    Ok(out)
}

/// Writes the pack as a new folder or `.tar` file.
fn write_pack(out: &str, pack: &lp_pack::Pack) -> Result<(), String> {
    if Path::new(out)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("tar"))
    {
        let tar = pack.to_tar()?;
        return crate::report::write_new(out, &tar);
    }
    std::fs::create_dir(out).map_err(|e| i18n::io_error(out, &e))?;
    for (path, bytes) in &pack.files {
        let full = Path::new(out).join(path);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| i18n::io_error(&parent.to_string_lossy(), &e))?;
        }
        crate::report::write_new(&full.to_string_lossy(), bytes)?;
    }
    Ok(())
}

/// `logicproof pack …`.
#[allow(clippy::too_many_lines, reason = "one block per step, in order")]
pub(crate) fn run(args: &[String], io: &Io<'_>) -> Outcome {
    let cmd = "pack";
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        return Outcome::Stdout(tr!("cli-help-pack"));
    }
    let (values, flags, positional) = match opts(
        cmd,
        args,
        &["--release", "--key", "--program", "--out", "--hints"],
        &["--check"],
    ) {
        Ok(x) => x,
        Err(e) => return e,
    };
    if !positional.is_empty() {
        return usage(
            cmd,
            &tr!("cli-unexpected-argument", argument = positional[0]),
        );
    }
    let check = flags.contains(&"--check");
    let (Some(spec_path), Some(key_path)) = (get(&values, "--release"), get(&values, "--key"))
    else {
        return usage(cmd, &tr!("cli-pack-release-key-required"));
    };
    let signer = match read_key(io, key_path) {
        Ok(s) => s,
        Err(e) => return usage(cmd, &e),
    };
    let tool = env!("CARGO_PKG_VERSION");
    let mut spec = match read_spec(io, spec_path, tool) {
        Ok(s) => s,
        Err(e) => return usage(cmd, &e),
    };
    if let Some(prev) = &spec.previous_pack {
        let files = match read_pack(prev) {
            Ok(f) => f,
            Err(e) => {
                return usage(
                    cmd,
                    &tr!("cli-pack-previous-invalid", path = prev.as_str(), error = e),
                );
            }
        };
        match lp_pack::previous_of(&files, &signer.public_key()) {
            Ok(p) => spec.input.release.previous = Some(p),
            Err(e) => {
                return usage(
                    cmd,
                    &tr!(
                        "cli-pack-previous-invalid",
                        path = prev.as_str(),
                        error = e.to_string()
                    ),
                );
            }
        }
    }
    let lang = Lang::parse(&spec.input.release.language).unwrap_or(Lang::En);
    if check {
        // The archive is not needed for the checks; a placeholder keeps "empty archive" quiet.
        spec.input.logic = vec![LogicFile {
            origin: "--check".to_owned(),
            kind: LogicKind::Source,
            bytes: Vec::new(),
        }];
        let missing = lp_pack::preconditions(&spec.input, &signer.public_key());
        if missing.is_empty() {
            return Outcome::Stdout(tr!(
                "cli-pack-check-ok",
                release = spec.input.release.release_id.as_str()
            ));
        }
        return Outcome::Findings(refusal(&spec.input.release.release_id, &missing));
    }
    let (Some(program), Some(out)) = (get(&values, "--program"), get(&values, "--out")) else {
        return usage(cmd, &tr!("cli-pack-program-out-required"));
    };
    if std::fs::symlink_metadata(out).is_ok() {
        return usage(cmd, &tr!("cli-exists-already", path = out));
    }
    spec.input.logic = match logic_of(io, program, get(&values, "--hints"), &spec.input, lang) {
        Ok(l) => l,
        Err(e) => return usage(cmd, &e),
    };
    let pack = match lp_pack::build_pack(&spec.input, &signer) {
        Ok(p) => p,
        Err(PackError::Preconditions(m)) => {
            return Outcome::Findings(refusal(&spec.input.release.release_id, &m));
        }
        Err(e) => return i18n::error(cmd, &e.to_string()),
    };
    if let Err(e) = write_pack(out, &pack) {
        return i18n::error(cmd, &e);
    }
    let files = pack.files.len() - 2;
    Outcome::Stdout(tr!(
        "cli-pack-done",
        pack = pack.pack_id.as_str(),
        release = pack.release_id.as_str(),
        files = files,
        manifest = MANIFEST_JSON,
        statement = MANIFEST_DSSE,
        manifest_sha256 = pack.manifest_sha256().to_string(),
        key_id = signer.public_key().key_id().to_string(),
        out = out
    ))
}

fn refusal(release: &str, missing: &[String]) -> String {
    let mut s = tr!("cli-pack-refused", release = release, count = missing.len());
    s.push('\n');
    for m in missing {
        let _ = writeln!(s, "  - {m}");
    }
    s.pop();
    s
}
