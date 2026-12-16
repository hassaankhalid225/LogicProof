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
  and an advisory lock serialises the changes (see [Several server processes](#several-server-processes)).

What stays the same:

- results, signed records, approval statements, release packs and the other documents stay
  in `data_dir/objects/`. This is a content-addressed store keyed by SHA-256; new objects
  are compressed with zstd. Back it up together with the database;
- the signed audit checkpoint `audit.checkpoint` stays in `data_dir`, with the optional
  copy in `audit_checkpoint_copy`;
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

   For a database on another host, use `sslmode=verify-full`. lp-server (sqlx with rustls)
   checks the server certificate against the system's trusted certificates, or against the
   file named by `sslrootcert=`. The tests of this version ran over loopback TCP without
   TLS; TLS to the database is **UNVERIFIED** in LogicProof's own tests.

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
imported 2 audit entries and the state (sha256 2fc4a7bc…cf704); 0 object(s) copied. Run `lp-server verify-store --config <file>` next.
lp-server: PostgreSQL store: schema version 1, 2 audit entries, 0 analyses
store postgres: audit log 2 entries, head seq 1 entry_hash 2745520e…0283d; chain, checkpoints and state seal verified
state sha256 2fc4a7bc…cf704
objects referenced by the state: 0, 0 problem(s)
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
2. `data_dir/objects/` and `data_dir/audit.checkpoint` (and the `audit_checkpoint_copy`
   folder if set);
3. `/etc/logicproof/` with the signing key (see `deploy/README.md` § Keys), and the
   connection-string files.

```sh
sudo systemctl stop logicproof          # every server process that uses the database
pg_dump --format=custom --file=/backup/logicproof-$(date -u +%Y%m%dT%H%M%SZ).dump \
  "$(sudo cat /etc/logicproof/pg-owner.url)"
sudo tar -C /var/lib/logicproof/data -czf /backup/logicproof-objects-$(date -u +%Y%m%dT%H%M%SZ).tar.gz \
  objects audit.checkpoint
sudo systemctl start logicproof
```

A dump taken while servers run is consistent in itself (`pg_dump` reads one snapshot).
Objects are written before the database row that names them, and they are never changed
or deleted. So an object copy taken **after** the dump holds every object the dump refers
to. The signed checkpoint, however, can be newer than the dump. Then the restore is refused
until you move that checkpoint aside (see below). With the servers stopped, dump and
checkpoint match.

The dump contains the audit log, user names, display names and password hashes. Encrypt
it like the file-store backup and keep copies off the host.

## Restore

1. Install the same LogicProof version. Restore `/etc/logicproof/` (key and configuration,
   mode `0600` for the key and the connection-string files).
2. Create an empty database owned by the owner role, and restore the dump into it as that
   role. The dump carries the privileges of the app role and the append-only trigger:

   ```sh
   createdb --owner=logicproof_owner logicproof
   pg_restore --exit-on-error --no-owner --dbname="$(sudo cat /etc/logicproof/pg-owner.url)" /backup/logicproof-….dump
   ```

3. Restore `objects/` and `audit.checkpoint` into `data_dir`.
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
   objects referenced by the state: 0, 0 problem(s)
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

Several lp-server processes can use one database. Each change (a request, or an offline
command such as `user-add`) holds a PostgreSQL advisory lock, re-reads the state if another
process changed it, and commits rows, seal and audit entries in one transaction. A process
that waits longer than `lock_timeout_secs` answers `503 store.unavailable`.

Limits of this version:

- sign-in sessions, the failed-login lockout and running analysis jobs are kept in each
  process's memory. A load balancer in front of several processes must send each browser to
  the same process (sticky sessions). The lockout counts per process;
- each process needs its own `data_dir`: at start-up a process clears its own job folder
  (`spool/`). The object store is not shared between data folders yet. So run one process
  per object store for now, or put the objects on shared storage only after the follow-up
  in ADR-0044 is done.

## Messages

| What you see | What it means |
|---|---|
| `503 store.unavailable` / "The server cannot reach its database right now." | The database cannot be reached, or another server process held the store longer than `lock_timeout_secs`. The server tries again with the next request. A change that was not saved is rolled back. |
| `PostgreSQL store: cannot reach the PostgreSQL server: …` at start | Host, port, firewall or `IPAddressAllow=`. The message never contains the connection string. |
| `… the connection string file is accessible by other users (mode 644); run chmod 600 on it` | The connection-string file is readable by others. |
| `the database schema is at version N, newer than this lp-server knows` | The database was migrated by a newer version. Run that version, or restore the backup. |
| `lp_audit_log is append-only: UPDATE refused` (from `psql`) | Expected: the audit table cannot be changed. |
| `lp_audit_log … checkpoint` or `first broken entry` at start | The audit table was changed outside the server. Restore from the backup. |
