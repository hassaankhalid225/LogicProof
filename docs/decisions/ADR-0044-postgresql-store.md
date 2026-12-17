# ADR-0044: Store seam and optional PostgreSQL store for lp-server

- **Status:** Accepted (PostgreSQL store agent, v1 build-out). Decisions 6, 7 and 9 are
  flagged for the founder (see "Open for the founder").
- **Date:** 2026-12-16
- **Deciders:** PostgreSQL store agent, under the founder's delegation of gate decisions
  (ADR-0021)
- **Related:** ADR-0007 (database and object storage), ADR-0010 (audit log design),
  ADR-0031/ADR-0032 (M8 fixes: state seal, signed checkpoints), ADR-0037 (platform: file-store
  backup), ADR-0040 (release packs in the CAS), ADR-0041 (SSO requests in the state); PRD
  FR-065, FR-066, FR-084, NFR-050; `services/api/DESIGN_NOTES.md` API-02, API-09, API-21;
  `docs/user-guide/postgresql-store.md`

## Context

lp-server kept its whole state in `data_dir`: `state.json` with a signed `state.seal`, the
hash-chained `audit.log` with signed checkpoints, and objects in `data_dir/objects/`. The
handlers reached the file layout directly, through `DataFolder` and the in-memory `Inner`.
That allows one server process per data folder (API-02). ADR-0007 chose PostgreSQL with
sqlx, and ADR-0010 chose an audit table that is append-only at the database level. Both were
deferred until M7/M8 shipped on files.

Requirements for this step:

- the file store stays the default and stays byte for byte compatible with existing data
  folders;
- PostgreSQL is optional and off by default;
- data and hashes are identical whichever store is used;
- connection strings never reach a log or the audit log;
- no network use except the configured database;
- nothing in `deny.toml` is widened.

## Decisions

1. **A store seam inside lp-server.** The trait `StoreBackend` (`services/api/src/backend/`)
   has `open`, `begin`, `persist` and `end`:
   - `open` runs the start-up checks and returns state, audit and seal;
   - `begin` and `end` frame each critical section (the existing `AppState::lock()` guard);
   - `persist` saves the state, sealed and with its audit entries.

   The handlers keep working on the in-memory `State` behind the one `Mutex`, so the
   workflow, RBAC, four-eyes, SSO, review, trace, rules and release code did not change.
   `FileBackend` is the previous `DataFolder` code moved unchanged. `Audit` is an enum over
   the file log (`lp-audit`) and the database log. A test opens a data folder written by the
   previous server (`services/api/tests/fixtures/data-file-v0.1`). The state re-serialises to
   the same bytes, the folder is not rewritten at open, the chain and seal verify, and every
   object and the signed record read back with their hashes.

2. **Objects in lp-cas for both stores.** `store::Objects` wraps `lp_cas::Store` at
   `data_dir`:
   - plain SHA-256 keys, the same layout `objects/ab/cdef…`;
   - new objects are zstd-compressed when that saves space (`Compression::Auto`);
   - objects written by earlier servers (raw) read through the same API, as the compat test
     shows;
   - `verify-store` runs `lp-cas` fsck.

   Out of scope here: `object_store` and S3, which ADR-0007 names (follow-up F-1).

3. **sqlx 0.9.1 with `postgres`, `runtime-tokio` and `tls-rustls-ring-native-roots`, without
   default features and without macros.**
   - `cargo deny check` passed on 2026-12-16: advisories, bans, licences and sources all ok.
     The only new warnings are duplicate versions (`base64`, `getrandom`, `rustc-hash`,
     `syn`, `hashbrown`).
   - Licence: MIT OR Apache-2.0 (`sqlx-0.9.1/Cargo.toml`). No compile-time query macros, so
     the build needs no database. `sqlx-macros` appears in `Cargo.lock` but is not in the
     build graph (`cargo tree -p lp-server -i sqlx-macros` prints nothing). Queries are built
     at run time; the few dynamic statements (table names from constants) go through
     `AssertSqlSafe`.
   - tokio-postgres was not needed.
   - Deviation from ADR-0007: ADR-0007 said "compile-time-checked SQL". The task forbids macros
     that need a database, and the SQL is small and covered by tests on a real server.
   - Cost: 80 new `Cargo.lock` entries, some platform-only.

