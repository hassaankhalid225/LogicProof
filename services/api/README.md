# lp-server — LogicProof server (M7, M8 part A)

On-premises HTTP server for the review and approval workflow: projects, change analyses
created from two server-side project folders, review with the four-eyes rule, signed change
records and a hash-chained audit log. It serves the web app (`apps/web`) from the same
origin. It makes **no outbound network connections and sends no telemetry**. Decision
support only: an approval in LogicProof is a recorded human decision with evidence, not a
certification. Customer files are parsed only by the separate `lp-analyzer` process, one per
analysis job (`DESIGN_NOTES.md` API-14).

Design decisions and open points: [`DESIGN_NOTES.md`](DESIGN_NOTES.md).

## Quick start (local, loopback only)

```sh
cargo build --release -p lp-server -p lp-analyzer -p lp-cli   # keep lp-analyzer next to lp-server
pnpm --filter @logicproof/web build            # apps/web/dist

mkdir -p /srv/logicproof/keys /srv/logicproof/inputs
logicproof keygen --out /srv/logicproof/keys/server   # server.key is created with mode 0600
cat > /srv/logicproof/server.json <<'JSON'
{
  "bind": "127.0.0.1:8080",
  "data_dir": "data",
  "input_root": "inputs",
  "input_root_label": "the LogicProof input share",
  "signing_key": "keys/server.key",
  "web_dist": "/path/to/LogicProof/apps/web/dist"
}
JSON

# Accounts (server stopped). The password is read from the first line of stdin.
printf '%s\n' "$ADMIN_PW" | lp-server user-add --config /srv/logicproof/server.json \
    --username admin --display-name "Site admin" --admin
printf '%s\n' "$ENG_PW"   | lp-server user-add --config /srv/logicproof/server.json \
    --username eng --display-name "Erik Engineer"

lp-server serve --config /srv/logicproof/server.json
```

Relative paths in the config are resolved against the config file's folder. Then open
<http://127.0.0.1:8080>, sign in as the admin, create a project and give members roles
(`PUT /api/v1/projects/{pid}/members/{username}` with `{"roles": ["author"]}`; a UI for this
comes later). Copy exported project folders, the safety-function register and optional
model hints below `input_root`; the "New change analysis" form takes paths relative to it.

| Config key | Meaning |
|---|---|
| `bind` | Listen address, default `127.0.0.1:8080`. Non-loopback needs `behind_tls: true`. |
| `data_dir` | State (`state.json`), objects (results, records) and `audit.log`. |
| `input_root` | The only folder analyses may read; `..`, absolute paths and symlinks are refused. |
| `input_root_label` | Name shown in the UI instead of the absolute path. |
| `signing_key` | Ed25519 private key (PEM) from `logicproof keygen`; must not be group/world-readable. |
| `web_dist` | Built web app to serve (optional). |
| `behind_tls` | Set when a TLS reverse proxy fronts the server: the cookie becomes `__Host-lp_session` with `Secure`. |
| `allowed_hosts` | Host names the server answers to (others: `421 host.not-allowed`). Default: `localhost`, `127.0.0.1`, `::1` and the bind address, which is what a proxy sends unless it passes the original host on; then list the public name. |
| `audit_checkpoint_copy` | A second folder (another disk or share) for the signed audit checkpoint; the server refuses to start when the log does not match a checkpoint there or in `data_dir`. |
| `two_admin_rule` | `true`: an approval is also refused when one admin created or granted the roles of both the author's and the approver's account, followed through admin accounts they set up, and the admin flag needs a second admin's confirmation (default `false`: only the password chain counts; ADR-0032). |
| `clear_drafts_on_sign_out` | `true`: the web app deletes the unsent texts it keeps in the browser when a person signs out (shared workstations; default `false`). Passed on in `SessionInfo`; the server stores no drafts (ADR-0052). |
| `rate_limit` | Optional limits on the anonymous single sign-on routes, per client address and per process (`sso_start_per_source`, `sso_start_global`, `sso_callback_per_source`, `sso_callback_global`, each `{burst, per_minute}`; `trusted_proxies`). Defaults and rules: [`docs/user-guide/single-sign-on.md`](../../docs/user-guide/single-sign-on.md) (ADR-0056). |
| `sso` | Optional single sign-on with an OpenID Connect provider (issuer, client id, client secret file, redirect URI, …); the keys and the set-up are in `deploy/README.md` § Single sign-on (ADR-0041). Off when absent. |
| `store` | Optional: `{"kind": "postgres", "url_file": …}` keeps state and audit log in PostgreSQL (append-only audit table, several processes); default `file`. See [`docs/user-guide/postgresql-store.md`](../../docs/user-guide/postgresql-store.md) (ADR-0044). |
| `analyzer.program` | The `lp-analyzer` binary; default: next to `lp-server`. Must be the same version. |
| `analyzer.launcher` | Optional argv in front of the analyzer for OS sandboxing (Linux examples below). |
| `analyzer.timeout_secs` | Wall-clock limit per analysis, default 1800; the process is killed after it. |
| `analyzer.memory_mib` | Resident-memory limit, default 8192 (Linux; 0 = off); killed above it. |
| `analyzer.max_parallel` | Analyses at the same time, default 2; further jobs are queued. |
| `analyzer.job_lease_secs` | PostgreSQL store with several processes: a job whose process wrote no heartbeat for this long is marked failed (`job.lease-expired`) by the others; default 120, 2 to 3600 (ADR-0056). |
| `analyzer.max_output_mib` | Size cap per analyzer output file, default 512. |
| `analyzer.sandbox` | `required` (default) or `best-effort`: the analyzer's in-process OS sandbox (Linux: Landlock, seccomp, rlimits). `required` refuses to start without it. |
| `analyzer.cache_mib` | Size limit of each project's analysis result cache in `data_dir/cache/<project id>/`, default 2048; 0 = off. An exact repeat of an analysis is answered from it; the re-run at approval never is (ADR-0042, `docs/user-guide/result-cache.md`). |
| `analysis.max_counted_nodes` | Graph size limit (ANALYSIS_SPEC AN-04a), default 5000000, 1000 to 100000000. A project whose graph would be larger fails with `analysis.too-large`. Server-wide; a value other than the default is named in the impact report, the signed record (`record-binding/4`) and the `import` audit entry, and approving an analysis made with another value fails with `409 inputs.changed` (ADR-0060, `docs/user-guide/large-projects.md`). |
| `analysis.is_clone_budget` | Budget of cloned ops in the instance-sensitive mode (AN-04), default 5000000, 1000 to 100000000; recorded like `analysis.max_counted_nodes`. |

