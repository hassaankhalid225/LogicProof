# ADR-0032: Fixes after the M8 security re-check (seccomp allowlist, disk and folder limits, audit start-up rules, admin chains, installer links)

- **Status:** Accepted
- **Date:** 2026-12-16
- **Deciders:** lead engineer, under the founder's delegation (ADR-0021)
- **Amends:** ADR-0031 decisions 1, 3 and 4; ADR-0029 (seccomp policy)
- **Related:** `docs/security/M8_SECURITY_REVIEW.md` §8 (findings N-01 to N-09) and §9 (fix
  status), THREAT_MODEL T-013, T-052, T-122, SR-040, SR-043, SR-044, RR-2,
  `crates/lp-analyzer/DESIGN_NOTES.md` (seccomp row, "Why an allowlist now"),
  `deploy/README.md`

## Context
The independent re-check of the ADR-0031 fixes found no Critical or High finding, but five
Medium ones and four Low/Info ones:

- the seccomp denylist missed `file_setattr` (N-01) and `setpgid`/`setsid` (N-07);
- `fallocate(FALLOC_FL_KEEP_SIZE)` passed the output cap and left a partial audit line, and
  the server then refused to start (N-02);
- the analyzer could create a folder chain deeper than the server could remove (N-03);
- one admin could still produce a four-eyes approval through a second admin account they
  control, even with `two_admin_rule` on (N-04);
- the data-folder checks could be bypassed without the key: an older consistent set put back,
  a deleted checkpoint, a deleted `state.json` (N-05);
- the installer followed a service-user link when re-run as root (N-06);
- the shutdown log line was untrue (N-08);
- a login flood makes legitimate logins wait or get 503 (N-09).

## Decision
1. **seccomp: allowlist, default `EPERM` (N-01, N-07; replaces ADR-0031 decision 1's
   denylist).** After the filter is loaded the analyzer may only call: `read`, `readv`,
   `pread64`, `write`, `writev`, `openat`, `close`, `lseek`, `fstat`, `newfstatat`, `statx`,
   `fsync`, `fdatasync`, `renameat`, `brk`, `munmap`, `mremap`, `madvise`, signal handling
   (`rt_sigaction`, `rt_sigprocmask`, `rt_sigreturn`, `sigaltstack`, `restart_syscall`),
   `getpid`, `gettid`, `futex`, `sched_yield`, `getrandom`, `exit`, `exit_group`, and on
   x86-64 `rename`, `stat`, `lstat`. With argument checks: `fcntl` only `F_DUPFD`, `F_GETFD`,
   `F_SETFD`; `renameat2` only with flags 0; `mmap`/`mprotect` never with `PROT_EXEC`;
   `kill`/`tkill`/`tgkill` only on itself (`abort`); `prlimit64` and `sched_getaffinity`
   only on itself. Every other call, including any number a newer kernel adds, gets `EPERM`
   (not a kill, so the Rust error paths still run and report). x32 numbers are not listed and
   so refused; a foreign architecture is killed (seccompiler's arch check).
   - The list was **measured**, not guessed: `strace -f` of the sandboxed release analyzer
     over the lp-eval `ci_subset` (228 runs), `full_open` (1418 runs, results unchanged),
     `holdout2` (1319 runs) and 65 public sample projects, with 0 `EPERM`; plus the
     out-of-memory abort path (`--max-memory-mib 40`: `abort` via `tgkill` on itself).
   - ADR-0029's reason for a denylist (a customer glibc that calls something new breaks the
     analyzer) is answered by `EPERM` as the default action: such a call fails with an error
     the analyzer reports, it does not kill a job silently, and `sandbox-status` plus the
     escape test show it before rollout. That risk is now judged smaller than a third
     missed call after F-01 and N-01.
   - `mkdir`/`mkdirat` (N-03), `fallocate` (N-02), `ftruncate`, `unlink*`, `link*`,
     `symlink*`, `file_getattr`/`file_setattr` (468/469), `setsid`, `setpgid` are therefore
     refused. `out.tmp` is created by the analyzer before the filter is loaded.
   - Residual: `stat` of a path outside the job folder still answers (Landlock does not cover
     it; `newfstatat`/`statx` are needed for the job folder). Low.
