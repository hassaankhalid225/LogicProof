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

use crate::{Io, Outcome};

/// Usage text of `keygen`.
pub(crate) const KEYGEN_USAGE: &str = "\
USAGE:
    logicproof keygen --out <prefix>

Generates an Ed25519 key pair for signing evidence: <prefix>.key (private key, PKCS#8 PEM,
file mode 0600 on Unix) and <prefix>.pub (public key, PEM). Existing files are never
overwritten. Prints the key id (SHA-256 of the public key). Keep the private key secret: never
commit it, mail it or paste it anywhere. Give the public key to whoever verifies records.

EXIT CODES:
    0  key pair written
    2  usage or I/O error (for example a file already exists)";

/// Usage text of `record`.
pub(crate) const RECORD_USAGE: &str = "\
USAGE:
    logicproof record [OPTIONS] --register <file> --reviewer <id> --decision <decision>
                      --reason <text> --at <time> --key <file> --out <file>
                      <old-folder> <new-folder>

Runs the impact analysis of the two folders (as `logicproof impact`) and writes a signed
change record: a DSSE envelope over an in-toto statement that binds, by SHA-256, every input
file of both versions, the register and hints files, the tool and analysis versions, the
options, the change set and the impact report, together with the reviewer's decision. The
record is evidence for review; the decision is stated by the caller and not authenticated by
this tool. The same inputs, decision and key give a byte-identical record.

OPTIONS:
    --register <file>    Safety-function register (JSON); only confirmed functions are used
    --hints <file>       Model hints, both versions
    --mode <mode>        ci, is or ci+refine (default ci+refine)
    --no-kills           Analysis option analysis.kills = off
    --reviewer <id>      Who reviewed (a pseudonymous person id is recommended)
    --decision <d>       approved, rejected or needs-analysis
    --reason <text>      Why (required, not empty)
    --at <time>          When the decision was taken, RFC 3339 (e.g. 2026-12-16T09:30:00Z)
    --key <file>         Private key from `logicproof keygen`
    --out <file>         Record file to write (must not exist)
    --report-out <file>  Also write the impact report (canonical JSON) that the record binds
    --vendor-compare <file>
                         Also reconcile with a typed vendor-compare list (as `logicproof
                         impact --vendor-compare`) and bind the list into the record: its
                         SHA-256, its content hash and who typed it (binding schema 2)
    --vendor-compare-typed-by <id>
                         Who typed the vendor-compare list (required with --vendor-compare;
                         a pseudonymous person id is recommended; stated, not authenticated)
    --rules              Also run the safety rule checks (as `logicproof impact --rules`) and
                         bind the rule set and its finding ids into the record (binding
                         schema 3); rule findings flag for review and change no verdict

EXIT CODES:
    0  record written
    2  usage or I/O error, invalid inputs or key, or an internal error";

/// Usage text of `verify`.
pub(crate) const VERIFY_USAGE: &str = "\
USAGE:
    logicproof verify [OPTIONS] --pubkey <file> <record>

Checks a change record offline and lists each check as ok, FAILED (with the reason) or
skipped (with why it could not be run): the envelope form, the Ed25519 signature against the
trusted public key, the record hash, and every hash that can be recomputed from the files
given. With --old, --new and --register (and --hints if the record used hints) it re-runs the
analysis with the recorded options and compares project.sem, the change-set hash and the
impact-report hash (with --vendor-compare too if the record used a vendor-compare list; with
the safety rule checks if the record ran them, which needs the same rule set).
With --approval it also checks an approval statement (approval/v3, /v2 or /v1, from
lp-server) against the record: signature, the record file it names, the record hash and the
decision; for approval/v3 with a re-run, also that every finding of the re-run analysis has
the disposition the approval binds (ADR-0034).
A valid signature shows that the record is unchanged since signing and who signed it;
it does not show that the analysis is correct.