4. **Configuration.** `store.kind` is `file` (default) or `postgres`.
   - The connection string comes from `url_file` (mode 0600 required) or `url_env`. An
     optional migration connection (`migration_url_file` or `migration_url_env`) and
     `app_role` set up role separation. `connect_timeout_secs` and `lock_timeout_secs` are
     also configurable.
   - Error messages describe the failure (cannot reach the server, TLS, protocol, SQLSTATE)
     without the URL. A unit test connects with a password in the URL and checks that the
     password is not in the error.
   - The server sets `application_name = lp-server`, `lock_timeout`, and
     `statement_timeout = 600s`.

5. **Schema and migrations.**
   - Migrations are numbered SQL files embedded with `include_str!`, applied forward only
     under an advisory lock. They are recorded in `lp_schema_migrations` with their SHA-256.
   - A database at a newer version, or with a migration whose SHA-256 differs from the
     binary's, is refused.
   - Tables: `lp_meta` (schema, generation, counters, state SHA-256, seal) and one table per
     state collection (`lp_users`, `lp_projects`, `lp_analyses`, `lp_notifications`,
     `lp_releases`, `lp_serials`, `lp_tests`, `lp_sso_requests`). Each row holds the
     record's JSON document plus indexed columns (status, project, hashes). Unique user
     names and SSO subjects are deferrable constraints.
   - The state is assembled from the rows into the same `State` type, so the state bytes,
     and so the seal, are identical to the file store.
   - `persist` writes only the rows that changed.

6. **Audit log at database level (ADR-0010 decision 3).**
   - `lp_audit_log` holds one row per entry: seq, entry hash, previous hash, time, actor,
     action, object, and the canonical line byte for byte.
   - Only the migration role owns the table. The app role gets `SELECT, INSERT` only
     (`REVOKE UPDATE, DELETE, TRUNCATE`).
   - A trigger refuses UPDATE and DELETE (per row) and TRUNCATE (per statement), for every
     role including the owner, with SQLSTATE 42501.
   - The chain is the same `lp_evidence::audit` chain. `lp_audit_log` read in seq order is
     byte-identical to `audit.log`, so `logicproof audit verify`, the signed checkpoints, the
     seal anchors and `audit_anchor` in approvals verify identically in both stores.
   - Start-up refuses a chain that does not verify (naming the first broken entry), a table
     shorter than or different from a signed checkpoint, a missing checkpoint, an empty table
     with an existing state or checkpoint, and a state that does not match its seal.
   - Tests show that the app role gets `permission denied` and the owner (a superuser in the
     test) hits the trigger for UPDATE, DELETE and TRUNCATE. With the trigger switched off by
     a superuser, a deleted or edited row is refused at start.
   - If the app role can change the table (no role separation), the server logs a warning
     at every start.
   - **Deviation (founder):** ADR-0010 says migrations "are themselves logged on next start"
     in the audit log. Here migrations and `store-import` are recorded in
     `lp_schema_migrations`, `lp_meta` and the server log, **not** as audit entries. Reason:
     an entry only in the PostgreSQL chain would break "same inputs, same hashes" across
     stores, and the import must copy the chain verbatim so that existing checkpoints and
     signed approvals still verify.

7. **One transaction per change; several processes.** Each critical section takes a session
   advisory lock (`pg_advisory_lock`, bounded by `lock_timeout`), then:
   - begins a transaction;
   - compares `lp_meta.generation` with what this process last saw, and re-reads the state
     if another process committed in between;
   - commits rows, meta, seal and audit entries together in `persist`.

   On drop the guard rolls back what was not committed, unlocks, and restores the in-memory
   state from the last commit. The file store instead keeps an unsaved change in memory,
   as before.

   A busy lock or a lost connection answers `503 store.unavailable` (EN/DE Fluent
   `error-store-unavailable`). The server recovers by itself with the next request.

   Why a session advisory lock rather than row locks or SERIALIZABLE: the server's model
   is one serialised state machine with one hash chain. A global lock keeps the chain linear
   and avoids retry loops. Throughput is fine for a site's review workload
   (UNVERIFIED: no load measurement).

   Tests cover two `AppState`s on one database creating 20 projects concurrently (unique
   ids, one linear chain, equal state), a lock held elsewhere, and a terminated connection.

   **Limits (founder):** sessions, lockout counters and jobs are still in-process memory.
   Several processes need sticky sessions, and the lockout counts per process. Each process
   needs its own `data_dir`, because the spool is cleared at start; objects are therefore
   not yet shared (follow-up F-2).

