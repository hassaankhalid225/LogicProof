//! `logicproof sign-bundle` and `logicproof verify-bundle`: the signed manifest of an offline
//! release bundle (ADR-0012, `lp_evidence::bundle`, `deploy/README.md`).
//!
//! `sign-bundle` runs at build time with a key passed in by the release process (never a key
//! from the repository; CI uses a throwaway test key). It writes `SHA256SUMS` (for
//! `sha256sum -c` in the install script) and `MANIFEST.dsse.json` (signed; lists every file
//! including `SHA256SUMS`). `verify-bundle` checks a bundle folder against a trusted public
//! key offline. Bundle folders must hold only regular files and folders: links and special
//! files are refused, never followed.

use std::fmt::Write as _;
use std::path::Path;

use lp_evidence::bundle::{
    BUNDLE_NOTICE, BundleFile, BundleInfo, BundleManifest, MANIFEST_FILE, is_bundle_path,
    verify_bundle,
};
use lp_evidence::{FileSigner, PublicKey, Signer as _, Status};

use crate::Outcome;

/// File with `sha256sum`-style lines, written by `sign-bundle`.
pub(crate) const SUMS_FILE: &str = "SHA256SUMS";

/// Usage text of `sign-bundle`.
pub(crate) const SIGN_USAGE: &str = "\
USAGE:
    logicproof sign-bundle --key <file> --target <triple> --source-date-epoch <seconds>
                           [--source-commit <id>] <bundle-folder>

Release step: hashes every file of the bundle folder, writes SHA256SUMS and the signed
manifest MANIFEST.dsse.json (a DSSE envelope over an in-toto statement listing every file
with its SHA-256, size and executable bit, and the product version, target, source commit
and SOURCE_DATE_EPOCH). The same files and key give byte-identical output. The folder may
hold only regular files and folders. Use the release key handed over for this build; never
a key stored in the repository.

EXIT CODES:
    0  manifest written
    2  usage or I/O error (for example a manifest exists already, or a link in the folder)";

/// Usage text of `verify-bundle`.
pub(crate) const VERIFY_USAGE: &str = "\
USAGE:
    logicproof verify-bundle --pubkey <file> <bundle-folder>

Checks an offline release bundle before installation: the manifest's Ed25519 signature
against the trusted public key, and every file of the folder against the manifest (nothing
missing, nothing extra, SHA-256, size and executable bit). Use a logicproof binary you
already trust (not the one inside the bundle being checked) and a public key received
separately; compare its key id with the one printed here.

EXIT CODES:
    0  every check passed
    1  a check FAILED: do not install this bundle
    2  usage or I/O error";

fn usage(cmd: &str, text: &str, msg: &str) -> Outcome {
    Outcome::Usage(format!("logicproof {cmd}: {msg}\n\n{text}"))
}

#[cfg(unix)]
fn is_executable(m: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    m.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_: &std::fs::Metadata) -> bool {
    false
}

