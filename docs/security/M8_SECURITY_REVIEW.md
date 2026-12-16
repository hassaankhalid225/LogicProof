# M8 security review (gate check "no critical findings")

| | |
|---|---|
| **Date** | 2026-12-16 |
| **Commit reviewed** | `fd23b010d7f36d7eeebdf167f9d7ca9fc1d2a7f7` (branch `claude/admiring-allen-rf1fdz`) |
| **Reviewer** | Independent reviewer (Claude), who did not write the code under review |
| **Result** | **No Critical finding. 1 High, 6 Medium, 7 Low, 5 Info.** The High finding (F-01) is a gap in the analyzer sandbox. It matters only after a separate code-execution bug in the analyzer, but it lets such a bug reach outside the sandbox. Fix F-01 before the gate is called "passed without reservations". |

This review flags issues and suggests fixes. It does not certify the product as secure.

## 1. Scope

The review covered the areas the M8 gate asked for:

- **Design claims:** `docs/architecture/THREAT_MODEL.md`, `docs/security/*`, ADR-0006, 0009, 0010, 0011 and 0029, `deploy/README.md`, `crates/lp-analyzer/DESIGN_NOTES.md` (AZ-07, AZ-09) and `services/api/DESIGN_NOTES.md`.
- **Untrusted input:**
  - `lp-xml`: limits and the DOCTYPE refusal.
  - `lp-st`: nesting limits; crafted inputs run through `logicproof ir`.
  - `lp-intake` and `lp-spool::capture`: the folder walk and symbolic links.
  - `lp-simaticml`, `lp-sd`, `lp-l5x` and `lp-catalog`: checked only for depth guards (see §6).
- **Sandbox:** `crates/lp-analyzer/src/sandbox.rs` (Landlock, seccomp, rlimits), `lp-spool` (job, capture, output import) and `services/api/src/analyzer.rs` (start, environment, kill, clean-up).
- **Server:** `services/api` (`api.rs`, `paths.rs`, `web.rs`, `store.rs`, `config.rs`), `lp-auth`, `lp-workflow` and `lp-audit`.
- **Evidence:** `lp-evidence` (DSSE/PAE, strict canonical JSON, Base64, signature verification, approval-to-record binding, audit chain, bundle manifest), plus `deploy/bundle/install.sh` and `logicproof.service`.
- **Web app:** `apps/web/src`, looking for XSS sinks, routing, storage and CSP.
- **Supply chain:** `deny.toml`, `.github/workflows/ci.yml` and build scripts.
- **Privacy:** a search for outbound network code.

## 2. Method

- **Code reading.** Every file listed above was read, with a focus on trust boundaries: request → server, input share → server, server → analyzer, analyzer → server, and bundle → installer.
- **Local server.** `lp-server` (debug build) was run against a scratch data folder. It was probed with `curl` from localhost only: headers, CSRF, RBAC, the lockout, memory use and the four-eyes workflow end to end.
- **Proof-of-concept programs.** These live outside the repository, in `/tmp/claude-0/s/794236087564/scratchpad/secreview/` (paths in §4). They are not committed and send nothing over the network.
- **Tools:**
  - `cargo deny --offline check advisories bans sources licenses`. The advisory DB is dated 2026-12-15. Result: all ok.
  - `cargo +nightly fuzz run st_lower` for 150 s: 288,050 runs, no crash.
  - Crafted deep or wide ST inputs run through `logicproof ir`: no crash, no runaway time.
- **Environment:** Linux 6.18, Landlock ABI 7. The PoCs were run both as root and as an unprivileged user (`setpriv --reuid=65534`).

## 3. Findings

Severity is rated for the on-premises threat model.

- **Attackers:**
  - an unauthenticated user on the office network;
  - an authenticated insider (Author, Admin);
  - someone who can write to the input share;
  - attacker code running inside `lp-analyzer` after a parser bug (the analyzer is sandboxed precisely to contain this case).
- **Critical:** exploitable without preconditions to forge evidence, steal keys or execute code.
- **High:** breaks a stated security boundary, given one realistic precondition.
- **Medium:** a real weakness with limited impact or an insider precondition.
- **Low:** hardening.
- **Info:** a note.

