# Clean-VM install runbook (ADR-0030 condition 1)

Purpose: show that the offline bundle installs on a **clean machine** (a separate VM with
systemd as PID 1, a supported distribution, no build tools) by following
[`deploy/README.md`](README.md) as an operator would, and time it: copy of the archive to the
**first verified change record** in under 30 minutes. This runbook is for the founder or
whoever owns the test VM. It takes about 15 minutes of hands-on time per distribution.

Status (2026-12-16): done in **containers** with systemd as PID 1 on stock Debian 12,
Ubuntu 24.04 and Rocky Linux 9 images (results below). **Not yet done on a real VM.** The
containers share the build host's kernel (6.18, Landlock ABI 7), so they say nothing about
the sandbox layers of a distribution's own kernel; that is the main thing the VM run adds.

## 1. What you need

| Item | Detail |
|---|---|
| VM | One fresh VM per distribution: Debian 12, Ubuntu 24.04 LTS, RHEL 9 (or Rocky/Alma 9). x86-64, 2 vCPU, 4 GB RAM, 10 GB free disk are plenty for the smoke test. Stock distribution kernel, default boot options. |
| On the VM | systemd, `sudo`, `curl`, `python3` (only for the check script, not for LogicProof). No compiler, Rust, Node or pnpm. Check with `command -v gcc cc cargo node pnpm` (no output expected). If `python3` is missing (possible on a RHEL "Minimal Install"), install it before you start the clock and note it. |
| Network | None needed after the copy. You may cut the VM off the network after step 1. |
| From the build machine | the bundle `logicproof-<version>-x86_64-unknown-linux-gnu.tar.gz`, its `.sha256`, the public key (`dist/TEST-KEY.pub` for a test build, renamed to `release.pub`), and `logicproof-clean-vm-kit.tar.gz`. |

Build them on the development machine (Docker needed for the glibc baseline image):

```sh
just bundle-build-image                      # once: Rocky Linux 9 + gcc, the glibc 2.34 baseline
just bundle-el9                              # binaries need glibc >= 2.34; prints "need glibc 2.34"
just clean-vm-kit                            # dist/logicproof-clean-vm-kit.tar.gz
ls dist/
```

With plain `just bundle` the bundle needs the build host's glibc (2.39 on Ubuntu 24.04), and
`install.sh` refuses Debian 12 and RHEL 9 (`this bundle needs glibc 2.39 or later`).

## 2. Timing sheet

Start a stopwatch at step 1. Write down the clock time at the end of each step. "Expected"
is what the container runs printed. Human reading time counts: the target is the whole
operator experience, not only command run time.

| # | Step (as root, or with `sudo`) | Expected | End time | Pass? |
|---|---|---|---|---|
| 0 | Before the clock: `cat /etc/os-release; uname -r; getconf GNU_LIBC_VERSION; systemctl --version \| head -1; cat /sys/kernel/security/lsm; stat -fc %T /sys/fs/cgroup` | note the values; `landlock` should be in the LSM list; `cgroup2fs` | – | – |
| 1 | Copy the four files to the VM: `scp logicproof-*.tar.gz* release.pub logicproof-clean-vm-kit.tar.gz root@vm:/root/lp/` (create `/root/lp` with mode 0700 first) | files present | | |
| 2 | `cd /root/lp && sha256sum -c logicproof-<v>-<t>.tar.gz.sha256 && tar -xzf logicproof-<v>-<t>.tar.gz` | `...tar.gz: OK` | | |
| 3 | `./logicproof-<v>-<t>/bin/logicproof verify-bundle --pubkey release.pub logicproof-<v>-<t>` | `Result: all checks passed.`; the `key id` line equals the key id you were given (compare all 64 hex digits) | | |
| 4 | `cd logicproof-<v>-<t> && sudo ./install.sh` | `glibc ok: host 2.xx, bundle needs 2.34 or later`, `created system user logicproof`, `analyzer sandbox: enforced on this kernel`, `done` | | |
| 5 | First administrator, exactly as README "First administrator" (`sudo systemctl stop logicproof`, then the `sudo -u logicproof bash -c 'IFS= read -rsp ...'` command; type a password) | `added admin as person-...` and an `audit checkpoint: head seq 1 ...` line | | |
| 6 | `sudo systemctl enable --now logicproof && curl -s http://127.0.0.1:8080/healthz` | `Created symlink ...`, `{"status":"ok"}` | | |
| 7 | `journalctl -u logicproof --no-pager \| grep -E 'analyzer sandbox\|listening\|Unknown\|ignoring'` | `analyzer sandbox enforced (required mode, linux): ...` and `listening on http://127.0.0.1:8080`; no `Unknown ... ignoring` lines | | |
| 8 | `cd /root/lp && tar -xzf logicproof-clean-vm-kit.tar.gz && sudo ./logicproof-clean-vm-kit/clean-vm-check.sh --test-host --pubkey release.pub` | every row PASS (WARN rules below); last lines `first verified record after ...` and `N passed, 0 warnings, 0 failed` | | |
| | **Total: step 1 start to the `record-verify` PASS of step 8** | **< 30 min** | | |
| 9 | Not timed: `sudo reboot`; after boot `systemctl is-active logicproof` and step 7's journal check again | `active`; the sandbox line again | | |
| 10 | Not timed: `cd /root/lp/logicproof-<v>-<t> && sudo ./uninstall.sh`, then `sudo ./uninstall.sh --purge --yes-delete-records-and-keys` | first: unit and `/opt/logicproof` gone, `/etc/logicproof`, `/var/lib/logicproof` kept; second: those gone and `removed the logicproof user` | | |

