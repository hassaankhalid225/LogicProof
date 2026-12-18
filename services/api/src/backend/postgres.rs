//! The PostgreSQL store (ADR-0007, ADR-0044; `DESIGN_NOTES.md` API-21).
//!
//! - **Tables** (`migrations/0001_init.sql`): one row per user, project, analysis, release, ...
//!   holding the canonical serde JSON of the state types (the same values `state.json` holds),
//!   a meta row with the counters, a generation and the signed state seal, and one row per
//!   audit entry holding its `audit.log` line. Immutable documents stay in the CAS
//!   (`lp-cas`); rows hold their keys.
//! - **Transactions and workers.** Every critical section of the server (the state lock) is
//!   one transaction under a session advisory lock: `pg_advisory_lock`, `BEGIN`, re-read the
//!   state if the generation changed (another server process committed), the handler's audit
//!   entries are inserted as they are appended, `persist` writes the changed rows, the meta
//!   row and the seal and commits; whatever is not persisted when the lock is released is
//!   rolled back and the in-memory state falls back to the committed one. The advisory lock
//!   serialises all critical sections of all server processes sharing the database, so the
//!   audit chain stays linear and gap-free (ADR-0010 decision 2) with plain READ COMMITTED.
//!   A dead connection releases the lock (PostgreSQL ends the session).
//! - **Append-only audit log**: trigger refusing `UPDATE`/`DELETE`/`TRUNCATE`; with a separate
//!   migration role the server's role gets only `SELECT, INSERT` on it (ADR-0010 decision 3).
//! - **Migrations** are forward-only, embedded in the binary and checked by SHA-256 at every
//!   start; a database migrated by a newer server is refused.
//! - **No compile-time-checked queries**: SQL is checked at run time (and by the tests against
//!   a real PostgreSQL), so builds need no database.
//! - Connection strings come from a file (0600) or a named environment variable; they are
//!   never logged, never audited and never part of an error message.
//!
//! sqlx is async; the server's state lock is synchronous. A dedicated thread runs a small
//! tokio runtime with the one connection of this process; calls block on a channel (as the
//! file store blocks on `fsync`).

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use lp_canon::Sha256Digest;
use lp_evidence::audit::{AuditEntry, EntryInput};
use lp_evidence::{FileSigner, PublicKey, Signer as _};
use serde::Serialize;
use serde::de::DeserializeOwned;
use sqlx::postgres::{PgConnectOptions, PgConnection, PgSslMode};
use sqlx::{AssertSqlSafe, Connection as _, Row as _};

use super::{Audit, Check, Loaded, Runtime, StoreBackend, TxState};
use crate::config::{Config, PgConfig};
use crate::store::State;
use crate::{Inner, SERVER_ACTOR, integrity, log_line};

/// Embedded, forward-only migrations: (version, name, SQL).
pub(crate) const MIGRATIONS: &[(i32, &str, &str)] = &[
    (1, "init", include_str!("migrations/0001_init.sql")),
    (2, "runtime", include_str!("migrations/0002_runtime.sql")),
];

/// The schema version this server needs.
pub(crate) fn schema_version() -> i32 {
    MIGRATIONS.last().map_or(0, |m| m.0)
}

/// Session advisory lock held for each critical section ("LP" "STATE").
const STATE_LOCK: i64 = 0x4C50_5354_4154_4501;
/// Advisory lock held while migrating.
const MIGRATION_LOCK: i64 = 0x4C50_5354_4154_4502;

// ---------------------------------------------------------------- connection strings

/// Reads a connection string from a file (which must not be readable by group or others on
/// Unix, like the signing key) or a named environment variable, and parses it. Errors name
/// the file or variable, never the value.
fn connect_options(
    file: Option<&Path>,
    env: Option<&str>,
    what: &str,
) -> Result<Option<PgConnectOptions>, String> {
    let (text, source) = match (file, env) {
        (Some(p), _) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                let m = std::fs::metadata(p).map_err(|e| format!("{}: {e}", p.display()))?;
                let mode = m.permissions().mode() & 0o777;
                if mode & 0o077 != 0 {
                    return Err(format!(
                        "{}: the {what} file is accessible by other users (mode {mode:o}); run `chmod 600` on it",
                        p.display()
                    ));
                }
            }
            let t = zeroize::Zeroizing::new(
                std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?,
            );
            (t, p.display().to_string())
        }
        (None, Some(v)) => {
            let t = zeroize::Zeroizing::new(
                std::env::var(v)
                    .map_err(|_| format!("environment variable {v} (the {what}) is not set"))?,
            );
            (t, format!("environment variable {v}"))
        }
        (None, None) => return Ok(None),
    };
    let url = text.trim();
    if !(url.starts_with("postgres://") || url.starts_with("postgresql://")) {
        return Err(format!(
            "{source}: the {what} must start with postgres:// (postgres://user@host:port/database)"
        ));
    }
    let opts = url
        .parse::<PgConnectOptions>()
        .map(|o| o.application_name("lp-server"))
        .map_err(|_| {
            format!(
                "{source}: the {what} is not a valid PostgreSQL connection string (postgres://user@host:port/database?sslmode=verify-full)"
            )
        })?;
    // ADR-0051: a database on another host only over TLS that checks the server's certificate
    // and name; the connection carries the audit log and password hashes.
    if !on_this_host(&opts) && !matches!(opts.get_ssl_mode(), PgSslMode::VerifyFull) {
        return Err(format!(
            "{source}: the {what} names a database server on another host without sslmode=verify-full; add sslmode=verify-full (and sslrootcert=<CA file> unless the server's certificate chains to a CA this system trusts) so that the connection is encrypted and goes to the server named (docs/user-guide/postgresql-store.md)"
        ));
    }
    Ok(Some(opts))
}

/// The connection stays on this host: a Unix socket, `localhost` or a loopback address.
/// Any other name counts as another host, also one that resolves to a loopback address.
fn on_this_host(opts: &PgConnectOptions) -> bool {
    if opts.get_socket().is_some() {
        return true;
    }
    let h = opts
        .get_host()
        .trim_start_matches('[')
        .trim_end_matches(']');
    h.eq_ignore_ascii_case("localhost")
        || h.parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// An error of the database, without anything of the connection string.
fn describe(e: &sqlx::Error) -> String {
    match e {
        sqlx::Error::Database(d) => format!(
            "PostgreSQL: {}{}",
            d.message(),
            d.code()
                .map(|c| format!(" (SQLSTATE {c})"))
                .unwrap_or_default()
        ),
        // rustls reports a refused certificate as an I/O error.
        sqlx::Error::Io(io) => {
            let t = io.to_string();
            match tls_hint(&t) {
                Some(h) => format!("TLS with the PostgreSQL server failed: {h}"),
                // Neither a TCP connect nor a TLS handshake says "not found": a file is missing.
                None if io.kind() == std::io::ErrorKind::NotFound => format!(
                    "cannot reach the PostgreSQL server: a file the connection needs is not there (the CA file named by sslrootcert, or the Unix socket folder) ({t})"
                ),
                None => format!("cannot reach the PostgreSQL server: {t}"),
            }
        }
        sqlx::Error::Tls(t) => {
            let t = t.to_string();
            format!(
                "TLS with the PostgreSQL server failed: {}",
                tls_hint(&t).unwrap_or(t)
            )
        }
        sqlx::Error::Protocol(p) => format!("PostgreSQL protocol error: {p}"),
        sqlx::Error::Configuration(_) => {
            "the PostgreSQL connection settings are not valid".to_owned()
        }
        sqlx::Error::ColumnDecode { index, source } => {
            format!("PostgreSQL: column {index} cannot be read: {source}")
        }
        other => format!("PostgreSQL: {other}"),
    }
}

/// A TLS failure in words an operator can act on (the library's text follows); `None` when
/// the text is not a TLS failure this function knows.
fn tls_hint(t: &str) -> Option<String> {
    let hint = if t.contains("does not support TLS") {
        "the server does not offer TLS (PostgreSQL ssl = off?); sslmode=verify-full refuses a plain-text connection"
    } else if t.contains("UnknownIssuer") || t.contains("unknown issuer") {
        "the server's certificate is not signed by a trusted CA (sslrootcert names the CA file)"
    } else if t.contains("NotValidForName") || t.contains("not valid for name") {
        "the server's certificate is not valid for the host name in the connection string"
    } else if t.contains("Expired") || t.contains("expired") {
        "the server's certificate has expired or is not valid yet"
    } else {
        return None;
    };
    Some(format!("{hint} ({t})"))
}

/// The connection cannot be used any more (it is dropped and opened again next time).
fn broken(e: &sqlx::Error) -> bool {
    match e {
        sqlx::Error::Io(_)
        | sqlx::Error::Tls(_)
        | sqlx::Error::Protocol(_)
        | sqlx::Error::WorkerCrashed => true,
        // 08: connection exception; 57P: operator intervention (shutdown, terminated).
        sqlx::Error::Database(d) => d
            .code()
            .is_some_and(|c| c.starts_with("08") || c.starts_with("57P")),
        _ => false,
    }
}

// ---------------------------------------------------------------- the worker thread

type ConnFuture = Pin<Box<dyn Future<Output = Option<PgConnection>> + Send>>;
type Job = Box<dyn FnOnce(Result<PgConnection, String>) -> ConnFuture + Send>;

/// One database connection on its own thread.
pub(crate) struct Pg {
    jobs: Mutex<mpsc::Sender<Job>>,
}

impl std::fmt::Debug for Pg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Pg")
    }
}

