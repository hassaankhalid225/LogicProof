# PostgreSQL store (optional)

By default lp-server keeps its state in files in `data_dir` (`state.json`, `state.seal`,
`audit.log`). Instead, an administrator can keep the state and the audit log in a PostgreSQL
database (ADR-0044). The file store remains the default and needs no database.

What changes with the PostgreSQL store:

- users, projects, analyses, notifications, releases, serial numbers, recorded tests and
  single sign-on requests are rows in the database. The state seal and the counters are in
  `lp_meta`;
- the audit log is the table `lp_audit_log`. Each row holds one audit line, byte for byte as
  in `audit.log`. The server's database role may only read and append to it, and a trigger
  refuses UPDATE, DELETE and TRUNCATE for every role, the table owner included;
- several lp-server processes can share one database. Each change runs in one transaction,
  and an advisory lock serialises the changes. Sign-in sessions, the failed-login lockout and
  the status of analysis jobs are in the database too, so every process sees them (see
  [Several server processes](#several-server-processes), ADR-0051).

What stays the same:

- results, signed records, approval statements, release packs and the other documents stay
  in a folder: `objects/` in the object store folder `store.cas_dir`, or in `data_dir` when
  that is not set. This is a content-addressed store keyed by SHA-256; new objects are
  compressed with zstd. Back it up together with the database;
- the signed audit checkpoint `audit.checkpoint` is a file in that same folder
  (`store.cas_dir`, else `data_dir`), with the optional copy in `audit_checkpoint_copy`;
- the server's responses, signed records, audit entries and hashes are identical whichever
  store is used. The test suite checks this byte for byte.

LogicProof flags and suggests; the database does not change what a record shows. It is
evidence for a review by a qualified person.

Tested with PostgreSQL 16.15 only. PostgreSQL 17, 18 and 19 are **UNVERIFIED** (ADR-0044).

## Set up

1. Create two roles and a database. The **owner** role creates the tables (migrations). The
   **app** role is what the server uses while it runs; it gets only the privileges it needs:

   ```sql
   CREATE ROLE logicproof_owner LOGIN PASSWORD '...';
   CREATE ROLE logicproof_app   LOGIN PASSWORD '...';
   CREATE DATABASE logicproof OWNER logicproof_owner;
   ```

2. Put each connection string into its own file, readable only by the account the server
   runs as. lp-server refuses a file that other users can read (`chmod 600`):

   ```sh
   umask 077
   echo 'postgres://logicproof_owner:...@db.example.internal:5432/logicproof?sslmode=verify-full' \
     | sudo -u logicproof tee /etc/logicproof/pg-owner.url >/dev/null
   echo 'postgres://logicproof_app:...@db.example.internal:5432/logicproof?sslmode=verify-full' \
     | sudo -u logicproof tee /etc/logicproof/pg-app.url >/dev/null
   ```

   Instead of a file, a connection string can come from an environment variable
   (`url_env`, `migration_url_env`), for example one set by a systemd credential or an
   `EnvironmentFile=` readable only by root. lp-server never writes a connection string or a
   password to its log, the audit log or an error message.

   For a database on another host, `sslmode=verify-full` is required: lp-server refuses to
   start with a connection string that names another host without it (ADR-0051; loopback
   addresses, `localhost` and Unix sockets are exempt). lp-server (sqlx with rustls) checks
   the server certificate against the system's trusted certificates, or against the CA file
   named by `sslrootcert=`, and checks that the certificate is valid for the host name in the
   connection string. `hostaddr=` connects to that address and still checks the certificate
   against the host name. On the PostgreSQL side, use `hostssl` lines in `pg_hba.conf` so that
   the server refuses connections without TLS.

   ```
   postgres://logicproof_app:...@db.example.internal:5432/logicproof?sslmode=verify-full&sslrootcert=/etc/logicproof/db-ca.crt
   ```

   Tested (`just test-pg`, PostgreSQL 16.15, TLSv1.3): the whole lp-server test suite runs
   over `sslmode=verify-full` against a throwaway cluster with its own test CA and only
   `hostssl` lines, and `services/api/tests/pg_tls.rs` checks the refusals. The messages
   from that test run:

   | Case | Message |
   |---|---|
   | CA file of another CA | `TLS with the PostgreSQL server failed: the server's certificate is not signed by a trusted CA (sslrootcert names the CA file) (invalid peer certificate: UnknownIssuer)` |
   | Host name not in the certificate | `TLS with the PostgreSQL server failed: the server's certificate is not valid for the host name in the connection string (invalid peer certificate: certificate not valid for name "other.lp-test.internal"; …)` |
   | Server without TLS | `TLS with the PostgreSQL server failed: the server does not offer TLS (PostgreSQL ssl = off?); sslmode=verify-full refuses a plain-text connection (server does not support TLS)` |
   | CA file missing | `cannot reach the PostgreSQL server: a file the connection needs is not there (the CA file named by sslrootcert, or the Unix socket folder) (No such file or directory (os error 2))` |
   | Other host, `sslmode=require` | `<file>: the connection string names a database server on another host without sslmode=verify-full; add sslmode=verify-full (and sslrootcert=<CA file> …)` |

   None of the messages contains the connection string or its password. Client certificates
   (`sslcert`, `sslkey`) are not tested (**UNVERIFIED**).

3. Add a `store` section to `server.json`:

   ```json
   "store": {
     "kind": "postgres",
     "url_file": "/etc/logicproof/pg-app.url",
     "migration_url_file": "/etc/logicproof/pg-owner.url",
     "app_role": "logicproof_app"
   }
   ```

   | Key | Meaning |
   |---|---|
   | `kind` | `file` (default) or `postgres`. |
   | `url_file` / `url_env` | The server's connection (exactly one of them). |
   | `migration_url_file` / `migration_url_env` | Optional connection for migrations (the owner role). |
   | `app_role` | With a migration connection: the role that gets the server's privileges after each migration (`GRANT`). |
   | `connect_timeout_secs` | Time to connect, default 10. |
   | `lock_timeout_secs` | How long a request waits for another server process's change, default 30; then `503 store.unavailable`. |
   | `cas_dir` | Optional absolute path of the object store folder (`objects/`, `tmp/`, `audit.checkpoint`, release `archive/`). Default: `data_dir`. Required for several server processes: all of them name the same folder. Also accepted for `"kind": "file"`. |

   Without a migration connection, the server's own role creates the tables and owns them.
   The trigger still refuses UPDATE and DELETE on the audit table, but the owner could switch
   the trigger off. lp-server then logs a warning at every start. Use two roles in
   production.

4. The hardened systemd unit only allows loopback addresses (`IPAddressAllow=localhost`).
   For a database on another host, add its address with a drop-in, as for a reverse proxy
   (`deploy/README.md`):

   ```ini
   # /etc/systemd/system/logicproof.service.d/database.conf
   [Service]
   IPAddressAllow=192.0.2.20
   ```

5. Start the server. On the first start it applies the embedded migrations
   (`lp_schema_migrations`), grants the app role its privileges, and writes the genesis
   audit entry followed by one `store-migration` entry per migration. Migrations only go forward: a database migrated by a newer lp-server is
   refused, and so is a migration whose recorded SHA-256 differs from the one in the binary.

## Move an existing data folder into PostgreSQL

Stop every server, then copy the file store into the empty database:

```sh
sudo systemctl stop logicproof
sudo -u logicproof lp-server store-import --config /etc/logicproof/server.json --from /var/lib/logicproof/data
sudo -u logicproof lp-server verify-store --config /etc/logicproof/server.json
```

Output of a run on a small data folder:

```
lp-server: PostgreSQL store: migration 1 (init) applied
imported 2 audit entries and the state (sha256 2fc4a7bc…cf704); 0 objects copied. Run `lp-server verify-store --config <file>` next.
lp-server: PostgreSQL store: schema version 1, 2 audit entries, 0 analyses
store postgres: audit log 2 entries, head seq 1 entry_hash 2745520e…0283d; chain, checkpoints and state seal verified
state sha256 2fc4a7bc…cf704
objects referenced by the state: 0, 0 problems
verify-store: ok
```

The import copies the audit lines and the state verbatim, so every signed checkpoint, state
seal anchor and approval statement still verifies. After the copied lines the import appends
two kinds of audit entries (ADR-0047): `store-import` (by `lp-server.local-operator`, with the
number of copied entries, the source head and the state's SHA-256) and one `store-migration`
per schema migration of the database (by `lp-server`, with the migration's version, name and
SHA-256), then writes a signed checkpoint that covers them. Up to the source head the chain is
byte-identical to the file store's `audit.log`. When `data_dir` in the configuration is another folder
than `--from`, the objects and the checkpoint are copied there. The import refuses a source
that does not pass the start-up checks, and a database that is not empty. Keep the old data
folder until a backup of the new store exists.

## Backup

Back up these three together. They belong together:

1. the database: `pg_dump --format=custom`, run as the owner role;
2. `objects/` and `audit.checkpoint` from the object store folder (`store.cas_dir`, else
   `data_dir`; and the `audit_checkpoint_copy` folder if set);
3. `/etc/logicproof/` with the signing key (see `deploy/README.md` § Keys), and the
   connection-string files.

```sh
sudo systemctl stop logicproof          # every server process that uses the database
pg_dump --format=custom --file=/backup/logicproof-$(date -u +%Y%m%dT%H%M%SZ).dump \
  "$(sudo cat /etc/logicproof/pg-owner.url)"
sudo tar -C /var/lib/logicproof/data -czf /backup/logicproof-objects-$(date -u +%Y%m%dT%H%M%SZ).tar.gz \
  objects audit.checkpoint      # -C <store.cas_dir> when it is set
sudo systemctl start logicproof
```

A dump taken while servers run is consistent in itself (`pg_dump` reads one snapshot).
Objects are written before the database row that names them, and they are never changed
or deleted. So an object copy taken **after** the dump holds every object the dump refers
to. The signed checkpoint, however, can be newer than the dump. Then the restore is refused
until you move that checkpoint aside (see below). With the servers stopped, dump and
checkpoint match.

The dump contains the audit log, user names, display names and password hashes, and since
ADR-0051 also the sign-in sessions (`lp_sessions`: session tokens, CSRF tokens and, for single
sign-on, the identity provider's ID token used as logout hint). Encrypt it like the file-store
backup and keep copies off the host. `deploy/backup/lp-backup.sh` and `lp-restore.sh` are for
the file store only and stop with a message on a PostgreSQL configuration.

## Restore

1. Install the same LogicProof version. Restore `/etc/logicproof/` (key and configuration,
   mode `0600` for the key and the connection-string files).
2. Create an empty database owned by the owner role, and restore the dump into it as that
   role. The dump carries the privileges of the app role and the append-only trigger:

   ```sh
   createdb --owner=logicproof_owner logicproof
   pg_restore --exit-on-error --no-owner --dbname="$(sudo cat /etc/logicproof/pg-owner.url)" /backup/logicproof-….dump
   ```

3. Restore `objects/` and `audit.checkpoint` into the object store folder (`store.cas_dir`,
   else `data_dir`).
4. With every server stopped, check the store:

   ```sh
   sudo -u logicproof lp-server verify-store --config /etc/logicproof/server.json
   ```

   `verify-store` runs the start-up checks: the audit chain, every signed checkpoint
   found, and the state seal. Then it reads back every object the state refers to (results,
   signed records, approval statements, registers, logic files, release packs) against its
   SHA-256, and checks every stored object. It exits with 0 only when all pass, for example:

   ```
   store postgres: audit log 3 entries, head seq 2 entry_hash eb6cef63…f92e1a; chain, checkpoints and state seal verified
   state sha256 54a0cbca…31fa3
   objects referenced by the state: 0, 0 problems
   verify-store: ok
   ```

   If the checkpoint is newer than the dump, or missing, it refuses. Example of a restore
   without the checkpoint:

   ```
   lp-server: …/audit.checkpoint: missing although the audit log has 3 entries (a deleted
   checkpoint would let a cut of the log go unnoticed). Refusing to start; restore the
   database and the data folder from the backup (docs/user-guide/postgresql-store.md), or
   check the state and run `lp-server reseal --config <file>` (audited) with every server
   stopped
   ```

   A newer checkpoint means the restore did cut the audit log. Record the restore in your
   change management, move the checkpoint aside (keep it), and run `verify-store` again.
   If `verify-store` still refuses, run `lp-server reseal` only after you have checked the
   state; `reseal` is audited as `restore`.
5. Start the server.

To check the audit chain with the offline tool as well, export it as a file:

```sh
psql -X -At "$(sudo cat /etc/logicproof/pg-owner.url)" -c "SELECT line FROM lp_audit_log ORDER BY seq" > audit.log
logicproof audit verify audit.log
```

The exported file is byte-identical to the file store's `audit.log`. An administrator can
also download it in the web app (audit export).

**Journal head.** At every checkpoint the server writes the audit head to its log (the
journal under systemd). On the PostgreSQL store the line names the export, because there is
no `audit.log` file in the data folder:
`audit checkpoint: head seq <n> entry_hash <hash> (verify later: export the log (web app audit
export, GET /api/v1/audit/export, or psql "SELECT line FROM lp_audit_log ORDER BY seq"; …) to a
file, then: logicproof audit verify <exported file> --expect-head <n>:<hash>)`. Check the
exported file against the last head the journal names, as described for the file store in
`deploy/README.md` (Journal head):

```sh
H=$(journalctl -u logicproof -o cat | grep -o 'head seq [0-9]* entry_hash [0-9a-f]*' | tail -1 | awk '{print $3":"$5}')
logicproof audit verify audit.log --expect-head "$H"
```

**Import and migrations in the audit log (ADR-0047).** `store-import` appends a
`store-import` entry after the copied lines (the copied part stays byte-identical to the file
store's `audit.log`), and every schema migration the database received is recorded as a
`store-migration` entry: by the import, or at the next start of the server or of an offline
command for migrations applied there. Earlier databases get their `store-migration` entries
at the first start of this version.

Test a restore at least once before relying on the backup.

## Several server processes

Several lp-server processes can use one database (ADR-0051). Each change (a request, or an
offline command such as `user-add`) holds a PostgreSQL advisory lock, re-reads the state if
another process changed it, and commits rows, seal and audit entries in one transaction. A
process that waits longer than `lock_timeout_secs` answers `503 store.unavailable`.

Set up each process like this:

- **its own `data_dir`** (job folder `spool/`, result cache, `instance-id`). A data folder
  is locked by the process that uses it (`lp-server.lock`); a second process on it is refused:

  ```
  lp-server: /var/lib/logicproof/a: another lp-server process (a server or an offline command such as user-add) is using this data folder. One process per data folder: stop the other process first. Several server processes need the PostgreSQL store, each with its own data_dir and one shared store.cas_dir (docs/user-guide/postgresql-store.md)
  ```

- **one shared `store.cas_dir`**, the same path in every process's `server.json`, on storage
  that every process can read and write (a local folder for processes on one host; a network
  file system for several hosts is **UNVERIFIED**, see `crates/lp-cas/DESIGN_NOTES.md` CAS-11).
  The signed audit checkpoint is written there too, so every process checks the newest one;
- the same signing key, the same database and the same LogicProof version.

What is shared through the database: sign-in sessions (a load balancer does not need sticky
sessions; a sign-out on one process ends the session on all), the failed-login lockout (failed
attempts on all processes count together) and the status of analysis jobs (a job started on
one process can be followed on another; its result is read from the shared object store). The
analysis itself runs on the process that accepted it. While a job is queued or running, that
process writes a sign of life (heartbeat) to the job row every quarter of the lease
(ADR-0056). If the process stops or is killed, the other processes mark its open jobs as
**failed** with `job.lease-expired` once there has been no sign of life for longer than
`analyzer.job_lease_secs` (default 120 s, range 2 to 3600); the job then no longer counts
against the queue limit. Start the analysis again. A result that arrives after its job
expired is not imported. When the process starts again, its job folder is cleared. The
expiry is not in the audit log (jobs are not audited; the analysis that is imported is).
Keep `job_lease_secs` at least twice `lock_timeout_secs` (the server logs a warning
otherwise): a process that waits for the store lock cannot write its heartbeat. The lease is
measured with the servers' clocks; processes on several hosts need synchronised clocks (NTP).

Tested with two `lp-server serve` processes on one host (`services/api/tests/multiprocess.rs`,
part of `just test-pg`): sign-in on one and use on the other, sign-out across, interleaved
writes from both (one linear audit chain, unique ids), lockout counted across both, a job
followed and its result read on the other process, four-eyes across processes, a third process
on a data folder in use refused, a job of a process killed with SIGKILL marked failed
(`job.lease-expired`) by the other process after its lease; after both stop, `lp-server verify-store` passes for each and
the audit log verifies against the shared checkpoint. Output of `verify-store` after such a run:

```
store postgres: audit log 4 entries, head seq 3 entry_hash 40527dc1…07202; chain, checkpoints and state seal verified
state sha256 c40fa9a3…0b7af
objects referenced by the state: 0, 0 problems
object store /srv/logicproof/cas: 0 stored objects read and checked against their SHA-256
verify-store: ok
```

**Moving an existing single process to `store.cas_dir`.** Stop the server, move `objects/` and
`audit.checkpoint` (and `archive/` if present) from `data_dir` into the new folder, add
`cas_dir` to the `store` section, then run `lp-server verify-store`. A server whose object store
holds none of the objects its state refers to refuses to start (wrong `cas_dir`).

The file store stays one process per data folder: a second server, an offline command or
`verify-store` on a data folder in use is refused with the message above.

## Messages

| What you see | What it means |
|---|---|
| `503 store.unavailable` / "The server cannot reach its database right now." | The database cannot be reached, or another server process held the store longer than `lock_timeout_secs`. The server tries again with the next request. A change that was not saved is rolled back. |
| `PostgreSQL store: cannot reach the PostgreSQL server: …` at start | Host, port, firewall or `IPAddressAllow=`. The message never contains the connection string. |
| `… the connection string file is accessible by other users (mode 644); run chmod 600 on it` | The connection-string file is readable by others. |
| `the database schema is at version N, newer than this lp-server knows` | The database was migrated by a newer version. Run that version, or restore the backup. |
| `lp_audit_log is append-only: UPDATE refused` (from `psql`) | Expected: the audit table cannot be changed. |
| `lp_audit_log … checkpoint` or `first broken entry` at start | The audit table was changed outside the server. Restore from the backup. |
| Job failed with `job.lease-expired` | The process that ran it stopped answering for longer than `analyzer.job_lease_secs` (stopped, killed, or blocked). Start the analysis again; check that process's log. |
| `analyzer.job_lease_secs (N) is less than twice store.lock_timeout_secs (M)` (warning at start) | Raise `analyzer.job_lease_secs`, or jobs of a process that waits for the store lock may be marked failed although they are still running. |
| `another lp-server process … is using this data folder` | Each process needs its own `data_dir`; stop the other process or give this one its own folder. |
| `… names a database server on another host without sslmode=verify-full` | Add `sslmode=verify-full` (and `sslrootcert=` for a private CA) to the connection string. |
| `TLS with the PostgreSQL server failed: …` | Certificate not from the CA in `sslrootcert`, not valid for the host name, or the server has no TLS; the message names which. |
| `store.cas_dir …: must be an absolute path` (and similar) | Fix `cas_dir` in `server.json`; the message names the rule. |
| `NOTE object store: leftover …` from `verify-store` | A temporary file of a write in progress or interrupted (another process may be writing); not a failure. |
