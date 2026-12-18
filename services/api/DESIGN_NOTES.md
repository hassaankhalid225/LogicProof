# lp-server — design notes (M7 slices, M8 part A)

Decisions taken while building the first M7 slice: review and approval workflow, local
accounts with RBAC, and the web screens. The lead moves accepted items into `docs/` (ADRs,
ARCHITECTURE). Each entry gives the decision, the reason, and the follow-up.

Crates: `lp-server` (this folder), `crates/lp-api-types` (wire contract), `crates/lp-auth`
(passwords, sessions, CSRF, lockout, permission matrix, SSO seam), `crates/lp-workflow`
(states, four-eyes policy), `crates/lp-audit` (file-backed audit chain on `lp-evidence::audit`).

## API-01 Analysis runs in a separate lp-analyzer process (resolved in M8, API-14)

M7 ran the analysis in-process (`spawn_blocking`). Since M8 `lp-server` links no parser:
every analysis is a job run by a separate `lp-analyzer` process through a job folder
(ADR-0006, ADR-0027 condition 4; API-14). `cargo tree -p lp-server` shows no `lp-intake`,
`lp-st`, `lp-simaticml`, `lp-xml` or `lp-pipeline`.

## API-02 File-backed state instead of PostgreSQL

`data_dir/state.json` (users, projects, members, analyses, history) is written atomically
(temporary file, `fsync`, rename) under one in-process lock. Results and signed records are
immutable blobs in `data_dir/objects/ab/cdef…` keyed by SHA-256 and re-hashed on read. The
audit log is `data_dir/audit.log` (API-09). One server process per data folder. Since
ADR-0044 this is the default `file` store behind the `StoreBackend` seam; an optional
PostgreSQL store with a DB-level append-only audit table exists (API-21), and objects go
through `lp-cas` (zstd at rest for new objects, old raw objects still read).

## API-03 Wire types, the OpenAPI 3.1 document (ADR-0047)

`lp-api-types` (plus the release and trace response types in `src/release.rs`, `src/trace.rs`)
is the source of the wire contract; `apps/web/src/api/types.ts` mirrors it by hand. Rules: v1
changes are additive only; enums are kebab-case strings; errors are RFC 9457-style problem
objects with a stable `code` (and `violations` for workflow refusals).

`services/api/openapi.json` (OpenAPI 3.1.0, JSON Schema 2020-12) describes every route and
method, path and query parameters, request and response bodies (closed objects:
`additionalProperties: false`, except the analysis `result` and the trace `function`, which
have their own schemas), the cookie session (`lp_session` / `__Host-lp_session`) and the
`X-CSRF-Token` header as security schemes, and the problem codes: a catalogue
`x-problem-codes` (code → statuses, description) and per operation the codes it can answer.
It is hand-written, not generated: no OpenAPI or JSON Schema generator crate is in the lock
file, and `deny.toml` is not widened for one. `tests/openapi.rs` keeps it honest: paths equal
the router's (`api::Routes` records every path it registers; `testing::route_paths`), methods
equal the router's (`Allow` of a `405`), every problem code the server can send is catalogued
and every catalogued code exists in the sources, and 44 real responses of a fixture journey
validate against the operation's schema (Python `jsonschema`; skipped with a message when
missing). Integration notes for API users: `docs/user-guide/api.md`.

## API-04 Shared analysis pipeline (resolved, EV-08)

`lp-analyzer` calls `lp-pipeline` (`ingest`, `Pair`, `analyse`, `Analysis::binding`), the same
code as `logicproof impact --json --revalidation` and `logicproof record` (options
`ci+refine`, kills on; same tool version), so `logicproof verify` re-runs the analysis and
gets the same hashes. The stored result is byte-identical to the CLI output: the tests run
the real `logicproof` binary and compare bytes (`tests/api.rs::stored_results_are_deterministic`,
`vendor_compare_list_is_bound_into_the_record`, and the launcher test). An analysis may name
a vendor-compare list (`vendor_compare_path`); it is then bound into the record
(record-binding/2, lp-evidence EV-17) with **the signed-in author's actor id as `typed_by`**
(ADR-0027 condition 3). A client-sent `vendor_compare_typed_by` is refused with
`422 input.vendor-compare-typed-by`; the member stays in the request type only so that old
clients get a clear error instead of `deny_unknown_fields`. The analysis detail returns the
bound id (`inputs.vendor_compare_typed_by`) and the account behind it
(`inputs.vendor_compare_typist`, a `Person`), plus the plain SHA-256 of the list file bound in
the record (`inputs.vendor_compare_sha256`; absent for analyses stored before this field), so
the page can show what the record binds. `SessionInfo.two_admin_rule` tells the web app
whether administrator grants need a second administrator (ADR-0032). The CLI keeps free text
(`--vendor-compare-typed-by`, "stated, not authenticated"). Codes:
`input.vendor-compare-typed-by`, `input.vendor-compare-invalid`.

## API-05 Asynchronous analysis request (202 + job)

`POST …/analyses` checks the caller (Author role, not admin), the title and the input paths
(API-06) synchronously, then answers **`202 Accepted`** with an `AnalysisJob`
`{id, project_id, state, created_at, analysis_id, error}` and `Location:
/api/v1/projects/{pid}/jobs/{jid}`. `GET …/jobs/{jid}` answers the job; only its author sees
it (others, and unknown ids, get `404 job.not-found`). States: `queued` (waiting for a slot,
`analyzer.max_parallel`), `running`, `done` (`analysis_id` set; the analysis is stored and
audited as before) or `failed` (`error: {code, detail}`; nothing stored or audited). Jobs are
kept in memory only (newest 500 finished jobs); after a restart a job id answers
`job.not-found` and the spool folder is emptied. If the author loses the Author role while
the job runs, the job fails with `rbac.role` and nothing is stored. The web app polls every
500 ms and announces queued/running in a polite live region. Job ids are `job-` + 24 random
hex digits (not guessable). The approval re-run (API-07, `inputs.changed`) uses the same
analyzer synchronously within the approval request.

## API-06 Inputs are paths under one configured input root

Clients never upload code in this slice. A request names two folders and a register (plus
optional hints) **relative to `input_root`**. `src/paths.rs` refuses: empty or over-long paths,
control characters, backslashes, leading `/`, drive letters / `:`, empty, `.` and `..`
segments, a symbolic link at any segment (checked with `symlink_metadata` before
`canonicalize`), and anything whose canonical path is not inside the canonical root. Files
are read with a size cap and a same-file check. Symlinks *inside* an analysed folder are left
to lp-intake's safe walk, which skips them and marks the version blocking. The absolute
root is never sent to clients; the UI shows `input_root_label`.
Since the M8 security review (F-06) the checks run on file descriptors: the root is opened
once and each request path is walked from it with `O_NOFOLLOW | O_DIRECTORY` (lp-spool
`InputRoot`), and the capture reads relative to those descriptors, so a folder swapped for a
link after the check is never followed. A project can have an `input_folder` beneath the root
(F-08, set when an admin creates it): its analyses' paths are then relative to that folder,
checked before joining, also at the approval re-run.

## API-07 Review workflow and four-eyes policy

