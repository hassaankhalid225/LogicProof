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