/// Session settings after each connect.
#[derive(Debug, Clone, Copy)]
struct Session {
    connect_timeout: Duration,
    lock_timeout_secs: u64,
}

async fn connect(opts: &PgConnectOptions, s: Session) -> Result<PgConnection, String> {
    let mut c = tokio::time::timeout(s.connect_timeout, PgConnection::connect_with(opts))
        .await
        .map_err(|_| {
            format!(
                "cannot reach the PostgreSQL server: no connection within {} s",
                s.connect_timeout.as_secs()
            )
        })?
        .map_err(|e| describe(&e))?;
    // A request waits at most this long for another server process's critical section.
    let set = format!(
        "SET lock_timeout = '{}s'; SET statement_timeout = '600s'",
        s.lock_timeout_secs
    );
    sqlx::raw_sql(AssertSqlSafe(set))
        .execute(&mut c)
        .await
        .map_err(|e| describe(&e))?;
    Ok(c)
}

impl Pg {
    fn start(opts: PgConnectOptions, s: Session) -> Result<Self, String> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("PostgreSQL worker: {e}"))?;
        let (tx, rx) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("lp-store-pg".to_owned())
            .spawn(move || {
                let mut conn: Option<PgConnection> = None;
                while let Ok(job) = rx.recv() {
                    conn = rt.block_on(async {
                        let c = match conn.take() {
                            Some(c) => Ok(c),
                            None => connect(&opts, s).await,
                        };
                        job(c).await
                    });
                }
                if let Some(c) = conn {
                    let _ = rt.block_on(c.close());
                }
            })
            .map_err(|e| format!("PostgreSQL worker: {e}"))?;
        Ok(Self {
            jobs: Mutex::new(tx),
        })
    }

    /// Runs `f` on the connection and waits for its result. `f` gets the connection and
    /// gives it back with its result (so nothing borrowed crosses the thread).
    fn call<T, F, Fut>(&self, f: F) -> Result<T, String>
    where
        T: Send + 'static,
        F: FnOnce(PgConnection) -> Fut + Send + 'static,
        Fut: Future<Output = (PgConnection, Result<T, sqlx::Error>)> + Send + 'static,
    {
        let (tx, rx) = mpsc::sync_channel::<Result<T, String>>(1);
        let job: Job = Box::new(move |c| {
            Box::pin(async move {
                match c {
                    Err(e) => {
                        let _ = tx.send(Err(e));
                        None
                    }
                    Ok(c) => {
                        let (c, r) = f(c).await;
                        let keep = r.as_ref().err().is_none_or(|e| !broken(e));
                        let _ = tx.send(r.map_err(|e| describe(&e)));
                        keep.then_some(c)
                    }
                }
            })
        });
        self.jobs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .send(job)
            .map_err(|_| "the PostgreSQL worker has stopped".to_owned())?;
        rx.recv()
            .map_err(|_| "the PostgreSQL worker has stopped".to_owned())?
    }
}

/// Runs an async block on a [`Pg`] connection: `pg_run!(pg, |c| { ... Ok(x) })`.
macro_rules! pg_run {
    ($pg:expr, |$c:ident| $body:block) => {
        $pg.call(move |mut conn: PgConnection| async move {
            let r = async {
                let $c = &mut conn;
                $body
            }
            .await;
            (conn, r)
        })
    };
}

// ---------------------------------------------------------------- migrations

/// Applies the pending migrations (under an advisory lock, each in its own transaction) and
/// checks the applied ones. Returns the versions applied now.
fn migrate(pg: &Pg) -> Result<Vec<i32>, String> {
    let known: Vec<(i32, String, String)> = MIGRATIONS
        .iter()
        .map(|(v, n, sql)| {
            (
                *v,
                (*n).to_owned(),
                lp_canon::sha256(sql.as_bytes()).to_hex(),
            )
        })
        .collect();
    let applied: Vec<(i32, String)> = pg_run!(pg, |c| {
        sqlx::query("SELECT pg_advisory_lock($1)")
            .bind(MIGRATION_LOCK)
            .execute(&mut *c)
            .await?;
        sqlx::raw_sql(
            "CREATE TABLE IF NOT EXISTS lp_schema_migrations (
                version integer PRIMARY KEY,
                name text NOT NULL,
                sha256 text NOT NULL,
                applied_at timestamptz NOT NULL DEFAULT now(),
                applied_by text NOT NULL DEFAULT current_user
            )",
        )
        .execute(&mut *c)
        .await?;
        sqlx::query_as::<_, (i32, String)>(
            "SELECT version, sha256 FROM lp_schema_migrations ORDER BY version",
        )
        .fetch_all(&mut *c)
        .await
    })
    .inspect_err(|_| unlock_migrations(pg))?;
    let result = check_and_apply(pg, &known, &applied);
    unlock_migrations(pg);
    result
}

fn unlock_migrations(pg: &Pg) {
    let _ = pg_run!(pg, |c| {
        sqlx::query("SELECT pg_advisory_unlock($1)")
            .bind(MIGRATION_LOCK)
            .execute(&mut *c)
            .await
            .map(|_| ())
    });
}

fn check_and_apply(
    pg: &Pg,
    known: &[(i32, String, String)],
    applied: &[(i32, String)],
) -> Result<Vec<i32>, String> {
    let latest = schema_version();
    for (v, sha) in applied {
        match known.iter().find(|k| k.0 == *v) {
            None => {
                return Err(format!(
                    "the database schema is at version {v}, newer than this lp-server knows ({latest}): run the lp-server version that migrated it, or restore the database from the backup"
                ));
            }
            Some(k) if &k.2 != sha => {
                return Err(format!(
                    "migration {v} ({}) applied to the database differs from the one in this lp-server (SHA-256 {sha} instead of {}): the database was migrated by a modified build",
                    k.1, k.2
                ));
            }
            Some(_) => {}
        }
    }
    let mut done = Vec::new();
    for (v, name, sha) in known {
        if applied.iter().any(|a| a.0 == *v) {
            continue;
        }
        let sql = MIGRATIONS
            .iter()
            .find(|m| m.0 == *v)
            .map(|m| m.2)
            .ok_or("internal: migration vanished")?;
        let (v2, name2, sha2) = (*v, name.clone(), sha.clone());
        pg_run!(pg, |c| {
            let mut t = c.begin().await?;
            sqlx::raw_sql(sql).execute(&mut *t).await?;
            sqlx::query(
                "INSERT INTO lp_schema_migrations (version, name, sha256) VALUES ($1, $2, $3)",
            )
            .bind(v2)
            .bind(name2)
            .bind(sha2)
            .execute(&mut *t)
            .await?;
            t.commit().await
        })
        .map_err(|e| format!("migration {v} ({name}): {e}"))?;
        log_line(&format!("PostgreSQL store: migration {v} ({name}) applied"));
        done.push(*v);
    }
    Ok(done)
}

/// Audit entries for the migrations the database holds that the audit log does not name yet
/// (ADR-0047, ADR-0044 follow-up F-6): one `store-migration` entry per version, oldest
/// first. Read inside the critical section, so two processes starting together do not both
/// record a migration.
fn migration_entries(pg: &Pg, log: &[u8], now: &str) -> Result<Vec<EntryInput>, String> {
    let audited = audited_migrations(log)?;
    let rows: Vec<(i32, String)> = pg_run!(pg, |c| {
        sqlx::query_as(
            "SELECT version, to_char(applied_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') \
             FROM lp_schema_migrations ORDER BY version",
        )
        .fetch_all(&mut *c)
        .await
    })?;
    rows.into_iter()
        .filter(|(v, _)| !audited.contains(v))
        .map(|(v, at)| migration_entry(v, &at, now))
        .collect()
}

/// The versions named by `store-migration` entries of the PostgreSQL store in `log`.
fn audited_migrations(log: &[u8]) -> Result<std::collections::BTreeSet<i32>, String> {
    let mut done = std::collections::BTreeSet::new();
    for line in log.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
        let e = AuditEntry::from_line(line).map_err(|e| format!("audit log: {e}"))?;
        if e.input.action != MIGRATION_ACTION
            || e.input.details.get("store") != Some(&lp_canon::Value::from("postgres"))
        {
            continue;
        }
        if let Some(lp_canon::Value::Int(v)) = e.input.details.get("version")
            && let Ok(v) = i32::try_from(v.get())
        {
            done.insert(v);
        }
    }
    Ok(done)
}

/// Audit action of a schema migration (ADR-0047).
pub(crate) const MIGRATION_ACTION: &str = "store-migration";

/// The `store-migration` entry of one embedded migration: actor `lp-server` (the binary that
/// applied it), object `postgres/<version>`, object hash the SHA-256 of its SQL (the value
/// `lp_schema_migrations` records and every start checks), the time the database recorded.
fn migration_entry(version: i32, applied_at: &str, now: &str) -> Result<EntryInput, String> {
    let (_, name, sql) = MIGRATIONS
        .iter()
        .find(|m| m.0 == version)
        .ok_or_else(|| format!("migration {version} is not known to this lp-server"))?;
    let digest = lp_canon::sha256(sql.as_bytes());
    let mut d = lp_canon::Object::new();
    d.insert("store", "postgres");
    d.insert("version", version);
    d.insert("name", *name);
    d.insert("sha256", digest.to_hex());
    d.insert("applied_at", applied_at);
    Ok(EntryInput {
        ts: now.to_owned(),
        actor_id: SERVER_ACTOR.to_owned(),
        action: MIGRATION_ACTION.to_owned(),
        object_type: "store-schema".to_owned(),
        object_id: format!("postgres/{version}"),
        object_hash: digest,
        details: d,
    })
}