8. **Database runtime inside a sync server.** The handlers hold a `std::sync::Mutex` and
   call the store synchronously. The PostgreSQL connection lives on one dedicated thread
   with a current-thread tokio runtime; calls are sent over a channel. One connection per
   process is enough because critical sections are serialised anyway. This keeps the
   PostgreSQL code out of the async handlers and works from offline commands (`user-add`,
   `reseal`, `verify-store`, `store-import`).

9. **Backup, restore, import.**
   - `lp-server store-import --from <data folder>` copies a checked file store verbatim into
     an empty database, plus objects and checkpoint.
   - `lp-server verify-store` checks after a restore: start-up checks, every object the
     state refers to against its SHA-256, and lp-cas fsck.
   - Backup is `pg_dump` plus `objects/` plus `audit.checkpoint` (user guide).
   - Restoring an older dump while a newer checkpoint is in place is refused (FR-084). This
     is deliberate, but operators must be told; the guide does.
   - Overlap with ADR-0037 (file-store backup) is kept to the PostgreSQL part.

10. **Tests on a real PostgreSQL.**
    - `just test-pg` starts a throwaway cluster (`tools/pg-test/with-temp-cluster.sh`:
      initdb in a temp folder, 127.0.0.1 and a random port, removed afterwards) and runs the
      whole lp-server suite with `LP_TEST_PG_URL` set, one fresh database per test.
    - The same behavioural tests (`tests/api.rs`, `release.rs`, `sso.rs`, `trace.rs`,
      `healthz.rs`) run on both stores. A few file-layout tests (cut, torn or deleted
      `audit.log`, file modes) return early on PostgreSQL; database equivalents are in
      `tests/store.rs`.
    - `tests/store.rs` imports the fixture into PostgreSQL and runs the same actions on both
      stores: approval, a new analysis through the real `lp-analyzer`, dispositions, a
      comment, submit, a project, an audit export. It compares state bytes, audit log,
      records, statements, results, details, dashboard, export and object sets byte for
      byte, then runs `verify-store` on both.
    - `just ci` runs without a database; the PostgreSQL tests return early there.
    - `just e2e-pg` runs the Playwright and axe journeys with the server on the throwaway
      cluster: 26 of 26 passed locally on 2026-12-16. The SSO spec starts its own server
      on the file store.
    - Tested by the agent with PostgreSQL 16.15 (Ubuntu 16.15-0ubuntu0.24.04.1). **Lead
      re-run 2026-12-16 after the merge**: the same suite (`cargo test -p lp-server --lib
      --tests` with `LP_TEST_PG_URL`) passed 83/83 on 16.15 (`just test-pg`) and on the
      official `postgres` images 17.12, 18.7 and 19.0 (Debian pgdg builds, loopback, trust
      auth, no TLS); with an unreachable URL the PostgreSQL tests fail (5 of 6 in
      `tests/store.rs`), so they really use the database. Versions before 16 are not tested.
      TLS to the database remains UNVERIFIED.

## Consequences

- Customers who want a database get one with DB-level append-only audit and transactional
  changes. Customers who do not, change nothing.
- The determinism rule holds across stores, and a test checks it.
- More code to secure: about 1 500 lines in `backend/postgres.rs` and 80 new crates.
- Operators of the PostgreSQL store must back up the database **and** `data_dir` together.
- `lp-evidence` gained `AuditEntry::from_line` (parse one line and check its own hash).
  This is used to load and import rows without re-serialising them.

## Options considered

| Option | Why not (now) |
|---|---|
| Keep files, add a lock file for several processes | No DB-level append-only audit; no transactions; ADR-0007/0010 ask for PostgreSQL. |
| Rows only, no JSON documents | Many tables and migrations for every state field; JSON documents plus indexed columns keep the state bytes identical and the schema small. Indexes can be added per query need. |
| Row locks or SERIALIZABLE with retries | A single hash chain needs a global order anyway; retries would re-run handler logic. |
| sqlx pool in the async handlers | The handlers hold a std `Mutex` across the critical section; a pool adds nothing while sections are serialised. |
| tokio-postgres | Not needed: sqlx passed `cargo deny`. |
| Migrations as audit entries | Breaks byte-identity across stores and the verbatim import (decision 6). |