OPTIONS:
    --pubkey <file>      Trusted public key (PEM)
    --old <folder>       Old version: compare every file with the record
    --new <folder>       New version: compare every file with the record
    --register <file>    Register file to compare
    --hints <file>       Hints file to compare
    --report <file>      Impact report file (from `record --report-out`) to compare
    --vendor-compare <file>
                         Vendor-compare list to compare (records that bound one)
    --approval <file>    Approval statement to check against the record (signed by the same key)

EXIT CODES:
    0  every check that could be run passed
    1  a check FAILED: do not rely on the record
    2  usage or I/O error";

/// Usage text of `audit`.
pub(crate) const AUDIT_USAGE: &str = "\
USAGE:
    logicproof audit init <log> --pubkey <file> --actor <id> --at <time>
    logicproof audit append <log> --actor <id> --action <code> --object-type <type>
                     --object-id <id> --object-hash <sha256-hex> --at <time>
                     [--details <json-file>]
    logicproof audit verify <log> [--checkpoint <file>] [--anchor-from <approval>]
                     [--pubkey <file>] [--expect-head <seq>:<entry_hash>]
    logicproof audit checkpoint <log> --key <file> --at <time> --out <file>

A hash-chained, append-only audit log file: one canonical JSON entry per line, each with the
previous entry's hash. `init` writes the genesis entry naming the signing key; `append`
checks the whole chain first and refuses to extend a broken log; `verify` names the first
broken entry and, with a signed checkpoint (lp-server writes `audit.checkpoint` next to the
log) or an approval statement that carries the log head (`--anchor-from`, lp-server
approvals), also detects entries cut off the end or a rewritten log; both need --pubkey;
`checkpoint` signs the current head. `--expect-head` checks that the log still holds the
entry with that sequence number and entry hash: take it from a place the server's account
cannot rewrite, such as lp-server's `audit checkpoint: head seq ...` lines in the system
journal, to detect a whole data folder put back to an older, consistent copy (M8 re-check
N-05). Actors should be pseudonymous ids, not names. Times are RFC 3339 and supplied by the
caller.

Actions: genesis (init only), import, mapping, disposition, record, decision, approval,
release, export, reconciliation, role-change, checkpoint, restore, project-create,
user-create, user-update, product-defect, comment, invalidation, sso.login, sso.link,
sso.unlink, sso.reauth, sso.refused, sso.request, sso.request-dismiss.

EXIT CODES:
    0  done; for verify: every check that could be run passed
    1  verify: a check FAILED; append/checkpoint: the existing log is broken
    2  usage or I/O error";

fn usage(cmd: &str, text: &str, msg: &str) -> Outcome {
    Outcome::Usage(format!("logicproof {cmd}: {msg}\n\n{text}"))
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
        text: &str,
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
                    return Err(usage(cmd, text, &format!("{a} needs a value")));
                };
                if o.values.iter().any(|(k, _)| k == a) {
                    return Err(usage(cmd, text, &format!("{a} given twice")));
                }
                o.values.push((a.clone(), v.clone()));
            } else if flags.contains(&a.as_str()) {
                o.flags.push(a.clone());
            } else if a.starts_with('-') {
                return Err(usage(cmd, text, &format!("unknown option: {a}")));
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

    fn need(&self, cmd: &str, text: &str, name: &str) -> Result<&str, Outcome> {
        self.get(name)
            .ok_or_else(|| usage(cmd, text, &format!("{name} is required")))
    }

    fn flag(&self, name: &str) -> bool {
        self.flags.iter().any(|f| f == name)
    }
}

fn read(io: &Io<'_>, cmd: &str, text: &str, path: &str) -> Result<Vec<u8>, Outcome> {
    (io.read)(path).map_err(|e| usage(cmd, text, &format!("{path}: {e}")))
}