/// Grants the server's role what it needs: read and write the state tables, read and append
/// (never change) the audit log (ADR-0010 decision 3). Idempotent.
fn grant(pg: &Pg, role: &str) -> Result<(), String> {
    // `role` was checked against [a-z_][a-z0-9_]* (config); quoted anyway.
    let r = format!("\"{role}\"");
    let sql = format!(
        "GRANT SELECT, INSERT, UPDATE, DELETE ON lp_meta, lp_users, lp_projects, lp_analyses, \
         lp_notifications, lp_releases, lp_serials, lp_tests, lp_sso_requests TO {r};
         GRANT SELECT, INSERT, UPDATE, DELETE ON lp_runtime, lp_sessions, lp_lockout, lp_jobs TO {r};
         GRANT SELECT, INSERT ON lp_audit_log TO {r};
         REVOKE UPDATE, DELETE, TRUNCATE ON lp_audit_log FROM {r};
         GRANT SELECT ON lp_schema_migrations TO {r};"
    );
    pg_run!(pg, |c| {
        let schema: String = sqlx::query_scalar("SELECT current_schema()")
            .fetch_one(&mut *c)
            .await?;
        let usage = format!(
            "GRANT USAGE ON SCHEMA \"{}\" TO {r}",
            schema.replace('"', "\"\"")
        );
        sqlx::raw_sql(AssertSqlSafe(usage)).execute(&mut *c).await?;
        sqlx::raw_sql(AssertSqlSafe(sql))
            .execute(&mut *c)
            .await
            .map(|_| ())
    })
}

// ---------------------------------------------------------------- rows

/// A state table: name and the index columns after `id` and `doc`.
struct Table {
    name: &'static str,
    extra: &'static [&'static str],
}

const USERS: Table = Table {
    name: "lp_users",
    extra: &["username_key", "sso_issuer", "sso_subject"],
};
const PROJECTS: Table = Table {
    name: "lp_projects",
    extra: &[],
};
const ANALYSES: Table = Table {
    name: "lp_analyses",
    extra: &["project_id", "status", "result_sha256"],
};
const NOTIFICATIONS: Table = Table {
    name: "lp_notifications",
    extra: &[],
};
const RELEASES: Table = Table {
    name: "lp_releases",
    extra: &["project_id", "pack_sha256"],
};
const SERIALS: Table = Table {
    name: "lp_serials",
    extra: &[],
};
const TESTS: Table = Table {
    name: "lp_tests",
    extra: &[],
};
const SSO_REQUESTS: Table = Table {
    name: "lp_sso_requests",
    extra: &[],
};

/// One row change of a commit (owned: it crosses to the worker thread).
enum Write {
    Upsert {
        table: &'static Table,
        id: String,
        doc: String,
        extra: Vec<Option<String>>,
    },
    Delete {
        table: &'static Table,
        id: String,
    },
}

impl Table {
    fn upsert_sql(&self) -> String {
        let mut cols = vec!["id", "doc"];
        cols.extend_from_slice(self.extra);
        let params: Vec<String> = (1..=cols.len()).map(|i| format!("${i}")).collect();
        let updates: Vec<String> = cols
            .iter()
            .skip(1)
            .map(|c| format!("{c} = EXCLUDED.{c}"))
            .collect();
        format!(
            "INSERT INTO {} ({}) VALUES ({}) ON CONFLICT (id) DO UPDATE SET {}",
            self.name,
            cols.join(", "),
            params.join(", "),
            updates.join(", ")
        )
    }
}

/// The rows that differ between `old` and `new` (compared as values; only changed rows are
/// serialised).
fn diff_map<T: PartialEq + Serialize>(
    table: &'static Table,
    old: &std::collections::BTreeMap<String, T>,
    new: &std::collections::BTreeMap<String, T>,
    extra: impl Fn(&T) -> Vec<Option<String>>,
    out: &mut Vec<Write>,
) -> Result<(), String> {
    for id in old.keys().filter(|k| !new.contains_key(*k)) {
        out.push(Write::Delete {
            table,
            id: id.clone(),
        });
    }
    for (id, v) in new {
        if old.get(id) == Some(v) {
            continue;
        }
        out.push(Write::Upsert {
            table,
            id: id.clone(),
            doc: serde_json::to_string(v).map_err(|e| format!("{}: {e}", table.name))?,
            extra: extra(v),
        });
    }
    Ok(())
}

fn status_text(s: lp_api_types::Status) -> String {
    serde_json::to_value(s)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// Every row change from `old` to `new`.
fn diff(old: &State, new: &State) -> Result<Vec<Write>, String> {
    let mut w = Vec::new();
    diff_map(
        &USERS,
        &old.users,
        &new.users,
        |u| {
            vec![
                Some(u.username.to_ascii_lowercase()),
                u.sso.as_ref().map(|l| l.issuer.clone()),
                u.sso.as_ref().map(|l| l.subject.clone()),
            ]
        },
        &mut w,
    )?;
    diff_map(&PROJECTS, &old.projects, &new.projects, |_| vec![], &mut w)?;
    diff_map(
        &ANALYSES,
        &old.analyses,
        &new.analyses,
        |a| {
            vec![
                Some(a.project_id.clone()),
                Some(status_text(a.status)),
                Some(a.result_sha256.clone()),
            ]
        },
        &mut w,
    )?;
    diff_map(
        &NOTIFICATIONS,
        &old.notifications,
        &new.notifications,
        |_| vec![],
        &mut w,
    )?;
    diff_map(
        &RELEASES,
        &old.releases,
        &new.releases,
        |r| vec![Some(r.project_id.clone()), Some(r.pack_sha256.clone())],
        &mut w,
    )?;
    diff_map(&SERIALS, &old.serials, &new.serials, |_| vec![], &mut w)?;
    diff_map(&TESTS, &old.tests, &new.tests, |_| vec![], &mut w)?;
    diff_map(
        &SSO_REQUESTS,
        &old.sso_requests,
        &new.sso_requests,
        |_| vec![],
        &mut w,
    )?;
    Ok(w)
}

async fn apply(c: &mut PgConnection, writes: Vec<Write>) -> Result<(), sqlx::Error> {
    for w in writes {
        match w {
            Write::Delete { table, id } => {
                sqlx::query(AssertSqlSafe(format!(
                    "DELETE FROM {} WHERE id = $1",
                    table.name
                )))
                .bind(id)
                .execute(&mut *c)
                .await?;
            }
            Write::Upsert {
                table,
                id,
                doc,
                extra,
            } => {
                let mut q = sqlx::query(AssertSqlSafe(table.upsert_sql()))
                    .bind(id)
                    .bind(doc);
                for x in extra {
                    q = q.bind(x);
                }
                q.execute(&mut *c).await?;
            }
        }
    }
    Ok(())
}

/// The meta row.
#[derive(Debug, Clone)]
struct Meta {
    state_schema: String,
    generation: i64,
    next_project: i64,
    next_analysis: i64,
    next_notification: i64,
    next_release: i64,
    state_sha256: String,
    seal: Vec<u8>,
}

fn int(n: u64, what: &str) -> Result<i64, String> {
    i64::try_from(n).map_err(|_| format!("{what} {n} is too large for the database"))
}

fn uint<T: TryFrom<i64>>(n: i64, what: &str) -> Result<T, String> {
    T::try_from(n).map_err(|_| format!("lp_meta.{what} {n} is out of range"))
}

/// Everything the state is made of, as read.
struct Snapshot {
    meta: Option<Meta>,
    rows: Vec<(&'static str, Vec<(String, String)>)>,
}

const ALL_TABLES: [&Table; 8] = [
    &USERS,
    &PROJECTS,
    &ANALYSES,
    &NOTIFICATIONS,
    &RELEASES,
    &SERIALS,
    &TESTS,
    &SSO_REQUESTS,
];

async fn read_snapshot(c: &mut PgConnection) -> Result<Snapshot, sqlx::Error> {
    let meta = sqlx::query(
        "SELECT state_schema, generation, next_project, next_analysis, next_notification, \
         next_release, state_sha256, seal FROM lp_meta WHERE id = 1",
    )
    .fetch_optional(&mut *c)
    .await?
    .map(|r| {
        Ok::<_, sqlx::Error>(Meta {
            state_schema: r.try_get(0)?,
            generation: r.try_get(1)?,
            next_project: r.try_get(2)?,
            next_analysis: r.try_get(3)?,
            next_notification: r.try_get(4)?,
            next_release: r.try_get(5)?,
            state_sha256: r.try_get(6)?,
            seal: r.try_get(7)?,
        })
    })
    .transpose()?;
    let mut rows = Vec::new();
    for t in ALL_TABLES {
        let r: Vec<(String, String)> = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT id, doc FROM {} ORDER BY id",
            t.name
        )))
        .fetch_all(&mut *c)
        .await?;
        rows.push((t.name, r));
    }
    Ok(Snapshot { meta, rows })
}