Analyses run as jobs in `data_dir/spool/<job>/` (inputs copied there, deleted after the job).
The analyzer confines itself on Linux (Landlock, seccomp, resource limits; check with
`lp-analyzer sandbox-status`). On top of that an administrator can add a launcher that
executes the analyzer in place, for example:

```json
"analyzer": {
  "launcher": ["/usr/bin/unshare", "--user", "--net", "--"],
  "timeout_secs": 1800,
  "memory_mib": 8192
}
```

`unshare --net` gives the analyzer a network namespace without interfaces (`--user` lets a
non-root service account do that where unprivileged user namespaces are enabled);
`["/usr/bin/prlimit", "--as=17179869184", "--nofile=256", "--"]` sets rlimits. What is
enforced on Linux and on Windows: `DESIGN_NOTES.md` API-14.

## Roles (ADR-0011)

Viewer (read), Author (create and submit analyses), Safety reviewer (send back or reject),
Safety approver (approve, reject, send back), Release manager and Auditor (read; the Auditor
also reads `/api/v1/audit/status`). Admin is a global account flag: creates projects and
assigns roles, but cannot author, review or approve. The author of an analysis can never
approve it, whatever roles they hold.

## API (v1, JSON, same origin)

All state-changing requests need the session cookie and the `X-CSRF-Token` header (the token
comes with `GET/POST /api/v1/session`). Errors are problem objects with a stable `code`.

| Method and path | Purpose |
|---|---|
| `GET/POST/DELETE /api/v1/session` | Current session / sign in (JSON only) / sign out |
| `PUT /api/v1/session/password` | Change your own password (`{current_password, new_password}`) |
| `GET/POST /api/v1/projects` | Projects of the caller / create (Admin; optional `input_folder` under the input root) |
| `GET/POST /api/v1/users` | Accounts / add an account (Admin) |
| `PUT /api/v1/users/{username}` | Disable or enable, grant or revoke admin (`{disabled?, admin?}`; Admin, not your own account) |
| `PUT /api/v1/users/{username}/password` | Password reset (`{password}`; Admin, not your own account) |
| `GET /api/v1/projects/{pid}` | Project with members and analyses |
| `PUT /api/v1/projects/{pid}/members/{username}` | Set a member's roles (Admin) |
| `POST /api/v1/projects/{pid}/analyses` | Start a change analysis from input paths (Author): `202` + job |
| `GET /api/v1/projects/{pid}/jobs/{jid}` | Job state `queued`, `running`, `done` (`analysis_id`) or `failed` (`error`) |
| `GET /api/v1/projects/{pid}/analyses/{aid}` | Result, history, allowed actions, policy |
| `POST /api/v1/projects/{pid}/analyses/{aid}/decisions` | submit, approve, reject, needs-analysis |
| `GET …/analyses/{aid}/record` | Signed change record (after approval) |
| `GET …/analyses/{aid}/result` | Canonical analysis result JSON |
| `GET /api/v1/keys/server`, `/api/v1/keys/server.pem` | Server public key and key id |
| `GET /api/v1/audit/status` | Audit chain status (Admin or Auditor) |
| `GET /healthz` | Liveness |

## Checking a record offline

```sh
logicproof verify --pubkey logicproof-server.pub \
    --old <old folder> --new <new folder> --register <register.json> [--hints <hints.json>] \
    CA-0001.record.json
logicproof audit verify /srv/logicproof/data/audit.log \
    --checkpoint /srv/logicproof/data/audit.checkpoint --anchor-from CA-0001.approval.json \
    --pubkey logicproof-server.pub
```

`verify` recomputes every hash from the files and checks the signature; exit code 0 means
every check that could run passed.

## Tests

- `cargo test -p lp-server -p lp-auth -p lp-workflow -p lp-audit -p lp-api-types` (the API
  tests build and run the real `lp-analyzer` and `logicproof` binaries)
- `just test-pg`: the lp-server tests again on a throwaway local PostgreSQL cluster
  (needs the PostgreSQL server binaries; not in CI)
- `just e2e`: Playwright + axe against the real server and the built web app
  (see [`../../tests/e2e/README.md`](../../tests/e2e/README.md)). Not part of CI, because CI
  runners have no browser and downloading one needs network access.