States: `draft → in-review → approved | rejected | needs-analysis`; `needs-analysis →
in-review` on resubmission; approved and rejected are final. Policy `lp.four-eyes.default@1`
(`lp-workflow::Policy::default_policy`): approval needs the Safety approver role, the author
may not decide (D-12), a person who sent the analysis back may not approve it later
(`four-eyes.reviewer`), a reason of at least 15 characters, the confirmed statement and the
password (re-authentication). Admin is a global flag that cannot author, review or approve
(ADR-0011). Every rule is checked on the server; the UI only displays what
`actions.*.allowed/reason` says. All violations are returned at once (`violations`).
Account independence (M8 review F-05, ADR-0031): the server records who created each
account, who set the password in force and who granted each project role. An approval is
refused with `four-eyes.same-admin` when one admin set the passwords of both the author and
the approver (or is one of them and set the other's); with `two_admin_rule`, creation and
role grants count too. Accounts added offline by the host operator do not count. Since the
re-check (N-04, ADR-0032) control is followed transitively through admin accounts (an
account whose password was set by `admin2`, whose own password `admin1` set, is controlled by
both), the check compares the two controller sets (`controlled_by`), and under
`two_admin_rule` the admin flag is granted only when a second, independent, pre-existing
admin confirms a request (`409 user.admin-confirm-same` otherwise). Both
accounts' history is stored with the approval (`author_account`, `approver_account` in the
API) and written to the approval's audit entry (`details.accounts`).
Before signing, the server re-runs the analysis on the current files and refuses with
`409 inputs.changed` if the record hash differs from the one the reviewer saw.
Since ADR-0034, submission and approval also need a disposition for every blocking finding
(`409 disposition.missing` with the open finding ids), and a disposition changed after
approval withdraws it (API-16).

## API-08 Signed record and what it does not say

On approval the server builds the same `Binding` as `logicproof record` and signs a
`ChangeRecord` with the server key (`signing_key`, Ed25519 PKCS#8 PEM from
`logicproof keygen`; refused if group/other can read it). `reviewer` is the pseudonymous
actor id; the record keeps `reviewer_authenticated: false`. The server then signs an
`approval/v2` statement (lp-evidence EV-18, EV-20) that references the record by file SHA-256
and record hash and carries the authenticated reviewer (pseudonymous id and acting role, **no
display name** since M8, ADR-0027 condition 3), policy id and version, reason, time,
`reviewer_authenticated: true` and `reauthentication: "password"` (`"oidc"` for a single
sign-on session that re-authenticated at the provider, API-19). `approval/v1` files from
M7 (with the display name) still verify. Since ADR-0034 the server signs `approval/3`
(`approval/2` plus the dispositions, lp-evidence EV-23); `approval/2` and `/1` files still
verify.
Both files are stored in the object store; `GET …/approval` downloads `<aid>.approval.json`
(audited as `export`, `404 approval.not-found` for approvals made before this slice). The
audit entry of the approval also records `approval_sha256`.
`logicproof verify --approval <file> <record>` checks the pair offline.

## API-09 Audit log

`lp-audit` keeps a hash-chained JSON-lines file built on `lp_evidence::audit`; the chain is
verified on start, and an append refuses if the file length changed outside the server.
Actions used: `project-create`, `user-create`, `role-change`, `import` (analysis created; with
`vendor_compare_sha256` when a list is used), `decision` (submit, reject, needs-analysis),
`approval`, `export` (record, approval or result downloaded). Actor ids are pseudonymous;
names and passwords never enter the log. The entry is appended (and synced) before
`state.json` is saved, so a crash can leave an audit entry without a state change but never
the reverse. Each entry is one `write`; a failed or short write cuts the file back to the
last complete entry (re-check N-02). Offline `lp-server user-add` is logged too (since M8): it opens the log (creating
the genesis entry if there is none), verifies the chain and appends `user-create` with details
`{person, admin, channel: "offline"}` and actor `lp-server.local-operator` before saving the
account; a broken chain or a refused account leaves both files unchanged. Run it while the
server is stopped (one process per data folder, API-02).
`logicproof audit verify data/audit.log` checks the file offline.

Since the M8 security review (F-07, ADR-0031): the server signs a checkpoint of the log
(`audit.checkpoint`, DSSE, `logicproof.audit-checkpoint/1`) at start-up, every 100 entries,
after every approval, after offline commands and at shutdown (SIGTERM or Ctrl-C), and copies
it to `audit_checkpoint_copy` if set. `state.json` is sealed: `state.seal` is a signed
statement over the state's SHA-256 (with the previous state's hash and the audit head),
written before the state. At start-up (and in `user-add`) the server refuses a data folder
where `state.json` exists but `audit.log` does not, where the log is shorter than or differs
from any checkpoint found, or where `state.json` matches neither the seal nor its previous
hash. `lp-server reseal` (server stopped, audited as `restore` by the local operator) seals
a state after an operator checked it (an upgrade from an older server, or a restore). Each
signed approval carries the audit head before its own entry (`audit_anchor`); `logicproof
audit verify --anchor-from <approval>` fails on a log cut below it. RR-2 still applies: the
host owner holds the signing key and can re-sign everything; the copy folder and exported
approvals limit what a cut can hide from someone who kept them.

Since the re-check (N-05, ADR-0032): the state is written to `state.json.next`, sealed (the
seal names the audit head), then renamed; a sealed `.next` is rolled forward at start-up.
Start-up also refuses entries after the sealed head, a missing checkpoint beyond genesis, a
missing state where a log beyond genesis or a seal exists, and a state put back one step.
Exports save (and so seal) the state. A torn last line not covered by a checkpoint or the
seal is cut, kept in `audit.log.torn-<len>` and recorded as a `restore` entry. Each
checkpoint head goes to stderr with the `logicproof audit verify --expect-head` command, so
the journal can detect a whole data folder put back to an older consistent copy.

## API-10 Accounts, sessions, CSRF

- Local accounts only. The first administrator is created with `lp-server user-add`
  (password on stdin, never argv) while the server is stopped; further accounts by an Admin
  through `POST /api/v1/users` (`{username, display_name, password, admin}`, unknown members
  refused; same rules as `user-add`; codes `input.username`, `input.display-name`,
  `input.password`, `user.exists`; `201` with the account, never the password or hash; hashing
  runs off the async runtime and the password is zeroised). `GET /api/v1/users` lists accounts
  (Admin only). Membership and roles are set by an Admin (`PUT …/members/{username}`).
- Passwords: Argon2id via the RustCrypto `argon2` 0.6 crate (pure Rust, MIT OR Apache-2.0,
  passes `cargo deny`), library defaults (m = 19 MiB, t = 2, p = 1), PHC strings; only
  `$argon2id$` hashes verify. Rules: at least 12 characters, at most 1024
  bytes, no control characters, not the username. Unknown users
  are checked against a dummy hash to keep timing similar. `PasswordHasher` is a trait.
- Lockout: 5 failures → 5 minutes (`429 auth.locked`), per lowercased username. Since the
  M8 review (F-02) every attempt is reserved under the lock before the hash runs (in-flight
  attempts count), for logins, approval re-authentication and password changes. User names
  over 64 bytes are refused before any lookup (F-04); the table holds at most 10 000 names
  and drops expired entries. Password hashing runs on at most `min(CPUs, 4)` threads with at
  most 64 waiting; more get `503 server.busy` (F-03).
