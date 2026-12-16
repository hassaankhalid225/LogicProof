# ADR-0031: Fixes after the M8 security review (sandbox, inputs, accounts, audit integrity)

- **Status:** Accepted
- **Date:** 2026-12-16
- **Deciders:** lead engineer, under the founder's delegation (ADR-0021)
- **Related:** `docs/security/M8_SECURITY_REVIEW.md` (findings F-01 to F-19 and their fix
  status), ADR-0006, ADR-0010, ADR-0011, ADR-0029, THREAT_MODEL T-013, T-052, T-053, T-122,
  SR-040, SR-043, SR-044, RR-2, `crates/lp-analyzer/DESIGN_NOTES.md` AZ-05, AZ-07, AZ-09,
  `services/api/DESIGN_NOTES.md` API-06 to API-11

## Context
The independent M8 security review found that the analyzer sandbox did not stop same-uid
system calls against the server (F-01), that the input-root checks could be raced (F-06),
that one administrator could produce a "four-eyes" approval alone (F-05), and that a cut or
deleted audit log and an edited `state.json` went unnoticed (F-07), plus smaller findings.
Several fixes needed decisions: a new dependency, a rule that can refuse approvals, new files
in the data folder, and what stays deferred.

## Decision
1. **Analyzer seccomp denylist, extended; separate uid deferred (F-01).** The denylist now
   also refuses file-attribute calls that Landlock does not cover (`chmod`, `chown`, `*xattr`,
   `utime*`), `readlink`, calls on other processes' limits and scheduling (`prlimit64` other
   than on itself, `setpriority`, `sched_set*`, `ioprio_*`, `migrate_pages`, `move_pages`),
   identity changes, System V IPC, POSIX message queues, inotify, fanotify and a few
   introspection calls, plus `fcntl(F_SETOWN*)` and three `ioctl`s by argument (AZ-09). We
   keep a denylist (ADR-0029's reason: an allowlist that breaks on a customer's glibc pushes
   operators to `best-effort`). Running the analyzer **as a different uid** is deferred to the
   v1 container worker mode: `lp-server` runs without capabilities and cannot switch uid, and
   a setuid helper would be a new privileged component. Residual: metadata reads (`stat`)
   outside the job folder still answer; the analyzer shares the server's uid.
2. **`rustix` for descriptor-relative input walking (F-06).** `lp-spool` and `lp-server` use
   `rustix` 1.1.6 (`fs`, `process`; MIT OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception; new
   transitive `linux-raw-sys` 0.12.1, same licences; `cargo deny` passes) for `openat` with
   `O_NOFOLLOW`, `fstat`, directory reading from a descriptor and `kill_process_group` (F-13).
   Our crates keep `#![forbid(unsafe_code)]`. `lp_intake::FsSource` (CLI only) is not changed
   here.
3. **Account independence for approvals (F-05, T-122, SR-044).** The server records who
   created each account, who set the password in force and who granted each project role.
   - Always on: an approval is refused (`four-eyes.same-admin`) when one admin set the
     passwords of both the author and the approver, or is one of them and set the other's
     password. That admin knows both passwords, so the "four eyes" are one person's.
   - Optional **two-admin rule** (`two_admin_rule`, T-013/SR-043's "two admins" option):
     creation and role grants count too, so a single admin cannot set up both sides at all;
     the role grants or accounts must come from a second admin or the host operator. Off by
     default because a site with one admin could not approve.
   - Accounts added offline by the host operator (`lp-server user-add`) do not count: under
     RR-2 the host owner is trusted, and every first install starts that way.
   - Both accounts' history is stored with the approval, shown in the web app and written to
     the approval's audit entry. Users can change their own password; an admin reset counts
     as set by that admin again.
   - **Residual, accepted for v0.5:** without the two-admin rule a single admin can still log
     in as an account they created and change its password, which then counts as set by its
     holder. That leaves `user-create`, `role-change` and `user-update` entries by and for the
     same people in the audit log, and the approval view shows "created by" and "roles
     granted by" the same admin for both accounts. Sites that need more turn on the two-admin
     rule. Person-level identity across accounts (SR-044 proper) comes with SSO.
4. **Signed checkpoints, state seal and approval anchors (F-07, SR-040).** The server signs
   `audit.checkpoint` (the existing `logicproof.audit-checkpoint/1` predicate) at start-up,
   every 100 entries, after every approval, after offline commands and at shutdown, and
   writes a copy to `audit_checkpoint_copy` if configured. `state.json` gets a signed seal
   (`state.seal`, predicate `logicproof.server-state-seal/1`: state SHA-256, previous state
   SHA-256, audit head, time), written before the state so that a stop in between leaves the
   previous state, which is accepted. Signed approvals carry the audit head
   (`audit_anchor`, optional member of `approval/v2`, so older files still verify). The
   server and `user-add` refuse a data folder whose state exists without its log, whose log
   is shorter than or differs from a checkpoint, or whose state matches neither the seal nor
   its previous hash. `lp-server reseal` (audited `restore` by the local operator) seals an
   older or restored data folder after an operator check. `logicproof audit verify` takes
   `--checkpoint`, `--anchor-from` and `--pubkey`.
   **Residual (RR-2):** the signing key is on the same host, so the host owner (or code
   running as the service user with write access to the data folder) can re-sign a rewritten
   log, checkpoint and seal. Checkpoint copies on other media and exported approvals are what
   detect that; PostgreSQL with an append-only role (v1) and an external anchor service are
   the stronger options.
5. **Account lifecycle (F-11).** Admins disable or enable accounts, grant or revoke the admin
   flag and reset passwords for other accounts (never their own, so one active admin always
   remains); users change their own password with the current one. Each change is a
   `user-update` audit entry and ends the affected sessions.
6. **Smaller fixes kept in the server:** atomic lockout reservation (F-02), bounded password
   hashing with `503 server.busy` (F-03, plus `MemoryMax=` in the unit), capped user names and
   a bounded lockout table (F-04), private file modes (F-09), group kill (F-13), `__Host-`
   cookie behind TLS (F-14), `Host` allow-list with `421` (F-15), opaque internal errors
   (F-16), per-author job cap (F-18), absolute data paths (F-19), per-project input folder
   (F-08). The installer reads `SHA256SUMS` once and checks the copy against it (F-10).
7. **Accepted as documented, not changed:** the analyzer's sandbox report is self-attested
   (F-17; the container or separate-uid worker of decision 1 is the stronger option), and the
   hard login lockout can be used to lock out a named approver for 5 minutes at a time (F-12;
   per-source throttling needs the client address, which the reverse proxy owns; revisit
   with SSO).

## Consequences
- New files in the data folder: `audit.checkpoint`, `state.seal`. A data folder from an
  earlier M8 build must be resealed once (`lp-server reseal`) after an operator check; the
  server says so and refuses to start until then.
- New error codes: `four-eyes.same-admin`, `user.self`, `server.busy`, `job.limit`,
  `host.not-allowed`. New config keys: `audit_checkpoint_copy`, `two_admin_rule`,
  `allowed_hosts`. New API routes: `PUT /api/v1/users/{username}`,
  `PUT /api/v1/users/{username}/password`, `PUT /api/v1/session/password`; projects take an
  optional `input_folder`.
- Proxies that pass the original `Host` on need `allowed_hosts`.
