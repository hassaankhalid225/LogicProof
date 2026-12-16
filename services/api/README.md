# lp-server — LogicProof server (M7 first slice)

On-premises HTTP server for the review and approval workflow: projects, change analyses
created from two server-side project folders, review with the four-eyes rule, signed change
records and a hash-chained audit log. It serves the web app (`apps/web`) from the same
origin. It makes **no outbound network connections and sends no telemetry**. Decision
support only: an approval in LogicProof is a recorded human decision with evidence, not a
certification.

Design decisions and open points: [`DESIGN_NOTES.md`](DESIGN_NOTES.md).

## Quick start (local, loopback only)

```sh
cargo build --release -p lp-server -p lp-cli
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
| `behind_tls` | Set when a TLS reverse proxy fronts the server: cookies get `Secure`. |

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
| `GET/POST /api/v1/projects` | Projects of the caller / create (Admin) |
| `GET /api/v1/projects/{pid}` | Project with members and analyses |
| `PUT /api/v1/projects/{pid}/members/{username}` | Set a member's roles (Admin) |
| `POST /api/v1/projects/{pid}/analyses` | New change analysis from input paths (Author) |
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
logicproof audit verify /srv/logicproof/data/audit.log
```

`verify` recomputes every hash from the files and checks the signature; exit code 0 means
every check that could run passed.

## Tests

- `cargo test -p lp-server -p lp-auth -p lp-workflow -p lp-audit -p lp-api-types`
- `just e2e`: Playwright + axe against the real server and the built web app
  (see [`../../tests/e2e/README.md`](../../tests/e2e/README.md)). Not part of CI, because CI
  runners have no browser and downloading one needs network access.
