# lp-server — design notes (M7 first slice)

Decisions taken while building the first M7 slice: review and approval workflow, local
accounts with RBAC, and the web screens. The lead moves accepted items into `docs/` (ADRs,
ARCHITECTURE). Each entry gives the decision, the reason, and the follow-up.

Crates: `lp-server` (this folder), `crates/lp-api-types` (wire contract), `crates/lp-auth`
(passwords, sessions, CSRF, lockout, permission matrix, SSO seam), `crates/lp-workflow`
(states, four-eyes policy), `crates/lp-audit` (file-backed audit chain on `lp-evidence::audit`).

## API-01 Analysis runs in-process, not through the lp-analyzer spool

ARCHITECTURE/ADR-0006 puts parsing and analysis in a separate, sandboxed `lp-analyzer` process
fed by a spool. `lp-analyzer` is still a skeleton, so this slice calls the library APIs
(`lp_intake::ingest`, `lp_diff::diff`, `lp_impact::impact`, `lp_impact::scope::suggest`)
inside `tokio::task::spawn_blocking`. Inputs come only from the allowlisted input root
(API-06), and every parser is the hardened one the CLI uses, but there is no process
isolation yet. **Follow-up:** move `analysis::run` behind the analyzer process boundary
when lp-analyzer lands; the API contract does not change.

## API-02 File-backed state instead of PostgreSQL

`data_dir/state.json` (users, projects, members, analyses, history) is written atomically
(temporary file, `fsync`, rename) under one in-process lock. Results and signed records are
immutable blobs in `data_dir/objects/ab/cdef…` keyed by SHA-256 and re-hashed on read. The
audit log is `data_dir/audit.log` (API-09). One server process per data folder. **Follow-up:**
PostgreSQL per ADR-0007 (row-level history, DB-level append-only audit table).

## API-03 Hand-written TypeScript types, no OpenAPI document yet

`lp-api-types` is the single source of the wire contract; `apps/web/src/api/types.ts` mirrors
it by hand. Rules: v1 changes are additive only; enums are kebab-case strings; errors are
RFC 9457-style problem objects with a stable `code` (and `violations` for workflow refusals).
**Follow-up:** generate `schemas/openapi/v1.json` from the Rust types and the TS types from it.

## API-04 Third copy of the analysis pipeline

`src/analysis.rs` repeats the pipeline of `logicproof impact --json --revalidation` and the
`Binding` of `logicproof record` (same options: `ci+refine`, kills on; same tool version) so
that `logicproof verify` re-runs the analysis and gets the same hashes. The stored result is
byte-identical to the CLI output (`tests/api.rs::stored_results_are_deterministic`).
**Follow-up (EV-08):** one shared helper crate used by lp-cli, lp-server and lp-analyzer.

## API-05 Synchronous analysis request

`POST …/analyses` runs the analysis and answers `201` with the result (the press fixture takes
well under a second). Large projects need a `202` job with polling. **Follow-up:** jobs with
the analyzer process (API-01).

## API-06 Inputs are paths under one configured input root

Clients never upload code in this slice. A request names two folders and a register (plus
optional hints) **relative to `input_root`**. `src/paths.rs` refuses: empty or over-long paths,
control characters, backslashes, leading `/`, drive letters / `:`, empty, `.` and `..`
segments, a symbolic link at any segment (checked with `symlink_metadata` before
`canonicalize`), and anything whose canonical path is not inside the canonical root. Files
are read with a size cap and a same-file check. Symlinks *inside* an analysed folder are left
to lp-intake's safe walk, which skips them and marks the version blocking. The absolute
root is never sent to clients; the UI shows `input_root_label`.

## API-07 Review workflow and four-eyes policy

