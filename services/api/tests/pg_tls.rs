//! TLS to the PostgreSQL store (ADR-0051; ADR-0044 follow-up F-4).
//!
//! `just test-pg` starts its throwaway cluster with TLS only (a throwaway test CA, a server
//! certificate for `db.lp-test.internal`, plain TCP rejected by `pg_hba`) plus a second cluster
//! without TLS, and sets `LP_TEST_PG_URL` to a `sslmode=verify-full` connection string, so the
//! whole lp-server suite runs over verified TLS. These tests add the refusals: a server
//! certificate from another CA, a certificate for another host name, a plain-text server, a
//! missing CA file; each is refused with an error that says what is wrong and never contains
//! the connection string or its password. Without `LP_TEST_PG_TLS_DIR` they return at once.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stderr,
    reason = "integration tests; the refusals are printed for the test log (--nocapture)"
)]

use std::path::{Path, PathBuf};

/// The cluster's TLS settings: (folder with ca.crt and wrong-ca.crt, host name, TLS port,
/// plain-text port).
fn tls() -> Option<(PathBuf, String, String, String)> {
    let v = |n: &str| std::env::var(n).ok().filter(|s| !s.is_empty());
    Some((
        PathBuf::from(v("LP_TEST_PG_TLS_DIR")?),
        v("LP_TEST_PG_TLS_HOST")?,
        v("LP_TEST_PG_PORT")?,
        v("LP_TEST_PG_PLAIN_PORT")?,
    ))
}

/// A server configuration whose connection string (with a password, which trust
/// authentication ignores) is in a 0600 file.
fn config(dir: &Path, name: &str, url: &str) -> lp_server::config::PgConfig {
    std::fs::create_dir_all(dir).unwrap();
    let p = dir.join(format!("{name}.url"));
    let mut o = lp_server::store::private_file();
    o.write(true).create(true).truncate(true);
    std::io::Write::write_all(&mut o.open(&p).unwrap(), url.as_bytes()).unwrap();
    let mut c = lp_server::config::PgConfig::with_url_file(p);
    c.connect_timeout_secs = 10;
    c
}

const PASSWORD: &str = "S3cretPw-tls";

#[test]
fn verify_full_connects_and_every_wrong_server_is_refused() {
    let Some((tls, host, port, plain)) = tls() else {
        return;
    };
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lp-pg-tls");
    let ca = tls.join("ca.crt");
    let url = |host: &str, port: &str, ca: &Path, extra: &str| {
        format!(
            "postgres://postgres:{PASSWORD}@{host}:{port}/postgres?sslmode=verify-full&sslrootcert={}&hostaddr=127.0.0.1{extra}",
            ca.display()
        )
    };
    // The right CA and host name: a TLS session.
    let (ssl, version) =
        lp_server::testing::session_tls(&config(&dir, "good", &url(&host, &port, &ca, "")))
            .unwrap();
    assert!(ssl, "not over TLS");
    assert!(
        version.as_deref().is_some_and(|v| v.starts_with("TLSv1.")),
        "{version:?}"
    );

    let refused = |name: &str, u: &str, want: &[&str]| {
        let e = lp_server::testing::session_tls(&config(&dir, name, u)).unwrap_err();
        for w in want {
            assert!(e.contains(w), "{name}: {e}");
        }
        assert!(
            !e.contains(PASSWORD)
                && !e.contains("postgres://")
                && !e.contains(&*tls.to_string_lossy()),
            "{name}: {e}"
        );
        e
    };
    // A certificate signed by another CA.
    let e = refused(
        "wrong-ca",
        &url(&host, &port, &tls.join("wrong-ca.crt"), ""),
        &["TLS", "trusted CA"],
    );
    eprintln!("wrong CA: {e}");
    // A certificate that is not valid for the name connected to (same server, same CA).
    let e = refused(
        "wrong-host",
        &url("other.lp-test.internal", &port, &ca, ""),
        &["TLS", "host name"],
    );
    eprintln!("wrong host name: {e}");
    // A server without TLS.
    let e = refused(
        "plain",
        &url(&host, &plain, &ca, ""),
        &["TLS", "does not offer TLS"],
    );
    eprintln!("plain-text server: {e}");
    // A CA file that is not there.
    let e = refused(
        "no-ca",
        &url(&host, &port, &tls.join("missing-ca.crt"), ""),
        &["CA file named by sslrootcert"],
    );
    eprintln!("missing CA file: {e}");
    // Without verify-full, another host is refused before any connection.
    let e = refused(
        "require",
        &format!("postgres://postgres:{PASSWORD}@{host}:{port}/postgres?sslmode=require"),
        &["sslmode=verify-full"],
    );
    eprintln!("sslmode=require: {e}");
    let _ = std::fs::remove_dir_all(&dir);
}
