//! `logicproof keygen`, `record`, `verify` and `audit init|append|verify|checkpoint`: signed
//! change records and the hash-chained audit log (M6-lite; `lp-evidence`, ADR-0009,
//! ADR-0010).
//!
//! `record` runs the impact analysis itself (the same pipeline as `logicproof impact`), so
//! every hash in the record comes from one run of this tool on the files given (EV-08). The
//! analysis reads no clock: the decision time is supplied with `--at`. Files are written with
//! "create new" and are never overwritten; private keys get mode 0600 on Unix and are never
//! printed.

use std::fmt::Write as _;
use std::io::Write as _;

use lp_canon::{HashKind, Object, Sha256Digest, Value, is_canonical, semantic_hash, sha256};
use lp_evidence::audit::{self, AuditEntry, EntryInput};
use lp_evidence::{
    ChangeRecord, Decision, DecisionKind, FileSigner, PublicKey, Signer as _, Verification,
    check_files, verify_approval, verify_record,
};
use lp_impact::reconcile::VendorCompare;
use lp_pipeline::Analysis;
use lp_safety::{Hints, Register};
use lp_slice::SliceMode;

use crate::{Io, Outcome, i18n};

fn usage(cmd: &str, msg: &str) -> Outcome {
    i18n::usage_error(cmd, msg)
}

/// Parsed `--name value` options and positional arguments.
struct Opts {
    values: Vec<(String, String)>,
    flags: Vec<String>,
    positional: Vec<String>,
}

impl Opts {
    fn parse(
        cmd: &str,
        args: &[String],
        with_value: &[&str],
        flags: &[&str],
    ) -> Result<Self, Outcome> {
        let mut o = Self {
            values: Vec::new(),
            flags: Vec::new(),
            positional: Vec::new(),
        };
        let mut it = args.iter();
        while let Some(a) = it.next() {
            if with_value.contains(&a.as_str()) {
                let Some(v) = it.next() else {
                    return Err(usage(cmd, &tr!("cli-needs-value", option = a)));
                };
                if o.values.iter().any(|(k, _)| k == a) {
                    return Err(usage(cmd, &tr!("cli-given-twice", option = a)));
                }
                o.values.push((a.clone(), v.clone()));
            } else if flags.contains(&a.as_str()) {
                o.flags.push(a.clone());
            } else if a.starts_with('-') {
                return Err(usage(cmd, &tr!("cli-unknown-option", option = a)));
            } else {
                o.positional.push(a.clone());
            }
        }
        Ok(o)
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    fn need(&self, cmd: &str, name: &str) -> Result<&str, Outcome> {
        self.get(name)
            .ok_or_else(|| usage(cmd, &tr!("cli-required", option = name)))
    }

    fn flag(&self, name: &str) -> bool {
        self.flags.iter().any(|f| f == name)
    }
}

fn read(io: &Io<'_>, cmd: &str, path: &str) -> Result<Vec<u8>, Outcome> {
    (io.read)(path).map_err(|e| usage(cmd, &i18n::io_error(path, &e)))
}

fn read_text(io: &Io<'_>, cmd: &str, path: &str) -> Result<String, Outcome> {
    String::from_utf8(read(io, cmd, path)?)
        .map_err(|_| usage(cmd, &tr!("cli-not-utf8", path = path)))
}

/// Writes a new file; refuses to overwrite. `private` sets mode 0600 on Unix.
fn write_new(path: &str, bytes: &[u8], private: bool) -> Result<(), String> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        if private {
            o.mode(0o600);
        }
    }
    #[cfg(not(unix))]
    let _ = private;
    let mut f = o.open(path).map_err(|e| i18n::io_error(path, &e))?;
    f.write_all(bytes)
        .and_then(|()| f.sync_all())
        .map_err(|e| i18n::io_error(path, &e))
}

/// Reads a private key file. On Unix the file must not be accessible by group or others.
fn read_key(io: &Io<'_>, cmd: &str, path: &str) -> Result<FileSigner, Outcome> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if let Ok(m) = std::fs::metadata(path) {
            let mode = m.permissions().mode() & 0o777;
            if mode & 0o077 != 0 {
                return Err(usage(
                    cmd,
                    &tr!(
                        "cli-key-permissions",
                        path = path,
                        mode = format!("{mode:o}")
                    ),
                ));
            }
        }
    }
    let t = zeroize::Zeroizing::new(read_text(io, cmd, path)?);
    FileSigner::from_pem(&t).map_err(|e| {
        usage(
            cmd,
            &tr!("cli-key-invalid", path = path, error = e.to_string()),
        )
    })
}

fn read_pubkey(io: &Io<'_>, cmd: &str, path: &str) -> Result<PublicKey, Outcome> {
    PublicKey::from_pem(&read_text(io, cmd, path)?).map_err(|e| {
        usage(
            cmd,
            &tr!("cli-pubkey-invalid", path = path, error = e.to_string()),
        )
    })
}

// ---------------------------------------------------------------- keygen

