//! In-process operating-system sandbox of the analyzer (ADR-0029 decision 2;
//! `DESIGN_NOTES.md` AZ-09).
//!
//! Applied once, before `job.json` is parsed, to the single thread of `lp-analyzer`:
//!
//! - **Linux:** resource limits (no core dumps, few file descriptors, no new processes,
//!   optional address-space and file-size caps); Landlock (read only below the job folder,
//!   write only into `out.tmp/`, no TCP bind/connect, no abstract UNIX sockets or signals
//!   outside the sandbox); a seccomp filter that refuses socket, process-creation, `ptrace`,
//!   namespace, mount, module, BPF, keyring and `io_uring` system calls and signals to other
//!   processes; `no_new_privs`. The `unsafe` system calls stay inside the `landlock`,
//!   `seccompiler` and `rlimit` crates; this crate keeps `#![forbid(unsafe_code)]`.
//! - **Windows and other systems:** nothing is enforced in-process yet (AZ-09: Job Objects
//!   through `windows-sys` need `unsafe` in our code); the report says so.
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
    /// Address-space cap in bytes (`RLIMIT_AS`).
    pub max_address_space: Option<u64>,
    /// Largest file the process may write, in bytes (`RLIMIT_FSIZE`).
    pub max_file_size: Option<u64>,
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
    }
}