fn docs<T: DeserializeOwned>(
    snap: &Snapshot,
    table: &Table,
) -> Result<std::collections::BTreeMap<String, T>, String> {
    let mut m = std::collections::BTreeMap::new();
    if let Some((_, rows)) = snap.rows.iter().find(|r| r.0 == table.name) {
        for (id, doc) in rows {
            let v: T =
                serde_json::from_str(doc).map_err(|e| format!("{} row {id:?}: {e}", table.name))?;
            m.insert(id.clone(), v);
        }
    }
    Ok(m)
}

/// The state the rows make up (the empty state when there is no meta row).
fn assemble(snap: &Snapshot) -> Result<State, String> {
    let Some(meta) = &snap.meta else {
        return Ok(State::default());
    };
    let s = State {
        schema: meta.state_schema.clone(),
        users: docs(snap, &USERS)?,
        projects: docs(snap, &PROJECTS)?,
        analyses: docs(snap, &ANALYSES)?,
        next_project: uint(meta.next_project, "next_project")?,
        next_analysis: uint(meta.next_analysis, "next_analysis")?,
        notifications: docs(snap, &NOTIFICATIONS)?,
        next_notification: uint(meta.next_notification, "next_notification")?,
        releases: docs(snap, &RELEASES)?,
        next_release: uint(meta.next_release, "next_release")?,
        serials: docs(snap, &SERIALS)?,
        tests: docs(snap, &TESTS)?,
        sso_requests: docs(snap, &SSO_REQUESTS)?,
    };
    if s.schema != crate::store::STATE_SCHEMA {
        return Err(format!("lp_meta: unknown state schema {:?}", s.schema));
    }
    Ok(s)
}

async fn audit_lines(c: &mut PgConnection, upto: Option<i64>) -> Result<Vec<u8>, sqlx::Error> {
    let lines: Vec<(i64, String)> = sqlx::query_as(
        "SELECT seq, line FROM lp_audit_log WHERE $1::bigint IS NULL OR seq <= $1 ORDER BY seq",
    )
    .bind(upto)
    .fetch_all(&mut *c)
    .await?;
    let mut b = Vec::new();
    for (_, l) in lines {
        b.extend_from_slice(l.as_bytes());
        b.push(b'\n');
    }
    Ok(b)
}

async fn insert_entry(c: &mut PgConnection, e: &AuditEntry) -> Result<(), sqlx::Error> {
    let line = e.line();
    let text = String::from_utf8_lossy(line.strip_suffix(b"\n").unwrap_or(&line)).into_owned();
    sqlx::query(
        "INSERT INTO lp_audit_log (seq, entry_hash, prev_hash, ts, actor_id, action, \
         object_type, object_id, object_hash, line) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(i64::try_from(e.seq).unwrap_or(i64::MAX))
    .bind(e.entry_hash.to_hex())
    .bind(e.prev_hash.to_hex())
    .bind(e.input.ts.clone())
    .bind(e.input.actor_id.clone())
    .bind(e.input.action.clone())
    .bind(e.input.object_type.clone())
    .bind(e.input.object_id.clone())
    .bind(e.input.object_hash.to_hex())
    .bind(text)
    .execute(&mut *c)
    .await
    .map(|_| ())
}

async fn write_meta(c: &mut PgConnection, m: Meta) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO lp_meta (id, state_schema, generation, next_project, next_analysis, \
         next_notification, next_release, state_sha256, seal) \
         VALUES (1, $1, 1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (id) DO UPDATE SET state_schema = EXCLUDED.state_schema, \
         generation = lp_meta.generation + 1, next_project = EXCLUDED.next_project, \
         next_analysis = EXCLUDED.next_analysis, next_notification = EXCLUDED.next_notification, \
         next_release = EXCLUDED.next_release, state_sha256 = EXCLUDED.state_sha256, \
         seal = EXCLUDED.seal RETURNING generation",
    )
    .bind(m.state_schema)
    .bind(m.next_project)
    .bind(m.next_analysis)
    .bind(m.next_notification)
    .bind(m.next_release)
    .bind(m.state_sha256)
    .bind(m.seal)
    .fetch_one(&mut *c)
    .await
}

fn meta_of(state: &State, digest: Sha256Digest, seal: Vec<u8>) -> Result<Meta, String> {
    Ok(Meta {
        state_schema: state.schema.clone(),
        generation: 0,
        next_project: int(u64::from(state.next_project), "next_project")?,
        next_analysis: int(u64::from(state.next_analysis), "next_analysis")?,
        next_notification: int(state.next_notification, "next_notification")?,
        next_release: int(state.next_release, "next_release")?,
        state_sha256: digest.to_hex(),
        seal,
    })
}

// ---------------------------------------------------------------- sessions, lockout, jobs

/// A session as a row document (`lp_sessions.doc`; ADR-0051). The row key is the SHA-256 of
/// the cookie token, never the token.
#[derive(Debug, Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SessionDoc {
    actor_id: String,
    csrf_token: String,
    created_at: u64,
    last_seen: u64,
    method: String,
    reauth_at: Option<u64>,
    /// A pending link proof (ADR-0056 §2); absent in rows written before it existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    link_proof_at: Option<u64>,
    /// The ID token of a single sign-on session, kept only as the logout hint.
    id_token: Option<String>,
}

impl SessionDoc {
    fn of(s: &lp_auth::Session) -> Self {
        Self {
            actor_id: s.actor_id.clone(),
            csrf_token: s.csrf_token.clone(),
            created_at: s.created_at,
            last_seen: s.last_seen,
            method: s.method.as_str().to_owned(),
            reauth_at: s.reauth_at,
            link_proof_at: s.link_proof_at,
            id_token: s.id_token.as_ref().map(|h| h.0.to_string()),
        }
    }

    fn session(self) -> Result<lp_auth::Session, String> {
        let method = match self.method.as_str() {
            "password" => lp_auth::AuthMethod::Password,
            "sso" => lp_auth::AuthMethod::Sso,
            other => return Err(format!("lp_sessions: unknown method {other:?}")),
        };
        Ok(lp_auth::Session {
            actor_id: self.actor_id,
            csrf_token: self.csrf_token,
            created_at: self.created_at,
            last_seen: self.last_seen,
            method,
            reauth_at: self.reauth_at,
            link_proof_at: self.link_proof_at,
            id_token: self
                .id_token
                .map(|t| lp_auth::Hidden(zeroize::Zeroizing::new(t))),
        })
    }
}

/// The lockout bookkeeping of one name as a row document (`lp_lockout.doc`).
#[derive(Debug, Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct AttemptsDoc {
    failures: u32,
    last: u64,
    in_flight: u32,
    flight_at: u64,
}

/// One change to the runtime tables.
enum RtWrite {
    Session {
        key: String,
        actor: String,
        doc: String,
    },
    SessionGone(String),
    Lockout {
        name: String,
        doc: String,
    },
    LockoutGone(String),
    Job {
        id: String,
        owner: String,
        doc: String,
    },
    JobGone(String),
}

/// The rows that differ between what was last read or written and what `inner` holds now.
fn runtime_writes(old: &Runtime, inner: &Inner) -> Result<Vec<RtWrite>, String> {
    let mut w = Vec::new();
    let sessions = inner.sessions.entries();
    for k in old.sessions.keys().filter(|k| !sessions.contains_key(*k)) {
        w.push(RtWrite::SessionGone(k.clone()));
    }
    for (k, s) in sessions {
        if old.sessions.get(k) != Some(s) {
            w.push(RtWrite::Session {
                key: k.clone(),
                actor: s.actor_id.clone(),
                doc: json(&SessionDoc::of(s))?,
            });
        }
    }
    let lockout = inner.lockout.entries();
    for k in old.lockout.keys().filter(|k| !lockout.contains_key(*k)) {
        w.push(RtWrite::LockoutGone(k.clone()));
    }
    for (k, a) in lockout {
        if old.lockout.get(k) != Some(a) {
            w.push(RtWrite::Lockout {
                name: k.clone(),
                doc: json(&AttemptsDoc {
                    failures: a.failures,
                    last: a.last,
                    in_flight: a.in_flight,
                    flight_at: a.flight_at,
                })?,
            });
        }
    }
    for k in old.jobs.keys().filter(|k| !inner.jobs.contains_key(*k)) {
        w.push(RtWrite::JobGone(k.clone()));
    }
    for (k, j) in &inner.jobs {
        if old.jobs.get(k) != Some(j) {
            w.push(RtWrite::Job {
                id: k.clone(),
                owner: j.owner.clone(),
                doc: json(j)?,
            });
        }
    }
    Ok(w)
}

fn json<T: Serialize>(v: &T) -> Result<String, String> {
    serde_json::to_string(v).map_err(|e| e.to_string())
}

