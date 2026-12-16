# Server API (integration notes)

The LogicProof server (`lp-server`) offers the HTTP API the web app uses. Your own scripts and
tools can use the same API, for example to start an analysis from a build job or to download
a release pack. This page explains how to connect. The full reference is the OpenAPI 3.1
document **`services/api/openapi.json`** in the source tree. Open it in any OpenAPI viewer that
runs on your own computer.

LogicProof flags which safety functions a change may touch and suggests a test scope. The
API returns the same evidence the web app shows. It does not certify anything, and the
decisions (approval, test results, release) stay with the people your process names.

Background: ADR-0047 (OpenAPI document), ADR-0029 (server design), `services/api/DESIGN_NOTES.md`.

## Base address

- The server listens on the address in its configuration (`bind`). The default is
  `http://127.0.0.1:8080` (only reachable from the server machine).
- Behind TLS, use the `https` address your operator gives you.
- The server answers only to the host names in `allowed_hosts`. Other host names get
  `421 host.not-allowed`.
- All API paths start with `/api/v1`. `GET /healthz` (no login) tells you that the server is
  running.

The server makes no outgoing network calls for the API. Your exports stay on the server
machine. `POST …/analyses` names files **below the server's input folder**. You do not upload
them over HTTP.

## Signing in, session cookie and CSRF token

1. `POST /api/v1/session` with `{"username": "…", "password": "…"}`. The answer is a
   `SessionInfo` and sets the session cookie: `lp_session` over plain HTTP, or
   `__Host-lp_session` behind TLS. The cookie is `HttpOnly` and `SameSite=Strict`.
   With single sign-on, people sign in in the browser instead (`GET /api/v1/sso/login`).
2. Send the cookie with every further request.
3. Every request that changes something (`POST`, `PUT`, `DELETE`, except the login itself)
   also needs the header **`X-CSRF-Token`** with the `csrf_token` value from `SessionInfo`.
   Without it you get `403 csrf.invalid`.
4. `DELETE /api/v1/session` signs out. Idle and absolute session limits apply as configured.
   After a limit you get `401 auth.expired` (no cookie at all: `401 auth.required`). Then sign
   in again.

Example with `curl` (loopback server, account `alice`):

```sh
curl -sc jar -H 'Content-Type: application/json' \
  -d '{"username":"alice","password":"…"}' http://127.0.0.1:8080/api/v1/session
# copy csrf_token from the answer, then:
curl -sb jar -H 'X-CSRF-Token: <csrf_token>' -H 'Content-Type: application/json' \
  -d '{"title":"Line 3 guard door","old_path":"line3/old","new_path":"line3/new",
       "register_path":"line3/register.json"}' \
  http://127.0.0.1:8080/api/v1/projects/<pid>/analyses
```

Use a separate account for each tool. Give it only the project role it needs. The audit log
records every action under that account's name. The approval step asks for the password
again, or for a fresh SSO sign-in. Do not automate it: the four-eyes rule needs a person.

## Long-running work

`POST …/analyses` answers `202` with a job. Ask for its state with
`GET /api/v1/projects/{pid}/jobs/{jid}` until the state is `done` or `failed`. A failed job
gives a stable `code` (for example `analysis.timeout`). If too many analyses are waiting,
`POST …/analyses` answers `429 job.limit`. Wait and try again later.

## Errors

Errors are RFC 9457 problem documents (`Content-Type: application/problem+json`):

```json
{"type":"https://logicproof.invalid/problems/csrf.invalid","title":"Forbidden",
 "status":403,"code":"csrf.invalid","detail":"missing or wrong X-CSRF-Token header"}
```

- **`code` is stable.** Use it in your scripts, not `title` or `detail`. The document lists
  every code with its HTTP status under `x-problem-codes`, and each operation lists the codes
  it can return. The `type` URL is only a name. Nothing is served there.
- Workflow refusals add `violations` (for example `four-eyes`), and some approval refusals
  add `findings`.
- Exception: if a request body is not valid JSON, or a member is missing or has the wrong
  type, the web framework refuses it with a **plain-text** `400`, `415` or `422`, not a problem
  document. Unknown members are refused the same way.

## Downloads

| Path | Content type |
|---|---|
| `GET …/analyses/{aid}/report?format=html&lang=de` | impact report; `format` is `html`, `json`, `sarif` or `views`, `lang` is `en` or `de` |
| `GET …/analyses/{aid}/record` | signed change record (JSON, the stored bytes) |
| `GET …/releases/{rid}/pack` | release evidence pack (`application/x-tar`) |
| `GET /api/v1/audit/export` | audit log, one JSON object per line (`application/jsonl`) |
| `GET /api/v1/keys/server.pem` | the server's public signing key |

Check signed records offline with `logicproof verify --pubkey <file> <record>` and packs with
`logicproof verify-pack --pubkey <file> <pack>`, using the server's public key.
See [Release evidence pack](release-pack.md).

## Versions and compatibility

- The API version is in the path (`/api/v1`). Within v1, LogicProof only adds members and
  operations. It does not rename or remove them. Ignore members you do not know.
- Signed and hashed documents carry their own schema name and version (for example
  `logicproof.approval/3`). Verifiers accept every older version.
- `services/api/tests/openapi.rs` checks the document on every build. It checks that the
  routes and methods match the server, that every problem code the server sends is listed,
  and that real answers match the schemas.