/// Applies the sandbox to the calling thread (and every thread or process it would start)
/// and reports what is enforced. Never panics; a layer that fails is reported as `failed`.
/// Irreversible: call it once, in the analyzer process only.
pub fn apply(mode: Mode, policy: &Policy<'_>) -> SandboxReport {
    #[cfg(target_os = "linux")]
    {
        report(mode, linux::apply(policy), &CORE_LAYERS)
    }
    #[cfg(windows)]
    {
        let _ = policy;
        report(
            mode,
            vec![layer(
                "job-object",
                "not-implemented",
                "Windows Job Object limits need unsafe calls in our code (windows-sys); not \
                 enforced in-process (DESIGN_NOTES AZ-09). The server's timeout, output cap and \
                 process boundary still apply.",
            )],
            &[],
        )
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

    pub(super) fn apply(policy: &Policy<'_>) -> Vec<SandboxLayer> {
        let mut layers = vec![rlimits(policy)];
        layers.extend(landlock(policy));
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
        layers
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

    fn landlock(policy: &Policy<'_>) -> Vec<SandboxLayer> {
        let status = match restrict(policy) {
            Ok(s) => s,
            Err(e) => {
                return vec![
                    layer("no-new-privs", "failed", "not set by Landlock"),
                    layer("landlock-fs", "failed", e.clone()),
                    layer("landlock-net", "failed", e.clone()),
                    layer("landlock-scope", "failed", e),
                ];
            }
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
            return vec![
                nnp,
                layer("landlock-fs", "unavailable", why.clone()),
                layer("landlock-net", "unavailable", why.clone()),
                layer("landlock-scope", "unavailable", why),
            ];
        }
        let mut v = vec![nnp];
        v.extend(abi_layers(abi, policy.job_dir.is_none()));
        v
    }

    fn abi_layers(abi: ABI, probe: bool) -> [SandboxLayer; 3] {
        let abi_n = abi as i32;
        let fs_detail = if probe {
            "reads and writes no file (status probe), executes nothing"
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

    /// x32 system calls on x86-64 have this bit set; a denylist must cover them too.
    #[cfg(target_arch = "x86_64")]
    const X32: i64 = 0x4000_0000;

    /// x32-only numbers of denied calls (`asm/unistd_x32.h`: `__X32_SYSCALL_BIT + n`).
    #[cfg(target_arch = "x86_64")]
    const X32_ONLY: [i64; 13] = [
        517, 518, 519, 520, 521, 528, 537, 538, 539, 540, 541, 542, 545,
    ];

    /// x32-only numbers of `rt_sigqueueinfo` and `rt_tgsigqueueinfo`.
    #[cfg(target_arch = "x86_64")]
    const X32_SIGNAL_ONLY: [i64; 2] = [524, 536];

    /// System calls refused outright with `EPERM`.
    fn denied() -> Vec<i64> {
        let v = vec![
            // Network: no sockets of any family.
            libc::SYS_socket,
            libc::SYS_socketpair,
            libc::SYS_connect,
            libc::SYS_bind,
            libc::SYS_listen,
            libc::SYS_accept,
            libc::SYS_accept4,
            libc::SYS_sendto,
            libc::SYS_sendmsg,
            libc::SYS_sendmmsg,
            libc::SYS_recvfrom,
            libc::SYS_recvmsg,
            libc::SYS_recvmmsg,
            libc::SYS_setsockopt,
            libc::SYS_getsockopt,
            libc::SYS_getsockname,
            libc::SYS_getpeername,
            libc::SYS_shutdown,
            // No new programs, processes or threads; no access to other processes.
            libc::SYS_execve,
            libc::SYS_execveat,
            libc::SYS_clone,
            libc::SYS_clone3,
            libc::SYS_ptrace,
            libc::SYS_process_vm_readv,
            libc::SYS_process_vm_writev,
            libc::SYS_pidfd_open,
            libc::SYS_pidfd_getfd,
            libc::SYS_pidfd_send_signal,
            libc::SYS_kcmp,
            // Namespaces, mounts, file handles.
            libc::SYS_unshare,
            libc::SYS_setns,
            libc::SYS_mount,
            libc::SYS_umount2,
            libc::SYS_pivot_root,
            libc::SYS_chroot,
            libc::SYS_open_tree,
            libc::SYS_move_mount,
            libc::SYS_fsopen,
            libc::SYS_fsconfig,
            libc::SYS_fsmount,
            libc::SYS_fspick,
            libc::SYS_mount_setattr,
            libc::SYS_name_to_handle_at,
            libc::SYS_open_by_handle_at,
            libc::SYS_mknodat,
            libc::SYS_truncate,
            // Kernel interfaces the analysis never needs.
            libc::SYS_bpf,
            libc::SYS_perf_event_open,
            libc::SYS_userfaultfd,
            libc::SYS_io_uring_setup,
            libc::SYS_io_uring_enter,
            libc::SYS_io_uring_register,
            libc::SYS_keyctl,
            libc::SYS_add_key,
            libc::SYS_request_key,
            libc::SYS_init_module,
            libc::SYS_finit_module,
            libc::SYS_delete_module,
            libc::SYS_kexec_load,
            libc::SYS_kexec_file_load,
            libc::SYS_personality,
            libc::SYS_acct,
            libc::SYS_swapon,
            libc::SYS_swapoff,
            libc::SYS_reboot,
            libc::SYS_sethostname,
            libc::SYS_setdomainname,
            libc::SYS_settimeofday,
            libc::SYS_clock_settime,
            libc::SYS_clock_adjtime,
            libc::SYS_adjtimex,
            libc::SYS_syslog,
            libc::SYS_quotactl,
        ];
        #[cfg(target_arch = "x86_64")]
        let v = [
            libc::SYS_fork,
            libc::SYS_vfork,
            libc::SYS_mknod,
            libc::SYS_iopl,
            libc::SYS_ioperm,
            libc::SYS_modify_ldt,
            libc::SYS_uselib,
        ]
        .into_iter()
        .chain(v)
        .collect();
        v
    }

    /// Signal calls whose first argument is a process (or thread group) id: allowed only for
    /// the analyzer itself (a single-threaded process: thread id = process id), so `abort()`
    /// still works but no other process can be signalled.
    fn signal_calls() -> Vec<i64> {
        vec![
            libc::SYS_kill,
            libc::SYS_tkill,
            libc::SYS_tgkill,
            libc::SYS_rt_sigqueueinfo,
            libc::SYS_rt_tgsigqueueinfo,
        ]
    }

    fn filter() -> Result<BpfProgram, String> {
        let own = u64::from(std::process::id());
        let not_me = || -> Result<Vec<SeccompRule>, String> {
            let c = SeccompCondition::new(0, SeccompCmpArgLen::Dword, SeccompCmpOp::Ne, own)
                .map_err(|e| e.to_string())?;
            Ok(vec![SeccompRule::new(vec![c]).map_err(|e| e.to_string())?])
        };
        let mut rules: BTreeMap<i64, Vec<SeccompRule>> = BTreeMap::new();
        for nr in denied() {
            rules.insert(nr, Vec::new());
        }
        for nr in signal_calls() {
            rules.insert(nr, not_me()?);
        }
        #[cfg(target_arch = "x86_64")]
        {
            for nr in denied().into_iter().chain(X32_ONLY) {
                rules.insert(X32 | nr, Vec::new());
            }
            for nr in signal_calls().into_iter().chain(X32_SIGNAL_ONLY) {
                rules.insert(X32 | nr, not_me()?);
            }
        }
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
                SeccompAction::Allow,
                SeccompAction::Errno(u32::try_from(libc::EPERM).unwrap_or(1)),
                arch,
            )
            .map_err(|e| e.to_string())?;
            BpfProgram::try_from(f).map_err(|e| e.to_string())
        }
    }

    /// Loads the filter; answers the layer and whether `no_new_privs` is now set.
    fn seccomp() -> (SandboxLayer, bool) {
        match filter().and_then(|p| seccompiler::apply_filter(&p).map_err(|e| e.to_string())) {
            Ok(()) => (
                layer(
                    "seccomp",
                    "enforced",
                    "EPERM for sockets, exec, fork/clone, ptrace, namespaces, mounts, modules, \
                     BPF, io_uring, keyrings and signals to other processes",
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
}