async fn apply_runtime(c: &mut PgConnection, writes: Vec<RtWrite>) -> Result<i64, sqlx::Error> {
    for w in writes {
        let q = match w {
            RtWrite::Session { key, actor, doc } => sqlx::query(
                "INSERT INTO lp_sessions (key, actor_id, doc) VALUES ($1, $2, $3) \
                 ON CONFLICT (key) DO UPDATE SET actor_id = EXCLUDED.actor_id, doc = EXCLUDED.doc",
            )
            .bind(key)
            .bind(actor)
            .bind(doc),
            RtWrite::SessionGone(key) => {
                sqlx::query("DELETE FROM lp_sessions WHERE key = $1").bind(key)
            }
            RtWrite::Lockout { name, doc } => sqlx::query(
                "INSERT INTO lp_lockout (name, doc) VALUES ($1, $2) \
                 ON CONFLICT (name) DO UPDATE SET doc = EXCLUDED.doc",
            )
            .bind(name)
            .bind(doc),
            RtWrite::LockoutGone(name) => {
                sqlx::query("DELETE FROM lp_lockout WHERE name = $1").bind(name)
            }
            RtWrite::Job { id, owner, doc } => sqlx::query(
                "INSERT INTO lp_jobs (id, owner, doc) VALUES ($1, $2, $3) \
                 ON CONFLICT (id) DO UPDATE SET doc = EXCLUDED.doc",
            )
            .bind(id)
            .bind(owner)
            .bind(doc),
            RtWrite::JobGone(id) => sqlx::query("DELETE FROM lp_jobs WHERE id = $1").bind(id),
        };
        q.execute(&mut *c).await?;
    }
    sqlx::query_scalar(
        "UPDATE lp_runtime SET generation = generation + 1 WHERE id = 1 RETURNING generation",
    )
    .fetch_one(&mut *c)
    .await
}

type RuntimeRows = (
    Vec<(String, String)>,
    Vec<(String, String)>,
    Vec<(String, String)>,
);

async fn read_runtime(c: &mut PgConnection) -> Result<RuntimeRows, sqlx::Error> {
    let s = sqlx::query_as("SELECT key, doc FROM lp_sessions ORDER BY key")
        .fetch_all(&mut *c)
        .await?;
    let l = sqlx::query_as("SELECT name, doc FROM lp_lockout ORDER BY name")
        .fetch_all(&mut *c)
        .await?;
    let j = sqlx::query_as("SELECT id, doc FROM lp_jobs ORDER BY id")
        .fetch_all(&mut *c)
        .await?;
    Ok((s, l, j))
}

fn runtime_of(rows: RuntimeRows) -> Result<Runtime, String> {
    let (s, l, j) = rows;
    let mut rt = Runtime::default();
    for (k, doc) in s {
        let d: SessionDoc =
            serde_json::from_str(&doc).map_err(|e| format!("lp_sessions row: {e}"))?;
        rt.sessions.insert(k, d.session()?);
    }
    for (k, doc) in l {
        let d: AttemptsDoc =
            serde_json::from_str(&doc).map_err(|e| format!("lp_lockout row {k:?}: {e}"))?;
        rt.lockout.insert(
            k,
            lp_auth::Attempts {
                failures: d.failures,
                last: d.last,
                in_flight: d.in_flight,
                flight_at: d.flight_at,
            },
        );
    }
    for (k, doc) in j {
        let job: crate::JobEntry =
            serde_json::from_str(&doc).map_err(|e| format!("lp_jobs row {k:?}: {e}"))?;
        rt.jobs.insert(k, job);
    }
    Ok(rt)
}

// ---------------------------------------------------------------- the audit log

/// The audit log in `lp_audit_log`.
#[derive(Debug)]
pub(crate) struct DbAudit {
    pg: Arc<Pg>,
    head: AuditEntry,
    /// The head as last committed.
    committed: AuditEntry,
}

impl DbAudit {
    /// Appends inside the open transaction.
    pub(crate) fn append(&mut self, input: EntryInput) -> Result<AuditEntry, String> {
        let e = AuditEntry::new(Some(&self.head), input).map_err(|e| e.to_string())?;
        let row = e.clone();
        pg_run!(self.pg, |c| { insert_entry(c, &row).await })
            .map_err(|err| format!("audit log: {err}"))?;
        self.head = e.clone();
        Ok(e)
    }

    pub(crate) fn head(&self) -> &AuditEntry {
        &self.head
    }

    pub(crate) fn log_bytes(&self) -> Result<Vec<u8>, String> {
        let upto = i64::try_from(self.head.seq).ok();
        pg_run!(self.pg, |c| { audit_lines(c, upto).await })
    }

    pub(crate) fn uncommitted(&self) -> bool {
        self.head.seq != self.committed.seq
    }
}

// ---------------------------------------------------------------- the backend

/// The PostgreSQL store.
#[derive(Debug)]
pub(crate) struct PgBackend {
    pg: Arc<Pg>,
    migration: Option<PgConnectOptions>,
    app_role: Option<String>,
    session: Session,
    key: PublicKey,
}

impl PgBackend {
    /// Reads the connection settings and starts the worker (no connection yet).
    ///
    /// # Errors
    /// A missing or unreadable connection string.
    pub(crate) fn new(cfg: &PgConfig, key: PublicKey) -> Result<Self, String> {
        cfg.check()?;
        let opts = connect_options(
            cfg.url_file.as_deref(),
            cfg.url_env.as_deref(),
            "connection string",
        )?
        .ok_or("store: url_file or url_env is required")?;
        let migration = connect_options(
            cfg.migration_url_file.as_deref(),
            cfg.migration_url_env.as_deref(),
            "migration connection string",
        )?;
        let session = Session {
            connect_timeout: Duration::from_secs(cfg.connect_timeout_secs),
            lock_timeout_secs: cfg.lock_timeout_secs,
        };
        Ok(Self {
            pg: Arc::new(Pg::start(opts, session)?),
            migration,
            app_role: cfg.app_role.clone(),
            session,
            key,
        })
    }

    /// Migrates (with the migration connection if configured, then grants the server's role),
    /// or checks that the schema is current.
    fn prepare_schema(&self) -> Result<(), String> {
        match &self.migration {
            Some(opts) => {
                let owner = Pg::start(opts.clone(), self.session)?;
                migrate(&owner).map_err(|e| format!("PostgreSQL store (migration role): {e}"))?;
                if let Some(role) = &self.app_role {
                    grant(&owner, role)
                        .map_err(|e| format!("PostgreSQL store: granting {role}: {e}"))?;
                }
                let latest = schema_version();
                let v: Option<i32> = pg_run!(self.pg, |c| {
                    sqlx::query_scalar("SELECT max(version) FROM lp_schema_migrations")
                        .fetch_one(&mut *c)
                        .await
                })
                .map_err(|e| format!("PostgreSQL store: {e}"))?;
                if v != Some(latest) {
                    return Err(format!(
                        "PostgreSQL store: the server's role sees schema version {v:?}, expected {latest} (does the connection string name the same database as the migration connection string?)"
                    ));
                }
            }
            None => {
                migrate(&self.pg).map_err(|e| format!("PostgreSQL store: {e}"))?;
            }
        }
        // ADR-0010 decision 3: the server's role should not be able to change the log.
        let writable: bool = pg_run!(self.pg, |c| {
            sqlx::query_scalar(
                "SELECT has_table_privilege('lp_audit_log', 'UPDATE') \
                 OR has_table_privilege('lp_audit_log', 'DELETE') \
                 OR has_table_privilege('lp_audit_log', 'TRUNCATE') \
                 OR pg_has_role((SELECT relowner FROM pg_class WHERE oid = 'lp_audit_log'::regclass), 'USAGE')",
            )
            .fetch_one(&mut *c)
            .await
        })
        .map_err(|e| format!("PostgreSQL store: {e}"))?;
        if writable {
            log_line(
                "PostgreSQL store: the server's database role owns or may change the audit table; append-only then rests on the trigger alone. Use a separate migration role (store.migration_url_file, store.app_role; docs/user-guide/postgresql-store.md)",
            );
        }
        Ok(())
    }

    /// Re-reads the state, the seal and the audit head inside the open transaction (another
    /// server process committed). The seal must name the rows' state and the log's head.
    fn reload(&self, inner: &mut Inner) -> Result<(), String> {
        let (snap, head_line) = pg_run!(self.pg, |c| {
            let snap = read_snapshot(c).await?;
            let head: Option<String> =
                sqlx::query_scalar("SELECT line FROM lp_audit_log ORDER BY seq DESC LIMIT 1")
                    .fetch_optional(&mut *c)
                    .await?;
            Ok((snap, head))
        })?;
        let state = assemble(&snap)?;
        let head_line = head_line.ok_or("the audit log table is empty")?;
        let head = AuditEntry::from_line(head_line.as_bytes())
            .map_err(|e| format!("audit log head: {e}"))?;
        let bytes = state.to_bytes()?;
        let digest = lp_canon::sha256(&bytes);
        if let Some(meta) = &snap.meta {
            let (sealed, seq, hash) = integrity::seal_parts(&meta.seal, &self.key)?;
            if sealed != digest || seq != head.seq || hash != head.entry_hash {
                return Err(
                    "the state in the database does not match its seal: it was changed outside the server; stop every server and check the database (lp-server verify-store)"
                        .to_owned(),
                );
            }
        }
        inner.tx.generation = snap.meta.as_ref().map_or(0, |m| m.generation);
        inner.tx.committed = Some(Box::new(state.clone()));
        inner.state = state;
        inner.state_sha256 = snap.meta.as_ref().map(|_| digest);
        inner.audit = Audit::Db(DbAudit {
            pg: Arc::clone(&self.pg),
            head: head.clone(),
            committed: head,
        });
        Ok(())
    }

    fn rollback_unlock(&self) -> Result<(), String> {
        pg_run!(self.pg, |c| {
            sqlx::raw_sql("ROLLBACK; SELECT pg_advisory_unlock_all()")
                .execute(&mut *c)
                .await
                .map(|_| ())
        })
    }
}

