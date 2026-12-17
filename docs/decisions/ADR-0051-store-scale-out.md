# ADR-0051: Store scale-out: shared object store, several server processes, TLS to PostgreSQL

- **Status:** Accepted by the lead 2026-12-17 (delegated per ADR-0021) for F-2, F-3 and F-4; F-1 deferred (L-47); proposed by the store scale-out agent
- **Date:** 2026-12-17
- **Deciders:** lead; proposed by the store scale-out agent
- **Related:** ADR-0044 (PostgreSQL store; follow-ups F-1 to F-4), ADR-0047 (audit entries
  for migrations), ADR-0040 (release archive), ADR-0007 (object storage), ADR-0010 (audit
  checkpoint); `services/api/DESIGN_NOTES.md` API-21, API-22; `crates/lp-cas/DESIGN_NOTES.md`
  CAS-11; `docs/user-guide/postgresql-store.md`; `deploy/backup/README.md`;
  `docs/legal/OPEN_QUESTIONS.md` L-47

## Context

ADR-0044 left four follow-ups before a customer can run lp-server on PostgreSQL in a more
demanding setup:

- F-1: an S3-compatible object store (`object_store` crate, ADR-0007);
- F-2: an object store folder separate from `data_dir`, safe for several processes;
- F-3: sessions, login lockout and analysis-job status in the database, so that several
  processes work without sticky sessions and the lockout counts across them;
- F-4: TLS to the database tested with `sslmode=verify-full`.

## Decision

1. **`store.cas_dir`** (both store kinds; optional, default `data_dir`) names the object
   store folder. It is checked at start-up: absolute, no `..`, not inside the data folder's
   `spool/`, `cache/` or `archive/`, and the data folder not inside its `objects/` or `tmp/`.
   Release archives go to `<cas root>/archive/`. On PostgreSQL the signed audit checkpoint is
   kept there as well, so every process checks against the newest one; it is written under a
   file lock and replaced only when the writer's log still holds the existing checkpoint's
   entry. A server whose object store holds none of the objects its state names refuses to
   start (a wrong `cas_dir` would otherwise show as missing results).
2. **Several writers on one object store** (lp-cas CAS-11): per-process nonce in temporary
   names, and `put` removes the other encoding of an object only when that copy does not read
   intact. The previous code could delete the intact copy another writer had just renamed
   into place (shown by a test that fails on it).
3. **One process per data folder**, enforced with an exclusive `flock` on
   `<data_dir>/lp-server.lock` (server; offline commands and `verify-store` on the file
   store). The file store therefore stays single-process and refuses a second process with a
   message that points to the PostgreSQL store.
4. **Runtime tables** (migration 0002 `runtime`, audited as `store-migration` per ADR-0047):
   `lp_sessions`, `lp_lockout`, `lp_jobs`, `lp_runtime.generation`. They are outside the
   sealed state and the audit log, as they were in memory before, so state, seal, audit log
   and records stay byte-identical between the file store and PostgreSQL. They are written at
   the end of each critical section under the existing advisory lock and re-read when the
   generation changed. Jobs carry the accepting process's `instance-id`; a process drops its
   own unfinished jobs when it starts again. A lockout reservation that is never settled
   expires after the lockout window.
5. **TLS**: a connection string naming another host without `sslmode=verify-full` is refused
   at start-up (loopback and Unix sockets exempt). TLS failures are named for the operator
   without the connection string. `just test-pg` now starts a TLS-only throwaway cluster
   (own test CA, server certificate for one DNS name, `hostssl` only) plus a plain-text
   cluster, and the whole lp-server suite runs over `sslmode=verify-full`.
6. **F-1 (S3) is not implemented.** `object_store` 0.14.3 with the `aws` feature fails `just
   deny` (banned `reqwest`, `hyper-rustls`, `hyper`/`hyper-util` client features; advisory
   RUSTSEC-2026-0543 for `chrono`). The allow-list is not widened; question L-47 records the
   options. Shared storage is a mounted folder named by `store.cas_dir`.

No HTTP route changed (`openapi.json` unchanged). No new audit action: the migration uses the
existing `store-migration`.

## Evidence (2026-12-17, PostgreSQL 16.15, TLSv1.3, Linux x86_64)