/// `logicproof keygen …`.
pub(crate) fn keygen(args: &[String]) -> Outcome {
    let cmd = "keygen";
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        return Outcome::Stdout(tr!("cli-help-keygen"));
    }
    let o = match Opts::parse(cmd, args, &["--out"], &[]) {
        Ok(o) => o,
        Err(e) => return e,
    };
    if !o.positional.is_empty() {
        return usage(
            cmd,
            &tr!(
                "cli-unexpected-argument",
                argument = o.positional[0].as_str()
            ),
        );
    }
    let prefix = match o.need(cmd, "--out") {
        Ok(p) => p.to_owned(),
        Err(e) => return e,
    };
    let (key_path, pub_path) = (format!("{prefix}.key"), format!("{prefix}.pub"));
    if std::fs::symlink_metadata(&pub_path).is_ok() {
        return usage(
            cmd,
            &tr!(
                "cli-io-error",
                path = pub_path.as_str(),
                reason = tr!("cli-io-already-exists")
            ),
        );
    }
    let signer = match FileSigner::generate() {
        Ok(s) => s,
        Err(e) => return i18n::error(cmd, &tr!("cli-keygen-failed", error = e.to_string())),
    };
    if let Err(e) = write_new(&key_path, signer.to_pem().as_bytes(), true) {
        return i18n::error(cmd, &e);
    }
    let public = signer.public_key();
    if let Err(e) = write_new(&pub_path, public.to_pem().as_bytes(), false) {
        return i18n::error(cmd, &e);
    }
    Outcome::Stdout(tr!(
        "cli-keygen-done",
        key_id = public.key_id().clone(),
        private = key_path,
        public = pub_path
    ))
}

// ---------------------------------------------------------------- analysis

/// The analysis inputs as files: register, hints and vendor-compare list text.
struct AnalysisFiles<'a> {
    register: &'a str,
    hints: Option<&'a str>,
    vendor_compare: Option<&'a str>,
    /// Run the safety rule checks (`--rules`; binding schema 3).
    rules: bool,
}

/// One run of the analysis through `lp-pipeline`, as `logicproof impact` runs it.
fn analyse(
    cmd: &str,
    io: &Io<'_>,
    folders: [&str; 2],
    files: &AnalysisFiles<'_>,
    options: lp_pipeline::Options,
) -> Result<Analysis, Outcome> {
    let internal = |e: String| i18n::internal(cmd, &e);
    let register = Register::parse(files.register)
        .map_err(|e| usage(cmd, &tr!("cli-register-invalid", errors = e.join("; "))))?;
    let hints = match files.hints {
        Some(t) => Hints::parse(t)
            .map_err(|e| usage(cmd, &tr!("cli-hints-invalid", errors = e.join("; "))))?,
        None => Hints::none(),
    };
    let vendor = match files.vendor_compare {
        Some(t) => Some(VendorCompare::parse(t).map_err(|e| {
            usage(
                cmd,
                &tr!("cli-vendor-compare-invalid", errors = e.join("; ")),
            )
        })?),
        None => None,
    };
    let mut out = Vec::new();
    for path in folders {
        let source = match (io.folder)(path) {
            Some(Ok(s)) => s,
            Some(Err(e)) => {
                return Err(usage(cmd, &tr!("cli-folder-error", path = path, error = e)));
            }
            None => return Err(usage(cmd, &tr!("cli-not-folder", path = path))),
        };
        out.push(lp_pipeline::ingest(source.as_ref(), &hints));
    }
    let (Some(new), Some(old)) = (out.pop(), out.pop()) else {
        return Err(usage(cmd, &tr!("cli-expected-old-new")));
    };
    let pair = lp_pipeline::Pair::new(old, new).map_err(|e| internal(e.message))?;
    lp_pipeline::analyse_with_rules(
        pair,
        register,
        vendor,
        options,
        files.rules.then_some(&hints),
    )
    .map_err(|e| i18n::pipeline_error(cmd, &e))
}

fn hex(s: &str) -> Result<Sha256Digest, String> {
    s.parse().map_err(|_| tr!("cli-not-sha256", value = s))
}

// ---------------------------------------------------------------- record