impl StoreBackend for PgBackend {
    fn kind(&self) -> &'static str {
        "postgres"
    }

    fn store_events(&self, inner: &Inner, now: &str) -> Result<Vec<EntryInput>, String> {
        migration_entries(&self.pg, &inner.audit.log_bytes()?, now)
    }

    #[allow(
        clippy::too_many_lines,
        reason = "the start-up rules in one place, in the order they are checked (as the file store)"
    )]
    fn open(
        &self,
        config: &Config,
        signer: &FileSigner,
        now: &str,
        check: Check,
    ) -> Result<Loaded, String> {
        self.prepare_schema()?;
        let key = signer.public_key();
        let restore = "Refusing to start; restore the database and the data folder from the backup (docs/user-guide/postgresql-store.md), or check the state and run `lp-server reseal --config <file>` (audited) with every server stopped";
        let table = "PostgreSQL table lp_audit_log";
        let (snap, mut log) = pg_run!(self.pg, |c| {
            let snap = read_snapshot(c).await?;
            let log = audit_lines(c, None).await?;
            Ok((snap, log))
        })
        .map_err(|e| format!("PostgreSQL store: {e}"))?;
        let cp_path = config.checkpoint_dir().join(integrity::CHECKPOINT_FILE);
        let cp_exists = std::fs::symlink_metadata(&cp_path).is_ok();
        if log.is_empty() {
            if snap.meta.is_some() || cp_exists {
                return Err(format!(
                    "{table}: empty although {}: the audit trail was deleted; restore the database from the backup (the server does not start a new trail)",
                    if snap.meta.is_some() {
                        "the database holds a state"
                    } else {
                        "an audit checkpoint exists in the data folder"
                    }
                ));
            }
            let g = AuditEntry::genesis(&key, env!("CARGO_PKG_VERSION"), SERVER_ACTOR, now)
                .map_err(|e| e.to_string())?;
            let row = g.clone();
            pg_run!(self.pg, |c| { insert_entry(c, &row).await })
                .map_err(|e| format!("PostgreSQL store: genesis entry: {e}"))?;
            log = g.line();
        }
        let entries = lp_evidence::audit::verify_chain(&log).map_err(|e| {
            format!(
                "{table}: {e}; the audit trail was changed: restore the database from the backup"
            )
        })?;
        let head = entries.last().cloned().ok_or("empty audit log")?;
        let beyond_genesis = head.seq > 0;
        for cp in integrity::checkpoint_paths(
            config.checkpoint_dir(),
            config.audit_checkpoint_copy.as_deref(),
        ) {
            match std::fs::read(&cp) {
                Ok(b) => {
                    let v = lp_evidence::audit::verify_log(&log, Some((&b, &key)));
                    if !v.passed() {
                        return Err(format!(
                            "{table}: does not match its signed checkpoint {} ({}); the audit trail was cut or rewritten: restore the database from the backup",
                            cp.display(),
                            v.checks
                                .iter()
                                .filter(|c| c.status == lp_evidence::Status::Failed)
                                .map(|c| format!("{}: {}", c.name, c.detail))
                                .collect::<Vec<_>>()
                                .join("; ")
                        ));
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    if cp != cp_path {
                        log_line(&format!(
                            "audit checkpoint copy {} not found (first use of the copy folder?); it is written now",
                            cp.display()
                        ));
                    }
                }
                Err(e) => return Err(format!("{}: {e}", cp.display())),
            }
        }
        if beyond_genesis && !cp_exists {
            let msg = format!(
                "{}: missing although the audit log has {} entries (a deleted checkpoint would let a cut of the log go unnoticed)",
                cp_path.display(),
                head.seq.saturating_add(1)
            );
            if check == Check::Strict {
                return Err(format!("{msg}. {restore}"));
            }
            log_line(&format!("{msg}; resealing writes a new one"));
        }
        if snap.meta.is_none() && beyond_genesis {
            let msg = "PostgreSQL table lp_meta: no state although the audit log has entries beyond genesis (the server would start with no accounts and reuse ids)";
            if check == Check::Strict {
                return Err(format!("{msg}. {restore}"));
            }
            log_line(&format!("{msg}; resealing an empty state"));
        }
        let state = assemble(&snap)?;
        let bytes = state.to_bytes()?;
        if let Some(meta) = &snap.meta {
            match integrity::check_seal(&meta.seal, &bytes, &key, &entries) {
                Ok(integrity::SealMatch::Current) => {}
                Ok(integrity::SealMatch::Previous) => {
                    let msg = "the state in the database is the one before the last seal: it was put back one step";
                    if check == Check::Strict {
                        return Err(format!("{msg}. {restore}"));
                    }
                    log_line(&format!("{msg} (resealing)"));
                }
                Err(e) if check == Check::Strict => {
                    return Err(format!(
                        "PostgreSQL state: {}. {restore}",
                        e.replace("state.json", "the state in the database")
                    ));
                }
                Err(e) => log_line(&format!("state seal: {e} (resealing)")),
            }
        }
        let digest = snap.meta.as_ref().map(|_| lp_canon::sha256(&bytes));
        log_line(&format!(
            "PostgreSQL store: schema version {}, {} audit entries, {} analyses",
            schema_version(),
            entries.len(),
            state.analyses.len()
        ));
        Ok(Loaded {
            audit: Audit::Db(DbAudit {
                pg: Arc::clone(&self.pg),
                head: head.clone(),
                committed: head,
            }),
            tx: TxState {
                generation: snap.meta.as_ref().map_or(0, |m| m.generation),
                committed: Some(Box::new(state.clone())),
                ..TxState::default()
            },
            state,
            state_sha256: digest,
        })
    }

    fn begin(&self, inner: &mut Inner) -> Result<(), String> {
        if inner.tx.open {
            return Ok(());
        }
        let (generation, runtime): (Option<i64>, Option<i64>) = pg_run!(self.pg, |c| {
            sqlx::query("SELECT pg_advisory_lock($1)")
                .bind(STATE_LOCK)
                .execute(&mut *c)
                .await?;
            let r = async {
                sqlx::raw_sql("BEGIN").execute(&mut *c).await?;
                sqlx::query_as(
                    "SELECT (SELECT generation FROM lp_meta WHERE id = 1), \
                     (SELECT generation FROM lp_runtime WHERE id = 1)",
                )
                .fetch_one(&mut *c)
                .await
            }
            .await;
            if r.is_err() {
                let _ = sqlx::raw_sql("ROLLBACK; SELECT pg_advisory_unlock_all()")
                    .execute(&mut *c)
                    .await;
            }
            r
        })?;
        inner.tx.open = true;
        if generation.unwrap_or(0) != inner.tx.generation
            && let Err(e) = self.reload(inner)
        {
            inner.tx.open = false;
            let _ = self.rollback_unlock();
            return Err(e);
        }
        // Sessions, lockout and jobs another process changed (ADR-0051).
        if runtime != inner.tx.runtime_generation || inner.tx.runtime.is_none() {
            match pg_run!(self.pg, |c| { read_runtime(c).await }).and_then(runtime_of) {
                Ok(rt) => {
                    inner.tx.runtime = Some(Box::new(rt.clone()));
                    inner.tx.runtime_generation = runtime;
                    rt.install(inner);
                }
                Err(e) => {
                    inner.tx.open = false;
                    let _ = self.rollback_unlock();
                    return Err(e);
                }
            }
        }
        Ok(())
    }

    fn persist(&self, inner: &mut Inner, signer: &FileSigner, now: &str) -> Result<(), String> {
        if !inner.tx.open {
            return Err("internal: persist outside a critical section".to_owned());
        }
        let empty = State::default();
        let old = inner.tx.committed.as_deref().unwrap_or(&empty);
        let writes = diff(old, &inner.state)?;
        let bytes = inner.state.to_bytes()?;
        let digest = lp_canon::sha256(&bytes);
        let seal = integrity::seal(&bytes, inner.state_sha256, inner.audit.head(), now, signer)?;
        let meta = meta_of(&inner.state, digest, seal)?;
        let committed = pg_run!(self.pg, |c| {
            apply(c, writes).await?;
            let g = write_meta(c, meta).await?;
            sqlx::raw_sql("COMMIT").execute(&mut *c).await?;
            Ok(g)
        })?;
        inner.tx.generation = committed;
        inner.tx.committed = Some(Box::new(inner.state.clone()));
        inner.state_sha256 = Some(digest);
        if let Audit::Db(d) = &mut inner.audit {
            d.committed = d.head.clone();
        }
        // The critical section goes on (more entries may follow): a new transaction under
        // the same advisory lock.
        if let Err(e) = pg_run!(self.pg, |c| {
            sqlx::raw_sql("BEGIN").execute(&mut *c).await.map(|_| ())
        }) {
            inner.tx.open = false;
            inner.tx.unavailable = Some(e);
        }
        Ok(())
    }

    fn end(&self, inner: &mut Inner) {
        if !inner.tx.open {
            return;
        }
        inner.tx.open = false;
        let dirty = inner.audit.uncommitted()
            || inner
                .tx
                .committed
                .as_deref()
                .is_some_and(|c| *c != inner.state);
        // Sessions, lockout and jobs changed in this critical section are written after the
        // state transaction ends (also when it is rolled back: a failed sign-in still counts),
        // still under the advisory lock (ADR-0051).
        let writes = match &inner.tx.runtime {
            Some(old) if !old.same_as(inner) => runtime_writes(old, inner),
            _ => Ok(Vec::new()),
        };
        let ended = match writes {
            Err(e) => Err(e),
            Ok(w) if w.is_empty() => self.rollback_unlock().map(|()| None),
            Ok(w) => pg_run!(self.pg, |c| {
                sqlx::raw_sql("ROLLBACK; BEGIN").execute(&mut *c).await?;
                let r = apply_runtime(c, w).await;
                let end = match &r {
                    Ok(_) => "COMMIT; SELECT pg_advisory_unlock_all()",
                    Err(_) => "ROLLBACK; SELECT pg_advisory_unlock_all()",
                };
                sqlx::raw_sql(end).execute(&mut *c).await?;
                r.map(Some)
            }),
        };
        match ended {
            Ok(None) => {}
            Ok(Some(g)) => {
                inner.tx.runtime = Some(Box::new(Runtime::of(inner)));
                inner.tx.runtime_generation = Some(g);
            }
            Err(e) => {
                // Read everything again at the next critical section.
                inner.tx.runtime = None;
                inner.tx.runtime_generation = None;
                let _ = self.rollback_unlock();
                log_line(&format!("PostgreSQL store: ending a transaction: {e}"));
            }
        }
        if dirty {
            if let Some(c) = &inner.tx.committed {
                inner.state = (**c).clone();
            }
            if let Audit::Db(d) = &mut inner.audit {
                d.head = d.committed.clone();
            }
            inner.tx.checkpoint_due = false;
            log_line(
                "PostgreSQL store: a change that was not saved was rolled back (the request failed before saving)",
            );
        }
    }
}

