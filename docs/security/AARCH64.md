# aarch64 (arm64 Linux): build, sandbox evidence and its limits

ADR-0030 condition 2 says the aarch64 seccomp handling of `lp-analyzer` was "checked by a BPF
interpreter test only, not on hardware". This file records what was done about it on
2026-12-16 (ADR-0037), what each piece of evidence shows, and what is still open.

## Summary

| Evidence | Where | Shows | Does not show |
|---|---|---|---|
| Cross-build of `lp-analyzer`, `lp-server`, `lp-spool`, `lp-cli` for `aarch64-unknown-linux-gnu` and `cargo clippy --target aarch64-unknown-linux-gnu -- -D warnings` | this container (x86-64) | the code builds and lints for aarch64; it found one aarch64-only warning (`unused_mut`, fixed) | anything at run time |
| Unit and integration tests of `lp-analyzer`, `lp-spool`, `lp-server` built for aarch64, run under qemu-user | this container (`just aarch64-test`) | the **aarch64 seccomp program** (aarch64 system-call numbers, `AUDIT_ARCH_AARCH64`) passes the BPF interpreter test `the_allowlist_refuses_every_finding_and_keeps_the_analysis`, compiled for and run as aarch64 code here; analysis, spool protocol and server logic behave the same (72 tests: lp-analyzer 16, lp-spool 8, lp-server 48; 0 failures) | that a real aarch64 kernel accepts and enforces the filter or Landlock: under qemu-user the sandbox is never enforced (below), so the escape tests take their "not enforceable" path |
| `logicproof` (aarch64, release) over the 12 SYNTHETIC determinism projects under qemu-user | this container | 63 output hashes identical to x86-64 (`ALL 633bc3c9…2e23ec`, 5 runs, at base `6bd878f`; the hash changes with each analysis change, so later merges give another value) | — |
| CI job `aarch64-sandbox` on the GitHub-hosted `ubuntu-24.04-arm` runner: `lp-analyzer sandbox-status` must report every layer enforced, then the analyzer, spool and server tests run in `required` mode | GitHub Actions | the real-kernel check ADR-0030 asks for | **not run yet** (no push from this session); result UNVERIFIED until the first run |
| CI `bundle` job on `ubuntu-24.04-arm`: `just bundle`, `fresh-install-test` (server start with the sandbox required, analysis job, record verification) and `backup-restore-test` | GitHub Actions | end-to-end on a real arm64 kernel | not run yet, as above |
| CI `determinism` job on `ubuntu-24.04-arm` (100 runs) and the cross-OS comparison | GitHub Actions | arm64 output hashes equal Linux x86-64 and Windows x86-64 | not run yet |

Conclusion: the local runs are **limited evidence**. ADR-0030 condition 2 (aarch64 part) stays
open until the `aarch64-sandbox` CI job has passed once on a real arm64 kernel; then the
evidence is "GitHub-hosted arm64 VM, Ubuntu 24.04 kernel", which is still not a customer's
arm64 server with a stock RHEL 9 or Debian 12 kernel.

## What qemu-user can and cannot show