2. **Disk limits (N-02).** The server's output cap counts allocated space
   (`max(st_size, st_blocks × 512)`) of `out.tmp/`, `out/` and the analyzer's standard-error
   file. The audit writer writes each entry with **one `write`**; on an error or a short write
   it cuts the file back to the last complete entry and fails the request (`500`, nothing is
   changed). The log therefore never ends in a partial line through the server.
3. **Torn last line at start-up (N-02).** Rule chosen: **cut it, keep it, record it**, and
   only where nothing signed covers it.
   - The server verifies the complete lines first. If a checkpoint or the state seal names a
     head beyond the last complete line, start-up is **refused** as before (fail-closed).
   - Otherwise the incomplete tail bytes are written to `audit.log.torn-<length>` (0600),
     the log is cut to the last complete line and synced, and a `restore` entry
     (`what: audit-torn-tail`, length and SHA-256 of the bytes, actor `lp-server`) is appended
     and sealed. A tail with no complete line before it (no genesis) is refused.
   - Alternative not taken: always refuse and add a manual repair command. A crash or a full
     disk during an append is an ordinary event; refusing would make the operator cut by
     hand, which is less safe than an audited, deterministic cut that keeps the bytes.
4. **Folder limits and clean-up (N-03).** `mkdir` is refused by the allowlist (decision 1).
   The server removes job folders with `lp_spool::remove_tree`: iterative, at most three
   descriptors whatever the depth, every step `openat(O_NOFOLLOW)`/`unlinkat` relative to a
   descriptor (no path longer than one name), `..` checked by device and inode on the way up
   (a moved tree stops the walk), links removed and never followed. Leftover job folders are
   removed the same way at start-up. Tested at depth 20 000 under `ulimit -n 16`.
5. **State save order and start-up rules (N-05; amends ADR-0031 decision 4).**
   - `state.json` is written to `state.json.next`, then the seal (which names the new state's
     SHA-256 and the **audit head**) is written, then `state.json.next` is renamed over
     `state.json`. At start a `state.json.next` that the seal names is rolled forward.
   - **The seal must be at the audit head.** Entries after the sealed head refuse start-up
     (the error lists them). Every audited action saves (and so seals) the state, including
     exports. The crash window between an audit append and the save is closed by the
     operator's audited `lp-server reseal` after a check, not automatically.
   - `state.json` that matches only the seal's *previous* hash is refused unless the
     `.next` file holds the sealed state (a state-only rollback, N-05 (a)).
   - A missing `audit.checkpoint` is refused once the log has entries beyond genesis.
     Repair: `lp-server reseal`.
   - A missing or empty `state.json` is refused when a log beyond genesis or a seal exists
     (no silent restart with no users and reused ids).
   - At every checkpoint the server writes the head (`seq` and `entry_hash`) to standard
     error, which systemd puts in the journal, together with the command
     `logicproof audit verify <audit.log> --expect-head <seq>:<entry_hash>`. The CLI checks
     that the log still holds that entry with that hash. The journal is outside the data
     folder and outside what the service user can rewrite.
   - `audit_checkpoint_copy` stays **off by default** but is written explicitly as `null`
     in the shipped `server.json`, with the operator guide saying what an effective target
     needs (a place the service user can add to but not rewrite).
   - **Residuals (RR-2, unchanged in kind):** someone who can write the data folder can still
     put back a complete older, consistent data folder (state, seal, log, checkpoint
     together); the server starts, and only the journal head (`--expect-head`), a checkpoint
     copy on other media or an exported approval's `audit_anchor` detect it. The host owner
     and anyone holding `server.key` (owned by the service user, which must read it) can
     re-sign anything. `$ETC/keys` itself is now root-owned (decision 8).