- Sessions: 256-bit random token in cookie `lp_session` (`HttpOnly; SameSite=Strict; Path=/`),
  behind TLS `__Host-lp_session` with `Secure` (F-14); a request with two session cookies has
  no session. Stored as SHA-256 only; idle 30 min, absolute 12 h.
- Account lifecycle (F-11): `PUT /api/v1/users/{username}` (`disabled`, `admin`) and
  `PUT /api/v1/users/{username}/password` (Admin, never their own account, `user.self`), and
  `PUT /api/v1/session/password` for oneself (current password checked with the lockout).
  Audited as `user-update` (details: `person` and `disabled`, `admin` or `password: reset |
  changed`); the account's sessions end (on a change by the holder: the other sessions).
  Disabled accounts cannot log in and are refused on every request.
- CSRF: every state-changing request needs header `X-CSRF-Token` equal to the session's
  token (constant-time compare). Login itself only accepts `application/json` (forms get
  `415`), which a cross-site form cannot send; SameSite=Strict covers the rest.
- SSO: OpenID Connect through `lp-oidc` when `sso` is configured (API-19, ADR-0041); the
  M7 `IdentityProvider`/`OidcStub` seam is gone. SAML only through the customer's OIDC broker
  (ADR-0011 option A).

## API-11 Network exposure and headers

Default bind `127.0.0.1:8080`; a non-loopback bind is refused unless `behind_tls: true` (TLS
terminates at a reverse proxy, ARCHITECTURE §14). No telemetry. The only outbound
connections are single sign-on requests to the configured identity provider's host, when an
administrator configures `sso` (API-19, `lp-oidc` OIDC-01/OIDC-04).
Requests whose `Host` is not in `allowed_hosts` (default: loopback names and the bind
address) get `421 host.not-allowed` (F-15, DNS rebinding). `server.internal` answers carry an
error id only; the detail goes to the server log (F-16). At most 4 open analysis jobs per
author and 32 in all (`429 job.limit`, F-18).
Responses carry CSP (same as `apps/web/index.html` plus `frame-ancestors 'none'`),
`X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`,
COOP/CORP same-origin; `/api/` responses are `Cache-Control: no-store`. The SPA is served
from `web_dist` through the same path checks as inputs.

## API-13 Dashboard

`GET /api/v1/dashboard` answers, per project the caller can see, the counts of analyses by
status, the in-review analyses the caller may decide (approve, reject or send back under the
policy, so the author never sees their own analysis there) and the newest affected/unknown
verdicts (at most 10, newest analysis first, from `flagged` stored with each analysis).
Admins without a project role get counts only (`can_read: false`); others only see projects
they are members of.

## API-14 Analyzer jobs: spool, limits, sandbox (ADR-0006, ADR-0027 condition 4)

`src/analyzer.rs`. Per job the server:

1. creates `<data_dir>/spool/<job id>/`, copies both input folders into `blobs/` (lp-spool
   `capture`: lists and copies bytes, parses nothing) and writes canonical `job.json` (also
   the register, hints and vendor-compare list as blobs, the tool version);
2. starts `lp-analyzer run <job folder>` (program: `analyzer.program`, default the
   `lp-analyzer` next to `lp-server`; optional `analyzer.launcher` argv in front) with an
   **empty environment**, stdin and stdout on the null device, stderr to a file in the job
   folder, the job folder as working directory;
3. polls the child (2 ms doubling to 50 ms) and **kills it** when `analyzer.timeout_secs`
   (default 1800) passes or, on Linux, when its resident memory (`/proc/<pid>/status`
   `VmRSS`) exceeds `analyzer.memory_mib` (default 8192, NFR-003; 0 = off);