fn read_text(io: &Io<'_>, cmd: &str, text: &str, path: &str) -> Result<String, Outcome> {
    String::from_utf8(read(io, cmd, text, path)?)
        .map_err(|_| usage(cmd, text, &format!("{path}: not UTF-8")))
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
    let mut f = o.open(path).map_err(|e| format!("{path}: {e}"))?;
    f.write_all(bytes)
        .and_then(|()| f.sync_all())
        .map_err(|e| format!("{path}: {e}"))
}

/// Reads a private key file. On Unix the file must not be accessible by group or others.
fn read_key(io: &Io<'_>, cmd: &str, text: &str, path: &str) -> Result<FileSigner, Outcome> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if let Ok(m) = std::fs::metadata(path) {
            let mode = m.permissions().mode() & 0o777;
            if mode & 0o077 != 0 {
                return Err(usage(
                    cmd,
                    text,
                    &format!(
                        "{path}: private key file is accessible by other users (mode {mode:o}); run `chmod 600 {path}`"
                    ),
                ));
            }
        }
    }
    let t = zeroize::Zeroizing::new(read_text(io, cmd, text, path)?);
    FileSigner::from_pem(&t).map_err(|e| usage(cmd, text, &format!("{path}: {e}")))
}

fn read_pubkey(io: &Io<'_>, cmd: &str, text: &str, path: &str) -> Result<PublicKey, Outcome> {
    PublicKey::from_pem(&read_text(io, cmd, text, path)?)
        .map_err(|e| usage(cmd, text, &format!("{path}: {e}")))
}

// ---------------------------------------------------------------- keygen

