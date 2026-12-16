#!/usr/bin/env bash
# Runs a command with aarch64 ELF binaries executable through qemu-user, without changing the
# host: a new user + mount namespace gets its own binfmt_misc instance (a binfmt_misc mount per
# user namespace works on Linux 6.18, where this was written; the first kernel version that
# allows it is UNVERIFIED) with one qemu-aarch64 entry. Child processes that the
# command starts (e.g. tests that spawn lp-analyzer) run under qemu too.
#
# LIMITED EVIDENCE (docs/security/AARCH64.md): qemu-user runs aarch64 code on the HOST kernel.
# It answers seccomp(2) and the Landlock system calls with ENOSYS and prctl(PR_SET_SECCOMP)
# with EINVAL, and it reports success for RLIMIT_AS/DATA/STACK without applying them. So the
# analyzer sandbox is never enforced here; this checks aarch64 code generation, the aarch64
# seccomp program (BPF interpreter test with aarch64 system-call numbers) and analysis output,
# not the sandbox on a real aarch64 kernel. That is the arm64 CI job's task.
#
# Needs: qemu-user (qemu-aarch64), the aarch64 glibc (libc6-dev-arm64-cross on Ubuntu/Debian),
# unprivileged user namespaces.
#
# Usage: tools/aarch64/qemu-ns.sh <command> [args...]
set -euo pipefail
qemu="$(command -v qemu-aarch64 || true)"
[ -n "$qemu" ] || { echo "qemu-ns.sh: qemu-aarch64 not found (apt install qemu-user)" >&2; exit 2; }
sysroot="${QEMU_LD_PREFIX:-/usr/aarch64-linux-gnu}"
[ -e "$sysroot/lib/ld-linux-aarch64.so.1" ] \
    || { echo "qemu-ns.sh: no aarch64 loader under $sysroot (apt install libc6-dev-arm64-cross)" >&2; exit 2; }

if [ "${LP_QEMU_NS_INNER:-}" != 1 ]; then
    exec unshare --user --map-root-user --mount --propagation private \
        env LP_QEMU_NS_INNER=1 "$0" "$@"
fi

mount -t binfmt_misc binfmt_misc /proc/sys/fs/binfmt_misc
# Magic and mask of the Debian/Ubuntu qemu-aarch64 binfmt entry (ELF64, little-endian,
# e_machine 0xb7); flag F opens the interpreter now, so it works from any mount namespace.
printf '%s' ':qemu-aarch64:M::\x7f\x45\x4c\x46\x02\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x02\x00\xb7\x00:\xff\xff\xff\xff\xff\xff\xff\x00\xff\xff\xff\xff\xff\xff\xff\xff\xfe\xff\xff\xff:'"$qemu"':F' \
    > /proc/sys/fs/binfmt_misc/register
export QEMU_LD_PREFIX="$sysroot"
exec "$@"