/// `logicproof record …`.
#[allow(
    clippy::too_many_lines,
    reason = "argument checks, analysis, record and output in order"
)]
pub(crate) fn record(args: &[String], io: &Io<'_>) -> Outcome {
    let cmd = "record";
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        return Outcome::Stdout(tr!("cli-help-record"));
    }
    let o = match Opts::parse(
        cmd,
        args,
        &[
            "--register",
            "--hints",
            "--mode",
            "--reviewer",
            "--decision",
            "--reason",
            "--at",
            "--key",
            "--out",
            "--report-out",
            "--vendor-compare",
            "--vendor-compare-typed-by",
            crate::limits::MAX_GRAPH_NODES,
            crate::limits::IS_CLONE_BUDGET,
        ],
        &["--no-kills", "--rules"],
    ) {
        Ok(o) => o,
        Err(e) => return e,
    };
    let [old_dir, new_dir] = o.positional.as_slice() else {
        return usage(cmd, &tr!("cli-expected-old-new"));
    };
    let mut req = Vec::new();
    for name in [
        "--register",
        "--reviewer",
        "--decision",
        "--reason",
        "--at",
        "--key",
        "--out",
    ] {
        match o.need(cmd, name) {
            Ok(v) => req.push(v),
            Err(e) => return e,
        }
    }
    let [reg_path, reviewer, decision, reason, at, key_path, out_path] = req.as_slice() else {
        return i18n::internal(cmd, &"argument list");
    };
    let Some(decision) = DecisionKind::parse(decision) else {
        return usage(cmd, &tr!("cli-record-decision-invalid", value = *decision));
    };
    let mode = match o.get("--mode") {
        None => SliceMode::CiRefine,
        Some(m) => match SliceMode::parse(m) {
            Some(m) => m,
            None => return usage(cmd, &tr!("cli-unknown-mode", mode = m)),
        },
    };
    let kills = !o.flag("--no-kills");
    // ADR-0060: the graph size settings; a value other than the default is bound into the
    // record (`record-binding/4`).
    let mut limits = crate::limits::Flags::default();
    for name in [
        crate::limits::MAX_GRAPH_NODES,
        crate::limits::IS_CLONE_BUDGET,
    ] {
        if let Some(v) = o.get(name) {
            let v = v.to_owned();
            if let Err(e) = limits.take(name, &mut |_| Ok(v.clone())) {
                return usage(cmd, &e);
            }
        }
    }
    let limits = limits.limits();
    let decision = Decision {
        reviewer: (*reviewer).to_owned(),
        decision,
        reason: (*reason).to_owned(),
        at: (*at).to_owned(),
    };
    if let Err(e) = decision.check() {
        return usage(
            cmd,
            &tr!("cli-record-decision-fields", errors = e.join("; ")),
        );
    }
    for p in [Some(*out_path), o.get("--report-out")]
        .into_iter()
        .flatten()
    {
        if std::fs::symlink_metadata(p).is_ok() {
            return usage(cmd, &tr!("cli-record-exists", path = p));
        }
    }
    let signer = match read_key(io, cmd, key_path) {
        Ok(s) => s,
        Err(e) => return e,
    };
    let reg_bytes = match read(io, cmd, reg_path) {
        Ok(b) => b,
        Err(e) => return e,
    };
    let Ok(reg_text) = std::str::from_utf8(&reg_bytes) else {
        return usage(cmd, &tr!("cli-not-utf8", path = *reg_path));
    };
    let hints = match o.get("--hints") {
        Some(p) => match read(io, cmd, p) {
            Ok(b) => Some(b),
            Err(e) => return e,
        },
        None => None,
    };
    let hints_text = match hints.as_deref().map(std::str::from_utf8) {
        Some(Ok(t)) => Some(t),
        Some(Err(_)) => {
            return usage(
                cmd,
                &tr!("cli-not-utf8", path = o.get("--hints").unwrap_or_default()),
            );
        }
        None => None,
    };
    // ADR-0026 condition 1: a vendor-compare list used for the analysis is bound into the
    // record with who typed it.
    let vendor = match (
        o.get("--vendor-compare"),
        o.get("--vendor-compare-typed-by"),
    ) {
        (None, None) => None,
        (Some(p), Some(by)) => match read(io, cmd, p) {
            Ok(b) => Some((b, by)),
            Err(e) => return e,
        },
        _ => {
            return usage(
                cmd,
                &tr!(
                    "cli-go-together",
                    first = "--vendor-compare",
                    second = "--vendor-compare-typed-by"
                ),
            );
        }
    };
    let vendor_text = match vendor.as_ref().map(|(b, _)| std::str::from_utf8(b)) {
        Some(Ok(t)) => Some(t),
        Some(Err(_)) => {
            return usage(
                cmd,
                &tr!(
                    "cli-not-utf8",
                    path = o.get("--vendor-compare").unwrap_or_default()
                ),
            );
        }
        None => None,
    };
    let run = match analyse(
        cmd,
        io,
        [old_dir, new_dir],
        &AnalysisFiles {
            register: reg_text,
            hints: hints_text,
            vendor_compare: vendor_text,
            rules: o.flag("--rules"),
        },
        lp_pipeline::Options {
            mode,
            kills,
            limits,
        },
    ) {
        Ok(r) => r,
        Err(e) => return e,
    };
    let binding = match run.binding(&lp_pipeline::BoundFiles {
        register: &reg_bytes,
        hints: hints.as_deref(),
        vendor_compare: vendor.as_ref().map(|(b, by)| (b.as_slice(), *by)),
    }) {
        Ok(b) => b,
        Err(e) => return i18n::error(cmd, &e.to_string()),
    };
    let rbytes = run.report_bytes();
    let rec = ChangeRecord { binding, decision };
    let envelope = match rec.sign(&signer) {
        Ok(b) => b,
        Err(e) => return i18n::error(cmd, &tr!("cli-sign-failed", error = e.to_string())),
    };
    if let Some(p) = o.get("--report-out")
        && let Err(e) = write_new(p, &rbytes, false)
    {
        return i18n::error(cmd, &e);
    }
    if let Err(e) = write_new(out_path, &envelope, false) {
        return i18n::error(cmd, &e);
    }
    let mut s = tr!(
        "cli-record-done",
        out = *out_path,
        record_hash = rec.binding.record_hash().to_string(),
        key_id = signer.public_key().key_id().clone(),
        analysis = rec.binding.tool_versions.analysis.as_str(),
        impact_hash = rec.binding.impact_hash.to_string(),
        decision = rec.decision.decision.as_str(),
        reviewer = format!("{:?}", rec.decision.reviewer),
        at = rec.decision.at.as_str()
    );
    s.push('\n');
    for f in &rec.binding.functions {
        let _ = writeln!(s, "  {}: {}", f.id, f.verdict);
    }
    if let Some(vc) = &rec.binding.vendor_compare {
        let _ = writeln!(
            s,
            "{}",
            tr!(
                "cli-record-vendor-compare",
                sha256 = vc.sha256.to_string(),
                typed_by = format!("{:?}", vc.typed_by),
                schema = rec.binding.schema()
            )
        );
    }
    if let Some(r) = &rec.binding.rules {
        let blocking = r.findings.iter().filter(|f| f.blocking).count();
        let _ = writeln!(
            s,
            "{}",
            tr!(
                "cli-record-rules",
                set = r.set_id.as_str(),
                version = r.set_version.as_str(),
                findings = r.findings.len(),
                blocking = blocking,
                not_checked = r.not_fully_checked,
                schema = rec.binding.schema()
            )
        );
    }
    if let Some(l) = &rec.binding.limits {
        let _ = writeln!(
            s,
            "{}",
            tr!(
                "cli-record-limits",
                max_counted_nodes = l.max_counted_nodes.to_string(),
                is_clone_budget = l.is_clone_budget.to_string(),
                schema = rec.binding.schema()
            )
        );
    }
    if rec.binding.old.blocking || rec.binding.new.blocking || rec.binding.unresolved_calls > 0 {
        s.push_str(&tr!("cli-record-note-incomplete"));
        s.push('\n');
    }
    s.push('\n');
    s.push_str(&tr!("cli-record-notice"));
    Outcome::Stdout(s)
}