qemu-user ("linux-user" mode) runs aarch64 user-space code by translating it and forwarding
its system calls to the **host** kernel; there is no aarch64 kernel. From the QEMU source
(`linux-user/syscall.c`, tags v8.2.2, the version used here, and v11.2.0, read 2026-12-16 at
<https://raw.githubusercontent.com/qemu/qemu/v8.2.2/linux-user/syscall.c> and
<https://raw.githubusercontent.com/qemu/qemu/v11.2.0/linux-user/syscall.c>):

- `prctl(PR_SET_SECCOMP)` and `prctl(PR_GET_SECCOMP)` return `EINVAL`, in a group commented
  "Disable to prevent the target disabling stuff we need".
- There is no case for the `seccomp(2)` system call or for `landlock_create_ruleset`,
  `landlock_add_rule`, `landlock_restrict_self`: unknown system calls end in the default
  branch, which logs "Unsupported syscall" and returns `ENOSYS`.
- `setrlimit`/`prlimit64` for `RLIMIT_AS`, `RLIMIT_DATA` and `RLIMIT_STACK` return success
  **without applying the limit** (the source comment: passing them through would limit QEMU's
  own allocations). Other limits (`RLIMIT_CORE`, `RLIMIT_NOFILE`, `RLIMIT_NPROC`, `RLIMIT_CPU`)
  are passed to the host kernel.
- `prctl(PR_SET_NO_NEW_PRIVS)` is passed through to the host kernel.

Observed in this container (QEMU 8.2.2, host Linux 6.18 x86-64), `lp-analyzer sandbox-status`
built for aarch64:

```
rlimits=enforced  no-new-privs=enforced
landlock-fs=unavailable  landlock-net=unavailable  landlock-scope=unavailable
seccomp=failed ("Error calling `seccomp`: Function not implemented (os error 38)")
kernel "Linux 6.18.44-fc-v2641 aarch64"   -> exit 3 (DEGRADED)
```

Consequences for reading results:

1. A run under qemu-user can never show that the aarch64 seccomp filter or Landlock work: the
   calls never reach a kernel that could enforce them. Even if a filter were installed, a host
   kernel would evaluate it against **x86-64** system calls made by QEMU, and the filter's
   architecture check (aarch64) would not match.
2. The `rlimits=enforced` line is partly false under qemu-user: when `--max-memory-mib` is set,
   `RLIMIT_AS`/`RLIMIT_DATA` report success but limit nothing. Never use a qemu-user run as
   evidence for memory limits.
3. The `kernel` field shows `aarch64` because QEMU reports the emulated machine in `uname`; the
   kernel release is the host's.
4. What qemu-user does show: aarch64 code generation, the aarch64 BPF program as data (the
   interpreter test), and the analysis output (byte-identical hashes).

## Running it locally

```sh
sudo apt-get install qemu-user gcc-aarch64-linux-gnu libc6-dev-arm64-cross   # Ubuntu/Debian
rustup target add --toolchain 1.97.0 aarch64-unknown-linux-gnu
just aarch64-test
```

`tools/aarch64/qemu-ns.sh` registers `qemu-aarch64` in the `binfmt_misc` instance of a new
user namespace, so the host's binfmt configuration is not changed, and tests that start
`lp-analyzer` as a child process work. The binaries are linked statically
(`-C target-feature=+crt-static`) because the tests clear the child's environment, which
removes `QEMU_LD_PREFIX`. The target folder is `/tmp/lp-aarch64-target`: one spool test binds
a Unix socket below `CARGO_TARGET_TMPDIR`, and a long worktree path plus the target triple
exceeded the 108-byte socket path limit (a test-setup limit, not a product issue).

## aarch64 bundles

`just bundle` and `just bundle-el9` build for the **host** architecture. The el9 build image
(`quay.io/rockylinux/rockylinux:9`) is published for `linux/arm64` as well as `linux/amd64`
(registry index read 2026-12-16), so on an arm64 build host `just bundle-build-image` and
`just bundle-el9` produce a glibc-2.34 aarch64 bundle without changes. Cross-building the
bundle on x86-64 is not supported: RHEL 9 has no packaged aarch64 cross glibc for the image,
and the bundle step runs the freshly built `logicproof` to sign the manifest, which needs the
host architecture. The CI `bundle` job builds and tests a (host-glibc) aarch64 bundle on the
arm64 runner; a pilot aarch64 bundle needs `just bundle-el9` on an arm64 machine (UNVERIFIED:
not run).

## GitHub-hosted arm64 runners

<https://docs.github.com/en/actions/reference/runners/github-hosted-runners> (read
2026-12-16) lists the labels `ubuntu-24.04-arm`, `ubuntu-22.04-arm` and `ubuntu-26.04-arm`
(arm64, 4 CPUs for public and 2 CPUs for private repositories) in both the "public
repositories" and the "private repositories" tables; for private repositories they draw from
the account's included minutes and are then billed. Whether the runner kernel has Landlock in
its LSM list is UNVERIFIED; the job prints `/sys/kernel/security/lsm` and fails if any sandbox
layer is not enforced.