// ---------------------------------------------------------------- import, verification, tests

/// What [`import_file_store`] copied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportReport {
    /// Audit entries copied.
    pub audit_entries: u64,
    /// Audit entries appended after the copied ones: `store-import` and one
    /// `store-migration` per migration of the database (ADR-0047).
    pub audit_added: u64,
    /// SHA-256 of the state (the bytes of `state.json`).
    pub state_sha256: String,
    /// Objects copied into the target data folder (0 when it is the same folder).
    pub objects_copied: u64,
}

/// Copies a checked file store (`from`: its data folder) into an empty PostgreSQL store,
/// verbatim: the same audit lines (so every checkpoint and every approval's audit anchor still
/// verifies), the same state (re-sealed at the same head), and the CAS objects into the
/// configured data folder. Refuses a database that holds a state or an audit entry.
///
/// # Errors
/// The source does not verify, the target is not empty, I/O or database errors.
pub(crate) fn import_file_store(
    config: &Config,
    from: &Path,
    signer: &FileSigner,
    now: &str,
) -> Result<ImportReport, String> {
    let crate::config::StoreConfig::Postgres(pg) = &config.store else {
        return Err("store-import: the configuration's store is not postgres".to_owned());
    };
    // No server may use the source data folder meanwhile (ADR-0051).
    let _source_lock = crate::lock_data_dir(from)?;
    let mut src_cfg = config.clone();
    src_cfg.data_dir = from.to_path_buf();
    src_cfg.store = crate::config::StoreConfig::file();
    let src = super::file::FileBackend {
        dir: from.to_path_buf(),
    }
    .open(&src_cfg, signer, now, Check::Strict)?;
    let log = src.audit.log_bytes()?;
    let entries = lp_evidence::audit::verify_chain(&log).map_err(|e| e.to_string())?;
    let head = entries.last().cloned().ok_or("empty audit log")?;
    let target = PgBackend::new(pg, signer.public_key())?;
    target.prepare_schema()?;
    let (has_meta, has_log): (bool, bool) = pg_run!(target.pg, |c| {
        let m: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM lp_meta)")
            .fetch_one(&mut *c)
            .await?;
        let l: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM lp_audit_log)")
            .fetch_one(&mut *c)
            .await?;
        Ok((m, l))
    })?;
    if has_meta || has_log {
        return Err(
            "store-import: the PostgreSQL database already holds a state or an audit log; import only into an empty database"
                .to_owned(),
        );
    }
    let bytes = src.state.to_bytes()?;
    let digest = lp_canon::sha256(&bytes);
    let n = u64::try_from(entries.len()).unwrap_or(u64::MAX);
    // ADR-0047 (ADR-0044 F-6): after the verbatim lines, the import itself and the
    // migrations this database received, so the chain names how the store came to be. Up to
    // the source head the log is byte-identical to the file store's `audit.log`.
    let mut added = vec![
        AuditEntry::new(Some(&head), import_entry(&head, &log, n, &digest, now))
            .map_err(|e| e.to_string())?,
    ];
    for input in migration_entries(&target.pg, &log, now)? {
        let prev = added.last().unwrap_or(&head);
        added.push(AuditEntry::new(Some(prev), input).map_err(|e| e.to_string())?);
    }
    let last = added.last().unwrap_or(&head);
    let seal = integrity::seal(&bytes, None, last, now, signer)?;
    let meta = meta_of(&src.state, digest, seal)?;
    let writes = diff(&State::default(), &src.state)?;
    let audit_added = u64::try_from(added.len()).unwrap_or(u64::MAX);
    pg_run!(target.pg, |c| {
        let mut t = c.begin().await?;
        for e in entries.iter().chain(&added) {
            insert_entry(&mut t, e).await?;
        }
        apply(&mut t, writes).await?;
        write_meta(&mut t, meta).await?;
        t.commit().await
    })?;
    // Objects into the configured object store and the checkpoint into its folder
    // (`store.cas_dir`, else the data folder; ADR-0051).
    let mut copied = 0;
    let same = |to: &Path| std::fs::canonicalize(from).ok() == std::fs::canonicalize(to).ok();
    if !same(config.cas_root()) {
        let from_cas = lp_cas::Store::open(from).map_err(|e| e.to_string())?;
        let to = crate::store::Objects::open(config.cas_root())?;
        for k in from_cas.list().map_err(|e| e.to_string())? {
            let b = from_cas.get(&k).map_err(|e| e.to_string())?;
            to.put(&b)?;
            copied += 1;
        }
    }
    crate::prepare_data_dir(&config.data_dir)?;
    if !same(config.checkpoint_dir()) {
        let cp = from.join(integrity::CHECKPOINT_FILE);
        if let Ok(b) = std::fs::read(&cp) {
            crate::store::write_atomic(
                &config.checkpoint_dir().join(integrity::CHECKPOINT_FILE),
                &b,
            )?;
        }
    }
    Ok(ImportReport {
        audit_entries: n,
        audit_added,
        state_sha256: digest.to_hex(),
        objects_copied: copied,
    })
}

/// Audit action of a file store imported into the PostgreSQL store (ADR-0047).
pub(crate) const IMPORT_ACTION: &str = "store-import";

/// The `store-import` entry (actor: the operator at the host, as for the other offline
/// commands): object hash the SHA-256 of the imported `audit.log` bytes; details the number
/// of entries copied, the source head and the SHA-256 of the state. No path of the host.
fn import_entry(
    head: &AuditEntry,
    log: &[u8],
    entries: u64,
    state: &Sha256Digest,
    now: &str,
) -> EntryInput {
    let mut d = lp_canon::Object::new();
    d.insert("from", "file");
    d.insert("to", "postgres");
    d.insert(
        "entries",
        lp_canon::Int::try_from(entries).map_or(lp_canon::Value::Null, lp_canon::Value::Int),
    );
    d.insert(
        "source_head_seq",
        lp_canon::Int::try_from(head.seq).map_or(lp_canon::Value::Null, lp_canon::Value::Int),
    );
    d.insert("source_head_hash", head.entry_hash.to_hex());
    d.insert("state_sha256", state.to_hex());
    d.insert("channel", "offline");
    EntryInput {
        ts: now.to_owned(),
        actor_id: crate::LOCAL_OPERATOR.to_owned(),
        action: IMPORT_ACTION.to_owned(),
        object_type: "store".to_owned(),
        object_id: "postgres".to_owned(),
        object_hash: lp_canon::sha256(log),
        details: d,
    }
}

/// Test support: a fresh database per test on the cluster named by `LP_TEST_PG_URL` (a
/// superuser connection string; `just test-pg`), with the server's role `lp_test_app` apart
/// from the owner that migrates. Connection strings go to 0600 files under `dir`.
///
/// # Errors
/// The cluster cannot be reached.
#[doc(hidden)]
pub fn test_store(admin_url: &str, name: &str, dir: &Path) -> Result<PgConfig, String> {
    let db: String = std::iter::once("lp_t_".to_owned())
        .chain(name.chars().map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase().to_string()
            } else {
                "_".to_owned()
            }
        }))
        .collect::<String>()
        .chars()
        .take(63)
        .collect();
    let admin: PgConnectOptions = admin_url
        .parse()
        .map_err(|_| "LP_TEST_PG_URL is not a valid connection string".to_owned())?;
    let pg = Pg::start(
        admin,
        Session {
            connect_timeout: Duration::from_secs(10),
            lock_timeout_secs: 30,
        },
    )?;
    let db2 = db.clone();
    pg_run!(pg, |c| {
        sqlx::raw_sql(AssertSqlSafe(format!(
            "DROP DATABASE IF EXISTS \"{db2}\" WITH (FORCE)"
        )))
        .execute(&mut *c)
        .await?;
        sqlx::raw_sql(AssertSqlSafe(format!("CREATE DATABASE \"{db2}\"")))
            .execute(&mut *c)
            .await?;
        sqlx::raw_sql(
            "DO $$ BEGIN CREATE ROLE lp_test_app LOGIN; \
             EXCEPTION WHEN duplicate_object OR unique_violation THEN NULL; END $$",
        )
        .execute(&mut *c)
        .await
        .map(|_| ())
    })?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let write = |file: &str, url: String| -> Result<PathBuf, String> {
        let p = dir.join(file);
        let mut o = crate::store::private_file();
        o.write(true).create(true).truncate(true);
        let mut f = o.open(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        std::io::Write::write_all(&mut f, url.as_bytes())
            .map_err(|e| format!("{}: {e}", p.display()))?;
        Ok(p)
    };
    let owner = write("pg-owner.url", with_user_db(admin_url, None, &db)?)?;
    let app = write(
        "pg-app.url",
        with_user_db(admin_url, Some("lp_test_app"), &db)?,
    )?;
    let mut cfg = PgConfig::with_url_file(app);
    cfg.migration_url_file = Some(owner);
    cfg.app_role = Some("lp_test_app".to_owned());
    Ok(cfg)
}