// ---------------------------------------------------------------- verify

fn walk_files(io: &Io<'_>, path: &str) -> Result<Vec<(String, Sha256Digest)>, String> {
    let source = match (io.folder)(path) {
        Some(Ok(s)) => s,
        Some(Err(e)) => return Err(format!("{path}: {e}")),
        None => return Err(format!("{path}: not a folder")),
    };
    let inv = lp_intake::walk(source.as_ref(), lp_intake::IntakeLimits::DEFAULT);
    Ok(inv
        .entries
        .iter()
        .filter_map(|e| e.sha256.map(|h| (e.path.clone(), h)))
        .collect())
}

/// `logicproof verify …`.
#[allow(clippy::too_many_lines, reason = "one block per check, in order")]
pub(crate) fn verify(args: &[String], io: &Io<'_>) -> Outcome {
    let cmd = "verify";
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        return Outcome::Stdout(tr!("cli-help-verify"));
    }
    let opts = match Opts::parse(
        cmd,
        args,
        &[
            "--pubkey",
            "--old",
            "--new",
            "--register",
            "--hints",
            "--report",
            "--vendor-compare",
            "--approval",
        ],
        &[],
    ) {
        Ok(o) => o,
        Err(e) => return e,
    };
    let [record_path] = opts.positional.as_slice() else {
        return usage(cmd, &tr!("cli-verify-one-record"));
    };
    let key = match opts
        .need(cmd, "--pubkey")
        .and_then(|p| read_pubkey(io, cmd, p))
    {
        Ok(k) => k,
        Err(e) => return e,
    };
    let bytes = match read(io, cmd, record_path) {
        Ok(b) => b,
        Err(e) => return e,
    };
    let approval = match opts.get("--approval") {
        Some(p) => match read(io, cmd, p) {
            Ok(b) => Some(b),
            Err(e) => return e,
        },
        None => None,
    };
    let (mut checks, rec) = verify_record(&bytes, &key);
    let Some(rec) = rec else {
        if let Some(ab) = &approval {
            let (av, _) = verify_approval(ab, &key, &bytes, None);
            checks.checks.extend(av.checks);
        }
        return Outcome::Findings(checks.render_text());
    };
    let bind = &rec.binding;
    // Input folders.
    for (side, flag, recorded) in [("old", "--old", &bind.old), ("new", "--new", &bind.new)] {
        match opts.get(flag) {
            None => checks.skipped(
                &format!("inputs.{side}.files"),
                format!("no {flag} folder given"),
            ),
            Some(p) => match walk_files(io, p) {
                Ok(files) => check_files(&mut checks, side, recorded, &files),
                Err(e) => checks.failed(&format!("inputs.{side}.files"), e),
            },
        }
    }
    // Register.
    let mut reg_text = None;
    match opts.get("--register") {
        None => checks.skipped("register", "no --register file given"),
        Some(p) => match (io.read)(p) {
            Err(e) => checks.failed("register", format!("{p}: {e}")),
            Ok(rb) => {
                checks.compare("register.file", &bind.register_sha256, &sha256(&rb));
                match std::str::from_utf8(&rb).map(Register::parse) {
                    Ok(Ok(r)) => checks.compare("register.content", &bind.register_hash, &r.hash()),
                    _ => checks.failed("register.content", "not a valid register"),
                }
                reg_text = String::from_utf8(rb).ok();
            }
        },
    }
    // Hints.
    let mut hints_text = None;
    match (opts.get("--hints"), bind.hints_sha256) {
        (None, None) => checks.ok("hints", "the record was made without hints"),
        (None, Some(_)) => checks.skipped("hints", "the record used hints; no --hints file given"),
        (Some(p), None) => checks.failed(
            "hints",
            format!("the record was made without hints, but {p} was given"),
        ),
        (Some(p), Some(h)) => match (io.read)(p) {
            Err(e) => checks.failed("hints", format!("{p}: {e}")),
            Ok(hb) => {
                checks.compare("hints", &h, &sha256(&hb));
                hints_text = String::from_utf8(hb).ok();
            }
        },
    }
    // Report file.
    match opts.get("--report") {
        None => checks.skipped("report", "no --report file given"),
        Some(p) => match (io.read)(p) {
            Err(e) => checks.failed("report", format!("{p}: {e}")),
            Ok(rb) => {
                checks.compare("report.file", &bind.impact_sha256, &sha256(&rb));
                if is_canonical(&rb).unwrap_or(false) {
                    checks.compare(
                        "report.analysis-hash",
                        &bind.impact_hash,
                        &semantic_hash(HashKind::Analysis, &rb),
                    );
                } else {
                    checks.failed("report.analysis-hash", "the report is not canonical JSON");
                }
            }
        },
    }
    // Vendor-compare list (binding schema 2). No line at all for a record without one and no
    // file given, so the output for such records is as before.
    let mut vendor_text = None;
    match (opts.get("--vendor-compare"), &bind.vendor_compare) {
        (None, None) => {}
        (None, Some(_)) => checks.skipped(
            "vendor-compare.file",
            "the record used a vendor-compare list; no --vendor-compare file given",
        ),
        (Some(p), None) => checks.failed(
            "vendor-compare.file",
            format!("the record was made without a vendor-compare list, but {p} was given"),
        ),
        (Some(p), Some(vc)) => match (io.read)(p) {
            Err(e) => checks.failed("vendor-compare.file", format!("{p}: {e}")),
            Ok(vb) => {
                checks.compare("vendor-compare.file", &vc.sha256, &sha256(&vb));
                match std::str::from_utf8(&vb).map(VendorCompare::parse) {
                    Ok(Ok(list)) => match hex(&list.hash()) {
                        Ok(h) => checks.compare("vendor-compare.content", &vc.content_hash, &h),
                        Err(e) => checks.failed("vendor-compare.content", e),
                    },
                    _ => checks.failed(
                        "vendor-compare.content",
                        "not a valid logicproof.vendor-compare/1 list",
                    ),
                }
                vendor_text = String::from_utf8(vb).ok();
            }
        },
    }
    // Re-run.
    let rerun_result = rerun(
        &mut checks,
        io,
        &opts,
        &rec,
        &AnalysisFiles {
            register: reg_text.as_deref().unwrap_or_default(),
            hints: hints_text.as_deref(),
            vendor_compare: vendor_text.as_deref(),
            rules: bind.rules.is_some(),
        },
        reg_text.is_some(),
    );
    // Approval statement (approval/v3, /v2 or /v1), if given; for v3 the dispositions it
    // binds are compared with the findings of the re-run (ADR-0034).
    if let Some(ab) = &approval {
        let (av, ap) = verify_approval(ab, &key, &bytes, Some(&rec));
        checks.checks.extend(av.checks);
        if let Some(ap) = ap {
            match (&rerun_result, &ap.dispositions) {
                (Some(result), _) => {
                    lp_evidence::check_dispositions(
                        &mut checks,
                        ap.dispositions.as_deref(),
                        result,
                    );
                }
                (None, Some(_)) => checks.skipped(
                    "approval.dispositions-complete",
                    "needs the analysis re-run (--old, --new, --register) to derive the findings",
                ),
                (None, None) => {}
            }
        }
    }
    let text_out = checks.render_text();
    if checks.passed() {
        Outcome::Stdout(text_out)
    } else {
        Outcome::Findings(text_out)
    }
}

