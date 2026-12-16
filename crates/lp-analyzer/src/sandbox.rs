//! In-process operating-system sandbox of the analyzer (ADR-0029 decision 2;
//! `DESIGN_NOTES.md` AZ-09).
//!
//! Applied once, before `job.json` is parsed, to the single thread of `lp-analyzer`:
//!
//! - **Linux:** resource limits (no core dumps, few file descriptors, no new processes,
//!   optional address-space and file-size caps); Landlock (read only below the job folder,
//!   write only into `out.tmp/`, no TCP bind/connect, no abstract UNIX sockets or signals
//!   outside the sandbox); a seccomp **allowlist** (M8 re-check N-01/N-07, ADR-0032): only the
//!   system calls the analysis was measured to need (file reads and writes, non-executable
//!   memory, signals and limits of this process, one rename, exit) are allowed, every other
//!   call — sockets, process creation, `ptrace`, namespaces, mounts, `mkdir`, `fallocate`,
//!   `ioctl`, attribute changes (which Landlock does not control), sessions and process
//!   groups, IPC, and every call a newer kernel adds — fails with `EPERM`; `no_new_privs`.
//!   The `unsafe` system calls stay inside the `landlock`, `seccompiler` and `rlimit` crates.
//! - **Windows** ([`windows`] module, the only module of our crates with `unsafe` blocks,
//!   ADR-0029 decision 2): a Job Object with kill-on-close, one active process, a commit
//!   (memory) limit, a CPU-time limit and UI restrictions; privileges removed from the
//!   process token; the job folder labelled low integrity and the process lowered to low
//!   integrity (it can then write only into low-labelled places). There is no network or read
//!   confinement, so the report is never `enforced` on Windows: `required` refuses and an
//!   operator must choose `best-effort` explicitly. **Not run on Windows yet** (built and
//!   linted for `x86_64-pc-windows-msvc` only).
//! - **Other systems:** nothing is enforced in-process; the report says so.
//!
//! The sandbox never changes what is analysed: it only removes access the analysis does not
//! use. The report ([`SandboxReport`]) goes into `summary.json`, outside every hashed document.

use std::path::Path;

use lp_spool::output::{SANDBOX_SCHEMA, SandboxLayer, SandboxReport};

/// How strictly the sandbox is required.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Refuse the job if a core layer cannot be enforced (the default).
    Required,
    /// Run with whatever the system supports and report the gaps (degraded mode).
    BestEffort,
}

impl Mode {
    /// Parses `required` or `best-effort`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "required" => Some(Self::Required),
            "best-effort" => Some(Self::BestEffort),
            _ => None,
        }
    }

    /// The command-line and report spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Required => "required",
            Self::BestEffort => "best-effort",
        }
    }
}

/// What the sandboxed process may still do.
#[derive(Debug, Clone, Copy)]
pub struct Policy<'a> {
    /// Folder whose files and sub-folders may be read (the job folder), and in which one
    /// folder may be renamed (`out.tmp` to `out`). `None`: nothing may be read (the probe).
    pub job_dir: Option<&'a Path>,
    /// Folder into which new files may be written (`<job>/out.tmp`).
    pub write_dir: Option<&'a Path>,
    /// The objects folder of the project's result cache (`lp-incr`, ADR-0042): files below
    /// it may be read, created, written and renamed (atomic replace), nothing else; no
    /// folder may be created there and seccomp still refuses `unlink`. `None`: no cache.
    pub cache_dir: Option<&'a Path>,
    /// Address-space cap in bytes (`RLIMIT_AS`).
    pub max_address_space: Option<u64>,
    /// Largest file the process may write, in bytes (`RLIMIT_FSIZE`).
    pub max_file_size: Option<u64>,
    /// Memory cap in bytes where the system limits committed memory rather than address
    /// space (Windows Job Object `ProcessMemoryLimit`): the server's `memory_mib`.
    pub max_memory: Option<u64>,
    /// CPU-time cap in seconds (`RLIMIT_CPU`; Windows Job Object user time): the server's
    /// wall-clock timeout, so a process left behind by a stopped server still ends.
    pub max_cpu_secs: Option<u64>,
}