## Open for the founder

1. Decision 6: migrations and imports are not audit entries (deviation from ADR-0010
   decision 3). Alternative: a separate signed "store events" table.
2. Decision 7: several processes need sticky sessions, and the lockout is per process.
   Should sessions and lockout move into the database (follow-up F-3)?
3. Decision 9: is "older dump plus newer checkpoint is refused until moved aside" the wanted
   operator experience? It is the FR-084 intent, but it needs a documented manual step.
4. Which PostgreSQL versions to support. Only 16 is tested; ADR-0007 names 18 as baseline.
   CI has no database, so `just test-pg` is local only (as `just e2e` is).

## Lead decisions on the open points (2026-12-16, founder's delegation, ADR-0021)

1. **Migrations and imports outside the audit chain: accepted for now.** The file store stays
   the default and the first pilot runs on it (ADR-0030), so no pilot audit log is affected.
   Before a pilot on PostgreSQL, `store-import` and each migration must leave an audit entry
   (new action codes, appended after the verbatim import so both stores stay comparable up
   to that entry): follow-up F-6.
2. **One lp-server process per data store is the supported setup.** Several processes stay
   unsupported (documented as such) until F-3 moves sessions, lockout and job status into the
   database; the per-process lockout would otherwise weaken brute-force protection.
3. **Older dump plus newer checkpoint is refused: yes.** That is rollback protection
   (FR-084, ADR-0010); the manual step (move the checkpoint aside, which is itself a
   deliberate operator act) stays documented in `docs/user-guide/postgresql-store.md`.
4. **Supported PostgreSQL versions: 16, 17, 18 (baseline, ADR-0007) and 19**, as tested
   above. Older versions are not supported. CI has no database yet (F-5).

## Follow-ups

- F-1: `object_store` with a customer S3-compatible endpoint (ADR-0007). **Not done (ADR-0051):** the dependency fails `just deny`; question L-47.
- F-2: a configurable shared object store (`cas_dir`) separate from `data_dir` and the
  per-process spool, so several processes can share objects safely. **Done 2026-12-17 (ADR-0051):** `store.cas_dir`.
- F-3: sessions, lockout and job status in the database, for several processes without
  sticky sessions. **Done 2026-12-17 (ADR-0051):** migration 0002 `runtime`.
- F-4: run `just test-pg` with TLS to the database (`sslmode=verify-full`) and record the
  result here (17, 18, 19 done by the lead on 2026-12-16). **Done for 16.15 on 2026-12-17 (ADR-0051):** `just test-pg` runs over verify-full.
- F-6: audit entries for `store-import` and migrations (lead decision 1), before any
  PostgreSQL pilot.
- F-5: `just test-pg` and `just e2e-pg` in CI, once a runner with PostgreSQL is
  available. **Done 2026-12-16 (ADR-0047)**: audit actions `store-import` and `store-migration`; a migration not yet in the log is audited at the next start.

## Sources (accessed 2026-12-16)

- sqlx 0.9.1 crate manifest in the local cargo registry: `license = "MIT OR Apache-2.0"`,
  `rust-version = "1.94.0"`; repository https://github.com/launchbadge/sqlx.
- `cargo deny check` on this repository's `deny.toml`, run 2026-12-16 with sqlx added: all four
  checks ok.
- PostgreSQL 16.15 server as installed on the build host
  (`postgres (PostgreSQL) 16.15 (Ubuntu 16.15-0ubuntu0.24.04.1)`); trigger, privilege,
  advisory-lock and `lock_timeout` behaviour as observed in `services/api/tests/store.rs`.
- PostgreSQL documentation (behaviour relied on; observed on 16.15, not re-read for 17–19):
  https://www.postgresql.org/docs/16/explicit-locking.html#ADVISORY-LOCKS,
  https://www.postgresql.org/docs/16/sql-createtrigger.html,
  https://www.postgresql.org/docs/16/runtime-config-client.html (`lock_timeout`,
  `statement_timeout`), https://www.postgresql.org/docs/16/app-pgdump.html.