/// A record with rule checks can only be re-run with the same rule set.
fn rule_set_comparable(b: &lp_evidence::Binding) -> Result<(), String> {
    let Some(r) = &b.rules else { return Ok(()) };
    let here = lp_rules::RuleSet::builtin().ok();
    if here.is_some_and(|s| s.content_hash == r.content_hash) {
        return Ok(());
    }
    Err(format!(
        "recorded with rule set {} {}; this tool has {}: results are not comparable, verify with the recorded tool version",
        r.set_id,
        r.set_version,
        here.map_or_else(|| "none".to_owned(), |s| format!("{} {}", s.id, s.version))
    ))
}

/// Re-runs the analysis and compares it with the record; answers the re-run's result document
/// (as `logicproof impact --json`, without the revalidation scope) when it ran and matched the
/// recorded impact hash, for the approval's disposition check.
#[allow(clippy::too_many_lines, reason = "one block per check, in order")]
fn rerun(
    v: &mut Verification,
    io: &Io<'_>,
    o: &Opts,
    rec: &ChangeRecord,
    files: &AnalysisFiles<'_>,
    have_register: bool,
) -> Option<Value> {
    let b = &rec.binding;
    let name = "analysis.rerun";
    let (Some(old), Some(new), true) = (o.get("--old"), o.get("--new"), have_register) else {
        v.skipped(name, "needs --old, --new and --register");
        return None;
    };
    if b.hints_sha256.is_some() && files.hints.is_none() {
        v.skipped(name, "the record used hints; needs --hints");
        return None;
    }
    if b.vendor_compare.is_some() && files.vendor_compare.is_none() {
        v.skipped(
            name,
            "the record used a vendor-compare list; needs --vendor-compare",
        );
        return None;
    }
    if let Err(e) = rule_set_comparable(b) {
        v.skipped(name, e);
        return None;
    }
    let catalogue = lp_catalog::Catalogue::builtin().ok();
    let comparable = b.tool_versions.analysis == lp_ir::ANALYSIS_VERSION
        && b.tool_versions.canon == lp_ir::CANON_VERSION
        && catalogue.is_some_and(|c| c.content_hash() == b.catalogue_hash);
    if !comparable {
        v.skipped(
            name,
            format!(
                "recorded with {} and catalogue {}; this tool runs {} and catalogue {}: results are not comparable, verify with the recorded tool version",
                b.tool_versions.analysis,
                b.catalogue_version,
                lp_ir::ANALYSIS_VERSION,
                catalogue.map_or("none", |c| c.version())
            ),
        );
        return None;
    }
    let Some(mode) = SliceMode::parse(&b.mode) else {
        v.failed(name, format!("unknown recorded mode {:?}", b.mode));
        return None;
    };
    let run = match analyse(
        "verify",
        io,
        [old, new],
        files,
        lp_pipeline::Options {
            mode,
            kills: b.kills,
            // The recorded graph size settings (ADR-0060); none recorded: the defaults.
            limits: b.limits.unwrap_or_default(),
        },
    ) {
        Ok(r) => r,
        Err(Outcome::Usage(e) | Outcome::Stdout(e) | Outcome::Findings(e)) => {
            v.failed(name, e.lines().next().unwrap_or_default().to_owned());
            return None;
        }
        Err(Outcome::Written { .. }) => return None,
    };
    if run.pair.old.tool_versions != b.tool_versions
        || run.pair.new.tool_versions != b.tool_versions
    {
        v.skipped(
            name,
            "tool versions differ from the record; results are not comparable",
        );
        return None;
    }
    v.ok(
        name,
        match &b.limits {
            None => format!(
                "re-ran the analysis with mode {} and kills {}",
                b.mode, b.kills
            ),
            Some(l) => format!(
                "re-ran the analysis with mode {}, kills {}, analysis.max_counted_nodes {} and \
                 analysis.is_clone_budget {}",
                b.mode, b.kills, l.max_counted_nodes, l.is_clone_budget
            ),
        },
    );
    for (side, i, recorded) in [
        ("old", &run.pair.old, &b.old),
        ("new", &run.pair.new, &b.new),
    ] {
        match i.project_sem() {
            Ok(h) => v.compare(
                &format!("analysis.{side}.project-sem"),
                &recorded.project_sem,
                &h,
            ),
            Err(e) => v.failed(&format!("analysis.{side}.project-sem"), e),
        }
    }
    v.compare("analysis.catalogue", &b.catalogue_hash, &run.catalogue_hash);
    match hex(&run.pair.changes.hash()) {
        Ok(h) => v.compare("analysis.diff-hash", &b.diff_hash, &h),
        Err(e) => v.failed("analysis.diff-hash", e),
    }
    let rb = run.report_bytes();
    let impact = semantic_hash(HashKind::Analysis, &rb);
    v.compare("analysis.impact-hash", &b.impact_hash, &impact);
    if impact != b.impact_hash {
        return None;
    }
    match run.result_value(None) {
        Ok(r) => Some(r),
        Err(e) => {
            v.failed("analysis.result", e.to_string());
            None
        }
    }
}