6. **Admin chains (N-04; amends ADR-0031 decision 3).**
   - Under `two_admin_rule`, granting the admin flag is a **request**: at creation the
     account is created without the flag (`201`), later the update answers `202 Accepted`;
     either way the user list shows `admin_requested_by` and the audit entry records the
     request (`admin_requested: true` at creation, `admin: "requested"` on update).
     A second admin who already is an admin confirms it with the same request; the grant is
     refused (`409 user.admin-confirm-same`) when the confirmer and the requester control one
     another or share a controller, or when the confirmer controls the account. The first
     admin(s) are added **offline only** (`lp-server user-add --admin`, host operator).
   - Control is followed **transitively**: an account is controlled by whoever set its
     password in force, and under the rule also by whoever created it or granted its project
     roles; when that is an admin, by that admin's controllers too, up to the admins added
     offline. The host operator and the account itself do not count. The two admins who
     granted an admin flag are recorded (`admin_granted_by`) but do not count as
     controllers: neither knows the password, and counting them would make every later
     admin "controlled" by the first two.
   - `four-eyes.same-admin` refuses an approval when the author's and approver's controller
     sets meet, or when one side is in the other's set. The approval view and the approval's
     audit entry show the chain (`controlled_by`).
   - **Not** turned on automatically when two or more admins exist. Reasons: the admin being
     restrained could disable the other admin to turn it off again; behaviour that flips
     with the admin count is hard to explain in an audit; and sites with two admins who
     share one desk would be blocked without warning. The rule stays an explicit site
     decision, recommended in the operator guide for every site with two or more admins.
   - **Residual without the rule** (documented in the approval view text and the operator
     guide): one admin can create an account, log in as it and change its password so that it
     counts as self-set; creation and role grants then do not count. The audit log shows
     these steps.
7. **Truthful shutdown (N-08).** The shutdown line says whether the final checkpoint was
   written, and names the error when it was not.
8. **Installer (N-06).** Every root action in `install.sh` refuses a symbolic link or an
   unexpected owner and uses `chown -h`. Folders are created race-safely: a parent must be
   root-owned and not writable by group or others before a child is created or changed in
   it. New ownership: `$ETC` root 0755, `$ETC/keys` root:group 0750 (was the service user),
   `$VAR` root:group 0750 (was the service user), `$VAR/data` service user 0700, the input
   share root:group 0750 only when the installer creates it. Missing keys are generated in a
   private folder below `$ETC` and moved in. `uninstall.sh --purge` refuses links.
   `install-links-test.sh` (run by `just fresh-install-test`) replays the PoC and further
   link and owner cases (key files, input share, `$VAR` itself, a foreign owner, an older
   layout, uninstall).
9. **Login flood (N-09): documented, not changed.** The F-03 bound (64 waiting hashes, 10 s)
   stays; the operator guide recommends per-source rate limits at the reverse proxy. A
   reserved hashing slot for re-authentication was not added: it would need a second
   semaphore and a fairness rule, and re-authentication happens at approval time, where a
   retry is acceptable.

## Consequences
- New and changed files in the data folder: `state.json.next` (transient),
  `audit.log.torn-<length>` (only after a repair). A data folder whose log goes beyond the
  seal (for example one written by an earlier M8 build after an export) must be resealed
  once after an operator check; the server says so.
- New error code: `user.admin-confirm-same`. `PUT /api/v1/users/{username}` and
  `POST /api/v1/users` can answer `202` with the account unchanged (admin request).
  `UserInfo` gains `admin_requested_by`; account history gains `controlled_by`.
- New CLI option: `logicproof audit verify --expect-head <seq>:<entry_hash>`.
- The analyzer refuses any system call not listed. A new analysis feature that needs a new
  call must add it with a test and a measurement; the escape test and the BPF unit test fail
  otherwise.
- An upgrade re-run of `install.sh` converts `$VAR` and `$ETC/keys` to root ownership.