fn layer(name: &str, state: &str, detail: impl Into<String>) -> SandboxLayer {
    SandboxLayer {
        name: name.to_owned(),
        state: state.to_owned(),
        detail: detail.into(),
    }
}

/// Layers whose state decides [`SandboxReport::enforced`] (`partial` counts as enforced).
#[cfg(target_os = "linux")]
const CORE_LAYERS: [&str; 4] = ["rlimits", "no-new-privs", "landlock-fs", "seccomp"];

/// Core layers on Windows. `network` is always `unavailable` in-process, so a Windows
/// report is never `enforced` and `required` mode refuses (operator decision: `best-effort`).
#[cfg(windows)]
const CORE_LAYERS_WINDOWS: [&str; 3] = ["job-object", "integrity", "network"];

fn report(mode: Mode, layers: Vec<SandboxLayer>, core: &[&str]) -> SandboxReport {
    let enforced = !core.is_empty()
        && core.iter().all(|c| {
            layers
                .iter()
                .any(|l| l.name == *c && (l.state == "enforced" || l.state == "partial"))
        });
    SandboxReport {
        schema: SANDBOX_SCHEMA.to_owned(),
        platform: std::env::consts::OS.to_owned(),
        mode: mode.as_str().to_owned(),
        layers,
        enforced,
        kernel: None,
        landlock_abi: None,
    }
}

/// Applies the sandbox to the calling thread (and every thread or process it would start)
/// and reports what is enforced. Never panics; a layer that fails is reported as `failed`.
/// Irreversible: call it once, in the analyzer process only.
pub fn apply(mode: Mode, policy: &Policy<'_>) -> SandboxReport {
    #[cfg(target_os = "linux")]
    {
        // Read before the sandbox is applied (`uname` is not on the seccomp allowlist).
        let kernel = linux::kernel();
        let (layers, abi) = linux::apply(policy);
        let mut r = report(mode, layers, &CORE_LAYERS);
        r.kernel = Some(kernel);
        r.landlock_abi = abi;
        r
    }
    #[cfg(windows)]
    {
        report(mode, windows::apply(policy), &CORE_LAYERS_WINDOWS)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = policy;
        report(
            mode,
            vec![layer(
                "os",
                "not-implemented",
                "no in-process sandbox on this operating system",
            )],
            &[],
        )
    }
}