// ---------------------------------------------------------------- audit

/// `logicproof audit …`.
pub(crate) fn audit(args: &[String], io: &Io<'_>) -> Outcome {
    let cmd = "audit";
    match args.first().map(String::as_str) {
        Some("--help" | "-h") | None => Outcome::Stdout(tr!("cli-help-audit")),
        Some("init") => audit_init(args.get(1..).unwrap_or_default(), io),
        Some("append") => audit_append(args.get(1..).unwrap_or_default(), io),
        Some("verify") => audit_verify(args.get(1..).unwrap_or_default(), io),
        Some("checkpoint") => audit_checkpoint(args.get(1..).unwrap_or_default(), io),
        Some(other) => usage(
            cmd,
            &tr!(
                "cli-unknown-subcommand",
                name = other,
                expected = "init, append, verify, checkpoint"
            ),
        ),
    }
}

fn one_log(cmd: &str, o: &Opts) -> Result<String, Outcome> {
    match o.positional.as_slice() {
        [p] => Ok(p.clone()),
        _ => Err(usage(cmd, &tr!("cli-audit-one-log"))),
    }
}

fn audit_init(args: &[String], io: &Io<'_>) -> Outcome {
    let cmd = "audit init";
    let r = (|| {
        let o = Opts::parse(cmd, args, &["--pubkey", "--actor", "--at"], &[])?;
        let log = one_log(cmd, &o)?;
        let key = read_pubkey(io, cmd, o.need(cmd, "--pubkey")?)?;
        let g = AuditEntry::genesis(
            &key,
            env!("CARGO_PKG_VERSION"),
            o.need(cmd, "--actor")?,
            o.need(cmd, "--at")?,
        )
        .map_err(|e| usage(cmd, &e.to_string()))?;
        write_new(&log, &g.line(), false).map_err(|e| i18n::error(cmd, &e))?;
        Ok(Outcome::Stdout(tr!(
            "cli-audit-init-done",
            log = log.as_str(),
            entry_hash = g.entry_hash.to_string(),
            key_id = key.key_id().clone()
        )))
    })();
    r.unwrap_or_else(|e| e)
}