/// `logicproof keygen …`.
pub(crate) fn keygen(args: &[String]) -> Outcome {
    let (cmd, text) = ("keygen", KEYGEN_USAGE);
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        return Outcome::Stdout(KEYGEN_USAGE.to_owned());
    }
    let o = match Opts::parse(cmd, text, args, &["--out"], &[]) {
        Ok(o) => o,
        Err(e) => return e,
    };
    if !o.positional.is_empty() {
        return usage(cmd, text, "unexpected argument");
    }
    let prefix = match o.need(cmd, text, "--out") {
        Ok(p) => p.to_owned(),
        Err(e) => return e,
    };
    let (key_path, pub_path) = (format!("{prefix}.key"), format!("{prefix}.pub"));
    if std::fs::symlink_metadata(&pub_path).is_ok() {
        return usage(cmd, text, &format!("{pub_path}: already exists"));
    }
    let signer = match FileSigner::generate() {
        Ok(s) => s,
        Err(e) => return usage(cmd, text, &e.to_string()),
    };
    if let Err(e) = write_new(&key_path, signer.to_pem().as_bytes(), true) {
        return usage(cmd, text, &e);
    }
    let public = signer.public_key();
    if let Err(e) = write_new(&pub_path, public.to_pem().as_bytes(), false) {
        return usage(cmd, text, &e);
    }
    Outcome::Stdout(format!(
        "key id       {}\nprivate key  {key_path} (keep secret; never commit or send it)\npublic key   {pub_path} (give this to whoever verifies records)",
        public.key_id()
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
    text: &str,
    io: &Io<'_>,
    folders: [&str; 2],
    files: &AnalysisFiles<'_>,
    options: lp_pipeline::Options,
) -> Result<Analysis, Outcome> {
    let internal = |e: String| Outcome::Usage(format!("logicproof {cmd}: internal error: {e}"));
    let register = Register::parse(files.register).map_err(|e| {
        usage(
            cmd,
            text,
            &format!("register is not valid: {}", e.join("; ")),
        )
    })?;
    let hints = match files.hints {
        Some(t) => Hints::parse(t)
            .map_err(|e| usage(cmd, text, &format!("hints are not valid: {}", e.join("; "))))?,
        None => Hints::none(),
    };
    let vendor = match files.vendor_compare {
        Some(t) => Some(VendorCompare::parse(t).map_err(|e| {
            usage(
                cmd,
                text,
                &format!("vendor-compare list is not valid: {}", e.join("; ")),
            )
        })?),
        None => None,
    };
    let mut out = Vec::new();
    for path in folders {
        let source = match (io.folder)(path) {
            Some(Ok(s)) => s,
            Some(Err(e)) => return Err(usage(cmd, text, &format!("{path}: {e}"))),
            None => return Err(usage(cmd, text, &format!("{path}: not a folder"))),
        };
        out.push(lp_pipeline::ingest(source.as_ref(), &hints));
    }
    let (Some(new), Some(old)) = (out.pop(), out.pop()) else {
        return Err(usage(cmd, text, "expected an old and a new folder"));
    };
    let pair = lp_pipeline::Pair::new(old, new).map_err(|e| internal(e.0))?;
    lp_pipeline::analyse_with_rules(
        pair,
        register,
        vendor,
        options,
        files.rules.then_some(&hints),
    )
    .map_err(|e| internal(e.0))
}

fn hex(s: &str) -> Result<Sha256Digest, String> {
    s.parse()
        .map_err(|_| format!("not a SHA-256 hex digest: {s:?}"))
}

// ---------------------------------------------------------------- record

/// `logicproof record …`.
#[allow(
    clippy::too_many_lines,
    reason = "argument checks, analysis, record and output in order"
)]
pub(crate) fn record(args: &[String], io: &Io<'_>) -> Outcome {
    let (cmd, text) = ("record", RECORD_USAGE);
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        return Outcome::Stdout(RECORD_USAGE.to_owned());
    }
    let o = match Opts::parse(
        cmd,
        text,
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
        ],
        &["--no-kills", "--rules"],
    ) {
        Ok(o) => o,
        Err(e) => return e,
    };
    let [old_dir, new_dir] = o.positional.as_slice() else {
        return usage(cmd, text, "expected an old and a new folder");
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
        match o.need(cmd, text, name) {
            Ok(v) => req.push(v),
            Err(e) => return e,
        }
    }
    let [reg_path, reviewer, decision, reason, at, key_path, out_path] = req.as_slice() else {
        return usage(cmd, text, "internal argument error");
    };
    let Some(decision) = DecisionKind::parse(decision) else {
        return usage(
            cmd,
            text,
            &format!("--decision {decision:?}: expected approved, rejected or needs-analysis"),
        );
    };
    let mode = match o.get("--mode") {
        None => SliceMode::CiRefine,
        Some(m) => match SliceMode::parse(m) {
            Some(m) => m,
            None => return usage(cmd, text, &format!("unknown mode: {m}")),
        },
    };
    let kills = !o.flag("--no-kills");
    let decision = Decision {
        reviewer: (*reviewer).to_owned(),
        decision,
        reason: (*reason).to_owned(),
        at: (*at).to_owned(),
    };
    if let Err(e) = decision.check() {
        return usage(cmd, text, &e.join("; "));
    }
    for p in [Some(*out_path), o.get("--report-out")]
        .into_iter()
        .flatten()
    {
        if std::fs::symlink_metadata(p).is_ok() {
            return usage(
                cmd,
                text,
                &format!("{p}: already exists (records are never overwritten)"),
            );
        }
    }
    let signer = match read_key(io, cmd, text, key_path) {
        Ok(s) => s,
        Err(e) => return e,
    };
    let reg_bytes = match read(io, cmd, text, reg_path) {
        Ok(b) => b,
        Err(e) => return e,
    };
    let Ok(reg_text) = std::str::from_utf8(&reg_bytes) else {
        return usage(cmd, text, &format!("{reg_path}: not UTF-8"));
    };
    let hints = match o.get("--hints") {
        Some(p) => match read(io, cmd, text, p) {
            Ok(b) => Some(b),
            Err(e) => return e,
        },
        None => None,
    };
    let hints_text = match hints.as_deref().map(std::str::from_utf8) {
        Some(Ok(t)) => Some(t),
        Some(Err(_)) => return usage(cmd, text, "hints file: not UTF-8"),
        None => None,
    };
    // ADR-0026 condition 1: a vendor-compare list used for the analysis is bound into the
    // record with who typed it.
    let vendor = match (
        o.get("--vendor-compare"),
        o.get("--vendor-compare-typed-by"),
    ) {
        (None, None) => None,
        (Some(p), Some(by)) => match read(io, cmd, text, p) {
            Ok(b) => Some((b, by)),
            Err(e) => return e,
        },
        _ => {
            return usage(
                cmd,
                text,
                "--vendor-compare and --vendor-compare-typed-by go together",
            );
        }
    };
    let vendor_text = match vendor.as_ref().map(|(b, _)| std::str::from_utf8(b)) {
        Some(Ok(t)) => Some(t),
        Some(Err(_)) => return usage(cmd, text, "vendor-compare file: not UTF-8"),
        None => None,
    };
    let run = match analyse(
        cmd,
        text,
        io,
        [old_dir, new_dir],
        &AnalysisFiles {
            register: reg_text,
            hints: hints_text,
            vendor_compare: vendor_text,
            rules: o.flag("--rules"),
        },
        lp_pipeline::Options { mode, kills },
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
        Err(e) => return Outcome::Usage(format!("logicproof {cmd}: {e}")),
    };
    let rbytes = run.report_bytes();
    let rec = ChangeRecord { binding, decision };
    let envelope = match rec.sign(&signer) {
        Ok(b) => b,
        Err(e) => return usage(cmd, text, &e.to_string()),
    };
    if let Some(p) = o.get("--report-out")
        && let Err(e) = write_new(p, &rbytes, false)
    {
        return usage(cmd, text, &e);
    }
    if let Err(e) = write_new(out_path, &envelope, false) {
        return usage(cmd, text, &e);
    }
    let mut s = format!(
        "record      {out_path}\nrecord hash {}\nkey id      {}\nanalysis    {} (impact hash {})\ndecision    {} by {:?} at {}\n",
        rec.binding.record_hash(),
        signer.public_key().key_id(),
        rec.binding.tool_versions.analysis,
        rec.binding.impact_hash,
        rec.decision.decision.as_str(),
        rec.decision.reviewer,
        rec.decision.at
    );
    for f in &rec.binding.functions {
        let _ = writeln!(s, "  {}: {}", f.id, f.verdict);
    }
    if let Some(vc) = &rec.binding.vendor_compare {
        let _ = writeln!(
            s,
            "vendor list {} (typed by {:?}; bound into the record, schema {})",
            vc.sha256,
            vc.typed_by,
            rec.binding.schema()
        );
    }
    if let Some(r) = &rec.binding.rules {
        let blocking = r.findings.iter().filter(|f| f.blocking).count();
        let _ = writeln!(
            s,
            "rules       {} {}: {} findings, {blocking} blocking, {} rules not fully checked (bound into the record, schema {}; see `logicproof impact --rules`)",
            r.set_id,
            r.set_version,
            r.findings.len(),
            r.not_fully_checked,
            rec.binding.schema()
        );
    }
    if rec.binding.old.blocking || rec.binding.new.blocking || rec.binding.unresolved_calls > 0 {
        s.push_str("note: the analysis reported blocking diagnostics or calls of unknown code; see `logicproof impact`\n");
    }
    s.push('\n');
    s.push_str(lp_evidence::NOTICE);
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
    let (cmd, text) = ("verify", VERIFY_USAGE);
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        return Outcome::Stdout(VERIFY_USAGE.to_owned());
    }
    let opts = match Opts::parse(
        cmd,
        text,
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
        return usage(cmd, text, "expected one record file");
    };
    let key = match opts
        .need(cmd, text, "--pubkey")
        .and_then(|p| read_pubkey(io, cmd, text, p))
    {
        Ok(k) => k,
        Err(e) => return e,
    };
    let bytes = match read(io, cmd, text, record_path) {
        Ok(b) => b,
        Err(e) => return e,
    };
    let approval = match opts.get("--approval") {
        Some(p) => match read(io, cmd, text, p) {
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
        VERIFY_USAGE,
        io,
        [old, new],
        files,
        lp_pipeline::Options {
            mode,
            kills: b.kills,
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
        format!(
            "re-ran the analysis with mode {} and kills {}",
            b.mode, b.kills
        ),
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
    let (cmd, text) = ("audit", AUDIT_USAGE);
    match args.first().map(String::as_str) {
        Some("--help" | "-h") | None => Outcome::Stdout(AUDIT_USAGE.to_owned()),
        Some("init") => audit_init(args.get(1..).unwrap_or_default(), io),
        Some("append") => audit_append(args.get(1..).unwrap_or_default(), io),
        Some("verify") => audit_verify(args.get(1..).unwrap_or_default(), io),
        Some("checkpoint") => audit_checkpoint(args.get(1..).unwrap_or_default(), io),
        Some(other) => usage(cmd, text, &format!("unknown subcommand: {other}")),
    }
}

fn one_log(cmd: &str, o: &Opts) -> Result<String, Outcome> {
    match o.positional.as_slice() {
        [p] => Ok(p.clone()),
        _ => Err(usage(cmd, AUDIT_USAGE, "expected one log file")),
    }
}

fn audit_init(args: &[String], io: &Io<'_>) -> Outcome {
    let (cmd, text) = ("audit init", AUDIT_USAGE);
    let r = (|| {
        let o = Opts::parse(cmd, text, args, &["--pubkey", "--actor", "--at"], &[])?;
        let log = one_log(cmd, &o)?;
        let key = read_pubkey(io, cmd, text, o.need(cmd, text, "--pubkey")?)?;
        let g = AuditEntry::genesis(
            &key,
            env!("CARGO_PKG_VERSION"),
            o.need(cmd, text, "--actor")?,
            o.need(cmd, text, "--at")?,
        )
        .map_err(|e| usage(cmd, text, &e.to_string()))?;
        write_new(&log, &g.line(), false).map_err(|e| usage(cmd, text, &e))?;
        Ok(Outcome::Stdout(format!(
            "audit log {log} created; genesis entry {} names key {}",
            g.entry_hash,
            key.key_id()
        )))
    })();
    r.unwrap_or_else(|e| e)
}

fn audit_append(args: &[String], io: &Io<'_>) -> Outcome {
    let (cmd, text) = ("audit append", AUDIT_USAGE);
    let r = (|| {
        let o = Opts::parse(
            cmd,
            text,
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
                let t = read_text(io, cmd, text, p)?;
                let json: serde_json::Value =
                    serde_json::from_str(&t).map_err(|e| usage(cmd, text, &format!("{p}: {e}")))?;
                match Value::from_json(&json) {
                    Ok(Value::Object(obj)) => obj,
                    Ok(_) => return Err(usage(cmd, text, &format!("{p}: expected a JSON object"))),
                    Err(e) => return Err(usage(cmd, text, &format!("{p}: {e}"))),
                }
            }
        };
        let input = EntryInput {
            ts: o.need(cmd, text, "--at")?.to_owned(),
            actor_id: o.need(cmd, text, "--actor")?.to_owned(),
            action: o.need(cmd, text, "--action")?.to_owned(),
            object_type: o.need(cmd, text, "--object-type")?.to_owned(),
            object_id: o.need(cmd, text, "--object-id")?.to_owned(),
            object_hash: hex(o.need(cmd, text, "--object-hash")?)
                .map_err(|e| usage(cmd, text, &format!("--object-hash: {e}")))?,
            details,
        };
        let bytes = read(io, cmd, text, &log)?;
        let entries = match audit::verify_chain(&bytes) {
            Ok(e) => e,
            Err(e) => {
                return Ok(Outcome::Findings(format!(
                    "audit log {log} is broken; nothing appended.\n{e}"
                )));
            }
        };
        let e =
            AuditEntry::new(entries.last(), input).map_err(|e| usage(cmd, text, &e.to_string()))?;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&log)
            .map_err(|e| usage(cmd, text, &format!("{log}: {e}")))?;
        f.write_all(&e.line())
            .and_then(|()| f.sync_all())
            .map_err(|e| usage(cmd, text, &format!("{log}: {e}")))?;
        Ok(Outcome::Stdout(format!(
            "appended seq {} ({}) entry_hash {}",
            e.seq, e.input.action, e.entry_hash
        )))
    })();
    r.unwrap_or_else(|e| e)
}