| ID | Title | Severity (rationale) | Affected | PoC / reasoning | Recommended fix |
|---|---|---|---|---|---|
| **F-01** | The analyzer sandbox lets confined code change file permissions outside the sandbox and change the resource limits and priority of `lp-server` | **High.** It breaks the AZ-09 boundary ("only removes access…"). It needs code execution in the analyzer first, which is unlikely in safe Rust (`forbid(unsafe_code)`). That is why this is not rated Critical. | `crates/lp-analyzer/src/sandbox.rs:209-246` (Landlock rights), `:360-466` (denylist), `:469-510` (filter with default `Allow`) | `poc/../sandbox-poc/src/main.rs`. After `sandbox_job()` reports every core layer `enforced`, the confined process, run as root and as uid 65534, was able to:<br>(1) `chmod 0644` a 0600 file outside the job folder (it could not read the file, but could make it world-readable). Landlock has no rights for chmod/chown/setxattr/utime, and seccomp does not deny them;<br>(2) call `prlimit64(getppid(), RLIMIT_FSIZE=1)`: the parent was then **killed with SIGXFSZ** at its next file write. `RLIMIT_NOFILE=3` was also accepted, which would leave the server unable to accept connections;<br>(3) call `setpriority(getppid(), 19)`;<br>(4) call `shmget` (SysV IPC with same-uid processes);<br>(5) call `stat` and `readlink` on arbitrary paths (metadata disclosure).<br>The analyzer knows `data_dir`: it is in its argv and cwd. It can therefore `chmod 0777` the data folder, `state.json` (accounts, admin flags, password hashes) and `audit.log`. In a non-systemd install it can also do this to the signing key (`signing_key` is a fixed path). Under the shipped systemd unit, `ProtectSystem=strict` makes `/etc` read-only, so the key is protected, but `/var/lib/logicproof` stays writable. RLIMIT_FSIZE is per file, so the analyzer can also fill the disk that holds the audit log by writing many files in `out.tmp/`. | Add to the seccomp denylist: `chmod`, `fchmod`, `fchmodat`, `fchmodat2`, `chown`, `fchown`, `fchownat`, `lchown`, `*setxattr`, `*removexattr`, `utime*`, `futimesat`, `prlimit64` (unless pid is 0 or self), `setpriority`, `sched_set*` and `ioprio_set` on other pids, `shmget`/`msgget`/`semget`/`mq_open`, `migrate_pages`, `move_pages`. Better: switch to an allowlist and test it on the supported distributions. Also run the analyzer as a different uid than `lp-server` (systemd `DynamicUser` helper or a dedicated user) so that same-uid kernel checks no longer apply. Cap the file count and total bytes in `out.tmp`. Add these escape attempts to `a_sandboxed_job_cannot_reach_outside_its_folder_or_the_network`, running as non-root. |
| **F-02** | The login lockout can be bypassed with parallel requests | **Medium.** An unauthenticated network attacker gets far more than 5 guesses per 5 minutes against any account. Argon2 cost still limits the rate. | `services/api/src/api.rs:267-292` (`locked()` checked before the hash, `failed()` recorded after the hash) | `poc/lockout_race.sh http://127.0.0.1:18080 bob 100`: **98 of 100** wrong-password guesses were verified (401). Only 2 were refused as locked (429). The same race exists for the approval re-authentication in `decide` (`api.rs:1340-1375`). | Reserve the attempt under the lock before verifying: increment an "in-flight" counter and refuse at the threshold, then settle after the hash. Alternatively, serialise logins per user name. Add a global and per-source concurrency limit. |
| **F-03** | Unauthenticated memory exhaustion through parallel Argon2 | **Medium.** Any network client can take the server down. On-prem exposure is the office network behind the TLS proxy. | `api.rs:259-265` (`spawn_blocking` per login); `lp-auth/src/lib.rs:132-152` (m = 19 MiB per hash); no request concurrency limit; the unit has no `MemoryMax=` | `poc/argon_mem.sh`: three waves of 400 parallel logins for unknown names got `lp-server` **SIGKILLed by the OOM killer** in the review container (task exit 137). The tokio blocking pool allows 512 threads, so the bound is about 512 × 19 MiB ≈ 9.5 GiB. | Bound password hashing with a semaphore (e.g. CPU count) and reject with 429 or 503 when it is full. Add `tower` concurrency and rate limits on `/api/v1/session`. Set `MemoryMax=` in `logicproof.service`. |
| **F-04** | The lockout table grows without bound and stores attacker-sized user names | **Medium.** Unauthenticated and persistent until restart. | `lp-auth/src/lib.rs:282-320` (`Lockout.failures`, entries removed only on success); `LoginRequest.username` has no length check (axum's 2 MB body limit only) | `poc/lockout_map_growth.sh`: 60 failed logins with 1.9 MB user names grew RSS from 28 MB to **159 MB** (+130 MB, still held after 5 s). | Refuse user names longer than 64 bytes (the account rule) before any lookup. Bound the map (LRU) and drop entries after `LOCKOUT_SECS`. |
| **F-05** | One administrator can produce a "four-eyes" approval alone | **Medium.** An insider Admin can do this. The audit log shows `user-create` by the admin, but the signed `approval/v2` looks independent. THREAT_MODEL T-122 and SR-044 (independence by person, "two admins" option) are not implemented. | `api.rs:531-583` (`set_member`: an admin may assign any role to anyone, including themselves); `api.rs:630-700` (`create_user`: the admin sets the password) | `poc/admin_four_eyes_bypass.sh`: the admin created `p2-author` and `p2-approver`, assigned their roles, ran the analysis, submitted, approved, and downloaded the signed approval (all 2xx). | Admin-created accounts should get a one-time password that must be changed at first login, and the admin should not learn the new password. Require a second admin (or the host operator) for role grants of Safety approver. Flag accounts created or role-granted by the same admin who later appear as both author and approver on one analysis. Show the account creator and the role-grant history in the approval view. Implement SR-044 when SSO lands. |
| **F-06** | The input-root confinement can be bypassed by swapping a directory for a symbolic link (TOCTOU) | **Medium.** It needs write access to the input share, which engineers typically have. It reads files the service user can read. Disclosure is mostly names, sizes and hashes, plus the contents of files that parse as a supported format. It defeats DESIGN_NOTES API-06. | `services/api/src/paths.rs:105-158` (checks each segment with `lstat`, then later opens by path); `crates/lp-spool/src/capture.rs:144-160, 174-` (`read_dir` and `open` follow a link swapped in after the `lstat`); `capture.rs:112-140` (the `same_file` check compares two link-following lookups) | `sandbox-poc/src/bin/capture_race.rs`: a thread swaps `old/sub` (a directory) for a symlink to an outside folder. `lp_spool::capture` copied `outside-secret/server.key` into the job blobs (hit at attempt 689 with a naive swapper; `renameat2(RENAME_EXCHANGE)` would make it near-deterministic). The same race applies to the old/new roots (between `resolve` and `capture`) and to the register, hints and vendor files (`read_file`). | Walk with directory file descriptors: `openat(dirfd, name, O_NOFOLLOW \| O_DIRECTORY)` for folders and `openat(..., O_NOFOLLOW)` plus `fstat` for files (e.g. `cap-std` or `rustix`). Open the input root once with `O_PATH \| O_DIRECTORY` and resolve relative to it (`openat2` with `RESOLVE_BENEATH \| RESOLVE_NO_SYMLINKS` on Linux ≥ 5.6). Apply the same change to `lp_intake::FsSource`. |
| **F-07** | Audit log truncation, deletion or full recomputation is not detected; `state.json` has no integrity protection | **Medium.** Anyone with write access to the data folder (host admin, service user, or F-01) can do this. RR-2 accepts host-owner attacks, but SR-040 (signed checkpoints, anchors in records) is not implemented, so even simple cuts go unseen. | `services/api/crates/lp-audit/src/lib.rs:73-108` (a missing file means a new genesis; verification is chain-only, unkeyed); the server never calls `lp_evidence::audit::sign_checkpoint`; records and approvals carry no log anchor; `services/api/src/store.rs:196-219` | `poc/audit_truncation.sh`: the first 3 of 20 entries verify as intact (`logicproof audit verify`, exit 0). Deleting `audit.log` makes the next start write a fresh genesis with no error. Editing `state.json` (status, `admin`) is not detected. | Sign a checkpoint at start-up, periodically and on every approval. Put the audit head (seq and hash) into the signed approval statement. Refuse to start when `audit.log` is missing but `state.json` exists. Store the last checkpoint outside the data folder (and in exported packs). Bind `state.json` to the log (e.g. its hash in each entry) until PostgreSQL arrives. |
| **F-08** | One input root is shared by all projects | **Low.** Any Author of any project can analyse any folder under the root and read the result, which bypasses per-project RBAC for exports. Exposure is limited if share permissions already give the same people direct access. | `services/api/src/api.rs:928-950` (`resolve_inputs` against the global `s.input_root`) | By reading: `create_analysis` checks the Author role on `pid` only; the paths are not tied to the project. | Map each project to its own sub-root (set by an admin) and resolve paths beneath it. |
| **F-09** | Server files are created with the process umask | **Low.** Only for installs outside the shipped unit (manual or `services/api` README runs). The unit sets `UMask=0077` and the installer sets `data` to 0700. | `services/api/src/store.rs:257` (`File::create`); `lp-audit` `OpenOptions` without a mode; `create_dir_all` for `data_dir` and `objects/` | In the local run, `state.json` (password hashes) and `audit.log` were created **0644** in a 0755 folder. | Create files with `mode(0o600)` and folders with `0o700` (`OpenOptionsExt`/`DirBuilderExt`). At start-up, refuse or warn if `data_dir` is group- or world-accessible (as is already done for the key). |
| **F-10** | `install.sh`: time-of-check/time-of-use gap between verification and copy | **Low.** It needs someone else who can write the unpacked bundle folder while root installs (e.g. a shared `/tmp`). | `deploy/bundle/install.sh:79-90` (check), `:131-141` (re-reads each file and re-copies `SHA256SUMS` from the bundle folder; the copy check uses the copied `SHA256SUMS`; the signature is not re-checked on the copy) | By reading: swap a binary and `SHA256SUMS` after `verify-bundle` and the first `sha256sum -c`. The copy check then passes against the swapped list. | Hold `SHA256SUMS` in a variable or temp file captured before verification and check the copied tree against that. Run `verify-bundle` on the copied `$TMP` tree before `mv`. Refuse a bundle folder that is writable by others. |
| **F-11** | No account lifecycle | **Low.** A leaver keeps a working login (they can still read `/keys`, `/session`, and any project where roles were not removed). An admin flag cannot be revoked. A compromised password cannot be rotated through the product. | `services/api/src/api.rs` (no disable, delete, password-change or admin-revoke route); `SessionStore::remove_user` is never called | By reading. | Add disable, password reset and admin-revoke, each audited. Call `remove_user` on disable, password change and admin revoke. |
| **F-12** | Targeted lockout of approvers | **Low.** Five bad logins by anyone lock a named approver for 5 minutes, repeatably (e.g. just before a release). This is the usual trade-off. | `lp-auth/src/lib.rs:290-320`; failed re-authentication also counts (`api.rs:1362-1372`) | By reading. | Use per-source plus per-account throttling with exponential back-off instead of a hard lock. Alert the admin. |
| **F-13** | The analyzer kill is not group-wide | **Low.** With a launcher that does not exec in place (e.g. `systemd-run` without `--scope`, or `unshare --fork`), the timeout and memory kill hit the launcher and the analyzer keeps running. This is acknowledged in AZ-07. | `services/api/src/analyzer.rs:368-394` | By reading. | Start the child in its own process group (`process_group(0)`) and kill `-pgid`. Alternatively, document that only exec-in-place launchers are supported and check for it. |
| **F-14** | Session cookie name has no `__Host-` prefix; the first `lp_session` cookie wins | **Low.** A sibling subdomain can plant a cookie (cookie tossing) and fixate a victim into the attacker's session. | `services/api/src/api.rs:186-196, 241-249` | By reading. | Name the cookie `__Host-lp_session` when `behind_tls`, and refuse requests that carry more than one session cookie. |
| **F-15** | No `Host` header check | **Info.** DNS rebinding can make a victim's browser reach the loopback-bound server. Cookies do not flow, so only unauthenticated endpoints are exposed (login guesses → F-02/F-12). | `services/api/src/lib.rs:407-416` (`app`) | `curl -H 'Host: evil.example' …/healthz` returns 200. | Allow-list the configured host names (new config key) and return 421 otherwise. |
| **F-16** | Internal errors return server paths | **Info.** | `services/api/src/store.rs:249-268` (`"{path}: {e}"`) passed through `api::internal` | By reading. | Log the detail on the server and return a generic `server.internal` with an error id. |
| **F-17** | The sandbox report is self-attested | **Info.** A compromised analyzer can report `enforced: true`. The server's start-up `sandbox-status` probe only shows that the kernel supports the sandbox. | `crates/lp-spool/src/output.rs:373, 390-405` | By design. | Accept, and document it. The stronger option is the container or separate-uid worker (AZ-07). |
| **F-18** | Authors can queue jobs without bound | **Info.** An Author can cause memory and disk pressure: each queued job holds up to 3 × 4 MiB in memory and spools its inputs. | `api.rs:1144-1300` (no per-user queue cap) | By reading. | Cap queued jobs per user and in total. |
| **F-19** | A relative `--config` path breaks analyses (robustness, not security) | **Info.** `data_dir` stays relative, and the analyzer is started with the job folder as cwd **and** a relative job path. | `services/api/src/config.rs:166-190`; `analyzer.rs:340-366` | `lp-server serve --config server.json` → every job fails with `analysis.crashed` ("cannot write the output: entity not found"). | Canonicalise `data_dir` at load, or pass absolute paths to the analyzer. |

## 4. Proof-of-concept files

None of these are committed. All are under `/tmp/claude-0/s/794236087564/scratchpad/secreview/`.

| File | Finding |
|---|---|
| `/tmp/claude-0/s/794236087564/scratchpad/secreview/sandbox-poc/src/main.rs` (crate `sandbox-poc`; run `target/debug/sandbox-poc <workdir>`) | F-01 |
| `/tmp/claude-0/s/794236087564/scratchpad/secreview/sandbox-poc/src/bin/capture_race.rs` | F-06 |
| `/tmp/claude-0/s/794236087564/scratchpad/secreview/poc/lockout_race.sh` | F-02 |
| `/tmp/claude-0/s/794236087564/scratchpad/secreview/poc/argon_mem.sh` | F-03 |
| `/tmp/claude-0/s/794236087564/scratchpad/secreview/poc/lockout_map_growth.sh` | F-04 |
| `/tmp/claude-0/s/794236087564/scratchpad/secreview/poc/admin_four_eyes_bypass.sh` | F-05 |
| `/tmp/claude-0/s/794236087564/scratchpad/secreview/poc/audit_truncation.sh` | F-07 |
| `/tmp/claude-0/s/794236087564/scratchpad/secreview/dos/*.st` | Deep and wide ST inputs (no issue found) |

## 5. Checked and found OK

- **XML (`lp-xml`).**
  - Refused: DOCTYPE (so there is no entity expansion or XXE), undeclared entity references and XML 1.1 / non-UTF-8 declarations.
  - Hard ceilings: input size, depth (256), attribute count and size, text size and element count. Limits can only be tightened.
- **ST parser.** It has a depth limit (128) and token, size and error limits. 127-deep parentheses, a 400k-term operator chain and 3000 variables × 3000 statements finished in ≤ 1.3 s (debug) without a crash. Fuzzing `st_lower` for 150 s (288k runs) found no crash.
- **Analyzer filesystem and process isolation** (apart from F-01):
  - It cannot read outside the job folder, write outside `out.tmp`, list `/`, create links, sockets or processes, exec, or signal other processes.
  - Foreign-architecture syscalls (i386 `int 0x80`) **kill** the process (seccompiler arch check), and x32 numbers are denied.
  - `no_new_privs` is set. The environment is cleared, stdin and stdout are closed, and handles are close-on-exec.
- **Output import (`lp-spool::output`).**
  - Output files must be regular files (`lstat`), under the size cap and in canonical form, with exactly the expected names. Duplicate keys and floats are refused by the canonical round trip.
  - The job hash, binding and result are cross-checked against the job the server wrote.
  - The analyzer cannot create symlinks, hard links or FIFOs (Landlock `MakeSym`/`Refer`/`MakeFifo` are not granted), so the import does not follow attacker links.
  - The job folder is removed on every path.
- **Authentication and sessions.**
  - Argon2id with the crate defaults (m = 19 MiB, t = 2, p = 1, the OWASP minimum).
  - Unknown users are checked against a dummy hash (no timing-based user enumeration).
  - Session tokens are 256-bit, stored as SHA-256, with a 30 min idle and 12 h absolute timeout. A new token is issued at login. Logout invalidates the session on the server.
  - The cookie is `HttpOnly; SameSite=Strict`, plus `Secure` when `behind_tls`.
- **CSRF.**
  - Every mutating route needs a per-session token, compared in constant time.
  - Login accepts JSON only (`axum::Json` refuses other content types, so a cross-site form cannot log in), and CORS is not enabled.
- **RBAC and object-level access (IDOR).**
  - Non-members get 404 for a project.
  - Analyses are looked up with the `project_id` filter (`analysis_of`), and jobs by project and author.
  - Downloads check the read role on `pid` and that the analysis belongs to it.
  - Admins cannot author or decide (`Violation::Admin`), even after granting themselves roles (the four-eyes rules still apply; see F-05 for the gap).
- **Four-eyes workflow.**
  - Author ≠ decider, and a reviewer ≠ approver.
  - Status and roles are re-evaluated under the lock just before the decision, so two approvers cannot both win and a role removed mid-review takes effect.
  - Re-authentication with the password is required in the same request.
  - For approval, the analysis is re-run and the record hash compared (FR-054).
  - `vendor_compare_typed_by` sent by the client is refused.
- **Paths.**
  - Refused: absolute paths, `..`, `.`, backslashes, `:`, control characters, empty segments, symlinks on every segment, and paths that leave the canonical root (apart from the race in F-06).
  - Static web files go through the same checks. Percent-encoded `..` is not decoded into a traversal.
- **Responses.**
  - Strict CSP (no inline script or style, `frame-ancestors 'none'`), `nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`, COOP and CORP, and `no-store` on the API.
  - Downloads are `attachment` with server-generated names (`CA-0001.record.json`) and `application/json`.
- **Web app.** No `dangerouslySetInnerHTML`, `innerHTML`, `eval` or local/session storage. All untrusted strings (tag and file names, verdicts) are rendered as React text. Hash routes accept only `[A-Za-z0-9-]` ids. No dynamic `href` from analysis content.
- **Evidence.**
  - PAE matches the DSSE test vector.
  - Envelopes must be canonical JSON with exactly the DSSE members and strict Base64 (padding and unused bits are checked).
  - Exactly one signature is accepted, with the key id matching the trusted key, verified with Ed25519 `verify_strict`.
  - Statements must re-serialise to the same bytes.
  - An approval binds `record_sha256` (the file) **and** `record_hash`, and the verifier checks both against the record. The approval and record predicate types are distinct.
  - Bundle manifest paths are refused if they contain `..`, are absolute, or contain a backslash or colon.
- **Signing key.**
  - The server refuses a key with group or other permissions.
  - The key is generated with `umask 077`, and the installer sets the key folder to 0750 owned by the service user.
  - The key never reaches the analyzer (in memory only; Landlock).
- **Installer integrity.** The listed files must equal the present files, symlinks are refused, `VERSION` is sanitised, and downgrades are refused unless asked for. The shipped systemd unit is well hardened (`ProtectSystem=strict`, an empty capability set, `RestrictAddressFamilies`, `IPAddressDeny=any`, `SystemCallFilter`, `UMask=0077`).
- **Supply chain.**
  - `cargo deny` advisories, bans, sources and licences pass (advisory DB dated 2026-12-15). HTTP-client and telemetry crates and the hyper client feature are banned.
  - CI uses `permissions: contents: read`, actions pinned by commit SHA, `persist-credentials: false`, and no `pull_request_target`.
  - There are no `build.rs` build scripts in the workspace (`lp-graph/src/build.rs` is a module).
- **Privacy.**
  - The server binary contains no HTTP client.
  - The only `TcpStream` use is in an analyzer test. The web app's only `fetch` is same-origin to the API.
  - No telemetry, update check or DNS lookup was found.

## 6. Limits of this review

- The review took about one working day by one reviewer. It was not a line-by-line audit of the parsers (`lp-simaticml`, `lp-sd`, `lp-l5x`, `lp-lower`, `lp-slice`, `lp-impact`). For those crates only the presence of depth guards and one fuzz target (150 s) were checked. Deep logic bugs that give a **wrong "not affected" verdict**, the product's most dangerous failure mode, were out of scope here and need the validation corpus.
- Windows (no in-process sandbox, AZ-09) and the TIA export agent were not tested.
- The PostgreSQL and SSO paths do not exist yet and were not reviewed. Running behind the customer's TLS reverse proxy was not tested.
- `pnpm audit` was not run (it needs the network). The npm licence and SBOM tooling was not re-run.
- The memory-exhaustion result (F-03) was obtained in a memory-limited container with a debug build. The bound (about 9.5 GiB) is computed, not measured on a production host.
- Severity ratings are the reviewer's judgement for the threat model in `THREAT_MODEL.md` §1.3.

**What I would still worry about** even after these fixes:

1. **The analyzer and the server run as the same uid.** Any future syscall or kernel-interface gap becomes a path from parser to server (F-01 is one example). A separate uid or container (AZ-07) is the structural fix.
2. **Approval independence depends entirely on administrator honesty** (F-05). For a product whose core promise is four-eyes evidence, that deserves a design decision at the next gate.
3. **The audit trail can be shortened silently** until checkpoints and anchors exist (F-07).
4. **TOCTOU on shared input folders** (F-06) is a class of bug. The CLI's `FsSource` walk follows the same pattern.

## 7. Fix status (after the review)

Added by the engineer who fixed the findings; the findings above are unchanged. Base:
`9bb0c06` (branch `claude/admiring-allen-rf1fdz`); decisions in ADR-0031. "Fixed" means the
reviewer's PoC (or the stated reasoning) no longer works and a regression test exists; it
does not mean the area is free of further issues.

| ID | Status | What changed | Evidence | Residual |
|---|---|---|---|---|
| F-01 | **Fixed (partly: same uid stays)** | seccomp also refuses `chmod`/`chown`/`*xattr`/`utime*` families, `readlink(at)`, `prlimit64` other than on itself, `setpriority`/`getpriority`, `sched_set*`, `ioprio_*`, `migrate_pages`, `move_pages`, set*id/capset, SysV IPC, `mq_*`, inotify, fanotify, `statmount`/`listmount`, `fcntl(F_SETOWN*)`, three `ioctl`s; x32 numbers too (`d283c84`). Output folder capped by file count and total size (`5b48c92`). `MemoryMax=` in the unit (`678db30`). | `crates/lp-analyzer/tests/sandbox_escape.rs` (the PoC as a self-exec test: chmod/chown/lchown on file and folder, readlink, prlimit on the parent; victim mode and parent limits unchanged); PoC re-run as root and uid 65534 (below). | Separate uid deferred to the v1 container worker (the server has no capability to switch uid; ADR-0031 §1). `stat` outside the job folder still answers (Landlock does not cover metadata). Denylist, not allowlist (ADR-0029). |
| F-02 | **Fixed** | Each attempt is reserved under the lock before the hash (in-flight count), settled after it; also for approval re-authentication and password changes (`d3edd50`, `e69a620`). | `lp-auth` `parallel_attempts_are_reserved_before_the_check`; API `parallel_logins_cannot_bypass_the_lockout`; PoC below. | — |
| F-03 | **Fixed** | Argon2 runs on at most min(CPUs, 4) threads, at most 64 waiting, 10 s wait; then `503 server.busy` (`d3edd50`). Login body capped at 16 KiB. `MemoryMax=18G` in the unit (`678db30`). | PoC below (reduced scale: the container is shared). | No per-source rate limit (the client address is the proxy's). |
| F-04 | **Fixed** | Names over 64 bytes refused before lookup, hash or table entry; table bounded to 10 000 names, expired entries dropped, then the oldest idle one (`d3edd50`). | `lockout_table_is_bounded`; PoC below. | Under a flood of 10 000 fresh names an idle lock entry can be evicted early (about 5 more guesses per eviction; Argon2 bounds the rate). |
| F-05 | **Fixed (partly; design decision)** | The server records creator, password setter and role granter. Approval refused (`four-eyes.same-admin`) when one admin set both passwords or is one side and set the other's; optional `two_admin_rule` also counts creation and role grants. Both accounts' history is stored with the approval, shown in the web app and in the approval's audit entry (`e69a620`, `5dbace2`; ADR-0031 §3). | API `one_admin_cannot_supply_both_sides_of_the_four_eyes_rule`, `the_two_admin_rule_needs_a_second_admin_for_role_grants`; PoC below. | Without the two-admin rule one admin can log in as a puppet and change its password (then "set by the holder"); visible in the audit log and the approval view. Person-level identity (SR-044) comes with SSO. |
| F-06 | **Fixed (server); CLI open** | Input root opened once; request paths walked with `openat(O_NOFOLLOW\|O_DIRECTORY)`; capture reads relative to parent descriptors with `O_NOFOLLOW` + `fstat` identity check (`rustix`; `23139c8`, `5b48c92`). | `crates/lp-spool/tests/capture_race.rs` (RENAME_EXCHANGE swapper, 600 captures, no outside file captured; swapped name refused); PoC below. | `lp_intake::FsSource` (CLI only, outside this change's scope) still walks by path. |
| F-07 | **Fixed (within RR-2)** | Signed `audit.checkpoint` at start-up, every 100 entries, after approvals, offline commands and shutdown (now also on SIGTERM), optional copy folder; signed `state.seal`; start-up refuses a missing log, a log shorter than or different from a checkpoint, an edited state; `lp-server reseal` (audited `restore`); approvals carry `audit_anchor`; `logicproof audit verify --checkpoint --anchor-from --pubkey` (`a44d2b6`, `943a633`). | API `a_cut_or_missing_audit_log_or_an_edited_state_refuses_start_up`, anchor check in `four_eyes_and_signed_record`; lp-audit and lp-evidence tests; PoC below. | The signing key is on the host: someone with the key and write access can re-sign (RR-2). Checkpoints in change records and packs, daily checkpoints and key separation are not done. |
| F-08 | **Fixed (opt-in)** | Projects can get an `input_folder` under the root when created; their analyses resolve beneath it, also at the approval re-run (`8717e78`). | API `a_project_input_folder_confines_its_analyses`. | Projects without a folder (and all existing ones) still use the whole root; there is no route to change a project's folder later. |
| F-09 | **Fixed** | Data folder 0700 (also narrowed at start-up), state/objects/spool files 0600, audit log 0600 (`5b48c92`). | API `data_files_are_private`. | — |
| F-10 | **Fixed** | `install.sh` refuses bundle files writable by others/another group or owned by another user (as root); reads `SHA256SUMS` and the manifest once into a private folder; checks the copy against that list and re-runs `verify-bundle` on the copy before activating it (`678db30`). | Synthetic bundle with a swap during the signature check, below. `just fresh-install-test` not run (needs `just bundle`, release build and cargo-cyclonedx). | — |
| F-11 | **Fixed** | Disable/enable, admin grant/revoke, admin password reset, own password change; audited `user-update`; sessions ended; disabled accounts refused on every request; web UI (`e69a620`, `5dbace2`). | API `account_lifecycle_disable_revoke_reset_and_change`; web tests in `admin.test.tsx`. | No account deletion (accounts stay for the audit trail; disable instead). |
| F-12 | **Accepted, documented** | — (ADR-0031 §7). | — | Five bad attempts still lock a named account for 5 minutes. |
| F-13 | **Fixed** | Analyzer (or launcher) started as a process-group leader; the group is killed at timeout, memory limit and after the job (`5b48c92`). | API `the_timeout_kills_the_whole_process_group`. | — |
| F-14 | **Fixed** | `__Host-lp_session` behind TLS; two session cookies = no session (`276ee6a`). | API `secure_cookie_behind_tls_and_lockout`. | Plain loopback HTTP keeps `lp_session` (browsers refuse `__Host-` without `Secure`). |
| F-15 | **Fixed** | `allowed_hosts` (default loopback names and the bind address); others `421 host.not-allowed` (`276ee6a`). | API `requests_for_other_host_names_are_refused`. | Requests without any Host (HTTP/1.0) pass. |
| F-16 | **Fixed** | `server.internal` answers carry an error id; details go to the server log (`276ee6a`). | API `internal_errors_do_not_reveal_server_paths`. | Path errors on inputs still name the relative request path (by design). |
| F-17 | **Accepted, documented** | — (ADR-0031 §7, AZ-07). | — | Stronger option: container or separate-uid worker. |
| F-18 | **Fixed** | At most 4 open jobs per author and 32 in all, checked before inputs are captured (`429 job.limit`, `276ee6a`). | API `an_author_cannot_queue_jobs_without_bound`. | — |
| F-19 | **Fixed** | Config paths made absolute at load; the data folder absolute in `AppState::open` (`5b48c92`). | API `a_relative_config_path_gives_absolute_paths`. | — |

**Verification of the fixed tree:** `just ci` passes (fmt, clippy `-D warnings`, 708 Rust
tests passed and 10 ignored, determinism vectors, `cargo deny`, web lint, typecheck and 29
web tests, npm licences); `just e2e` 9 of 9 with headless Chrome, including a new step where
the reviewer is refused by `four-eyes.same-admin` and sets her own password, and the axe
scans of the new pages.

### PoC re-runs, before and after

All after-runs on this branch in the review container (Linux 6.18, Landlock ABI 7), debug
builds, a server on a private port with throwaway keys; memory tests at reduced scale
because the container is shared.

**F-01** (`sandbox-poc`, run as root and as uid 65534 with the same output):

| Attempt from the confined analyzer | Before | After |
|---|---|---|
| `chmod 0644` a 0600 file outside | `Ok`, victim became 0644 | `EPERM`, victim stays 0600 |
| `readlink /proc/self/exe` | `Ok(path)` | `EPERM` |
| `prlimit64(ppid, FSIZE=1)`, `NOFILE=3` | `0`, `0`; parent later crashed with `EMFILE` | `-1` (`EPERM`); parent limits unchanged |
| `setpriority(ppid, 19)` | `0` | `-1`; nice 0 → 0 |
| `shmget` | `2` | `-1` |
| `stat /etc/shadow` | `Ok` | `Ok` (residual, metadata only) |

**F-02** (`lockout_race.sh`, 100 parallel wrong passwords for one user): before 98 × 401,
2 × 429; after **5 × 401, 95 × 429**.

**F-03** (`argon_mem.sh`, unknown names): before, 3 waves of 400 got `lp-server` killed by the
OOM killer; after, 3 waves of 100 (reduced scale): RSS 87.6 MB → peak 128.6 MB, and the
server kept answering (30 parallel logins afterwards: all 401 as expected). Requests beyond
the 64 waiting hashes get `503 server.busy` (by design; not counted in this run).

**F-04** (`lockout_map_growth.sh`, 1.9 MB user names): before RSS 28 → 159 MB; after
(50 requests) 87 556 → 87 628 kB.

**F-05** (`admin_four_eyes_bypass.sh`): before every step 2xx including approve and the signed
approval download; after `create 201, roles 204, job done, submit 200, approve 403
(four-eyes.same-admin), approval download 404`. Residual shown separately: after the admin
changes the puppet approver's password through the puppet's session, the approval goes
through, and the approval view and audit entry show `created_by` and `roles_granted_by` = the
admin for both accounts.

**F-06** (`capture_race`, naive swapper, 2000 attempts): before, `server.key` from outside was
captured at attempt 689; after, **0 hits**.

**F-07** (`audit_truncation.sh` and start-up):

| Step | Before | After |
|---|---|---|
| `audit verify` on a log with the last 2 entries cut | exit 0 | exit 0 without `--checkpoint`, now with "skipped audit.checkpoint: no checkpoint given: entries cut off the end of the log cannot be detected"; **exit 1** with `--checkpoint`: "the checkpoint names seq 3, but the log ends at seq 1: entries were cut off the end" |
| Server start on the cut log | starts | **refuses**: "audit log broken: does not match its signed checkpoint …" |
| Server start with `audit.log` deleted | new genesis, starts | **refuses**: "the audit log is missing although the server has state" |
| `state.json` edited (admin flag) | not detected | **refuses** (state seal; API test) |
| Data folder from before the seal | — | refuses once; `lp-server reseal` (audited `restore`) then starts |

**F-10** (synthetic bundle; another user swaps `bin/lp-analyzer` and `SHA256SUMS` during the
signature check): before, `installed …/9.9.9` with the swapped binary; after, "copy check
failed: the bundle changed while it was copied", nothing installed.

## 8. Re-check

| | |
|---|---|
| **Date** | 2026-12-16 |
| **Commit re-checked** | `668ae02` (branch `claude/admiring-allen-rf1fdz`) |
| **Reviewer** | A second independent reviewer (Claude), who wrote neither the code, the first review nor the fixes |
| **Result** | **No Critical and no High finding open.** F-01's High-impact escapes are closed. Six new findings: **5 Medium** (N-02 to N-06), **1 Low** (N-01, Medium where lp-server runs as root) and 3 Info (N-07 to N-09). F-01, F-05 and F-07 are only partly closed; what remains of them is N-01 to N-05. |

This re-check flags issues and suggests fixes. It does not certify the product as secure. The
§7 fix claims were treated as claims to test. The first review's PoCs were run again, and
bypasses were looked for.

### 8.1 Method

- Debug builds of `lp-server`, `lp-analyzer` and `logicproof` at `668ae02`. Linux 6.18 (ext4,
  Landlock ABI 7), in the shared review container.
- Servers ran on private loopback ports with throwaway keys and were probed with `curl` only.
- The sandbox PoCs ran as root and as uid 65534 (`setpriv`, no capabilities), with the same
  results except where noted.
- Disk-full tests used a 16 MiB tmpfs. Memory tests ran at reduced scale. Nothing was sent
  beyond localhost.
- Some tests need a compromised analyzer. For these, `analyzer.program` pointed to a small
  stand-in script that does what attacker code could do after the sandbox is applied. The
  real sandbox was shown separately to allow each of those calls (`sandbox-poc2`).
- PoCs are not committed. They are under
  `/tmp/claude-0/s/794236087564/scratchpad/recheck/` (paths in §8.5).

### 8.2 Verdict per finding

| ID (first rating) | Verdict | Evidence |
|---|---|---|
| F-01 (High) | **Partly closed.** No High left; N-01, N-02, N-03 and N-07 remain. | The first PoC was re-run as root and as uid 65534. All of these are refused with `EPERM`/`EACCES`: chmod of a 0600 file outside the job folder (mode stays 600), `readlink`, `prlimit64(ppid)`, `setpriority(ppid)` and `shmget`.<br>New probes, also refused: `kill(ppid)` and `kill(-1)`, `pidfd_send_signal`, `io_uring_setup`, `ptrace`, `keyctl`, `bpf`, `userfaultfd`, `perf_event_open`, `unshare(CLONE_NEWUSER)`, `personality`, and `execveat` of a memfd. Sockets of the `AF_UNIX`, `AF_NETLINK`, `AF_PACKET` and `AF_INET` families are refused, as are `ioctl(TIOCSTI)` and opening `/proc/self/mem`, `/proc/self/oom_score_adj` or `/proc/<ppid>/oom_score_adj` for writing. Linking an `O_PATH` handle of an outside file into `out.tmp` fails with `EXDEV` (Landlock refer), and so does `link`.<br>The analyzer inherits only fds 0 and 1 (`/dev/null`) and 2 (its stderr file in the job folder). Every server descriptor is close-on-exec, including the `rustix` ones.<br>x86-64 x32 numbers and the arch check were read in `sandbox.rs` and look complete for the listed calls. aarch64 was checked by reading only.<br>**Residual `stat`** outside the job folder (`stat /etc/shadow` = Ok): **Low.** It probes metadata by path; directories cannot be listed (`getdents` needs an open that Landlock refuses). `file_getattr` (N-01) adds the inode flags to what can be probed. |
| F-02 (Medium) | **Closed** | `lockout_race.sh`, 100 parallel wrong passwords: **5 × 401, 95 × 429**. 40 parallel case variants (`BOB`, `bOb` …): 40 × 429, because the lockout key is lower-cased like the lookup.<br>A Unicode variant is not a bypass. `"Kate"` (Kelvin sign) with Kate's correct password gets 401: the account lookup compares ASCII only, and the name maps to the same lockout key. |
| F-03 (Medium) | **Closed** | 3 waves of 100 parallel logins for unknown names: 68, 70 and 68 × 401 plus 32, 30 and 32 × 503. RSS peaked at 129.7 MB, and an admin login afterwards got 200. The trade-off is N-09. |
| F-04 (Medium) | **Closed** | A 200 KB user name gets **413** (16 KiB body cap). A 65-byte name gets 401 before any hash or table entry. The documented eviction residual stands. |
| F-05 (Medium) | **Partly closed.** N-04 remains. | The first PoC, re-run: `approve 403`, approval download 404. A single admin still gets through with a second admin account, even with `two_admin_rule` on (N-04). The documented residual (log in as the puppet and change its password) is unchanged.<br>Checked and OK: disabling and enabling an account does not reset `password_set_by`; role changes are re-checked at decision time; an admin cannot change their own account (409). |
| F-06 (Medium) | **Closed (server)** | `capture_race` (naive swapper, 2000 captures): **0 hits**. A new `renameat2(RENAME_EXCHANGE)` swapper (1.65 M atomic dir/symlink swaps, 3000 captures): **0 hits, 0 errors**. Every step is `openat(O_NOFOLLOW)` relative to a descriptor; only the web app's static files (admin-owned folder) are still resolved by path.<br>A **hard link** to an outside file is captured. This is not a bypass: it needs the same file system, and under `fs.protected_hardlinks` the share writer must own the target or be able to read and write it. The CLI `FsSource` remains open, as stated (Low). |
| F-07 (Medium) | **Partly closed.** N-05 remains. | These are now refused: a deleted log, a log cut below the checkpoint, a deleted `state.seal` ("no state seal … run `lp-server reseal`"), and an edited state.<br>Not refused, without the signing key: putting back an older state or an older consistent set of files, deleting `audit.checkpoint`, and deleting `state.json` (N-05). |
| F-08 (Low) | **Closed (opt-in)** | `input_folder` is opened at project creation with `open_dir` (no links). Each request path passes `check_relative` before it is joined, so `..` cannot climb out. |
| F-09 (Low) | **Closed** | Data folder 0700; `state.json`, `state.seal`, `audit.log`, `audit.checkpoint` and objects 0600 (umask 0022 in the test). |
| F-10 (Low) | **Closed** (by reading; the swap PoC was not re-run) | `SHA256SUMS` and the manifest are read once into a private folder. The copy is checked against them, and `verify-bundle` runs on the copy. Bundle files writable by others, or owned by another user, are refused.<br>The installer has a separate, older problem, missed in the first review: N-06. |
| F-11 (Low) | **Closed** | A non-admin calling `PUT /users/admin` or `/users/admin/password` gets 403. A request without CSRF gets 403, and so does a password change without CSRF. An admin changing their own account gets 409 `user.self`.<br>Disabling `BOB` (case variant) gives 200; Bob's existing session then gets 401, and a new login 401. |
| F-12 (Low) | Accepted (unchanged) | — |
| F-13 (Low) | **Closed for the direct child.** N-07 remains (Info). | The analyzer runs as a group leader. The server kills its group and also kills it by pid. |
| F-14 (Low) | **Closed** | A valid `lp_session` plus a planted second one gives 401; one valid cookie gives 200. `__Host-` is used behind TLS (by reading). |
| F-15 (Info) | **Closed** | 421 for `Host:` `evil.example`, `localhost.`, `localhost:80@evil` and `evil.example:80, localhost`. 200 for `LOCALHOST`, `127.0.0.1:1` and `[::1]:80`. HTTP/1.0 without `Host` gets 200 (documented). |
| F-16 (Info) | **Closed** | In the N-02 run, the 500 answers carried only an error id; the detail ("audit log changed outside the server …") went only to the server log. |
| F-17 (Info) | Accepted (unchanged) | — |
| F-18 (Info) | **Closed** (by reading) | `queue_room` (4 per author, 32 in all) is checked before capture, under the same lock as the insert. |
| F-19 (Info) | **Closed** (by reading and the API test) | — |

### 8.3 New findings

Severity uses the scale of §3.

| ID | Title | Severity (rationale) | Affected | PoC / evidence | Recommended fix |
|---|---|---|---|---|---|
| **N-01** | The analyzer can change inode flags of files outside its job folder with `file_setattr` (Linux 6.17+). The F-01 denylist misses this call. | **Low** under the shipped unit (non-root): only flags without privilege. **Medium** where `lp-server` runs as root: the immutable flag stops the server writing its audit log. It needs code execution in the analyzer, like F-01. | `crates/lp-analyzer/src/sandbox.rs` `denied()`: `file_getattr`/`file_setattr` (468/469, path based) are not listed. Landlock does not control them. | `recheck/sandbox-poc2/src/bin/fileattr.rs`, run under the real sandbox on a file outside the job folder:<br>• as uid 65534: `NODUMP`\|`NOATIME` set (xflags 0 → 192); `IMMUTABLE` refused (`EPERM`);<br>• as root: `IMMUTABLE` set, and the "server" then gets `EPERM` opening `audit.log` for append.<br>Under the unit, the analyzer can mark `audit.log` and `state.json` `nodump`, so dump-style backups skip them, and it can change their project id (quota). `/etc` is read-only under `ProtectSystem=strict`. This is the third time a gap of this kind has appeared (after F-01 and the 6.6+ calls added in the fix). New system calls are allowed by default. | Deny 468 and 469 now. Also deny every number above the highest reviewed one (for example 468–600) so that calls added by newer kernels are refused by default. Revisit the allowlist (ADR-0029). |
| **N-02** | The F-01 output cap can be bypassed. A compromised analyzer fills the data file system, the audit log gets a partial last line, and the server then refuses to start. | **Medium.** Availability only: no disclosure or forgery, and the server fails safe. It needs code execution in the analyzer. Recovery needs an operator to cut the partial line by hand. | `analyzer.rs` `output_usage` (counts `st_size` of `out.tmp`/`out` only); `sandbox.rs` (`fallocate` allowed; `RLIMIT_FSIZE` is not checked for `FALLOC_FL_KEEP_SIZE`); `lp-audit` `append` (a failed `write_all` leaves the partial bytes); the spool is in `data_dir`. | **Sandbox:** `fallocate(KEEP_SIZE, 64 MiB)` with `RLIMIT_FSIZE` = 1 MiB → 0. The file has `st_size` 0 and 64 MiB allocated, and the server's cap counts 0 bytes (`f01-root.txt`).<br>**Server** (`n02_disk_fill.sh`, data folder on a 16 MiB tmpfs, stand-in analyzer `fake/fake-analyzer`):<br>• while the job runs, the file system is 100 % full and 10 admin actions get **500**;<br>• after the job, the space is back, but every audited action still gets 500 "audit log changed outside the server since the last append";<br>• on restart: "audit log broken … line 10 (seq 9): **incomplete last line** … partial write", and the server **refuses to start**. | Refuse `fallocate` in the seccomp filter, or allow only mode 0. Count allocated blocks (`st_blocks`), not `st_size`. Put the spool on its own file system or quota.<br>In `AuditLog::append`, `ftruncate` back to the last good length when a write fails. Keep refusing a broken tail at start-up, but offer an audited repair command. |
| **N-03** | The analyzer can create unlimited folders anywhere in its job folder, outside the output cap. A deep chain crashes `lp-server` or can never be removed. | **Medium.** Availability, after code execution in the analyzer.<br>• If the open-file limit is about 14 k or more: the server process **aborts** (stack overflow).<br>• Under the shipped `LimitNOFILE=4096`: the folder is **never removed**, neither after the job nor at start-up. A breadth of folders inside it then exhausts inodes or disk for good, with the N-02 effect on the audit log. | `sandbox.rs` `restrict()`: `MakeDir` and `RemoveDir` are granted beneath the whole job folder; `chdir` is not restricted. `analyzer.rs` `remove` / `reset_spool` use `std::fs::remove_dir_all`, which holds one descriptor and one stack frame per level. | **Sandbox:** 500 folders made in `job/blobs/`, plus a 20 000-deep chain through `mkdir`+`chdir`; not counted by `output_usage`.<br>**`deep_rm`:** `remove_dir_all` on a 2 MiB thread overflows at a depth between 12 000 and 16 000. With an 8 MiB stack at depth 20 000 it fails with `EMFILE` instead.<br>**`n03_deep_tree.sh`** (stand-in `fake/fake-analyzer-deep`):<br>• `ulimit -n 20000`: "thread 'tokio-rt-worker' has overflowed its stack … aborting", and lp-server dies;<br>• `ulimit -n 4096`: no crash, but 1 job folder is left in the spool after the job **and after the restart's clean-up**. | Grant `MakeDir`/`RemoveDir` only on a dedicated parent of `out.tmp` (for example `<job>/o/out.tmp` → `<job>/o/out`), and keep the rest of the job folder read-only.<br>Count entries and blocks of the whole job folder. Remove job folders with an iterative, descriptor-bounded walk (`openat`/`unlinkat`, or a depth cap with a "cannot remove" alarm), not `remove_dir_all`. |
| **N-04** | One administrator can still produce a four-eyes approval alone, **even with `two_admin_rule` on**: they create a second admin account and use it for one side. | **Medium**, insider admin (as F-05). Worse than the documented residual: the approval view and the audit entry show **two different admins**, so the opt-in rule meant for stricter sites gives a false impression of independence. | `api.rs` `same_admin()` compares only the direct `created_by` / `password_set_by` / `roles_granted_by` of the two accounts. It does not follow that the second admin's own password and admin flag were set by the first. Creating an admin needs only one admin. | `n04_puppet_admin.sh`, with `two_admin_rule: true`:<br>1. `admin` creates `admin2` (admin) → 201;<br>2. logged in as `admin2` (password chosen by `admin`), it creates `author2` and grants Author → 201 / 204;<br>3. `admin` creates `approver1` and grants Safety approver;<br>4. submit 200, **approve 200**, signed approval download **200**.<br>The stored account history shows `author_account` = admin2/admin2/admin2 and `approver_account` = Admin/Admin/Admin. The same works without the rule, and also by resetting a real second admin's password. | Make control transitive: an account counts as controlled by every admin in the chain of `created_by` / `password_set_by` / admin-grant behind it, the admin accounts included. Under the two-admin rule, require a second admin (or the host operator) to grant the admin flag.<br>Refuse author and decision actions while `password_set_by_other` is true (forced first-login change). Show the full chain in the approval view. |
| **N-05** | The F-07 integrity checks can be got round without the signing key: an older consistent data folder (or `state.json` alone, one step back) is accepted, a deleted `audit.checkpoint` lets entries after the last state save be cut, and a deleted `state.json` restarts the server empty. | **Medium.** It needs write access to the data folder but not the key, so it is outside the RR-2 residual the ADR names ("with the key … can re-sign"). Example: a disabled leaver's account is re-enabled. | `lib.rs` `DataFolder::open`:<br>• a missing checkpoint is skipped (`NotFound => {}`);<br>• `state.json` absent → empty state, with no seal check, although a seal and a log exist;<br>• `SealMatch::Previous` is accepted with a log line only.<br>`audit_checkpoint_copy` is off in the bundle `server.json`. | `f07_rollback.sh`:<br>**(a)** `leaver` created, then disabled (login 401); `state.json` alone put back from before the disable → server starts ("state before the last seal … continuing"), and the **leaver logs in (200)**. The log still says "disabled".<br>**(b)** the older set of `state.json`, `state.seal`, `audit.log` and `audit.checkpoint` put back → starts; leaver 200; `/audit/status` "intact"; `logicproof audit verify --checkpoint` exit 0.<br>**(c)** with `audit_checkpoint_copy` configured → **refused**: the copy works, if the attacker cannot write it.<br>`f07_cut_after_seal.sh`: `audit.checkpoint` deleted and the `export` entry after the seal's head (seq 5) cut → starts; "intact"; verify exit 0.<br>`state.json` deleted (seal kept) → starts with no users. After `user-add`, the new project is again **`P-0001`**: analysis and project ids are reused under the same key. | Refuse to start when state exists but `audit.checkpoint` is missing, and when `state.json` is missing but a seal or a non-genesis log exists.<br>Write the state hash into the audit log at each save (for example a `state-commit` entry, or in the entry details), so that the log names the current state and a state-only rollback is caught. Keep the crash case by writing the state before its commit entry.<br>Turn on `audit_checkpoint_copy` by default, to a place the service user can add to but not overwrite (another account, WORM or remote syslog), and put the checkpoint into exported packs. Take ids from the log, not from `next_*`. |
| **N-06** | `install.sh`, re-run as root (upgrade or repair), follows a symbolic link at `$VAR/data` that the service user planted. It runs `install -d -m 0750`, `chown` to the service user and `chmod 0700` on the link's target. | **Medium.** Privilege escalation from the service user to root: point the link at `/etc`, and `/etc` becomes owned by the service user. It needs code running as the service user, which owns `$VAR` and may write it under the unit (`ReadWritePaths`). Root must also re-run the installer, which is the documented upgrade path. This is older code (unchanged since `fd23b01`), missed in the first review. | `deploy/bundle/install.sh` step 4: `install -d -m 0750 … "$VAR/data"`, `own … "$VAR" "$VAR/data"` (`chown` follows links), `chmod 0700 "$VAR/data"`. The same pattern applies to `$ETC/keys` (owned by the service user). | `n06_installer_symlink.sh` (synthetic bundle, `--prefix` install, `--user nobody`). After the first install, `$VAR` is `nobody 750`. `data` is replaced by a link to a root-owned 0755 folder, and `install.sh` is re-run as root. The folder is then **`nobody:nogroup 700`**. | Before touching them, refuse if `$VAR`, `$VAR/data`, `$ETC/keys` or the key files are symbolic links (`[ -L … ]`). Use `chown -h` and `chmod` only on paths just created. Better, keep `$VAR` root-owned and give the service user only `data/`. `uninstall.sh` was not reviewed for the same pattern. |
| **N-07** | The analyzer can leave its process group (`setpgid` into the server's group, then `setsid`). | **Info.** The server also kills the analyzer by pid, so the analyzer itself cannot outlive a limit. With a launcher that does not exec in place, the analyzer survives the group kill (the F-13 case). | `sandbox.rs` `denied()` lacks `setpgid` and `setsid`. | `sandbox-poc2`: `setpgid(0, server's pgid)` → 0 (pgrp 10429 → 10426); `setsid` → new session. | Deny `setpgid` and `setsid`. |
| **N-08** | The shutdown log says "audit checkpoint written" when the final checkpoint failed. | **Info.** It misleads the operator. | `main.rs` shutdown path, after `checkpoint_now()` | N-02 run log: "audit checkpoint: audit log changed outside …", then "stopped; audit checkpoint written". | Print the success line only on success. |
| **N-09** | A login flood makes logins of legitimate users fail with `503 server.busy`. | **Info.** Availability; this is the trade-off of the F-03 bound and better than the earlier OOM kill. | `api.rs` `hashing` (64 waiters, 10 s) | About a third of each 100-request wave got 503. | Per-source limits at the reverse proxy (deploy README); optionally a reserved slot for re-authentication of signed-in users. |

### 8.4 Overall statement

- **Critical:** none open, none found.
- **High:** none open. F-01's High-impact paths are closed under both root and an unprivileged
  uid: permission changes of keys or state, killing or slowing `lp-server` through `prlimit`
  or `setpriority`, and IPC with server processes. What remains of F-01 is availability and
  metadata (N-01 to N-03, N-07). By the §3 scale that is Medium or lower, because no
  confidentiality or integrity boundary is broken.
- **Medium open:** N-02, N-03, N-04, N-05 and N-06. N-01 is Medium only for root-run servers.
  N-04 and N-05 mean that F-05 and F-07, which the product's evidence promise rests on, are
  **only partly closed**.
- **Gate:** "no Critical finding" is met, and "no open High" is met. I would not describe
  F-05 and F-07 as "fixed" in customer-facing material until N-04 and N-05 are addressed, or
  documented as residuals next to the existing ones.

**Limits of this re-check:**
- About half a day, one reviewer.
- Not re-run: `just ci`, fuzzing, the F-10 swap PoC and `just fresh-install-test`.
- aarch64 was not executed.
- No systemd run (the container has no systemd); `LimitNOFILE` was reproduced with `ulimit`.
- The disk-full effect was shown on tmpfs. On ext4 the same partial write is expected whenever
  a line crosses into an unallocated block, but this was not measured.

### 8.5 PoC files

None are committed. All paths are under
`/tmp/claude-0/s/794236087564/scratchpad/recheck/`. The PoC crate's `Cargo.toml` points at the
re-check worktree; repoint it to rebuild.

| File | Finding |
|---|---|
| `/tmp/claude-0/s/794236087564/scratchpad/recheck/sandbox-poc2/src/main.rs` (output `f01-root.txt`, `f01-root-tail.txt`, `f01_65534.out`) | F-01 re-run, N-02 (`fallocate`), N-03 (folders), N-07 |
| `/tmp/claude-0/s/794236087564/scratchpad/recheck/sandbox-poc2/src/bin/fileattr.rs` (`n01_fileattr_root.out`, `n01_fileattr_65534.out`) | N-01 |
| `/tmp/claude-0/s/794236087564/scratchpad/recheck/sandbox-poc2/src/bin/deep_rm.rs` | N-03 (depth thresholds) |
| `/tmp/claude-0/s/794236087564/scratchpad/recheck/sandbox-poc2/src/bin/capture_race.rs`, `capture_exchange.rs` (`f06_*.out`) | F-06 |
| `/tmp/claude-0/s/794236087564/scratchpad/recheck/lib.sh` | server harness used by the scripts below |
| `/tmp/claude-0/s/794236087564/scratchpad/recheck/n02_disk_fill.sh` + `fake/fake-analyzer` | N-02 |
| `/tmp/claude-0/s/794236087564/scratchpad/recheck/n03_deep_tree.sh` + `fake/fake-analyzer-deep` | N-03 |
| `/tmp/claude-0/s/794236087564/scratchpad/recheck/n04_puppet_admin.sh`, `f05_original_rerun.out` | N-04, F-05 |
| `/tmp/claude-0/s/794236087564/scratchpad/recheck/f07_rollback.sh`, `f07_cut_after_seal.sh` | N-05, F-07 |
| `/tmp/claude-0/s/794236087564/scratchpad/recheck/n06_installer_symlink.sh` | N-06 |
| `/tmp/claude-0/s/794236087564/scratchpad/recheck/fake/fake-analyzer-fds` | inherited descriptors (F-01) |
| first review's `secreview/poc/lockout_race.sh` and `admin_four_eyes_bypass.sh`; inline loops for F-03, F-04, F-11, F-14 and F-15 | F-02 to F-05, F-11, F-14, F-15 |

## 9. Fixes after re-check

| | |
|---|---|
| **Date** | 2026-12-16 |
| **Base** | `f169195` (branch `claude/admiring-allen-rf1fdz`) |
| **Commits** | `1746962` (N-06), `0f8b56b` (N-01, N-02, N-03, N-07: analyzer), `2dc6c98` (N-02: audit writer), `c18cebb` (N-05: `--expect-head`), `655a5be` (N-04, N-05, N-08: server), `ff68a7d` (N-02, N-03: server), followed by the documentation commit |
| **Decisions** | ADR-0032 (amends ADR-0031 decisions 1, 3, 4 and ADR-0029's seccomp policy) |
| **Author** | The lead engineer (Claude); not the re-check reviewer. The fixes are not yet independently re-checked. |

These fixes are decision-support hardening. They do not make the product certified or
guaranteed secure. All PoC re-runs used copies of the §8 scripts pointed at a build of this
branch, under `/tmp/claude-0/s/794236087564/scratchpad/after/` (not committed).

### 9.1 Status per finding

| ID | Status | Fix | Evidence (before → after) |
|---|---|---|---|
| **N-01** | **Fixed** | seccomp is an allowlist with `EPERM` as default (ADR-0032 decision 1); `file_getattr`/`file_setattr` (468/469) and every unlisted or future number are refused. | `fileattr` PoC under the real sandbox, as root and as uid 65534: `NODUMP\|NOATIME` set / `IMMUTABLE` set as root → **`EPERM` for get and both sets; flags unchanged; the server can append to `audit.log`** (`after/n01_fileattr_root.out`, `after/n01_fileattr_65534.out`). BPF unit test: 468, 469, 470, 500 and 1000 refused on x86-64 and aarch64; x32 numbers refused; a foreign arch killed. |
| **N-02** | **Fixed** | `fallocate` refused (allowlist); output cap counts `max(st_size, st_blocks×512)` of `out.tmp/`, `out/` and `analyzer.stderr`; the audit writer uses one `write` per entry and cuts back on failure; a torn tail not covered by a checkpoint or the seal is repaired at start-up, kept and audited (decisions 2, 3). | Sandbox: `fallocate(KEEP_SIZE, 64 MiB)` → **`EPERM`, `st_blocks` 0**; `fallocate(0)` → `EPERM` (`after/f01-root.txt`). Server with the stand-in analyzer on a 16 MiB tmpfs (`n02_disk_fill.sh`): before, 10 × 500 during the job, **5 × 500 after it and restart refused** (partial line). After, default cap (2 GiB, larger than the tmpfs): 10 × 500 while the disk is full (`short write … disk full?`, `No space left`), then **5 × 201, log ends in `\n`, restart starts** (`n02_disk_fill_defaultcap.out`). With a cap below the file-system size (`max_output_mib` 1): the job is stopped within one poll, **10 × 201 during the job**, restart starts (`n02_disk_fill_cap1.out`). API tests `allocated_blocks_count_against_the_output_cap` (fails on the old `st_size` code with a timeout instead of `output-too-large`), `a_torn_audit_line_is_repaired_and_recorded`; lp-audit tests for `/dev/full` and the torn tail. |
| **N-03** | **Fixed** | `mkdir`/`mkdirat` refused (allowlist; `out.tmp` is created before the filter); `lp_spool::remove_tree`: iterative, at most three descriptors, `openat(O_NOFOLLOW)`/`unlinkat` relative to a descriptor, `..` checked by device and inode; used after each job and for leftovers at start-up (decision 4). | Sandbox: `mkdir job/blobs/d0..d499` → **0 created, `EPERM`** (`after/f01-root.txt`). `n03_deep_tree.sh` (stand-in builds a 20 000-deep chain): before, `ulimit -n 20000` → **lp-server aborted (stack overflow)**; `4096` → folder left after the job and after restart. After: both limits → **server keeps running, 0 folders left** (`n03_deep_tree_nofile{4096,20000}.out`). A 20 000-deep leftover at start-up under `ulimit -n 256` → **removed** (`n03b_startup_clean.out`). Unit test: depth 20 000 (220 000-byte path), 600-entry folder, mode-000 folder, links inside and at the top, passes under `ulimit -n 16`. |
| **N-04** | **Fixed with the rule; residual documented without it** | Under `two_admin_rule` the admin flag (create or update) is a request that a second, pre-existing, independent admin confirms (`409 user.admin-confirm-same` otherwise); first admins offline only. Control followed transitively through admin accounts; `four-eyes.same-admin` compares the controller sets; `controlled_by` in the history (decision 6). Not auto-enabled at two admins (reasons in ADR-0032). | `n04_puppet_admin.sh` (rule on): before, admin2 created as admin, approve **200**, signed approval **200**. After: admin2 **201 without the admin flag** (request), admin2's actions **403**, no analysis, approval download 404 (`after/recheck/n04_puppet_admin.out`). Rule off, same steps (`n04b_puppet_admin_rule_off.out`): admin2 is admin, but **approve 403 `four-eyes.same-admin`** (author2's password set by admin2, whose password admin set). Original F-05 PoC: approve 403 (`f05_original.out`). API tests `a_puppet_admin_cannot_fake_independence_under_the_two_admin_rule`, `a_puppet_admin_is_followed_through_its_password_chain`. |
| **N-05** | **Fixed for (a) state alone, deleted checkpoint, deleted state; detection added for (b) whole consistent set; residual RR-2** | State written to `state.json.next`, sealed (seal names the audit head), renamed; entries after the sealed head, a missing checkpoint or state beyond genesis, and a state put back one step refuse start-up; exports re-seal; the checkpoint head goes to the journal and `logicproof audit verify --expect-head` checks it; `audit_checkpoint_copy` explicit `null` in the bundle with guidance (decision 5). | `f07_rollback.sh` (`after/recheck/f07_rollback.out`): **(a)** before: started, leaver 200 → after: **refused** ("the state before the last seal, and no state.json.next holds the sealed one"). **(b)** before and after: starts (consistent older set) — after: `logicproof audit verify --expect-head <last journal head>` → **exit 1** ("the log ends at seq 2, before the expected head 3"). **(c)** with the copy: refused (unchanged). `f07_cut_after_seal.sh`: before, started on the cut log → after, the export is sealed (seal names seq 6, nothing after it to cut) and a deleted checkpoint is **refused**. Deleted `state.json`: refused. API test `rollbacks_and_deletions_of_the_data_folder_refuse_start_up`; CLI test `audit_verify_checks_an_expected_head`. |
| **N-06** | **Fixed** | Installer refuses links and unexpected owners at every root action, uses `chown -h`, creates folders only under root-owned, non-group/other-writable parents; `$VAR` and `$ETC/keys` now root-owned; keys generated in a private folder and moved in; `uninstall.sh --purge` refuses links (decision 8). | `n06_installer_symlink.sh`: before, victim **`nobody:nogroup 700`** → after, "is a symbolic link; refusing…", victim **`root:root 755`** (`after/n06_installer_symlink.out`). `deploy/bundle/install-links-test.sh` (part of `just fresh-install-test`) passes with the new installer and fails with the old one. |
| **N-07** | **Fixed** | `setsid`, `setpgid` refused (allowlist). | `setpgid(0, server's pgid)` → **`EPERM`** (before: moved into the server's group); `setsid` → **`EPERM`** (`after/f01-root.txt`, `sandbox_escape` test). |
| **N-08** | **Fixed** | The shutdown line reports success only when the final checkpoint was written, else "the final audit checkpoint was NOT written: <error>". | Code path in `main.rs`; covered by the N-02 run log. |
| **N-09** | **Documented** | Per-source limits at the reverse proxy in `deploy/README.md`; no reserved hashing slot (ADR-0032 decision 9). | — |

### 9.2 Allowlist compatibility

The allowlist was derived from `strace -f` of the sandboxed release analyzer and checked
with 0 `EPERM` on: lp-eval `ci_subset` (228 analyzer runs), `full_open` (1418 runs, pass,
results identical to the known misses and false positives), `holdout2` (1319 runs) and 65
public sample projects (TIA and L5X), plus the out-of-memory abort path. Calls seen after
the filter: `read`, `openat`, `close`, `statx`, `brk`, `write`, `fsync`, `sigaltstack`,
`rename`, `munmap`, `exit_group`, and `mmap`/`mremap` on large inputs. aarch64 was checked
with the BPF interpreter unit test only, not executed.

### 9.3 Original F-01 PoC

Re-run against the allowlist (`after/f01_original.out`): chmod, `readlink` and
`prlimit64` → `EPERM`; `setpriority`, `shmget` → -1; the victim stays 0600; the server's
limits and nice value are unchanged. Every probe of §8.2's F-01 row is still refused
(`after/f01-root.txt`, `after/f01_65534.out`).

### 9.4 Residuals

- **RR-2 (host owner and key holder):** the service user owns `server.key` (it must read
  it), so code running as the service user can re-sign a rewritten data folder. Anyone who
  can write the data folder can put back a complete older, consistent copy; the server
  starts. Detection: the journal head with `--expect-head`, a checkpoint copy the service
  user cannot rewrite, exported approvals' `audit_anchor`. `$ETC/keys` and `$VAR` are now
  root-owned; earlier installs had them owned by the service user until `install.sh` is
  re-run.
- **`stat` outside the job folder** still answers inside the sandbox (Low; unchanged).
- **Without `two_admin_rule`**, one admin can create an account, log in as it and change its
  password so that it counts as self-set (audit entries remain; stated in the approval view
  and the operator guide).
- **Crash between an audit entry and the state save** refuses start-up until the operator
  runs the audited `lp-server reseal` (deliberately not automatic).
- **Configured `audit_checkpoint_copy` folder missing**: the server logs that the copy was
  not written and continues (availability over protection; unchanged).
- **N-09**: login floods are bounded, not prevented, without proxy rate limits.
- **New-call risk:** a future kernel or C library that makes the analyzer use an unlisted
  call fails the analysis with `EPERM` until the list is extended (ADR-0032).

### 9.5 Verification

On this branch, in the shared container (Linux 6.18, x86-64):

- `just ci`: passed (fmt, clippy `-D warnings`, all Rust tests, determinism vectors,
  `cargo deny`, web lint/typecheck/tests, licence checks).
- `just e2e` (Chromium `/usr/bin/google-chrome`): 9 of 9 journeys passed, axe included.
- `just bundle`, then `just fresh-install-test`: passed, including the new
  `install-links-test.sh` (link at `$VAR/data` (the N-06 PoC), at a key file, in place of a
  missing key, at the input share, at `$VAR`; a foreign owner; an older layout converted;
  uninstall refusing a link), the smoke journey, offline record and audit verification, and
  `systemd-analyze security` 1.2 "OK".
- PoC re-runs as in §9.1, with outputs under
  `/tmp/claude-0/s/794236087564/scratchpad/after/` (not committed).

## 10. Pre-pilot hardening (after the M8 gate)

Addendum to ADR-0029 (sandbox) and ADR-0030 (M8 gate, conditions 2–4) for the work done after
the gate, on 2026-12-16. The ADRs are not rewritten: where this section departs from them, it
says so, and the lead must accept the departure.

### 10.1 What changed

| Item | Change | Commit | Evidence |
|---|---|---|---|
| F-06 residual (CLI) | `lp_intake::FsSource` walks by directory descriptor on Unix. The root is opened once with `O_DIRECTORY \| O_NOFOLLOW`. Each segment is opened with `openat(O_NOFOLLOW \| O_DIRECTORY)`, listings use `statat(SYMLINK_NOFOLLOW)`, and files are checked with `statat` (regular file, size limit), opened with `openat(O_NOFOLLOW \| O_NONBLOCK)` and compared by `fstat` (device and inode) (`rustix`). The limits are unchanged. Non-Unix: a documented path-based fallback (type and length re-checked, still racy). | `6bf8e52` | `crates/lp-intake/tests/fs_race.rs`: (1) a `renameat2(RENAME_EXCHANGE)` swapper over 600 walks: no file from outside the root is ever listed or read; (2) a link, FIFO, folder-to-link or bad name swapped in after the listing is refused; (3) a root swapped for a link is refused. All three tests fail on the old path-based code (checked by restoring it temporarily) and pass now. |
| Q-AZ-5 / F-17 | Each analysis stores the analyzer's sandbox report (schema `logicproof.analyzer-sandbox/2`: mode, enforced, per-layer state, gaps, kernel `sysname release machine`, Landlock ABI). Next to it the store keeps the server's own start-up probe, its time, and `matches_probe`. The report shows in `GET .../analyses/{id}` (`sandbox`) and on the approval (`approval.sandbox`), and goes into the hash-chained audit entries `import` and `approval` (`detail.sandbox`, `attested_by: "lp-analyzer (self-attested)"`). It is **not** in the change record (strict, deterministic, must stay byte-identical to `logicproof record`). It is not in the approval statement either: older verifiers would refuse it, and a self-attested claim would gain the weight of a signed statement (DESIGN_NOTES API-15). Refuse or flag follows `analyzer.sandbox`: `required` refuses a job whose report is not enforced; `best-effort` stores it with `enforced: false` and its gaps, and logs it. A mismatch with the probe is logged. | `014bafc` | `services/api/tests/api.rs` `the_sandbox_is_stored_with_the_analysis_and_its_approval`; `crates/lp-analyzer/tests/spool.rs` (kernel, ABI). |
| ADR-0030 cond. 3 (Windows) | `lp-analyzer` on Windows: a Job Object with kill-on-close, active processes = 1, die on unhandled exception, per-process memory limit, per-process CPU time limit and all eight UI restrictions. The process removes every token privilege except SeChangeNotify. It labels the job and output folders Low integrity, then lowers its own token to Low integrity. Network: none (reported `unavailable`). The report is never `enforced` on Windows, so `required` keeps refusing to start there. The operator must set `analyzer.sandbox = "best-effort"` explicitly, and the error message says so. | `1456253` | `cargo check` and `cargo clippy --all-targets -D warnings` for `x86_64-pc-windows-msvc` pass (`lp-analyzer`, `lp-server`, `lp-spool`, `lp-intake`). **Not run on Windows.** No Windows runtime test exists. |
| CPU limit | New `--max-cpu-secs` (the server passes `analyzer.timeout_secs`). On Linux it sets `RLIMIT_CPU`; on Windows it sets the Job Object per-process time limit. | `1456253` | `spool.rs` asserts `cpu=600` in the rlimits layer. |
| Advisories | `pnpm audit --prod`, `pnpm audit` and `cargo deny check advisories` recorded with dates. `make-vex.py` now reads the recorded npm audit and reviewed assessments, and refuses `not_affected` without a reason. | `33f1964` | `docs/security/DEPENDENCY_AUDIT.md`: 0 advisories on 2026-12-16. |
| D-09 | Release-key custody options and a recommendation for the founder. No key generated. | (this commit) | `docs/security/RELEASE_KEY_CUSTODY.md` |

### 10.2 Departures from ADR-0029 and open points

- **`unsafe` in `lp-analyzer`.** ADR-0029 decision 2 says our own crates keep `#![forbid(unsafe_code)]` and the `unsafe` stays inside audited dependencies. The Windows APIs
  have no safe wrapper in our dependency set, so `lp-analyzer` now uses `deny(unsafe_code)`
  instead of `forbid`. `unsafe` is allowed in exactly one module (`src/sandbox/windows.rs`,
  compiled only on Windows), and every block carries a `SAFETY:` comment
  (`undocumented_unsafe_blocks = "deny"`). `main.rs` keeps `forbid`; Linux builds contain no
  `unsafe` of ours. This needs lead acceptance and a second reviewer (SECURE_DEVELOPMENT §6.1: "`unsafe` needs a
  written justification and a second reviewer"; DESIGN_NOTES Q-AZ-2) before any Windows pilot. A safe wrapper crate such as `win32job` would remove some of
  it (`UNVERIFIED`: not evaluated).
- **Windows limits are weaker than Linux.** There is no system-call filter, no file-system
  allowlist (Low integrity only blocks writes to Medium-labelled objects, not reads), no
  network block, and no restricted token or AppContainer. The job is assigned by the analyzer
  itself after start-up, not by the server with a suspended process, so the first
  instructions run unconfined. ADR-0030 still excludes Windows from pilots. The new code does
  not change that.
- **Self-attestation (F-17) is unchanged.** Storing the report and the probe side by side makes
  a lie visible only when it differs from the probe. A compromised analyzer can still report
  what the probe reported. The stronger option remains the container or separate-uid worker
  (AZ-07).
- **Non-Unix `FsSource`** keeps a path-based walk (Low; CLI only, Windows CLI not shipped yet).
- **aarch64:** the Linux changes use only `rustix` calls that exist there, but they were built
  and tested on x86-64 only.

### 10.3 Verification

Container Linux 6.18 (Landlock ABI 7), x86-64, 2026-12-16:

- `just ci`: passed (fmt, clippy `-D warnings`, all Rust tests, determinism vectors,
  `cargo deny` with advisories, bans, licences and sources ok, web lint, typecheck and tests,
  licence checks).
- `just e2e` (`LP_E2E_CHROMIUM=/usr/bin/google-chrome`): 9 of 9 journeys passed, axe included.
- `cargo check -p lp-analyzer -p lp-server --target x86_64-pc-windows-msvc --locked` and
  `cargo clippy -p lp-analyzer -p lp-server -p lp-spool -p lp-intake --all-targets --target
  x86_64-pc-windows-msvc -- -D warnings`: passed.
- Not run: anything on Windows (the Job Object, privilege and integrity code is compiled, never
  executed), aarch64, `just bundle` / `just fresh-install-test` (unchanged scripts; owned by the
  deploy workstream).