4. reads `out/` through lp-spool `read_output` (each file capped at `analyzer.max_output_mib`,
   default 512; canonical form; summary names the job by SHA-256; binding re-parsed (EV-21)
   and its file list and hashes cross-checked against what the server captured; result hash
   equals the binding's) and maps the exit code: 0 + complete output = done, 3 + refusal =
   the refusal's code, anything else (signal, other code) = `analysis.crashed`;
5. always deletes the job folder; at start-up the whole spool folder is emptied, and
   `lp-analyzer --version` must answer the server's own version or the server does not start;
   `lp-analyzer sandbox-status --sandbox <analyzer.sandbox>` must report the sandbox enforced
   in `required` mode or the server does not start (the status line is logged either way).
   The server passes `--sandbox`, `--max-memory-mib`, `--max-output-mib` and
   `--max-cpu-secs` (= `timeout_secs`) after the job folder, so a launcher sees `$1` =
   program, `$2` = `run`, `$3` = job folder as before.

Failure codes in the job (`JobError.code`, Fluent `error-<code>`): input errors from the
analyzer (`input.register-invalid`, `input.hints-invalid`, `input.vendor-compare-invalid`,
`input.folder`), `input.too-large` (capture over the intake ceilings), `analysis.timeout`,
`analysis.memory`, `analysis.crashed`, `analysis.output-too-large`,
`analysis.output-invalid`, `analysis.internal`, `analysis.too-large` (API-24, 422), `job.invalid`, `job.version`,
`sandbox.unavailable` (M8 part B: the required analyzer sandbox could not be enforced). The analyzer's
stderr goes only to the server's stderr log (first 2 KiB, control characters blanked), never to the client: it could name
host paths.

**Isolation as built (child process, ADR-0006 option 3 plus the spool of option 4).** What
the server enforces itself, without `unsafe` code or new dependencies:

| Control | Linux | Windows |
|---|---|---|
| Separate process, no parser in lp-server | yes | yes |
| Inputs copied into the job folder; analyzer reads only blob ids (never turns names into paths) | yes | yes |
| Empty environment (no `PATH`, no proxy variables, no secrets) | yes | yes |
| No inherited stdin/stdout; stderr to a job file | yes | yes |
| Wall-clock limit, kill on expiry | yes | yes |
| Memory limit, kill above it | yes (`VmRSS` of the child, polled) | not measured by the server; the analyzer's Job Object limits committed memory to `memory_mib` (built, not run on Windows) |
| Output size cap and checked import | yes | yes |
| No network by construction (no socket code in lp-analyzer, no network crate linked) | yes | yes |
| In-process sandbox (`analyzer.sandbox`, default `required`; lp-analyzer AZ-09) | Landlock: read only the job folder, write only `out.tmp/` (and files in the project's result-cache objects folder, ADR-0042, lp-analyzer AZ-11), no exec, no TCP (ABI ≥ 4); seccomp: no sockets, exec, fork/clone, ptrace, namespaces, mounts, BPF, io_uring, signals to other processes; rlimits: no core dumps, 64 files, no processes, address space 2 × `memory_mib`, file size `max_output_mib`. The server refuses to start (and refuses degraded job reports) in `required` mode if a core layer is missing. | partial, built but **not run on Windows**: Job Object (one process, kill-on-close, memory, CPU time, UI restrictions), privileges removed, low integrity (no writes outside the job folder; reads not confined); no network confinement, so never `enforced`: `required` refuses, the operator sets `best-effort` (lp-analyzer AZ-09) |
| Network namespace (optional, on top) | launcher `["/usr/bin/unshare", "--net", "--"]` (root) or `["/usr/bin/unshare", "--user", "--net", "--"]` | **no** (Windows Firewall rule or AppContainer: operator) |
| Address-space / file-descriptor limits | in-process (above); a `prlimit` launcher still works | **no** |
| Read-only view of the rest of the file system, other user id | operator: separate service account, systemd sandboxing, or the container worker mode below | operator: separate account |

The three Linux launchers above were run in the development container (Linux 6.18, as root)
with the launcher test in `tests/api.rs`: the result stayed byte-identical to the CLI. A
launcher must exec the analyzer in place (as `prlimit` and `unshare` without `--fork` do):
the server measures memory of, and kills, the process it started; a forking launcher would
leave the analyzer outside both limits.

**Deviation from ADR-0006 as written (for the lead).** ADR-0006 chose option 4: a separate
analyzer *container* with no network that polls a spool (`incoming/running/done`, job id =
SHA-256 of `job.json`). M8 part A builds option 3 (spawned child) with a spool-like job
folder, because the server runs as a single binary today and the container deployment
(`deploy/`) does not exist yet. The job folder format (`job.json`, `blobs/`, `out/`, exit
codes) is designed so that a container worker mode only adds the claim/rename protocol; it is
not built. See `crates/lp-analyzer/DESIGN_NOTES.md` AZ-07.

## API-15 The sandbox of each analysis is recorded (Q-AZ-5; pre-pilot hardening)

Each analysis (and each approval's re-run) stores `sandbox` (`lp_api_types::AnalysisSandbox`):

- `job`: the analyzer's report for this job, shortened (`platform`, `mode`, `enforced`,
  layer names and states, `gaps` as `name: why`, `kernel`, `landlock_abi`).
  **Self-attested** (M8 review F-17): written by the process that parsed the customer files;
  `self_attested: true` says so in the API.
- `server_probe` and `server_probe_at`: the server's own `lp-analyzer sandbox-status` run at
  start-up (what the system can enforce, independent of any job), next to it.
- `matches_probe`: the job's platform, `enforced` and layer states equal the probe's; a
  difference is logged.

Shown in `GET …/analyses/{id}` (`sandbox`, and `approval.sandbox` for the re-run the signed
record was built from); written as a `sandbox` member into the `import` and `approval` audit
entries (`job`, `server_probe` with `layers` as `name=state`, `matches_probe`,
`attested_by: "lp-analyzer (self-attested)"`). Absent (`null`) for analyses stored before.

**Where it is not:** the change record and the approval statement are unchanged. The record
predicate (`change-record/1`) is strict and deterministic: the same inputs give the same
record bytes, also from `logicproof record`, and older verifiers refuse unknown members, so
an environment-dependent member would break both. `approval/v2` could carry it as an optional
member (as `audit_anchor`), but older `logicproof verify` builds would then refuse new
approvals, and a self-attested claim would gain the weight of a signed server statement. The
audit entries are hash-chained and covered by the signed checkpoints written after every
approval, which is the integrity this information needs.

**Refuse or flag, per configuration (`analyzer.sandbox`):** `required` (default) refuses a
job whose report is not enforced (`analysis.output-invalid`; the analyzer itself already
refuses with `sandbox.unavailable`) and the server does not start without the probe enforced;
`best-effort` stores the analysis with `job.enforced: false` and the gaps (flagged in the API
and the audit entry) and logs a `DEGRADED` line per job. Approvals in `best-effort` mode
record the re-run's degraded state the same way.

## API-16 Finding dispositions, comments, notifications (ADR-0034)

Findings are derived from the stored result on every request
(`lp_evidence::findings_of_result`; ids per lp-workflow WF-03) and shown in
`GET …/analyses/{id}` as `findings` (with `allowed`, `justification_required`, the disposition
in force and the comments) and `findings_status` (`total`, `blocking`, `dispositioned`,
`open_blocking`, `dispositions_sha256`); `actions.disposition` and `actions.comment` say what
the caller may do. Routes:

- `PUT /api/v1/projects/{pid}/analyses/{aid}/findings/{fid}/disposition`
  `{kind, justification?}` → the analysis. Rules: lp-workflow WF-04, WF-05. Audit entry
  `disposition` (object `finding` `<aid>/<fid>`, details: kind, source, finding kind, subject,
  justification, role, `previous`); a new `product-defect` disposition also writes a
  `product-defect` entry (`priority: P0` for R1, else `unrated`; FR-040). Identical repeat =
  no change, no entry. On an Approved analysis: an `invalidation` entry stating what changed
  (finding, subject, old → new disposition, old approver, `approval_sha256`, approved
  `dispositions_sha256`), the approval moves to `superseded_approvals` with `invalidated`, the
  status returns to In review, history step `invalidated` (FR-054). The record and approval
  downloads answer 404 until the next approval.
- `POST …/findings/{fid}/comments` `{text}` → the analysis. Rules: WF-08; at most 1000 comments
  per analysis (`409 comment.limit`). Audit entry `comment` with the text and the mentioned
  actor ids; comments are shown from the state and the entry's sequence number is their id.
- `GET /api/v1/notifications` → `{unread, items}` (newest first, the newest 200 kept per user,
  only for projects the user still has a role in); `POST /api/v1/notifications/read`
  `{ids?, all?}`. A mention of an enabled project member (not the writer) creates one; there is
  no e-mail. Notifications are state, not audit entries (the comment entry names the mentions).
- Decisions: `submit` and `approve` count open blocking findings (`409 disposition.missing`,
  `findings: [ids]`, detail names subject and source); `approve` accepts
  `dispositions_sha256` and refuses `409 dispositions.changed` if the list changed since the
  approver loaded it; the submit and approve audit entries record `dispositions` (count) and
  `dispositions_sha256`; the signed statement is `approval/3` and the stored approval has
  `statement_version: 3` and `dispositions_sha256`.
- `404 finding.not-found` for an id the result does not produce.

State: per analysis `dispositions` (by finding id), `comments`, `superseded_approvals`; global
`notifications`, `next_notification`; all omitted when empty so older state files
re-serialise byte-identically (the seal stays valid). Analyses already In review need
dispositions before approval; approved ones are untouched. The OpenAPI document
(`services/api/openapi.json`, API-03) describes these routes.

## API-17 Safety rule checks in review, rule-set invalidation, audit export (ADR-0038)

- **Rules in every analysis.** The analyzer runs the rule checks (lp-analyzer AZ-10). The stored
  analysis keeps `rule_set {id, version, content_hash}` from the binding. The import audit
  entry names it. `GET …/analyses/{id}` shows `rule_set` with `current` (is it the server's
  rule set now), and the rule findings appear in `findings` with `source: "rule"`,
  `kind` = rule id and `rule_finding_id`. Dispositions follow WF-04. On a rule finding,
  `confirmed` is shown as "Accepted deviation".
- **Four-eyes per disposition** (WF-10). Each disposition keeps `first_by` (omitted when it
  equals `by`), and the disposition audit entry records `first_by` and, for rule findings,
  `rule_finding`. The configuration key `approver_may_disposition` (default `false`) selects
  `Policy::site`. The approve audit entry records `approver_may_disposition` and `rule_set`.
  `four-eyes.disposition` is 403.
- **Rule-set invalidation** (FR-054, WF-11). At start-up (`AppState::open`, before the
  start-up checkpoint), every approved analysis whose `rule_set` is not
  `lp_rules::RuleSet::builtin()` (including analyses without one) is invalidated:
  - an `invalidation` entry by `lp-server` with `change: "rule-set"`, `from_rule_set` and
    `to_rule_set`;
  - status In review and a history step `invalidated`;
  - the approval moves to `superseded_approvals` with `invalidated.change = "rule-set"`;
  - state persisted and a checkpoint written.

  Approval of such an analysis is refused with `409 rule-set.changed`. The server depends on
  `lp-rules` only for the built-in rule set.
- **Audit export** (Q-34-4). `GET /api/v1/audit/export[?action=<code>]`, admin or Auditor. It
  answers with the verified log as JSON Lines (`application/jsonl`, attachment `logicproof-audit-<action or all>.jsonl`), the exact
  log lines, filtered to one action when given. The download is audited as `export`
  `{what: "audit export", filter_action, entries}`. Errors: `422 audit.action-unknown`,
  `422 audit.query-invalid`, `409 audit.broken` (the chain does not verify). The route is
  registered in `review::routes()`. The web Users page links "Download product-defect
  entries" (`action=product-defect`). Nothing is sent anywhere.
- **Report.** `GET …/report` adds the rule set, the rule checks and the dispositions of the
  stored approval/3 (lp-report RP-12).

## API-18 Traceability graph per safety function (FR-055, ADR-0039)

`GET /api/v1/projects/{pid}/analyses/{aid}/trace/{sf}` →
`{analysis_id, schema, analysis_version, impact_hash, trace_hash, result_sha256, function,
truncated?}` (module `trace`). `function` is the graph of `sf` taken from the `trace` member of
the stored result document, always in the `logicproof.trace/1` function shape: copied from a
`/1` document (lp-impact IM-23, results stored before ADR-0045) or expanded from the shared
tables of a `/2` document (IM-24; runs and indices are checked, a damaged member is a 500);
`schema` names the stored version. The graph is
computed by `lp-analyzer` in the job, the server only reads JSON (ADR-0029). Same access as
`GET …/analyses/{aid}` (`read_roles`); not audited, like that read (the result download is
audited as an export). Before answering, the server checks `trace.schema` and that
`trace.impact_hash` equals the result's `impact_hash` (else 500). Errors: `404
analysis.not-found`, `404 trace.function-not-found`, `404 trace.not-available` (a result
stored before the graphs existed; re-run the analysis). Tests: unit tests in `src/trace.rs`,
`tests/trace.rs` (same answer as the analysis read for every account, another project's
analysis, unknown ids, read-only, graph equal to the stored result and to
`logicproof impact --json`).

*Display cap (ADR-0045):* above `NODE_LIMIT` (250) elements or `EDGE_LIMIT` (1,000)
connections the answer holds a cut graph and `truncated: {node_limit, edge_limit, nodes_total,
nodes_shown, edges_total, edges_shown, hidden_nodes, hidden_edges}` (hidden counts per impact
`{affected, unknown, none}`; an unexpected impact value counts as unknown). Evidence elements
(affected, on the path, unchanged-affected, declared, changed, path steps) are always kept,
even above the cap; then unknown, then not-impacted elements, in stored order. A connection
is shown only with both ends, ranked on-path, affected, unknown, none. Deterministic: the same
stored graph gives the same answer. The stored result, its download and the release pack are
never cut. Unit tests: cap keeps the evidence and counts what it hides; evidence above the
cap; `/2` expansion equals `/1`; damaged `/2` refused.
## API-20 Releases, recorded tests, serial numbers, retention (ADR-0040)

`src/release.rs`; routes merged into the router with one line in `api.rs`. Permissions
(lp-auth): `RecordTests` = Safety reviewer or Safety approver; `Release` = Release manager.
Reading needs any role on the project. Every state change writes an audit entry; the action
codes are `test-record`, `release`, `serial-assign`, `retention` and `export`.

- `PUT /api/v1/projects/{pid}/analyses/{aid}/tests` `{acceptance_confirmed, tests: [{test_id,
  outcome: passed|failed|not-run, reference, note}]}` → the recorded tests. Only for an
  analysis that is approved and not invalidated (`409 tests.not-approved`) and not yet part of
  a release (`409 tests.released`). The record (`logicproof.test-record/1`) is bound to the
  approval's record hash. Every suggested test (from the stored result's revalidation scope)
  needs an entry, and `not-run` needs a note (`422 tests.invalid` with `violations`). Audit
  `test-record` (object `analysis`, hash of the test record; details: record hash, role,
  acceptance, `id=outcome` list). Recording again replaces the record and writes a new entry.
- `GET …/releases` → `{releases (newest first), candidates (approved, oldest first, with
  suggested and recorded tests and released_in), can_release, can_record_tests,
  default_retention_years}`. `GET …/releases/{rid}` → one release.
- `POST …/releases` `{label, manufacturer, machine_type, language, export_method,
  engineering_tool?, signatures: [{name, value, source}], printout_sha256?, identification,
  components?, analyses: [ids, oldest first], retention_years?}`. Refused with
  `409 release.preconditions` and every missing item in `violations` (FR-062): an analysis
  listed twice, not approved or already released; no recorded tests; field rules
  (`ReleaseDef::problems`); then the register file and every file of the final version are
  read from the input root (project folder applied) and must have the SHA-256 the last record
  names; then `lp_pack::preconditions` (chain from the previous release of the project, tests,
  approvals, signatures, identification). The vendor signatures are stored as confirmed by the
  caller at that time. Then (ADR-0047) the LAD/FBD drawings of the final version are made:
  with an analyzer slot (`analyzer.max_parallel`), `Analyzer::render` writes a drawing job
  (exactly the checked files, the hints file the last record binds, read from the input root
  and checked against `binding.hints_sha256` as a precondition, and the pack language) and
  runs `lp-analyzer render` in the sandbox with the analysis limits; the output is checked
  (`lp_spool::render::read_drawings`: SVG allow-list, files read = files given) and any
  failure is `500 release.drawings` with the analyzer's code (nothing recorded); drawings
  larger than `analyzer.max_output_mib` (`render.too-large`, ADR-0053) get a detail that
  names the limit and says to raise it. The drawings
  are stored as `StoredLogic {origin: "<unit> network <n>", sha256, kind: "svg"}` after the
  export files, and the release records `logic_source: "server-rendered"`; releases stored
  before ADR-0047 have neither member and rebuild as `server-exports` packs, byte for byte.
  On success: the register and logic files go into the object store, the
  audit entry `release` is written (object `release`, hash of the release definition) and its
  head becomes the pack's anchor (EP-15); the pack is built, signed with the server key and
  stored; `201` with the release.
  **Lock scope** (2026-12-16): the state lock is held only to read the plan (`ReleasePlan`:
  analyses, tests, review history, release definition, project serial events, release number,
  audit head) and, at the end, to record the release. Reading the stored objects and the input
  files, the preconditions, building, signing and storing the pack run on the blocking pool
  without the lock, so other requests are served meanwhile. The `release` entry is computed
  ahead (`AuditEntry::new` on the planned head) and is the anchor inside the pack. Under the
  lock again the plan is read a second time: if anything except the release number and the
  audit head differs, `409 release.changed` (nothing recorded; retry as is); if only the number
  or the head moved on (other activity), the pack is rebuilt with the new anchor, at most 3
  times, then `409 release.busy` (retry as is). The appended entry must equal the predicted
  one. Test: `tests/release.rs` `pack_is_built_outside_the_state_lock` (a test hook,
  `AppState::set_test_hook`, never set in production, holds the build while the test sends a
  concurrent request).
- `GET …/releases/{rid}/pack` → the pack as a deterministic `.tar`
  (`application/x-tar`, `Content-Disposition` attachment, header `x-logicproof-pack-id`). The
  pack is rebuilt from the stored inputs on every download, so it includes serial
  assignments made since the release; two downloads with no change in between are
  byte-identical. Audit `export` (pack id and manifest hash). The build runs without the
  state lock (a stored release does not change; the serial events are those at the request).
- `POST …/releases/{rid}/serials` `{serials, date, reason?}` (Release). Serials are a list or a
  range (lp-pack PK-15); the date is `YYYY-MM-DD`. If any serial is currently assigned to
  another release, `409 serial.reason-required` lists `serial: release` in `violations`; with a
  reason (10 to 2000 characters, `422 serial.reason` otherwise) the move is done. Audit
  `serial-assign` (object `release`, hash of the serial list; details: spec, date, count,
  `moved_from`, reason). The stored event's `seq` is that entry's sequence number. Refused
  for archived releases (`409 release.archived`).
- `GET …/serials` → the assignment in force per serial; `GET …/serials/{serial}` → the
  timeline (J6): every assignment, oldest first, with `current` and `moved_from`
  (`404 serial.not-found`, `400 serial.invalid`).
- `DELETE …/releases/{rid}` is always refused (FR-066): `409 retention.active` before
  `retention_until` (release date + retention years), `409 retention.procedure` after it. The
  attempt itself is logged (`retention`, details `operation: delete`, `outcome: refused`).
- `POST …/releases/{rid}/archive` `{reason}`: administrators only (`403 rbac.admin-only`),
  reason 10 to 2000 characters. Writes the release-time pack to
  `<data>/archive/<rid>/<pack_id>.tar`, marks the release archived, audit `retention`
  (`operation: archive`, `outcome: done`, reason). The archive move is the logged admin
  procedure FR-066 asks for; nothing is deleted.

Retention is per release (`retention_years`, minimum 5, default 10), not a server setting, so
`Config` did not change. State: `releases`, `next_release`, `serials` (per project),
`tests` (per analysis); all omitted when empty, so older state files re-serialise
byte-identically (the seal stays valid). The pack is built while the state lock is held
(simple and consistent, but a large logic archive blocks other requests for that time).
Tests: `tests/release.rs` (full journey: refusal list, tests and their roles, release, pack
verified with `verify_pack`, byte-identical downloads, tamper named, second release chained in
EP-03, serial move needing a reason, timeline, delete refused within and after retention,
archive by admin only, audit actions) and unit tests for the retention date.

## API-19 Single sign-on (OpenID Connect, ADR-0041)

`src/sso.rs` on top of `lp-oidc` (its DESIGN_NOTES OIDC-01..11). Off unless the configuration
has an `sso` section; `GET /api/v1/sso` tells the web app.

- **Flow.** `GET /api/v1/sso/login?purpose=login|link|reauth` is a top-level navigation: the
  server starts a flow (PKCE S256, `state`, `nonce`) and answers `303` to the provider with the
  flow cookie `lp_sso` (`__Host-lp_sso` behind TLS; `HttpOnly`, `SameSite=Lax`, 10 min). Lax
  is needed because the provider's redirect back is a cross-site navigation, on which the
  `Strict` session cookie is not sent. The cookie value is a random binding, not a secret
  of the flow; `state` alone is not enough to finish a flow (`take_flow` checks both). `link`
  and `reauth` need the signed-in session; the flow stores the SHA-256 of the session token
  (`lp_auth::session_key`), never the token.
- **Callback** `GET /api/v1/sso/callback`: a wrong, replayed, expired or foreign `state` is
  answered with `/?sso_error=sso.state` and only logged (anyone can call this URL). After a
  valid flow, a refusal is audited (`sso.refused` with purpose, code and reason) and
  answered `303 /?sso_error=<code>` (`#/account` for linking, `&sso_purpose=reauth` for
  re-authentication). Exception (internal OIDC review OIDC-R-05, 2026-12-17): a *sign-in*
  refused before the provider vouched for an identity (provider `error`, token endpoint
  refusal, provider unreachable) is only logged, because anyone can start a sign-in flow and
  send a made-up `error` or `code` to its callback; ID-token failures, refusals with a
  verified identity and every link or re-authentication refusal stay audited.
- **Identity** is `(iss, sub)`; `User.sso: Option<SsoLink {issuer, subject, linked_by,
  linked_at}>`. Never e-mail or name; those are kept only as hints on sign-in requests.
- **Provisioning.** `admin-approval` (default): an unlinked identity creates or refreshes a
  sign-in request (`state.sso_requests`, at most 200, the oldest dropped; audited once per
  identity as `sso.request`) and gets `sso.pending`. Admins list requests
  (`GET /api/v1/sso/requests`), create an account from one (`POST …/{id}/account`
  `{username, display_name}`: no password, no admin flag, no roles; `user-create` by the
  admin; `linked_by` = the admin) or dismiss it (`DELETE …/{id}`, `sso.request-dismiss`).
  `just-in-time`: the first sign-in creates such an account (`user-create` by
  `lp-server.sso`, `linked_by` none, user name from `preferred_username`, made unique).
  A signed-in person links their own account (`purpose=link`; `sso.link`, `linked_by` =
  self). `DELETE /api/v1/users/{username}/sso` (admin) unlinks and ends the person's
  sessions (`sso.unlink`). Roles are only ever granted in LogicProof; group claims are not
  read (ADR-0041 decision 4).
- **Sessions.** A successful sign-in creates a session with `method: sso` and the ID token kept
  as `Hidden` (logout hint only). `GET /api/v1/session` reports `auth_method`. Password-less
  accounts are checked against the dummy hash at the password login (same answer and time as
  an unknown name).
- **Approval re-authentication.** For an `sso` session the password is not accepted. The
  approver opens `purpose=reauth` (`prompt=login`, `max_age=0`); the callback requires the
  identity to be the one linked to the same, enabled account, `auth_time` after the request
  and at most 5 minutes old (OIDC-08), and records it on the session that asked
  (`Sessions::set_reauth`, audited `sso.reauth`). `decide` consumes it
  (`Sessions::take_reauth`): one approval attempt within 5 minutes. `GET
  /api/v1/session/reauth` lets the approval form poll. The signed approval carries
  `reauthentication: "oidc"`; the audit `approval` entry `reauthentication: "oidc"`.
- **Four-eyes.** An administrator who created an account from a request controls it like one
  who set its password (`controllers()` follows `sso.linked_by`; F-05, ADR-0032).
- **Logout.** `DELETE /api/v1/session` of an `sso` session answers `200 {idp_logout_url}` when
  the provider has an `end_session_endpoint` (RP-initiated logout with `id_token_hint`),
  else `204` as before.
- **Audit.** Object type `sso-identity`, object id = SHA-256 of `issuer + "\n" + subject`,
  details `issuer`, `subject_sha256` and the event's fields. No token, code, secret or raw
  subject (tested). New action codes in `lp_evidence::audit::ACTIONS`: `sso.login`,
  `sso.link`, `sso.unlink`, `sso.reauth`, `sso.refused`, `sso.request`, `sso.request-dismiss`.
- **Tests** (`tests/sso.rs`, against `lp-oidc-mock` on 127.0.0.1 with TLS): admin-approval
  path, request list and refusals for non-admins, password login of a password-less account,
  JIT accounts without roles and with unique names, self-link and taken identities, replayed
  `state`, foreign and missing flow cookie, expired flow, wrong signature, `HS256` with the
  public key, `none`, unknown `kid`, wrong `aud`, expired token, wrong `nonce`, provider
  error, disabled account, re-authentication (missing, password instead, stale and missing
  `auth_time`, another subject, older than 5 minutes, bound to the asking session, single
  use), the signed approval and audit entry naming `oidc`, four-eyes with an admin-created
  SSO account, RP-initiated logout, unlink ending sessions, and the audit trail free of
  secrets.

## API-21 Store seam and PostgreSQL store (ADR-0044)

`src/backend/`: `StoreBackend` (`open`, `begin`, `persist`, `end`) with `FileBackend` (the
former `DataFolder`, unchanged behaviour) and `PgBackend`. `AppState::lock()` returns a
`Guard` that calls `begin` (PostgreSQL: advisory lock, transaction, re-read on a new
generation) and, on drop, `end` (roll back what was not committed, unlock). `persist`
writes changed rows, `lp_meta` with the seal, and the audit entries of the section in one
commit. `Audit` is `File(lp_audit::AuditLog)` or `Db(DbAudit)`; both append through
`lp_evidence::audit`, so `audit_log_bytes()` is identical across stores. A store error in
`begin` marks the section unavailable: `caller()`, `audit()` and `save()` answer
`503 store.unavailable` (no connection detail), the next request tries again.

Decisions taken here:
- the database runs on one dedicated thread with a current-thread tokio runtime and one
  connection (critical sections are serialised anyway); `pg_run!` sends a job and waits;
- state rows are JSON documents of the same structs plus indexed columns, so the state
  bytes and the seal match the file store;
- migrations and `store-import` are audit entries since ADR-0047 (ADR-0044 F-6, lead
  decision 1): the import appends `store-import` (actor `lp-server.local-operator`, object
  hash = SHA-256 of the copied `audit.log`, details: entries, source head, state SHA-256)
  and one `store-migration` per migration (actor `lp-server`, object `postgres/<version>`,
  object hash = SHA-256 of the migration SQL, details: name, `applied_at` from
  `lp_schema_migrations`) **after** the verbatim lines, so both stores are byte-identical up
  to the source head. Migrations applied later are recorded at the next start (server or
  offline command), inside the critical section (`StoreBackend::store_events`, so two
  processes do not record one twice); a database of the previous version gets its entry at
  its first start. The file store owes none. The equivalence test replays the two entries
  onto the file store (`testing::replay_audit_lines`) and then compares byte for byte;
- on PostgreSQL an unsaved change is rolled back from memory at guard drop; the file store
  keeps it in memory as before;
- offline commands (`user-add`, `reseal`, `verify-store`, `store-import`) use `Offline`,
  the same backend code with the same checks.

Residual risks (ADR-0044): each process needs its own `data_dir` because the spool is
cleared at start; only PostgreSQL 16.15 tested. Sessions, lockout and jobs per process and the
unshared object store were closed by ADR-0051 (API-22). User guide:
`docs/user-guide/postgresql-store.md`.

## API-22 Several processes, shared object store, TLS to the database (ADR-0051)

- **One process per data folder.** `lock_data_dir` takes an exclusive `flock`
  (`std::fs::File::try_lock`) on `<data_dir>/lp-server.lock` for the server, for offline
  commands on the file store and for `verify-store` on the file store. It waits up to 3 s
  before refusing, because an analyzer child forked by another thread of the same process can
  briefly hold an inherited copy of the descriptor between `fork` and `exec`.
- **`store.cas_dir`** (both kinds): the object store's folder; `Config::cas_root()` is it or
  `data_dir`. Checked at start-up (absolute, no `..`, not inside the data folder's `spool/`,
  `cache/` or `archive/`, data folder not inside its `objects/` or `tmp/`). On PostgreSQL the
  signed audit checkpoint lives there (`Config::checkpoint_dir()`), so every process sees
  the newest; it is written under a file lock (`audit.checkpoint.lock`) and replaced only when
  the writer's log still holds the existing checkpoint's entry (never an older head over a
  newer one). Release archives go to `<cas root>/archive/`. At start-up the server refuses an
  object store that holds none of the objects the state refers to (wrong `cas_dir`).
- **Runtime tables** (migration 0002): `lp_sessions`, `lp_lockout`, `lp_jobs` and the counter
  `lp_runtime.generation`. They are not part of the sealed state or the audit log (they were
  in memory before, so the state and audit bytes stay identical to the file store's). `begin`
  re-reads them when the generation changed; `end` writes the difference to what was read
  (upsert/delete), bumps the generation and commits, still under the advisory lock. Sessions
  store the same fields as in memory (the SSO `id_token` hint included). Jobs carry the
  `owner` (the process's `instance-id` in its data folder); at start-up a process drops its
  own unfinished jobs (its spool was cleared), and jobs of other processes stay.
- **Lockout across processes**: failures and in-flight reservations are rows; a reservation
  never settled (the process stopped during the password check) stops counting after
  `LOCKOUT_SECS`.
- **TLS**: a connection string that names another host without `sslmode=verify-full` is
  refused at start-up (loopback and Unix sockets are exempt). TLS failures are named for the
  operator (unknown CA, wrong host name, server without TLS, missing CA file); rustls reports
  certificate errors as I/O errors, so `describe` maps those too. No message contains the
  connection string.
- **Tests**: `tests/multiprocess.rs` (two real `lp-server serve` processes; file-store
  refusals), `tests/pg_tls.rs` (verify-full, wrong CA, wrong host name, plain-text server,
  missing CA file), `backend::postgres::tests::another_host_needs_verify_full`,
  `config::tests::cas_dir_is_checked`; `just test-pg` runs the whole suite over
  `sslmode=verify-full`.

## API-23 Server hardening: SSO rate limits, link proof, job lease (ADR-0056)

- **Rate limits** (`src/limit.rs`): integer token buckets (one request = 60 000 units, refill
  `per_minute × 1000` units per second, so `Retry-After` is exact), one per client address
  (IPv4; IPv6 by /64) and one per process, for the anonymous start (`purpose=login`) and for
  callbacks that match no pending flow. At most 4 096 addresses are tracked: room is made by
  dropping full buckets (they carry no state); beyond that the remaining addresses share one
  overflow bucket. A refused request takes nothing. `X-Forwarded-For` counts only when the
  peer is in `rate_limit.trusted_proxies`, and then its right-most address that is not a
  listed proxy. The peer address comes from `ConnectInfo` (`main.rs` serves with
  `into_make_service_with_connect_info`); without it (tests through `oneshot`) all requests
  share the `Unknown` source. `Config::check` refuses a start limit whose
  `burst + per_minute × 10` reaches the flow table size (10 000 flows of 600 s), so in one
  process anonymous starts cannot fill the table. Refusals are logged at most once a minute.
- **Link proof** (`lp-auth` `Session::link_proof_at`, persisted in `lp_sessions`):
  `POST /session/sso/link` checks the password through `api::prove_password` (the lockout
  reservation as at login), then sets the proof; `start` with `purpose=link` takes it (single
  use, at most `lp_oidc::REAUTH_MAX_AGE_SECS` old) or redirects with `sso.link-proof`.
  `GET /session/sso` lists the link; `DELETE /session/sso` removes it (refused for an account
  without a password). `change_password` and `reset_password` call `sso::unlink_on_password`
  in the same critical section as the password write (`sso.unlink` with `by` =
  `password-change` / `password-reset`).
- **Job lease** (`JobEntry::heartbeat`, `serde(default)` so older rows read): the job task
  writes `heartbeat = now` every quarter of `analyzer.job_lease_secs` while the job is open;
  `expire_jobs` (in `get_job` and `create_analysis`) marks open jobs of *other* owners failed
  with `job.lease-expired` when `now − max(heartbeat, created) > lease`. `set_job` changes
  only open jobs, and the import is skipped when the job is no longer open, so a late result
  is dropped. Not audited (jobs are not). Test: `tests/multiprocess.rs`
  `a_job_of_a_killed_process_fails_after_its_lease` (SIGKILL, lease 2 s).

## API-24 Graph size settings, server-wide (ADR-0060)

Config section `analysis` (`AnalysisConfig`: `max_counted_nodes`, `is_clone_budget`;
`deny_unknown_fields`, serde defaults 5,000,000; `Config::check` refuses values outside
1,000 to 100,000,000 with the key's name, so the server does not start). Server-wide only:
a per-project override would fit the data model (the project document) but needs an admin
route, an audit action, a web form and rules for what a change does to queued jobs, cached
results and pending approvals; deferred (ADR-0060 open question).

- `run_analysis` passes `config.analysis.limits()` to the job (lp-analyzer AZ-13). The result
  (`impact.limits`) and the record binding (`record-binding/4`) name values other than the
  defaults; the `import` audit entry gets a `limits` detail then. Default settings: every
  stored byte as before.
- Approval: `settings_unchanged` compares the stored result's `impact.limits` (default when
  absent) with the current settings before the re-run; a difference is `409 inputs.changed`
  with a detail naming both values. The re-run would give another record hash anyway; the
  check gives the reason. Approvals already given are not withdrawn at start-up (unlike a
  rule-set change, FR-054): the signed record names the settings it ran with.
- `analysis.too-large` is an input-class job error (422), in the OpenAPI catalogue and the
  decisions operation (a re-run can hit it), with an EN/DE web message naming the setting.

Test: `tests/api.rs` `graph_size_settings_are_recorded_and_a_too_large_graph_is_refused`
(refusal without hints, nothing stored or audited; with hints: result, audit, 409 after a
restart with the defaults, approval and schema 4 after a restart with the original values).

## API-25 Server-rendered 429 page and proxy start-up warnings (ADR-0062)

- **Page** (`src/page.rs`): `sso::rate_limit` answers a refused request with
  `page::rate_limited` when `page::wants_html` holds, else with the problem JSON; both carry
  the same status, `Retry-After` and `Vary: Accept, Accept-Language, Sec-Fetch-Mode`.
  `wants_html`: `Sec-Fetch-Mode` decides when present (`navigate` only); without it an
  `Accept` entry `text/html` with a weight above 0 (RFC 9110 §12.4.2 weights in thousandths,
  integers only; a malformed weight drops the entry). `lang_of`: the highest-weighted
  `Accept-Language` range with primary subtag `en` or `de`, the earlier on a tie, else `en`.
  Texts: `locales/*/server.ftl` `server-page-*`, HTML-escaped. The response carries the
  extension `page::OwnCsp`; `web::security_headers` then sets that policy instead of
  `web::CSP`: `default-src 'none'; style-src 'sha256-<hash of page::STYLE>'; base-uri 'none';
  form-action 'none'; frame-ancestors 'none'` (computed once; the unit test checks the hash
  against the block in the page). Every other header of `security_headers` applies as before.
- **Start-up warnings** (`limit::address_warnings`, `Config::start_warnings`, logged by
  `main.rs` `serve` after "listening on"): only with `sso` set; (1) `trusted_proxies` empty
  while `behind_tls` or a non-loopback bind; (2) entries that cannot connect to the bind
  address (`limit::can_connect`: loopback bind → loopback of the same family; other specific
  address → not loopback; IPv4 wildcard → IPv4; IPv6 wildcard → any). Never refused.
- `limit::client_address` compares canonical addresses (`IpAddr::to_canonical`): with
  `bind` `[::]:…` (dual stack) an IPv4 proxy connects as `::ffff:a.b.c.d` and still matches a
  listed `a.b.c.d`.
- Tests: `page.rs` 6 unit tests, `limit.rs` 3 more; `tests/sso.rs`
  `a_browser_gets_a_page_and_an_api_client_the_problem_json` (EN, DE, Accept fallback, four
  API-client forms, callback, global scope, CSP and app CSP elsewhere);
  `tests/multiprocess.rs` `start_up_warns_about_proxy_addresses_and_429_is_a_page_for_browsers`
  (real process: the log lines, and the page over a real TCP connection); e2e
  `tests/e2e/sso.spec.ts` (Chromium, axe, keyboard, EN/DE).

## API-12 Tests

`tests/api.rs` (real router, temp data folder, fixed clock): cookies and CSRF, Secure cookie
and lockout, RBAC denials, path allowlist (`..`, absolute, symlinks, symlink inside a folder),
four-eyes and signed record (verified with `verify_record`, audit sequence checked),
send-back reviewer cannot approve, `inputs.changed`, determinism of stored results; approval
statement download verified with `verify_approval`; account creation (rules, CSRF, admin only,
audit); dashboard counts and visibility; vendor-compare list bound into the record with the
author as typist (client-sent `typed_by` refused); offline `user-add` audited and refused on a
broken chain. Analyzer jobs (with the real `lp-analyzer` and `logicproof` binaries, built by
the test): job visible to its author only, input refusal as a failed job, crash (signal and
exit code; stderr not leaked), timeout, memory limit (Linux), oversized output, tampered
output, missing output, launcher pass-through with one slot and two parallel jobs, spool
empty after every job. Results are compared byte for byte with `logicproof impact --json
--revalidation [--vendor-compare]` and record hashes with `logicproof record`. Dispositions
and comments (ADR-0034): the gate with the open finding list, kind and justification
refusals, product-defect P0 entry, `dispositions.changed`, approval/3 checked with
`verify_approval`, `check_dispositions` and the real `logicproof verify --approval`,
invalidation after approval, idempotent repeat, rejected is final; comments, mentions of
members only, notifications and read marks, refusals (viewer, non-member 404, empty, control
characters, too long, unknown fields, CSRF). End-to-end in a browser: `tests/e2e`
(`just e2e`). Store (ADR-0044, `tests/store.rs`): a data folder of the previous server opens
byte for byte. `just test-pg` runs the whole suite again on a throwaway PostgreSQL cluster
(`LP_TEST_PG_URL`; a few file-layout tests return early there), plus: the same actions on
both stores give byte-identical state, audit log, records and objects; the audit table
refuses UPDATE, DELETE and TRUNCATE (role and trigger); tampered rows refuse the start; two
processes share one database; a busy or unreachable database answers 503 and recovers.