States: `draft → in-review → approved | rejected | needs-analysis`; `needs-analysis →
in-review` on resubmission; approved and rejected are final. Policy `lp.four-eyes.default@1`
(`lp-workflow::Policy::default_policy`): approval needs the Safety approver role, the author
may not decide (D-12), a person who sent the analysis back may not approve it later
(`four-eyes.reviewer`), a reason of at least 15 characters, the confirmed statement and the
password (re-authentication). Admin is a global flag that cannot author, review or approve
(ADR-0011). Every rule is checked on the server; the UI only displays what
`actions.*.allowed/reason` says. All violations are returned at once (`violations`).
Before signing, the server re-runs the analysis on the current files and refuses with
`409 inputs.changed` if the record hash differs from the one the reviewer saw.

## API-08 Signed record and what it does not say

On approval the server builds the same `Binding` as `logicproof record` and signs a
`ChangeRecord` with the server key (`signing_key`, Ed25519 PKCS#8 PEM from
`logicproof keygen`; refused if group/other can read it). `reviewer` is the pseudonymous
actor id. `lp-evidence` v1 fixes `reviewer_authenticated: false` and does not carry the policy;
this slice does not change lp-evidence. Instead the audit entry of the approval records the
policy label, acting role, reason, record SHA-256, key id and `reauthenticated: true`.
**Open question for the lead:** an `approval/v1` predicate (or record v2) that carries
authentication and policy inside the signed record.

## API-09 Audit log

`lp-audit` keeps a hash-chained JSON-lines file built on `lp_evidence::audit`; the chain is
verified on start, and an append refuses if the file length changed outside the server.
Actions used: `role-change`, `import` (analysis created), `decision` (submit, reject,
needs-analysis), `approval`, `export` (record or result downloaded). Actor ids are
pseudonymous; names and passwords never enter the log. The entry is appended (and synced)
before `state.json` is saved, so a crash can leave an audit entry without a state change but
never the reverse. Project creation has no fitting action code yet and is not logged.
`logicproof audit verify data/audit.log` checks the file offline.

## API-10 Accounts, sessions, CSRF

- Local accounts only, created with `lp-server user-add` (password on stdin, never argv)
  while the server is stopped. Membership and roles are set through the API by an Admin.
- Passwords: Argon2id via the RustCrypto `argon2` 0.6 crate (pure Rust, MIT OR Apache-2.0,
  passes `cargo deny`), library defaults (m = 19 MiB, t = 2, p = 1), PHC strings; only
  `$argon2id$` hashes verify. Rules: at least 12 characters, at most 1024
  bytes, no control characters, not the username. Unknown users
  are checked against a dummy hash to keep timing similar. `PasswordHasher` is a trait.
- Lockout: 5 failures → 5 minutes (`429 auth.locked`), per lowercased username.
- Sessions: 256-bit random token in cookie `lp_session` (`HttpOnly; SameSite=Strict; Path=/`,
  plus `Secure` when `behind_tls` is set); stored as SHA-256 only; idle 30 min, absolute 12 h.
- CSRF: every state-changing request needs header `X-CSRF-Token` equal to the session's
  token (constant-time compare). Login itself only accepts `application/json` (forms get
  `415`), which a cross-site form cannot send; SameSite=Strict covers the rest.
- SSO: `IdentityProvider` trait with an `OidcStub` that always answers "not configured"; no
  external calls. Real OIDC/SAML is M7-next.

## API-11 Network exposure and headers

Default bind `127.0.0.1:8080`; a non-loopback bind is refused unless `behind_tls: true` (TLS
terminates at a reverse proxy, ARCHITECTURE §14). No outbound connections, no telemetry.
Responses carry CSP (same as `apps/web/index.html` plus `frame-ancestors 'none'`),
`X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`,
COOP/CORP same-origin; `/api/` responses are `Cache-Control: no-store`. The SPA is served
from `web_dist` through the same path checks as inputs.

## API-12 Tests

`tests/api.rs` (real router, temp data folder, fixed clock): cookies and CSRF, Secure cookie
and lockout, RBAC denials, path allowlist (`..`, absolute, symlinks, symlink inside a folder),
four-eyes and signed record (verified with `verify_record`, audit sequence checked),
send-back reviewer cannot approve, `inputs.changed`, determinism of stored results. End-to-end
in a browser: `tests/e2e` (`just e2e`).