/// Test support: changes the state rows the way someone with database rights would, outside
/// the server (no seal, no audit entry), so the tests can check that the server notices.
///
/// # Errors
/// The database cannot be reached, or `f` makes the state invalid.
#[doc(hidden)]
pub fn tamper_state(cfg: &PgConfig, f: impl FnOnce(&mut serde_json::Value)) -> Result<(), String> {
    let opts = connect_options(
        cfg.url_file.as_deref(),
        cfg.url_env.as_deref(),
        "connection string",
    )?
    .ok_or("no connection string")?;
    let pg = Pg::start(
        opts,
        Session {
            connect_timeout: Duration::from_secs(10),
            lock_timeout_secs: 30,
        },
    )?;
    let snap = pg_run!(pg, |c| { read_snapshot(c).await })?;
    let old = assemble(&snap)?;
    let mut v = serde_json::to_value(&old).map_err(|e| e.to_string())?;
    f(&mut v);
    let new: State = serde_json::from_value(v).map_err(|e| e.to_string())?;
    let writes = diff(&old, &new)?;
    pg_run!(pg, |c| { apply(c, writes).await })
}

/// Test support: connects with the server's connection settings of `cfg` (the same checks and
/// errors as the server) and reports whether the session runs over TLS and which version
/// (`pg_stat_ssl`).
///
/// # Errors
/// The connection string is refused, or the connection fails (no connection string in the
/// message).
#[doc(hidden)]
pub fn session_tls(cfg: &PgConfig) -> Result<(bool, Option<String>), String> {
    let opts = connect_options(
        cfg.url_file.as_deref(),
        cfg.url_env.as_deref(),
        "connection string",
    )?
    .ok_or("no connection string")?;
    let pg = Pg::start(
        opts,
        Session {
            connect_timeout: Duration::from_secs(cfg.connect_timeout_secs),
            lock_timeout_secs: cfg.lock_timeout_secs,
        },
    )?;
    pg_run!(pg, |c| {
        sqlx::query_as("SELECT ssl, version FROM pg_stat_ssl WHERE pid = pg_backend_pid()")
            .fetch_one(&mut *c)
            .await
    })
}

/// `postgres://user@host/db?q` with another user and database.
fn with_user_db(url: &str, user: Option<&str>, db: &str) -> Result<String, String> {
    let bad = || "LP_TEST_PG_URL: expected postgres://user@host:port/database".to_owned();
    let (scheme, rest) = url.split_once("://").ok_or_else(bad)?;
    let (rest, query) = match rest.split_once('?') {
        Some((r, q)) => (r, Some(q)),
        None => (rest, None),
    };
    let (authority, _) = rest.split_once('/').unwrap_or((rest, ""));
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let authority = match user {
        Some(u) => format!("{u}@{host}"),
        None => authority.to_owned(),
    };
    Ok(format!(
        "{scheme}://{authority}/{db}{}",
        query.map(|q| format!("?{q}")).unwrap_or_default()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_strings_never_appear_in_errors() {
        let dir = std::env::temp_dir().join(format!("lp-pg-url-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("bad.url");
        let mut o = crate::store::private_file();
        o.write(true).create(true).truncate(true);
        std::io::Write::write_all(&mut o.open(&p).unwrap(), b"mysql://lp:S3cretPassw0rd@h/db")
            .unwrap();
        let e = connect_options(Some(&p), None, "connection string").unwrap_err();
        assert!(!e.contains("S3cret"), "{e}");
        assert!(e.contains("postgres://"), "{e}");
        // A connection that fails names neither the password nor the string.
        std::fs::write(&p, "postgres://lp:S3cretPassw0rd@127.0.0.1:1/db").unwrap();
        let opts = connect_options(Some(&p), None, "connection string")
            .unwrap()
            .unwrap();
        let pg = Pg::start(
            opts,
            Session {
                connect_timeout: Duration::from_secs(5),
                lock_timeout_secs: 1,
            },
        )
        .unwrap();
        let e = pg_run!(pg, |c| {
            sqlx::query("SELECT 1").execute(&mut *c).await.map(|_| ())
        })
        .unwrap_err();
        assert!(!e.contains("S3cret") && !e.contains("postgres://"), "{e}");
        assert!(e.contains("cannot reach"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ADR-0051: a database on another host needs `sslmode=verify-full`; loopback and Unix
    /// sockets do not. The refusal names the source, never the string or its password.
    #[test]
    fn another_host_needs_verify_full() {
        let dir = std::env::temp_dir().join(format!("lp-pg-tls-rule-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("pg.url");
        let check = |url: &str| {
            let mut o = crate::store::private_file();
            o.write(true).create(true).truncate(true);
            std::io::Write::write_all(&mut o.open(&p).unwrap(), url.as_bytes()).unwrap();
            connect_options(Some(&p), None, "connection string").map(|_| ())
        };
        for bad in [
            "postgres://lp:S3cretPw@db.example.internal:5432/logicproof",
            "postgres://lp:S3cretPw@db.example.internal/logicproof?sslmode=prefer",
            "postgres://lp:S3cretPw@db.example.internal/logicproof?sslmode=require",
            "postgres://lp:S3cretPw@db.example.internal/logicproof?sslmode=verify-ca",
            "postgres://lp:S3cretPw@192.0.2.20/logicproof?sslmode=disable",
            "postgres://lp:S3cretPw@db.example.internal/logicproof?sslmode=verify-full&host=other.example.internal&sslmode=require",
        ] {
            let e = check(bad).unwrap_err();
            assert!(e.contains("sslmode=verify-full"), "{e}");
            assert!(!e.contains("S3cret") && !e.contains("postgres://lp"), "{e}");
        }
        for good in [
            "postgres://lp:S3cretPw@db.example.internal:5432/logicproof?sslmode=verify-full",
            "postgres://lp@db.example.internal/logicproof?sslmode=verify-full&sslrootcert=/etc/logicproof/db-ca.crt",
            "postgres://lp@127.0.0.1:5432/logicproof",
            "postgres://lp@localhost/logicproof",
            "postgres://lp@[::1]:5432/logicproof",
            "postgres://lp@%2Fvar%2Frun%2Fpostgresql/logicproof",
        ] {
            assert!(check(good).is_ok(), "{good}");
        }
        let hint = |t: &str| tls_hint(t).unwrap_or_default();
        assert!(hint("server does not support TLS").contains("does not offer TLS"));
        assert!(hint("invalid peer certificate: UnknownIssuer").contains("trusted CA"));
        assert!(hint("invalid peer certificate: NotValidForName").contains("host name"));
        assert!(tls_hint("Connection refused (os error 111)").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_connection_file_others_can_read_is_refused() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("lp-pg-mode-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("pg.url");
        std::fs::write(&p, "postgres://lp@localhost/db").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
        let e = connect_options(Some(&p), None, "connection string").unwrap_err();
        assert!(e.contains("chmod 600"), "{e}");
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(connect_options(Some(&p), None, "connection string").is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_urls_get_another_user_and_database() {
        assert_eq!(
            with_user_db("postgres://postgres@127.0.0.1:5432/postgres", None, "x").unwrap(),
            "postgres://postgres@127.0.0.1:5432/x"
        );
        assert_eq!(
            with_user_db(
                "postgres://postgres@127.0.0.1:5432/postgres?sslmode=disable",
                Some("app"),
                "x"
            )
            .unwrap(),
            "postgres://app@127.0.0.1:5432/x?sslmode=disable"
        );
        assert_eq!(
            with_user_db("postgres://localhost/postgres", Some("app"), "x").unwrap(),
            "postgres://app@localhost/x"
        );
    }

    #[test]
    fn migrations_are_numbered_from_one_without_gaps() {
        for (i, m) in MIGRATIONS.iter().enumerate() {
            assert_eq!(usize::try_from(m.0).unwrap(), i + 1);
        }
        assert_eq!(schema_version(), 2);
    }

    #[test]
    fn upsert_sql_names_every_column() {
        assert_eq!(
            ANALYSES.upsert_sql(),
            "INSERT INTO lp_analyses (id, doc, project_id, status, result_sha256) VALUES ($1, $2, $3, $4, $5) ON CONFLICT (id) DO UPDATE SET doc = EXCLUDED.doc, project_id = EXCLUDED.project_id, status = EXCLUDED.status, result_sha256 = EXCLUDED.result_sha256"
        );
    }
}