#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "Job Object and token calls through windows-sys (ADR-0029 decision 2); every \
              block states its contract"
)]
pub mod windows;

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::BTreeMap;

    use landlock::{
        ABI, Access, AccessFs, AccessNet, CompatLevel, Compatible, LandlockStatus, PathBeneath,
        PathFd, RestrictionStatus, Ruleset, RulesetAttr, RulesetCreatedAttr, RulesetStatus, Scope,
    };
    use lp_spool::output::SandboxLayer;
    use rlimit::Resource;
    use seccompiler::{
        BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition, SeccompFilter,
        SeccompRule,
    };

    use super::{Policy, layer};

    /// The Landlock ABI whose access rights are requested (tested on a 6.18 kernel, ABI 7).
    /// Newer rights are never requested implicitly (landlock crate compatibility rule).
    const TARGET_ABI: ABI = ABI::V6;

    /// File descriptors the analyzer may hold: three standard streams, `job.json`, one blob
    /// and one output file at a time, with headroom.
    const MAX_FILES: u64 = 64;

    /// `uname` system name, release and machine (never the host name).
    pub(super) fn kernel() -> String {
        let u = rustix::system::uname();
        format!(
            "{} {} {}",
            u.sysname().to_string_lossy(),
            u.release().to_string_lossy(),
            u.machine().to_string_lossy()
        )
    }

    /// The layers, and the Landlock ABI the kernel offers (when Landlock is available).
    pub(super) fn apply(policy: &Policy<'_>) -> (Vec<SandboxLayer>, Option<u32>) {
        let mut layers = vec![rlimits(policy)];
        let (ll, abi) = landlock(policy);
        layers.extend(ll);
        let (seccomp, nnp_by_seccomp) = seccomp();
        // `no_new_privs` is set by Landlock's restrict_self and by seccompiler before the
        // filter is loaded; either is enough.
        let nnp_index = layers.iter().position(|l| l.name == "no-new-privs");
        if nnp_by_seccomp && let Some(i) = nnp_index {
            layers[i] = layer(
                "no-new-privs",
                "enforced",
                "set-user-id and file capabilities cannot raise privileges",
            );
        }
        layers.push(seccomp);
        (layers, abi)
    }

    fn set(
        resource: Resource,
        name: &str,
        want: u64,
        done: &mut Vec<String>,
    ) -> Result<(), String> {
        // A hard limit can only be lowered: never ask for more than the current one.
        let (_, hard) = rlimit::getrlimit(resource).map_err(|e| format!("{name}: {e}"))?;
        let v = want.min(hard);
        rlimit::setrlimit(resource, v, v).map_err(|e| format!("{name}: {e}"))?;
        done.push(format!("{name}={v}"));
        Ok(())
    }

    fn rlimits(policy: &Policy<'_>) -> SandboxLayer {
        let mut done = Vec::new();
        let mut r = set(Resource::CORE, "core", 0, &mut done)
            .and_then(|()| set(Resource::NOFILE, "nofile", MAX_FILES, &mut done))
            .and_then(|()| set(Resource::NPROC, "nproc", 0, &mut done));
        if let Some(b) = policy.max_address_space {
            r = r.and_then(|()| set(Resource::AS, "as", b, &mut done));
        }
        if let Some(b) = policy.max_file_size {
            r = r.and_then(|()| set(Resource::FSIZE, "fsize", b, &mut done));
        }
        if let Some(s) = policy.max_cpu_secs {
            r = r.and_then(|()| set(Resource::CPU, "cpu", s, &mut done));
        }
        match r {
            Ok(()) => layer("rlimits", "enforced", done.join(" ")),
            Err(e) => layer(
                "rlimits",
                "failed",
                format!("{e} (set: {})", done.join(" ")),
            ),
        }
    }

    fn restrict(policy: &Policy<'_>) -> Result<RestrictionStatus, String> {
        let read = AccessFs::ReadFile | AccessFs::ReadDir;
        // Renaming out.tmp to out inside the job folder: remove + make a directory there.
        let job_rights = read | AccessFs::MakeDir | AccessFs::RemoveDir;
        let write_rights = job_rights | AccessFs::WriteFile | AccessFs::MakeReg;
        // The result cache (ADR-0042): read entries; write a temporary file and rename it onto
        // the entry's name in the same folder (`MakeReg` on the target, `RemoveFile` for the
        // source name and a replaced entry). No `ReadDir`, `MakeDir` or `Truncate`.
        let cache_rights =
            AccessFs::ReadFile | AccessFs::WriteFile | AccessFs::MakeReg | AccessFs::RemoveFile;
        let mut created = Ruleset::default()
            .set_compatibility(CompatLevel::BestEffort)
            .handle_access(AccessFs::from_all(TARGET_ABI))
            .map_err(|e| e.to_string())?
            .handle_access(AccessNet::from_all(TARGET_ABI))
            .map_err(|e| e.to_string())?
            .scope(Scope::from_all(TARGET_ABI))
            .map_err(|e| e.to_string())?
            .create()
            .map_err(|e| e.to_string())?;
        for (dir, rights) in [
            (policy.job_dir, job_rights),
            (policy.write_dir, write_rights),
            (policy.cache_dir, cache_rights),
        ] {
            if let Some(d) = dir {
                let fd = PathFd::new(d).map_err(|e| e.to_string())?;
                created = created
                    .add_rule(PathBeneath::new(fd, rights))
                    .map_err(|e| e.to_string())?;
            }
        }
        created.restrict_self().map_err(|e| e.to_string())
    }

    fn landlock(policy: &Policy<'_>) -> (Vec<SandboxLayer>, Option<u32>) {
        let status = match restrict(policy) {
            Ok(s) => s,
            Err(e) => {
                return (
                    vec![
                        layer("no-new-privs", "failed", "not set by Landlock"),
                        layer("landlock-fs", "failed", e.clone()),
                        layer("landlock-net", "failed", e.clone()),
                        layer("landlock-scope", "failed", e),
                    ],
                    None,
                );
            }
        };
        // The kernel's own ABI (newer than the crate knows, or the one used).
        let kernel_abi = match status.landlock {
            LandlockStatus::Available {
                effective_abi,
                kernel_abi,
            } => u32::try_from(kernel_abi.unwrap_or(effective_abi as i32)).ok(),
            LandlockStatus::NotEnabled | LandlockStatus::NotImplemented => None,
        };
        let nnp = if status.no_new_privs {
            layer(
                "no-new-privs",
                "enforced",
                "set-user-id and file capabilities cannot raise privileges",
            )
        } else {
            layer("no-new-privs", "unavailable", "not set by Landlock")
        };
        let (abi, why) = match status.landlock {
            LandlockStatus::Available { effective_abi, .. } => (effective_abi, String::new()),
            LandlockStatus::NotEnabled => (
                ABI::Unsupported,
                "Landlock is built into the kernel but not enabled (boot parameter lsm=)".into(),
            ),
            LandlockStatus::NotImplemented => (
                ABI::Unsupported,
                "the kernel has no Landlock (Linux 5.13 or later with CONFIG_SECURITY_LANDLOCK)"
                    .into(),
            ),
        };
        if status.ruleset == RulesetStatus::NotEnforced || abi == ABI::Unsupported {
            let why = if why.is_empty() {
                "Landlock ruleset not enforced".to_owned()
            } else {
                why
            };
            return (
                vec![
                    nnp,
                    layer("landlock-fs", "unavailable", why.clone()),
                    layer("landlock-net", "unavailable", why.clone()),
                    layer("landlock-scope", "unavailable", why),
                ],
                kernel_abi,
            );
        }
        let mut v = vec![nnp];
        v.extend(abi_layers(
            abi,
            policy.job_dir.is_none(),
            policy.cache_dir.is_some(),
        ));
        (v, kernel_abi)
    }

    fn abi_layers(abi: ABI, probe: bool, cache: bool) -> [SandboxLayer; 3] {
        let abi_n = abi as i32;
        let fs_detail = if probe {
            "reads and writes no file (status probe), executes nothing"
        } else if cache {
            "reads only below the job folder, writes only into out.tmp and the project's \
             result cache folder, executes nothing"
        } else {
            "reads only below the job folder, writes only into out.tmp, executes nothing"
        };
        let mut fs = if abi >= ABI::V3 {
            layer(
                "landlock-fs",
                "enforced",
                format!("{fs_detail} (Landlock ABI {abi_n})"),
            )
        } else {
            layer(
                "landlock-fs",
                "partial",
                format!(
                    "{fs_detail} (Landlock ABI {abi_n}: truncate(2) is not controlled by \
                     Landlock below ABI 3 and is refused by seccomp instead)"
                ),
            )
        };
        // Check it: listing the root folder must be refused.
        if std::fs::read_dir("/").is_ok() {
            fs = layer(
                "landlock-fs",
                "failed",
                "the root folder can still be listed after restrict_self",
            );
        }
        let net = if abi >= ABI::V4 {
            layer("landlock-net", "enforced", "no TCP bind or connect")
        } else {
            layer(
                "landlock-net",
                "unavailable",
                format!("Landlock ABI {abi_n} has no network rules (ABI 4, Linux 6.7)"),
            )
        };
        let scope = if abi >= ABI::V6 {
            layer(
                "landlock-scope",
                "enforced",
                "no abstract UNIX sockets or signals outside the sandbox",
            )
        } else {
            layer(
                "landlock-scope",
                "unavailable",
                format!("Landlock ABI {abi_n} has no scopes (ABI 6, Linux 6.12)"),
            )
        };
        [fs, net, scope]
    }

    /// `PROT_EXEC`: no new executable memory after the sandbox is applied.
    const PROT_EXEC: u64 = 0x4;

    /// `fcntl` commands the standard library may use on its own descriptors: `F_GETFD`,
    /// `F_SETFD`, `F_GETFL`. Every other command (`F_SETOWN*`, leases, locks, pipes) is
    /// refused.
    const FCNTL_ALLOWED: [u64; 3] = [1, 2, 3];

    fn cond(arg: u8, op: SeccompCmpOp, value: u64) -> Result<SeccompCondition, String> {
        SeccompCondition::new(arg, SeccompCmpArgLen::Dword, op, value).map_err(|e| e.to_string())
    }

    fn rule(conds: Vec<SeccompCondition>) -> Result<SeccompRule, String> {
        SeccompRule::new(conds).map_err(|e| e.to_string())
    }

    /// Rules "argument `arg` is one of `values`".
    fn one_of(arg: u8, values: &[u64]) -> Result<Vec<SeccompRule>, String> {
        values
            .iter()
            .map(|x| rule(vec![cond(arg, SeccompCmpOp::Eq, *x)?]))
            .collect()
    }

    /// The **allowlist** (M8 re-check N-01, N-07; ADR-0032): the only system calls the
    /// analyzer may make once the sandbox is applied, with argument rules where a call is
    /// allowed only for some arguments (a call matching any rule of its entry is allowed; an
    /// empty rule list allows every argument). Everything else — including every call a newer
    /// kernel adds, `file_getattr`/`file_setattr`, `setsid`, `setpgid`, `fallocate`, `mkdir`,
    /// sockets, `ioctl`, process creation — fails with `EPERM`.
    ///
    /// Measured with `strace -f` on the sandboxed analyzer over the repository fixtures, the
    /// lp-eval corpora (open set) and the public-sample flows; the error paths (panic message,
    /// `abort`, stack-overflow handler, allocation failure) are added by reading the standard
    /// library and glibc. `own` is the analyzer's process id (single-threaded: its thread id).
    pub(super) fn allowed(own: u64) -> Result<Vec<(i64, Vec<SeccompRule>)>, String> {
        let any = Vec::new;
        let me = || one_of(0, &[own]);
        let me_or_zero = || one_of(0, &[0, own]);
        let no_exec = || -> Result<Vec<SeccompRule>, String> {
            Ok(vec![rule(vec![cond(
                2,
                SeccompCmpOp::MaskedEq(PROT_EXEC),
                0,
            )?])?])
        };
        #[cfg_attr(
            not(target_arch = "x86_64"),
            allow(unused_mut, reason = "only x86-64 adds its legacy system calls below")
        )]
        let mut v = vec![
            // Reading the job and writing out.tmp/ (Landlock decides which files).
            (libc::SYS_read, any()),
            (libc::SYS_readv, any()),
            (libc::SYS_pread64, any()),
            (libc::SYS_write, any()),
            (libc::SYS_writev, any()),
            (libc::SYS_openat, any()),
            (libc::SYS_close, any()),
            (libc::SYS_lseek, any()),
            (libc::SYS_fstat, any()),
            (libc::SYS_newfstatat, any()),
            (libc::SYS_statx, any()),
            (libc::SYS_fsync, any()),
            (libc::SYS_fdatasync, any()),
            (libc::SYS_fcntl, one_of(1, &FCNTL_ALLOWED)?),
            // out.tmp -> out (one rename; no exchange or whiteout flags).
            (libc::SYS_renameat, any()),
            (libc::SYS_renameat2, one_of(4, &[0])?),
            // Memory: no executable mappings.
            (libc::SYS_brk, any()),
            (libc::SYS_mmap, no_exec()?),
            (libc::SYS_mprotect, no_exec()?),
            (libc::SYS_munmap, any()),
            (libc::SYS_mremap, any()),
            (libc::SYS_madvise, any()),
            // Signals of this process only (panic = abort, the stack-overflow handler).
            (libc::SYS_rt_sigaction, any()),
            (libc::SYS_rt_sigprocmask, any()),
            (libc::SYS_rt_sigreturn, any()),
            (libc::SYS_sigaltstack, any()),
            (libc::SYS_restart_syscall, any()),
            (libc::SYS_getpid, any()),
            (libc::SYS_gettid, any()),
            (libc::SYS_kill, me()?),
            (libc::SYS_tkill, me()?),
            (libc::SYS_tgkill, me()?),
            // Its own limits and CPU set only (F-01: never another process's).
            (libc::SYS_prlimit64, me_or_zero()?),
            (libc::SYS_sched_getaffinity, me_or_zero()?),
            // Locks of the standard library, hash seeds, the end.
            (libc::SYS_futex, any()),
            (libc::SYS_sched_yield, any()),
            (libc::SYS_getrandom, any()),
            (libc::SYS_exit, any()),
            (libc::SYS_exit_group, any()),
        ];
        // The older names glibc still uses on x86-64 (`rename` for `std::fs::rename`).
        #[cfg(target_arch = "x86_64")]
        v.extend([
            (libc::SYS_rename, any()),
            (libc::SYS_stat, any()),
            (libc::SYS_lstat, any()),
        ]);
        Ok(v)
    }

    /// The seccomp program: the allowlist, `EPERM` for every other call of this architecture,
    /// and seccompiler's architecture check (another architecture's calls kill the process).
    /// On x86-64 the x32 calls (number | `0x4000_0000`) are never in the list, so they get
    /// `EPERM` too.
    pub(super) fn filter_for(own: u64) -> Result<BpfProgram, String> {
        let rules: BTreeMap<i64, Vec<SeccompRule>> = allowed(own)?.into_iter().collect();
        #[cfg(target_arch = "x86_64")]
        let arch = seccompiler::TargetArch::x86_64;
        #[cfg(target_arch = "aarch64")]
        let arch = seccompiler::TargetArch::aarch64;
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        return Err("no seccomp filter for this CPU architecture".to_owned());
        #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
        {
            let f = SeccompFilter::new(
                rules,
                SeccompAction::Errno(u32::try_from(libc::EPERM).unwrap_or(1)),
                SeccompAction::Allow,
                arch,
            )
            .map_err(|e| e.to_string())?;
            BpfProgram::try_from(f).map_err(|e| e.to_string())
        }
    }

    pub(super) fn filter() -> Result<BpfProgram, String> {
        filter_for(u64::from(std::process::id()))
    }

    /// Loads the filter; answers the layer and whether `no_new_privs` is now set.
    fn seccomp() -> (SandboxLayer, bool) {
        match filter().and_then(|p| seccompiler::apply_filter(&p).map_err(|e| e.to_string())) {
            Ok(()) => (
                layer(
                    "seccomp",
                    "enforced",
                    "allowlist: file reads and writes, memory (no executable mappings), \
                     signals and limits of this process only, rename, exit; EPERM for every \
                     other system call (sockets, exec, fork/clone, ptrace, namespaces, mounts, \
                     mkdir, fallocate, ioctl, attribute changes, sessions and process groups, \
                     IPC, and calls added by newer kernels)",
                ),
                true,
            ),
            Err(e) => (layer("seccomp", "failed", e), false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_round_trip() {
        for m in [Mode::Required, Mode::BestEffort] {
            assert_eq!(Mode::parse(m.as_str()), Some(m));
        }
        assert_eq!(Mode::parse("off"), None);
    }

    #[test]
    fn enforced_needs_every_core_layer() {
        let core = ["a", "b"];
        let ok = report(
            Mode::Required,
            vec![layer("a", "enforced", ""), layer("b", "partial", "")],
            &core,
        );
        assert!(ok.enforced);
        assert!(ok.gaps().is_empty());
        let bad = report(
            Mode::Required,
            vec![layer("a", "enforced", ""), layer("b", "unavailable", "why")],
            &core,
        );
        assert!(!bad.enforced);
        assert_eq!(bad.gaps(), ["b: why"]);
        assert!(bad.one_line().starts_with("DEGRADED (required mode"));
        let missing = report(Mode::BestEffort, vec![layer("a", "enforced", "")], &core);
        assert!(!missing.enforced);
        // A platform without core layers (Windows today) is never "enforced".
        assert!(!report(Mode::BestEffort, vec![], &[]).enforced);
    }

    /// A classic-BPF interpreter for the subset seccompiler emits (absolute 32-bit loads,
    /// `and`, `ja`/`jeq`/`jgt`/`jge`/`jset` with constants, `ret`): runs the real filter on a
    /// synthetic `seccomp_data`, so the test needs no system call of its own (this crate
    /// forbids `unsafe`).
    #[cfg(target_os = "linux")]
    fn run_bpf(prog: &[seccompiler::sock_filter], arch: u32, nr: i64, args: [u64; 6]) -> u32 {
        let word = |off: u32| -> u32 {
            match off {
                0 => u32::try_from(nr & 0xffff_ffff).unwrap(),
                4 => arch,
                16..=63 => {
                    let i = usize::try_from((off - 16) / 8).unwrap();
                    let a = args[i];
                    if (off - 16).is_multiple_of(8) {
                        u32::try_from(a & 0xffff_ffff).unwrap()
                    } else {
                        u32::try_from(a >> 32).unwrap()
                    }
                }
                _ => 0,
            }
        };
        let (mut pc, mut acc) = (0_usize, 0_u32);
        loop {
            let i = &prog[pc];
            let k = i.k;
            match i.code {
                0x20 => acc = word(k), // ld w abs
                0x54 => acc &= k,      // alu and k
                0x06 => return k,      // ret k
                0x05 => {
                    pc += usize::try_from(k).unwrap(); // ja
                }
                code if code & 0x07 == 0x05 => {
                    let taken = match code & 0xf0 {
                        0x10 => acc == k,
                        0x20 => acc > k,
                        0x30 => acc >= k,
                        0x40 => acc & k != 0,
                        other => panic!("unexpected jump {other:#x}"),
                    };
                    pc += usize::from(if taken { i.jt } else { i.jf });
                }
                other => panic!("unexpected BPF opcode {other:#x}"),
            }
            pc += 1;
        }
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    const AUDIT_ARCH: u32 = 0xC000_003E;
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    const AUDIT_ARCH: u32 = 0xC000_00B7;

    /// M8 review F-01 and re-check N-01, N-02, N-03, N-07: the allowlist filter, evaluated
    /// on the calls each finding used, refuses them with `EPERM`, and still allows what the
    /// analyzer needs (with the argument rules).
    #[cfg(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "one table of calls per finding, read top to bottom"
    )]
    fn the_allowlist_refuses_every_finding_and_keeps_the_analysis() {
        const OWN: u64 = 4242;
        const ALLOW: u32 = 0x7fff_0000;
        let eperm = 0x0005_0000 | u32::try_from(libc::EPERM).unwrap();
        let prog = linux::filter_for(OWN).unwrap();
        let run = |nr: i64, args: [u64; 6]| run_bpf(&prog, AUDIT_ARCH, nr, args);
        let none = [0_u64; 6];
        // Refused outright (any arguments).
        #[cfg_attr(
            not(target_arch = "x86_64"),
            allow(unused_mut, reason = "only x86-64 adds its legacy system calls below")
        )]
        let mut refused = vec![
            libc::SYS_fchmod,
            libc::SYS_fchmodat,
            libc::SYS_fchownat,
            libc::SYS_setxattr,
            libc::SYS_fsetxattr,
            libc::SYS_removexattr,
            libc::SYS_utimensat,
            libc::SYS_setpriority,
            libc::SYS_sched_setaffinity,
            libc::SYS_ioprio_set,
            libc::SYS_shmget,
            libc::SYS_msgget,
            libc::SYS_semget,
            libc::SYS_mq_open,
            libc::SYS_migrate_pages,
            libc::SYS_move_pages,
            libc::SYS_ptrace,
            libc::SYS_process_vm_writev,
            libc::SYS_pidfd_open,
            libc::SYS_pidfd_send_signal,
            libc::SYS_readlinkat,
            libc::SYS_socket,
            libc::SYS_execve,
            libc::SYS_execveat,
            libc::SYS_clone,
            libc::SYS_clone3,
            libc::SYS_unshare,
            libc::SYS_io_uring_setup,
            libc::SYS_bpf,
            libc::SYS_keyctl,
            libc::SYS_userfaultfd,
            libc::SYS_perf_event_open,
            libc::SYS_personality,
            libc::SYS_ioctl,
            libc::SYS_truncate,
            libc::SYS_ftruncate,
            libc::SYS_unlinkat,
            libc::SYS_symlinkat,
            libc::SYS_linkat,
            libc::SYS_mknodat,
            libc::SYS_rt_sigqueueinfo,
            libc::SYS_openat2,
            // N-02: fallocate (KEEP_SIZE bypassed RLIMIT_FSIZE and the output cap).
            libc::SYS_fallocate,
            // N-03: no folders (deep chains in the job folder).
            libc::SYS_mkdirat,
            // N-07: no leaving the process group or session.
            libc::SYS_setsid,
            libc::SYS_setpgid,
            // N-01: file_getattr / file_setattr (Linux 6.17), and numbers of future kernels.
            468,
            469,
            470,
            500,
            1000,
        ];
        #[cfg(target_arch = "x86_64")]
        refused.extend([
            libc::SYS_mkdir,
            libc::SYS_fork,
            libc::SYS_chmod,
            libc::SYS_readlink,
        ]);
        for nr in refused {
            assert_eq!(run(nr, none), eperm, "syscall {nr} not refused");
        }
        // Allowed, with arguments.
        for nr in [
            libc::SYS_read,
            libc::SYS_write,
            libc::SYS_openat,
            libc::SYS_close,
            libc::SYS_statx,
            libc::SYS_fsync,
            libc::SYS_brk,
            libc::SYS_munmap,
            libc::SYS_exit_group,
            libc::SYS_rt_sigreturn,
        ] {
            assert_eq!(run(nr, none), ALLOW, "syscall {nr} refused");
        }
        // Memory: read/write mappings yes, executable no.
        assert_eq!(run(libc::SYS_mmap, [0, 4096, 3, 0x22, 0, 0]), ALLOW);
        assert_eq!(run(libc::SYS_mmap, [0, 4096, 7, 0x22, 0, 0]), eperm);
        assert_eq!(run(libc::SYS_mprotect, [0, 4096, 5, 0, 0, 0]), eperm);
        // Signals and limits: only this process (F-01: kill/prlimit of the server).
        assert_eq!(run(libc::SYS_tgkill, [OWN, OWN, 6, 0, 0, 0]), ALLOW);
        assert_eq!(run(libc::SYS_tgkill, [OWN + 1, OWN + 1, 9, 0, 0, 0]), eperm);
        assert_eq!(run(libc::SYS_kill, [1, 9, 0, 0, 0, 0]), eperm);
        assert_eq!(
            run(libc::SYS_kill, [u64::from(u32::MAX), 9, 0, 0, 0, 0]),
            eperm
        );
        assert_eq!(run(libc::SYS_prlimit64, [0, 1, 0, 0, 0, 0]), ALLOW);
        assert_eq!(run(libc::SYS_prlimit64, [OWN, 1, 0, 0, 0, 0]), ALLOW);
        assert_eq!(run(libc::SYS_prlimit64, [OWN - 1, 1, 0, 0, 0, 0]), eperm);
        // fcntl: descriptor flags only (F_SETOWN = 8, F_SETOWN_EX = 15 refused).
        assert_eq!(run(libc::SYS_fcntl, [3, 1, 0, 0, 0, 0]), ALLOW);
        assert_eq!(run(libc::SYS_fcntl, [3, 8, 0, 0, 0, 0]), eperm);
        assert_eq!(run(libc::SYS_fcntl, [3, 15, 0, 0, 0, 0]), eperm);
        // rename only without flags (no RENAME_EXCHANGE / RENAME_WHITEOUT).
        assert_eq!(run(libc::SYS_renameat2, [0, 0, 0, 0, 0, 0]), ALLOW);
        assert_eq!(run(libc::SYS_renameat2, [0, 0, 0, 0, 2, 0]), eperm);
        // x32 numbers on x86-64 are never allowed.
        #[cfg(target_arch = "x86_64")]
        {
            assert_eq!(run(0x4000_0000 | libc::SYS_read, none), eperm);
            assert_eq!(run(0x4000_0000 | libc::SYS_fallocate, none), eperm);
        }
        // Another architecture's calls kill the process (seccompiler's arch check).
        assert_eq!(
            run_bpf(&prog, 0x4000_0003, libc::SYS_read, none),
            0x8000_0000
        );
    }
}