- `just test-pg`: every lp-server test binary passes over `sslmode=verify-full`, including
  `tests/pg_tls.rs` (verify-full connects; wrong CA, wrong host name, plain-text server,
  missing CA file and `sslmode=require` to another host refused; no message contains the
  password, `postgres://` or the CA folder) and `tests/multiprocess.rs` (two real `lp-server
  serve` processes: session and sign-out across, interleaved writes with unique ids and one
  chain, lockout across, job followed and result read on the other process, four-eyes across,
  third process refused; `verify-store` passes for both and the audit log verifies against the
  shared checkpoint, which names the last entry).
- lp-cas: `concurrent_writers_of_the_same_objects_keep_one_intact_copy` fails on the previous
  removal code (NotFound) and passes 5 of 5 runs with the fix; `concurrent_processes_write_one_store`.
- `just backup-restore-test` passes with the objects in `store.cas_dir` (default) and with
  `LP_BACKUP_TEST_LAYOUT=plain`.

## Consequences

- Operators of several processes give each its own `data_dir` and the same `store.cas_dir`.
  Existing single-process installations need no change.
- The database dump now also holds session tokens and the SSO ID-token hint (`lp_sessions`);
  the user guide says so. Encrypting dumps was already required.
- Backup scripts handle `store.cas_dir` for the file store and refuse a PostgreSQL
  configuration with a pointer to the PostgreSQL procedure.

## Residual risks

- A network file system for `store.cas_dir` (several hosts) is **UNVERIFIED**: tests ran on
  one local file system; CAS-11 relies on atomic `rename` and `O_EXCL`.
- Only PostgreSQL 16.15 ran in this session's tests; client certificates (`sslcert`,
  `sslkey`) are untested (**UNVERIFIED**).
- An analysis runs on the process that accepted it; if that process stops, the job is lost and
  is dropped at its next start (others see it as queued/running until then).
- The data-folder lock is advisory (`flock`); a process that ignores it is not stopped, and
  `flock` on network file systems is **UNVERIFIED**.
- The lock waits up to 3 s before refusing, because a forked analyzer child can briefly hold
  an inherited descriptor between `fork` and `exec`.
- The data-folder refusal and the new start-up messages are English only, like the other
  start-up errors of lp-server; `verify-store`'s object-store line is in EN and DE.

## Lead decisions (2026-12-17)

1. **F-2, F-3, F-4 accepted.** Lead re-ran after merging with the UI and analysis-coverage
   work: `just ci`, `just test-pg` (TLS `verify-full`), `just e2e`, `just e2e-pg`, `just bundle`
   and `just backup-restore-test` (results in `docs/STATUS.md`).
2. **F-1 (S3) deferred.** The allow-list stays as it is (no HTTP client crates, NFR-030).
   Option to evaluate when a pilot asks for S3: a minimal S3 client on the rustls + ring stack
   that `lp-oidc` already uses (SigV4, PUT/GET/HEAD only), with its own fuzz targets and review.
   Until then `store.cas_dir` on a local disk is the supported layout.
3. **Network file systems for `cas_dir` or the data-folder lock stay unsupported** until tested;
   the user guide says "tested on one local disk and one host".
4. **Follow-up:** a job owned by a process that died stays "queued/running" for the others until
   that process restarts. Add a lease with expiry (job heartbeat in `lp_jobs`) before a
   several-process pilot.
5. **Follow-up:** run `just test-pg` over TLS on PostgreSQL 17, 18 and 19 as well (16.15 only so
   far); client certificates stay UNVERIFIED.

## Sources (accessed 2026-12-17)

- sqlx-postgres 0.9.1 source, `src/options/{mod,parse}.rs` and sqlx-core 0.9.1
  `src/net/tls/mod.rs` (local cargo registry copy): parameters `sslmode`, `sslrootcert`,
  `hostaddr`; `get_ssl_mode`, `get_host`, `get_socket`. Behaviour confirmed by
  `tests/pg_tls.rs`.
- Rust standard library `std::fs::File::try_lock` / `lock`,
  https://doc.rust-lang.org/std/fs/struct.File.html (stable since Rust 1.89; compile-checked
  with the pinned 1.97.0 toolchain).
- PostgreSQL 16 `pg_hba.conf` `hostssl`, https://www.postgresql.org/docs/16/auth-pg-hba-conf.html,
  and `pg_stat_ssl`, https://www.postgresql.org/docs/16/monitoring-stats.html (behaviour
  confirmed against PostgreSQL 16.15 by `tools/pg-test/with-temp-cluster.sh` and
  `tests/pg_tls.rs`).
- `cargo deny check` output for `object_store` 0.14.3 (`aws` feature), run 2026-12-17 in a
  scratch crate with this repository's `deny.toml` (recorded in L-47).