fn audit_verify(args: &[String], io: &Io<'_>) -> Outcome {
    let (cmd, text) = ("audit verify", AUDIT_USAGE);
    let r = (|| {
        let o = Opts::parse(
            cmd,
            text,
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
                    .ok_or_else(|| {
                        usage(
                            cmd,
                            text,
                            "--expect-head: expected <seq>:<entry_hash> (decimal, 64 hex digits)",
                        )
                    })?,
            ),
        };
        let bytes = read(io, cmd, text, &log)?;
        let key = match (
            o.get("--checkpoint").or(o.get("--anchor-from")),
            o.get("--pubkey"),
        ) {
            (None, None) => None,
            (Some(_), Some(k)) => Some(read_pubkey(io, cmd, text, k)?),
            _ => {
                return Err(usage(
                    cmd,
                    text,
                    "--checkpoint and --anchor-from need --pubkey (and --pubkey needs one of them)",
                ));
            }
        };
        let cp = match (o.get("--checkpoint"), &key) {
            (Some(c), Some(k)) => Some((read(io, cmd, text, c)?, k)),
            _ => None,
        };
        let mut v = audit::verify_log(&bytes, cp.as_ref().map(|(c, k)| (c.as_slice(), *k)));
        if let (Some(a), Some(k)) = (o.get("--anchor-from"), &key) {
            let approval = read(io, cmd, text, a)?;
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
    let (cmd, text) = ("audit checkpoint", AUDIT_USAGE);
    let r = (|| {
        let o = Opts::parse(cmd, text, args, &["--key", "--at", "--out"], &[])?;
        let log = one_log(cmd, &o)?;
        let out = o.need(cmd, text, "--out")?;
        if std::fs::symlink_metadata(out).is_ok() {
            return Err(usage(cmd, text, &format!("{out}: already exists")));
        }
        let signer = read_key(io, cmd, text, o.need(cmd, text, "--key")?)?;
        let bytes = read(io, cmd, text, &log)?;
        if let Err(e) = audit::verify_chain(&bytes) {
            return Ok(Outcome::Findings(format!(
                "audit log {log} is broken; no checkpoint written.\n{e}"
            )));
        }
        let cp = audit::sign_checkpoint(&bytes, o.need(cmd, text, "--at")?, &signer)
            .map_err(|e| usage(cmd, text, &e.to_string()))?;
        write_new(out, &cp, false).map_err(|e| usage(cmd, text, &e))?;
        Ok(Outcome::Stdout(format!(
            "checkpoint {out} signed by key {}; keep a copy outside this machine (anchor)",
            signer.public_key().key_id()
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
            KEYGEN_USAGE,
            RECORD_USAGE,
            VERIFY_USAGE,
            AUDIT_USAGE,
            lp_evidence::NOTICE,
            crate::bundle::SIGN_USAGE,
            crate::bundle::VERIFY_USAGE,
            lp_evidence::bundle::BUNDLE_NOTICE,
        ] {
            assert_eq!(banned_words(u), Vec::<String>::new(), "{u}");
        }
        assert_eq!(
            banned_words("It proves and ensures, certified."),
            ["proves", "ensures", "certified"]
        );
        assert!(RECORD_USAGE.contains("evidence"));
        assert!(VERIFY_USAGE.contains("does not show that the analysis is correct"));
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