fn audit_append(args: &[String], io: &Io<'_>) -> Outcome {
    let cmd = "audit append";
    let r = (|| {
        let o = Opts::parse(
            cmd,
            args,
            &[
                "--actor",
                "--action",
                "--object-type",
                "--object-id",
                "--object-hash",
                "--at",
                "--details",
            ],
            &[],
        )?;
        let log = one_log(cmd, &o)?;
        let details = match o.get("--details") {
            None => Object::new(),
            Some(p) => {
                let t = read_text(io, cmd, p)?;
                let json: serde_json::Value = serde_json::from_str(&t).map_err(|e| {
                    usage(cmd, &tr!("cli-not-json", path = p, error = e.to_string()))
                })?;
                match Value::from_json(&json) {
                    Ok(Value::Object(obj)) => obj,
                    Ok(_) => return Err(usage(cmd, &tr!("cli-audit-details-object", path = p))),
                    Err(e) => {
                        return Err(usage(
                            cmd,
                            &tr!("cli-not-json", path = p, error = e.to_string()),
                        ));
                    }
                }
            }
        };
        let input = EntryInput {
            ts: o.need(cmd, "--at")?.to_owned(),
            actor_id: o.need(cmd, "--actor")?.to_owned(),
            action: o.need(cmd, "--action")?.to_owned(),
            object_type: o.need(cmd, "--object-type")?.to_owned(),
            object_id: o.need(cmd, "--object-id")?.to_owned(),
            object_hash: hex(o.need(cmd, "--object-hash")?)
                .map_err(|e| usage(cmd, &format!("--object-hash: {e}")))?,
            details,
        };
        let bytes = read(io, cmd, &log)?;
        let entries = match audit::verify_chain(&bytes) {
            Ok(e) => e,
            Err(e) => {
                return Ok(Outcome::Findings(format!(
                    "{}\n{e}",
                    tr!("cli-audit-broken-nothing-appended", log = log.as_str())
                )));
            }
        };
        let e = AuditEntry::new(entries.last(), input).map_err(|e| usage(cmd, &e.to_string()))?;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&log)
            .map_err(|e| i18n::error(cmd, &i18n::io_error(&log, &e)))?;
        f.write_all(&e.line())
            .and_then(|()| f.sync_all())
            .map_err(|e| i18n::error(cmd, &i18n::io_error(&log, &e)))?;
        Ok(Outcome::Stdout(tr!(
            "cli-audit-append-done",
            seq = e.seq,
            action = e.input.action.as_str(),
            entry_hash = e.entry_hash.to_string()
        )))
    })();
    r.unwrap_or_else(|e| e)
}

fn audit_verify(args: &[String], io: &Io<'_>) -> Outcome {
    let cmd = "audit verify";
    let r = (|| {
        let o = Opts::parse(
            cmd,
            args,
            &["--checkpoint", "--anchor-from", "--pubkey", "--expect-head"],
            &[],
        )?;
        let log = one_log(cmd, &o)?;
        let expect = match o.get("--expect-head") {
            None => None,
            Some(x) => Some(
                x.split_once(':')
                    .and_then(|(seq, h)| Some((seq.parse::<u64>().ok()?, hex(h).ok()?)))
                    .ok_or_else(|| usage(cmd, &tr!("cli-audit-expect-head-invalid")))?,
            ),
        };
        let bytes = read(io, cmd, &log)?;
        let key = match (
            o.get("--checkpoint").or(o.get("--anchor-from")),
            o.get("--pubkey"),
        ) {
            (None, None) => None,
            (Some(_), Some(k)) => Some(read_pubkey(io, cmd, k)?),
            _ => {
                return Err(usage(cmd, &tr!("cli-audit-pubkey-pairing")));
            }
        };
        let cp = match (o.get("--checkpoint"), &key) {
            (Some(c), Some(k)) => Some((read(io, cmd, c)?, k)),
            _ => None,
        };
        let mut v = audit::verify_log(&bytes, cp.as_ref().map(|(c, k)| (c.as_slice(), *k)));
        if let (Some(a), Some(k)) = (o.get("--anchor-from"), &key) {
            let approval = read(io, cmd, a)?;
            audit::verify_anchor_from_approval(&bytes, &approval, k, &mut v);
        }
        if let Some((seq, hash)) = expect {
            expected_head(&bytes, seq, hash, &mut v);
        }
        let out = v.render_text();
        Ok(if v.passed() {
            Outcome::Stdout(out)
        } else {
            Outcome::Findings(out)
        })
    })();
    r.unwrap_or_else(|e| e)
}