`clean-vm-check.sh` changes the installation (it stops and starts the service and adds three
`vmcheck-*` accounts, a project and an analysis); it refuses to run without `--test-host`.
It writes `report.txt`, the record and the server's public key into `/var/tmp/lp-vm-check.*/`.
Keep that folder.

## 3. Pass / fail criteria

The run **passes** when all of these hold:

1. Total time from step 1 to the verified record is under 30 minutes.
2. Steps 2 to 7 show the expected output, without improvising commands that the README does
   not give. Every deviation (a missing package, a wrong or unclear README line) is noted, even
   if you worked around it.
3. `clean-vm-check.sh` exits 0 with no FAIL row. In particular: `systemd-pid1`,
   `no-build-tools`, `verify-bundle`, `unit-parse`, `service-active`, `server-process`,
   `sandbox-journal`, `smoke-journey`, `record-verify`, `audit-verify`,
   `audit-journal-head`, `systemd-analyze` (exposure 2.0 or lower; 1.2 expected).
4. WARN rows are allowed only as follows and must be written down:
   - `sandbox-status` WARN: the core layers (rlimits, no-new-privs, landlock-fs, seccomp) are
     enforced, but the stock kernel lacks newer Landlock features. Expected from the kernel
     versions and the analyzer's own messages (UNVERIFIED until the VM run): Debian 12
     (kernel 6.1) and RHEL 9 (5.14 with backports) without `landlock-net` and
     `landlock-scope`, and with `landlock-fs` `partial` below ABI 3; Ubuntu 24.04 (6.8)
     without `landlock-scope`. Record the reported ABI and layers; the founder decides whether
     to accept them for the pilot (ADR-0030 condition 3 lists the accepted residuals).
   - `ip-filter` WARN only if the VM has no non-loopback IPv4 address (then the probe cannot
     run).
5. Reboot (step 9) brings the service back with the sandbox line; uninstall (step 10)
   behaves as described.

The run **fails** on any FAIL row, a service that does not start, a sandbox line other than
`analyzer sandbox enforced`, or a total over 30 minutes. If the server refuses to start with
`the analyzer sandbox is required ... but not available`, record the message and the step 0
values (LSM list, kernel); do **not** switch to `best-effort` to make the test pass.

Send back: the filled timing sheet, `report.txt`, the step 0 values, and any README step
you had to guess.

## 4. Results so far (containers, 2026-12-16)

Run with `just container-install-test <distro>` (`deploy/bundle/container-install-test.sh`):
stock image plus systemd, sudo, python3 and curl; `--privileged` with the host's cgroup tree
(cgroup v1/hybrid on this host, Docker 29.9); only the archive, `.sha256`, public key and kit
copied in; the steps above run as `docker exec` commands. Bundle from commit `5eddca5`, built
with the `logicproof-build:el9` image (glibc 2.34) and a fixed test key, archive SHA-256
`0a6991f591b8fb9dd7208c6982bd7b9e68184c1199dd423065dcd8acf9e9b12c`.

| Step | Debian 12 | Ubuntu 24.04 | Rocky Linux 9 |
|---|---|---|---|
| 1 copy archive, .sha256, key, kit | 0.13 s | 0.13 s | 0.13 s |
| 2 sha256sum -c, tar -xzf | 0.26 s | 0.23 s | 0.26 s |
| 3 verify-bundle | 0.08 s | 0.10 s | 0.18 s |
| 4 install.sh | 0.49 s | 0.37 s | 0.58 s |
| 5 first administrator | 0.13 s | 0.11 s | 0.18 s |
| 6 enable --now, /healthz | 0.27 s | 0.28 s | 0.26 s |
| 7–8 clean-vm-check.sh (incl. 3 s IP-filter probe; smoke to verified record) | 4.05 s | 4.29 s | 4.13 s |
| **copy to first verified record** | **5.4 s** | **5.5 s** | **5.7 s** |
| glibc / systemd | 2.36 / 252 | 2.39 / 255 | 2.34 / 252 |
| clean-vm-check.sh | 17 PASS, 0 WARN, 0 FAIL | same | same |
| analyzer sandbox | all 6 layers enforced (host kernel 6.18, Landlock ABI 7) | same | same |
| `systemd-analyze security` (running service) | 1.2 OK | 1.2 OK | 1.2 OK |
| unit IP filter probe | blocked (timeout) vs refused outside | same | same |
| uninstall, then --purge | passed | passed | passed |

Also checked: `lp-analyzer sandbox-status` in an unprivileged container (Docker's default
seccomp profile, root and uid 65534) on Debian 12 and Rocky 9 images reports all six layers
enforced on this host. A bundle built on the Ubuntu 24.04 host with plain `just bundle` is refused by
`install.sh` on Debian 12 (`this bundle needs glibc 2.39 or later; this host has 2.36`).

Command run time is seconds; the 30-minute budget is for a person reading the README.

Found and fixed on the way (commit `fix(deploy): make the bundle start on Debian 12 and
Rocky 9 with systemd`):

- systemd 252 (Debian 12, Rocky 9) does not know the `@sandbox` syscall group, so the unit's
  filter blocked `landlock_*` and `seccomp` and the server refused to start. The unit now names
  the four calls.
- A bundle built on Ubuntu 24.04 needs glibc 2.39 (`lp-server` failed to load on Debian 12 and
  Rocky 9). Baseline build image, `glibc_min` in `VERSION`, install-time refusal.
- README: the first-install `verify-bundle` path did not exist yet; `sh -c 'read -rs'` fails
  on Debian/Ubuntu (`dash`); missing glibc prerequisite and health check.
- `uninstall.sh --purge` claimed to remove the user when `userdel` had failed (Rocky 9:
  the account's `systemd --user` was still running after `sudo -u logicproof`).