/// Every regular file below `root` (except the manifest at the root), in path order.
fn walk(root: &Path) -> Result<Vec<BundleFile>, String> {
    fn go(dir: &Path, rel: &str, out: &mut Vec<BundleFile>) -> Result<(), String> {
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
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            if path == MANIFEST_FILE {
                continue;
            }
            let meta =
                std::fs::symlink_metadata(e.path()).map_err(|err| format!("{path}: {err}"))?;
            let t = meta.file_type();
            if t.is_dir() {
                go(&e.path(), &path, out)?;
            } else if t.is_file() {
                if !is_bundle_path(&path) {
                    return Err(format!("{path}: not a valid bundle path"));
                }
                let bytes = std::fs::read(e.path()).map_err(|err| format!("{path}: {err}"))?;
                out.push(BundleFile {
                    sha256: lp_canon::sha256(&bytes),
                    size: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
                    executable: is_executable(&meta),
                    path,
                });
            } else {
                return Err(format!(
                    "{path}: not a regular file or folder (links are not allowed in a bundle)"
                ));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    go(root, "", &mut out)?;
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

/// `--name value` pairs and positional arguments.
type Parsed<'a> = (Vec<(&'a str, &'a str)>, Vec<&'a str>);

fn opts<'a>(
    cmd: &str,
    text: &str,
    args: &'a [String],
    with_value: &[&str],
) -> Result<Parsed<'a>, Outcome> {
    let (mut values, mut positional) = (Vec::new(), Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if with_value.contains(&a.as_str()) {
            let Some(v) = it.next() else {
                return Err(usage(cmd, text, &format!("{a} needs a value")));
            };
            if values.iter().any(|(k, _)| k == a) {
                return Err(usage(cmd, text, &format!("{a} given twice")));
            }
            values.push((a.as_str(), v.as_str()));
        } else if a.starts_with('-') {
            return Err(usage(cmd, text, &format!("unknown option: {a}")));
        } else {
            positional.push(a.as_str());
        }
    }
    Ok((values, positional))
}

fn get<'a>(values: &[(&str, &'a str)], name: &str) -> Option<&'a str> {
    values.iter().find(|(k, _)| *k == name).map(|(_, v)| *v)
}

fn one_folder<'a>(cmd: &str, text: &str, positional: &[&'a str]) -> Result<&'a str, Outcome> {
    match positional {
        [d] => Ok(d),
        [] => Err(usage(cmd, text, "the bundle folder is required")),
        _ => Err(usage(cmd, text, "exactly one bundle folder")),
    }
}

/// Reads a private key file; on Unix it must not be accessible by group or others.
fn read_key(cmd: &str, path: &str) -> Result<FileSigner, Outcome> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if let Ok(m) = std::fs::metadata(path)
            && m.permissions().mode() & 0o077 != 0
        {
            return Err(usage(
                cmd,
                SIGN_USAGE,
                &format!(
                    "{path}: private key file is accessible by other users; run `chmod 600 {path}`"
                ),
            ));
        }
    }
    let text = zeroize::Zeroizing::new(
        std::fs::read_to_string(path)
            .map_err(|e| usage(cmd, SIGN_USAGE, &format!("{path}: {e}")))?,
    );
    FileSigner::from_pem(&text).map_err(|e| usage(cmd, SIGN_USAGE, &format!("{path}: {e}")))
}

/// `logicproof sign-bundle …`.
pub(crate) fn sign(args: &[String]) -> Outcome {
    let (cmd, text) = ("sign-bundle", SIGN_USAGE);
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        return Outcome::Stdout(SIGN_USAGE.to_owned());
    }
    let (values, positional) = match opts(
        cmd,
        text,
        args,
        &[
            "--key",
            "--target",
            "--source-date-epoch",
            "--source-commit",
        ],
    ) {
        Ok(x) => x,
        Err(e) => return e,
    };
    let dir = match one_folder(cmd, text, &positional) {
        Ok(d) => Path::new(d),
        Err(e) => return e,
    };
    let (Some(key), Some(target), Some(epoch)) = (
        get(&values, "--key"),
        get(&values, "--target"),
        get(&values, "--source-date-epoch"),
    ) else {
        return usage(
            cmd,
            text,
            "--key, --target and --source-date-epoch are required",
        );
    };
    let Ok(epoch) = epoch.parse::<u64>() else {
        return usage(cmd, text, "--source-date-epoch: seconds since 1970");
    };
    let signer = match read_key(cmd, key) {
        Ok(s) => s,
        Err(e) => return e,
    };
    for f in [MANIFEST_FILE, SUMS_FILE] {
        if std::fs::symlink_metadata(dir.join(f)).is_ok() {
            return usage(
                cmd,
                text,
                &format!("{f} exists already in the bundle folder"),
            );
        }
    }
    // SHA256SUMS first (it is a subject of the manifest itself).
    let files = match walk(dir) {
        Ok(f) => f,
        Err(e) => return usage(cmd, text, &e),
    };
    let mut sums = String::new();
    for f in &files {
        let _ = writeln!(sums, "{}  {}", f.sha256, f.path);
    }
    if let Err(e) = std::fs::write(dir.join(SUMS_FILE), &sums) {
        return usage(cmd, text, &format!("{SUMS_FILE}: {e}"));
    }
    let files = match walk(dir) {
        Ok(f) => f,
        Err(e) => return usage(cmd, text, &e),
    };
    let manifest = BundleManifest {
        info: BundleInfo {
            product: "LogicProof".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            target: target.to_owned(),
            source_commit: get(&values, "--source-commit").map(str::to_owned),
            source_date_epoch: epoch,
        },
        files,
    };
    let bytes = match manifest.sign(&signer) {
        Ok(b) => b,
        Err(e) => return usage(cmd, text, &e.to_string()),
    };
    if let Err(e) = std::fs::write(dir.join(MANIFEST_FILE), &bytes) {
        return usage(cmd, text, &format!("{MANIFEST_FILE}: {e}"));
    }
    Outcome::Stdout(format!(
        "signed {} files ({MANIFEST_FILE}, {SUMS_FILE})\nkey id  {}",
        manifest.files.len(),
        signer.public_key().key_id()
    ))
}