/// `--expect-head`: the log still holds entry `seq` with entry hash `hash` (a head recorded
/// outside the data folder, e.g. in the system journal; M8 re-check N-05).
fn expected_head(log: &[u8], seq: u64, hash: Sha256Digest, v: &mut Verification) {
    let name = "audit.expected-head";
    let Ok(entries) = audit::verify_chain(log) else {
        v.failed(
            name,
            "the chain does not verify, so the expected head cannot be checked",
        );
        return;
    };
    match usize::try_from(seq).ok().and_then(|i| entries.get(i)) {
        Some(e) if e.entry_hash == hash => v.ok(
            name,
            format!(
                "entry {seq} has the expected hash; the log goes on to seq {}",
                entries.len().saturating_sub(1)
            ),
        ),
        Some(_) => v.failed(
            name,
            format!("entry {seq} differs from the expected one: the log was rewritten or replaced by another copy"),
        ),
        None => v.failed(
            name,
            format!(
                "the log ends at seq {}, before the expected head {seq}: it was cut, or the data folder was put back to an older copy",
                entries.len().saturating_sub(1)
            ),
        ),
    }
}

fn audit_checkpoint(args: &[String], io: &Io<'_>) -> Outcome {
    let cmd = "audit checkpoint";
    let r = (|| {
        let o = Opts::parse(cmd, args, &["--key", "--at", "--out"], &[])?;
        let log = one_log(cmd, &o)?;
        let out = o.need(cmd, "--out")?;
        if std::fs::symlink_metadata(out).is_ok() {
            return Err(usage(
                cmd,
                &tr!(
                    "cli-io-error",
                    path = out,
                    reason = tr!("cli-io-already-exists")
                ),
            ));
        }
        let signer = read_key(io, cmd, o.need(cmd, "--key")?)?;
        let bytes = read(io, cmd, &log)?;
        if let Err(e) = audit::verify_chain(&bytes) {
            return Ok(Outcome::Findings(format!(
                "{}\n{e}",
                tr!("cli-audit-broken-no-checkpoint", log = log.as_str())
            )));
        }
        let cp = audit::sign_checkpoint(&bytes, o.need(cmd, "--at")?, &signer)
            .map_err(|e| usage(cmd, &e.to_string()))?;
        write_new(out, &cp, false).map_err(|e| i18n::error(cmd, &e))?;
        Ok(Outcome::Stdout(tr!(
            "cli-audit-checkpoint-done",
            out = out,
            key_id = signer.public_key().key_id().clone()
        )))
    })();
    r.unwrap_or_else(|e| e)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Words that claim more than decision support (FR-070). `approved` is a decision value,
    /// so "prove" is matched as a word, not as a substring.
    pub(crate) fn banned_words(text: &str) -> Vec<String> {
        text.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| {
                w.starts_with("certif")
                    || w.starts_with("guarant")
                    || w.starts_with("ensur")
                    || w.starts_with("zertifiz")
                    || w.starts_with("garantier")
                    || matches!(*w, "prove" | "proves" | "proven" | "compliant" | "konform")
            })
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn usage_texts_use_decision_support_wording() {
        for u in [
            tr!("cli-help-keygen"),
            tr!("cli-help-record"),
            tr!("cli-help-verify"),
            tr!("cli-help-audit"),
            lp_evidence::NOTICE.to_owned(),
            tr!("cli-help-sign-bundle"),
            tr!("cli-help-verify-bundle"),
            lp_evidence::bundle::BUNDLE_NOTICE.to_owned(),
        ] {
            assert_eq!(banned_words(&u), Vec::<String>::new(), "{u}");
        }
        assert_eq!(
            banned_words("It proves and ensures, certified."),
            ["proves", "ensures", "certified"]
        );
        assert!(tr!("cli-help-record").contains("evidence"));
        assert!(tr!("cli-help-verify").contains("does not show that the analysis is correct"));
        assert!(lp_evidence::NOTICE.contains("does not show that the analysis is correct"));
    }

    fn io_none() -> Io<'static> {
        Io {
            read: &|_| Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no file")),
            folder: &|_| None,
        }
    }

    #[test]
    fn usage_errors() {
        let io = io_none();
        let s = |v: &[&str]| v.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        for a in [
            s(&["old", "new"]),
            s(&["--register", "r", "old", "new"]),
            s(&[
                "--register",
                "r",
                "--reviewer",
                "p",
                "--decision",
                "maybe",
                "--reason",
                "x",
                "--at",
                "2026-12-16T09:30:00Z",
                "--key",
                "k",
                "--out",
                "o",
                "old",
                "new",
            ]),
            s(&[
                "--register",
                "r",
                "--reviewer",
                "p",
                "--decision",
                "approved",
                "--reason",
                "x",
                "--at",
                "today",
                "--key",
                "k",
                "--out",
                "o",
                "old",
                "new",
            ]),
            s(&["--frobnicate"]),
        ] {
            assert!(matches!(record(&a, &io), Outcome::Usage(_)), "{a:?}");
        }
        assert!(matches!(verify(&s(&["rec.json"]), &io), Outcome::Usage(_)));
        assert!(matches!(
            verify(&s(&["--pubkey", "k"]), &io),
            Outcome::Usage(_)
        ));
        assert!(matches!(keygen(&s(&[])), Outcome::Usage(_)));
        assert!(matches!(audit(&s(&["bogus"]), &io), Outcome::Usage(_)));
        assert!(matches!(
            audit(&s(&["verify", "log", "--checkpoint", "c"]), &io),
            Outcome::Usage(_)
        ));
        for help in [
            record(&s(&["--help"]), &io),
            verify(&s(&["-h"]), &io),
            keygen(&s(&["--help"])),
            audit(&s(&["--help"]), &io),
        ] {
            assert!(matches!(help, Outcome::Stdout(_)));
        }
    }
}