/// `logicproof verify-bundle …`.
pub(crate) fn verify(args: &[String]) -> Outcome {
    let (cmd, text) = ("verify-bundle", VERIFY_USAGE);
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        return Outcome::Stdout(VERIFY_USAGE.to_owned());
    }
    let (values, positional) = match opts(cmd, text, args, &["--pubkey"]) {
        Ok(x) => x,
        Err(e) => return e,
    };
    let dir = match one_folder(cmd, text, &positional) {
        Ok(d) => Path::new(d),
        Err(e) => return e,
    };
    let Some(pub_path) = get(&values, "--pubkey") else {
        return usage(cmd, text, "--pubkey is required");
    };
    let trusted = match std::fs::read_to_string(pub_path)
        .map_err(|e| e.to_string())
        .and_then(|t| PublicKey::from_pem(&t).map_err(|e| e.to_string()))
    {
        Ok(k) => k,
        Err(e) => return usage(cmd, text, &format!("{pub_path}: {e}")),
    };
    let manifest = match std::fs::read(dir.join(MANIFEST_FILE)) {
        Ok(b) => b,
        Err(e) => return usage(cmd, text, &format!("{MANIFEST_FILE}: {e}")),
    };
    let files = match walk(dir) {
        Ok(f) => f,
        Err(e) => {
            // A link or special file in a bundle is itself a failed check.
            return Outcome::Findings(format!(
                "FAILED   files  {e}\n\nResult: FAILED. Do not install this bundle."
            ));
        }
    };
    let (v, m) = verify_bundle(&manifest, &trusted, &files, cfg!(unix));
    let width = v.checks.iter().map(|c| c.name.len()).max().unwrap_or(0);
    let mut s = String::new();
    if let Some(m) = &m {
        let _ = writeln!(
            s,
            "bundle   {} {} ({}), source {}",
            m.info.product,
            m.info.version,
            m.info.target,
            m.info.source_commit.as_deref().unwrap_or("not stated")
        );
    }
    let _ = writeln!(s, "key id   {}\n", trusted.key_id());
    for c in &v.checks {
        let _ = writeln!(s, "{}  {:<width$}  {}", c.status.label(), c.name, c.detail);
    }
    let failed = v
        .checks
        .iter()
        .filter(|c| c.status == Status::Failed)
        .count();
    if v.passed() {
        let _ = write!(s, "\nResult: all checks passed.\n\n{BUNDLE_NOTICE}");
        Outcome::Stdout(s)
    } else {
        let _ = write!(
            s,
            "\nResult: FAILED ({failed} checks). Do not install this bundle.\n\n{BUNDLE_NOTICE}"
        );
        Outcome::Findings(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(a: &[&str]) -> Vec<String> {
        a.iter().map(|x| (*x).to_owned()).collect()
    }

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("lp-cli-bundle-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("bin")).unwrap();
        std::fs::write(d.join("bin/lp-server"), b"server").unwrap();
        std::fs::write(d.join("README.md"), b"read me").unwrap();
        d
    }

    fn key(d: &Path) -> (String, String) {
        let k = FileSigner::from_seed(&[9; 32]);
        let (kp, pp) = (d.with_extension("key"), d.with_extension("pub"));
        std::fs::write(&kp, k.to_pem().as_bytes()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&kp, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        std::fs::write(&pp, k.public_key().to_pem()).unwrap();
        (
            kp.to_string_lossy().into_owned(),
            pp.to_string_lossy().into_owned(),
        )
    }

    #[test]
    #[allow(clippy::many_single_char_names, reason = "test")]
    fn sign_then_verify_then_tamper() {
        let d = dir("roundtrip");
        let (k, p) = key(&d);
        let ds = d.to_string_lossy().into_owned();
        let signed = sign(&s(&[
            "--key",
            &k,
            "--target",
            "x86_64-unknown-linux-gnu",
            "--source-date-epoch",
            "1765000000",
            &ds,
        ]));
        assert!(
            matches!(signed, Outcome::Stdout(ref t) if t.contains("signed 3 files")),
            "{signed:?}"
        );
        let sums = std::fs::read_to_string(d.join(SUMS_FILE)).unwrap();
        assert!(sums.contains("  bin/lp-server\n") && sums.contains("  README.md\n"));
        let ok = verify(&s(&["--pubkey", &p, &ds]));
        assert!(
            matches!(ok, Outcome::Stdout(ref t) if t.contains("all checks passed")),
            "{ok:?}"
        );
        // Signing twice is refused (no silent overwrite).
        assert!(matches!(
            sign(&s(&[
                "--key",
                &k,
                "--target",
                "t",
                "--source-date-epoch",
                "1",
                &ds
            ])),
            Outcome::Usage(_)
        ));
        // A changed file, an extra file and a link are each detected.
        std::fs::write(d.join("README.md"), b"read me!").unwrap();
        let r = verify(&s(&["--pubkey", &p, &ds]));
        assert!(
            matches!(r, Outcome::Findings(ref t) if t.contains("files.sha256")),
            "{r:?}"
        );
        std::fs::write(d.join("README.md"), b"read me").unwrap();
        std::fs::write(d.join("bin/extra"), b"x").unwrap();
        let r = verify(&s(&["--pubkey", &p, &ds]));
        assert!(
            matches!(r, Outcome::Findings(ref t) if t.contains("files.extra")),
            "{r:?}"
        );
        std::fs::remove_file(d.join("bin/extra")).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/etc/passwd", d.join("bin/link")).unwrap();
            let r = verify(&s(&["--pubkey", &p, &ds]));
            assert!(
                matches!(r, Outcome::Findings(ref t) if t.contains("links are not allowed")),
                "{r:?}"
            );
            std::fs::remove_file(d.join("bin/link")).unwrap();
        }
        assert!(matches!(
            verify(&s(&["--pubkey", &p, &ds])),
            Outcome::Stdout(_)
        ));
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_file(&k);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn usage_errors() {
        assert!(matches!(sign(&s(&[])), Outcome::Usage(_)));
        assert!(matches!(verify(&s(&["x"])), Outcome::Usage(_)));
        assert!(matches!(verify(&s(&["--pubkey"])), Outcome::Usage(_)));
        assert!(matches!(sign(&s(&["--help"])), Outcome::Stdout(_)));
    }
}
