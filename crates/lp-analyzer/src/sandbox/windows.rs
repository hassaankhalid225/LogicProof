//! The analyzer sandbox on Windows (ADR-0029 decision 2; pre-pilot hardening,
//! `docs/security/M8_SECURITY_REVIEW.md` §10). The only module of our crates with `unsafe`
//! blocks: every one calls `windows-sys` and states the contract it relies on.
//!
//! Applied by the analyzer to itself, before `job.json` is read (as on Linux: nothing
//! untrusted has been parsed yet), in this order:
//!
//! 1. **`job-object`**: a new Job Object with `KILL_ON_JOB_CLOSE`, `ACTIVE_PROCESS` = 1 (no
//!    child process can start), `PROCESS_MEMORY` (committed memory, the server's
//!    `memory_mib`), `PROCESS_TIME` (user CPU time, the server's timeout),
//!    `DIE_ON_UNHANDLED_EXCEPTION` (no error dialog) and every basic UI restriction (no
//!    desktop switch, clipboard, global atoms, foreign USER handles, display or system
//!    settings, log-off). The process assigns itself and never closes the handle: when it ends,
//!    the job closes and kills anything left in it.
//! 2. **`privileges`**: every privilege is removed from the process token
//!    (`SE_PRIVILEGE_REMOVED`, irreversible) except `SeChangeNotifyPrivilege` (bypass
//!    traverse checking, needed to reach the job folder).
//! 3. **`integrity`**: the job folder and `out.tmp` get a low mandatory label (`NW`, inherited
//!    by new children), then the process token is lowered to low integrity. Windows then
//!    refuses every write ("no write up") to objects labelled medium or higher: the server's
//!    data folder, keys, the audit log, the user profile. Reading is **not** confined (low
//!    integrity may read medium objects), and low-labelled places elsewhere (for example
//!    `%LOCALAPPDATA%Low`) stay writable: `partial`.
//! 4. **`network`**: `unavailable`. Without an `AppContainer` (a separate process creation with
//!    capabilities) or a firewall rule, a Windows process cannot drop its own network access.
//!
//! **Not done, and why:** server-side assignment of a process created suspended (the server
//! would need `windows-sys` too, which ADR-0029 does not allow; the self-assignment above
//! happens before any input is read); a restricted token (a token can only be restricted for
//! a new process, and thread impersonation of a restricted token can be reverted by the same
//! code); `AppContainer`.
//!
//! **Untested at run time**: built and linted for `x86_64-pc-windows-msvc` only; no Windows
//! machine has run it.

use std::ffi::{OsStr, c_void};
use std::os::windows::ffi::OsStrExt as _;
use std::path::Path;
use std::ptr::{null, null_mut};

use lp_spool::output::SandboxLayer;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_NOT_ALL_ASSIGNED, GetLastError, HANDLE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, ConvertStringSidToSidW, SDDL_REVISION_1,
    SE_FILE_OBJECT, SetNamedSecurityInfoW,
};
use windows_sys::Win32::Security::{
    ACL, AdjustTokenPrivileges, GetLengthSid, GetSecurityDescriptorSacl, GetTokenInformation,
    LABEL_SECURITY_INFORMATION, LUID_AND_ATTRIBUTES, PSECURITY_DESCRIPTOR, PSID,
    SE_PRIVILEGE_ENABLED, SE_PRIVILEGE_REMOVED, SID_AND_ATTRIBUTES, SetTokenInformation,
    TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_PRIVILEGES, TOKEN_MANDATORY_LABEL, TOKEN_PRIVILEGES,
    TOKEN_QUERY, TokenIntegrityLevel, TokenPrivileges,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
    JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOB_OBJECT_LIMIT_PROCESS_TIME, JOB_OBJECT_UILIMIT_DESKTOP,
    JOB_OBJECT_UILIMIT_DISPLAYSETTINGS, JOB_OBJECT_UILIMIT_EXITWINDOWS,
    JOB_OBJECT_UILIMIT_GLOBALATOMS, JOB_OBJECT_UILIMIT_HANDLES, JOB_OBJECT_UILIMIT_READCLIPBOARD,
    JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS, JOB_OBJECT_UILIMIT_WRITECLIPBOARD,
    JOBOBJECT_BASIC_UI_RESTRICTIONS, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectBasicUIRestrictions, JobObjectExtendedLimitInformation, SetInformationJobObject,
};
use windows_sys::Win32::System::SystemServices::SE_GROUP_INTEGRITY;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use super::{Policy, layer};

/// SDDL of a SACL with one mandatory label: low integrity (`LW`), no write up (`NW`),
/// inherited by files (`OI`) and folders (`CI`) created below.
const LOW_LABEL_SDDL: &str = "S:(ML;OICI;NW;;;LW)";

/// The low mandatory level SID.
const LOW_INTEGRITY_SID: &str = "S-1-16-4096";

/// The well-known LUID of `SeChangeNotifyPrivilege` (bypass traverse checking).
const SE_CHANGE_NOTIFY_LUID: u32 = 23;

/// 100-nanosecond units per second (Job Object time limits).
const TICKS_PER_SEC: u64 = 10_000_000;

pub(super) fn apply(policy: &Policy<'_>) -> Vec<SandboxLayer> {
    let job = match job_object(policy.max_memory, policy.max_cpu_secs) {
        Ok(d) => layer("job-object", "enforced", d),
        Err(e) => layer("job-object", "failed", e),
    };
    let privileges = match remove_privileges() {
        Ok(n) => layer(
            "privileges",
            "enforced",
            format!("{n} privileges removed from the process token (SeChangeNotifyPrivilege kept)"),
        ),
        Err(e) => layer("privileges", "failed", e),
    };
    let integrity = match low_integrity(policy) {
        Ok(()) => layer(
            "integrity",
            "partial",
            if policy.job_dir.is_some() {
                "low integrity: writes only to low-labelled objects (the job folder); reads \
                 are not confined"
            } else {
                "low integrity (status probe): writes only to low-labelled objects; reads are \
                 not confined"
            },
        ),
        Err(e) => layer("integrity", "failed", e),
    };
    vec![
        job,
        privileges,
        integrity,
        layer(
            "network",
            "unavailable",
            "no in-process network restriction on Windows (needs an AppContainer or a \
             firewall rule for lp-analyzer.exe); the analyzer contains no network code",
        ),
    ]
}

fn last_error(what: &str) -> String {
    // SAFETY: `GetLastError` has no preconditions; it reads this thread's last-error value.
    let e = unsafe { GetLastError() };
    format!("{what} failed (Windows error {e})")
}

/// A NUL-terminated UTF-16 copy.
fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(Some(0)).collect()
}

/// A kernel handle closed on drop.
struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: `self.0` is a handle this process opened and owns; it is closed once.
        unsafe {
            CloseHandle(self.0);
        }
    }
}

/// Memory from `LocalAlloc` (returned by the `ConvertString*` calls), freed on drop.
struct Local(*mut c_void);

impl Drop for Local {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was allocated by the system with `LocalAlloc` for this
            // process and is freed once.
            unsafe {
                LocalFree(self.0);
            }
        }
    }
}

fn size_u32<T>() -> u32 {
    u32::try_from(size_of::<T>()).unwrap_or(u32::MAX)
}

/// Creates the Job Object, sets its limits and assigns this process to it. The handle is
/// deliberately never closed (kill-on-close).
fn job_object(max_memory: Option<u64>, max_cpu_secs: Option<u64>) -> Result<String, String> {
    // SAFETY: null security attributes and a null name are allowed: an unnamed job with the
    // default security descriptor. A null return is handled.
    let job = unsafe { CreateJobObjectW(null(), null()) };
    if job.is_null() {
        return Err(last_error("CreateJobObjectW"));
    }
    let job = Handle(job);
    let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    let mut flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
        | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
    info.BasicLimitInformation.ActiveProcessLimit = 1;
    let mut done = vec!["kill-on-close".to_owned(), "active-processes=1".to_owned()];
    if let Some(b) = max_memory {
        flags |= JOB_OBJECT_LIMIT_PROCESS_MEMORY;
        info.ProcessMemoryLimit = usize::try_from(b).unwrap_or(usize::MAX);
        done.push(format!("memory={b}"));
    }
    if let Some(s) = max_cpu_secs {
        flags |= JOB_OBJECT_LIMIT_PROCESS_TIME;
        info.BasicLimitInformation.PerProcessUserTimeLimit =
            i64::try_from(s.saturating_mul(TICKS_PER_SEC)).unwrap_or(i64::MAX);
        done.push(format!("cpu={s}s"));
    }
    info.BasicLimitInformation.LimitFlags = flags;
    // SAFETY: `job` is a valid job handle; `info` is an initialised
    // JOBOBJECT_EXTENDED_LIMIT_INFORMATION that lives across the call, and the length passed
    // is its size, as the information class requires.
    let ok = unsafe {
        SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            (&raw const info).cast::<c_void>(),
            size_u32::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>(),
        )
    };
    if ok == 0 {
        return Err(last_error("SetInformationJobObject (limits)"));
    }
    let ui = JOBOBJECT_BASIC_UI_RESTRICTIONS {
        UIRestrictionsClass: JOB_OBJECT_UILIMIT_DESKTOP
            | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
            | JOB_OBJECT_UILIMIT_EXITWINDOWS
            | JOB_OBJECT_UILIMIT_GLOBALATOMS
            | JOB_OBJECT_UILIMIT_HANDLES
            | JOB_OBJECT_UILIMIT_READCLIPBOARD
            | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
            | JOB_OBJECT_UILIMIT_WRITECLIPBOARD,
    };
    // SAFETY: as above, with a JOBOBJECT_BASIC_UI_RESTRICTIONS and its size.
    let ok = unsafe {
        SetInformationJobObject(
            job.0,
            JobObjectBasicUIRestrictions,
            (&raw const ui).cast::<c_void>(),
            size_u32::<JOBOBJECT_BASIC_UI_RESTRICTIONS>(),
        )
    };
    if ok == 0 {
        return Err(last_error("SetInformationJobObject (UI restrictions)"));
    }
    done.push("ui-restricted".to_owned());
    // SAFETY: `job` is a valid job handle; `GetCurrentProcess` returns this process's
    // pseudo-handle, which needs no closing.
    let ok = unsafe { AssignProcessToJobObject(job.0, GetCurrentProcess()) };
    if ok == 0 {
        // Dropping `job` closes the handle; no process is in the job.
        return Err(last_error("AssignProcessToJobObject"));
    }
    // Kept open for the life of the process: closing it would end the process
    // (kill-on-close); the system closes it when the process exits.
    std::mem::forget(job);
    Ok(done.join(" "))
}

fn open_token(access: u32) -> Result<Handle, String> {
    let mut h: HANDLE = null_mut();
    // SAFETY: the pseudo-handle of this process and a valid out-pointer for the token handle.
    let ok = unsafe { OpenProcessToken(GetCurrentProcess(), access, &raw mut h) };
    if ok == 0 {
        return Err(last_error("OpenProcessToken"));
    }
    Ok(Handle(h))
}

/// Removes every privilege except `SeChangeNotifyPrivilege` from the process token. Returns
/// how many were removed.
fn remove_privileges() -> Result<usize, String> {
    let token = open_token(TOKEN_QUERY | TOKEN_ADJUST_PRIVILEGES)?;
    let mut len = 0_u32;
    // SAFETY: a null buffer of length 0 asks for the size needed (the call fails with
    // ERROR_INSUFFICIENT_BUFFER and writes `len`).
    unsafe {
        GetTokenInformation(token.0, TokenPrivileges, null_mut(), 0, &raw mut len);
    }
    let bytes = usize::try_from(len).unwrap_or(0);
    if bytes < size_of::<TOKEN_PRIVILEGES>() || bytes > 1 << 20 {
        return Err(last_error("GetTokenInformation (size)"));
    }
    // `u64` elements: at least as aligned as TOKEN_PRIVILEGES (4).
    let mut buf = vec![0_u64; bytes.div_ceil(8)];
    let base = buf.as_mut_ptr().cast::<TOKEN_PRIVILEGES>();
    // SAFETY: `buf` holds at least `len` writable, suitably aligned bytes.
    let ok = unsafe {
        GetTokenInformation(
            token.0,
            TokenPrivileges,
            base.cast::<c_void>(),
            len,
            &raw mut len,
        )
    };
    if ok == 0 {
        return Err(last_error("GetTokenInformation"));
    }
    // SAFETY: the call wrote a TOKEN_PRIVILEGES at the start of `buf`.
    let count = usize::try_from(unsafe { (*base).PrivilegeCount }).unwrap_or(usize::MAX);
    let first = std::mem::offset_of!(TOKEN_PRIVILEGES, Privileges);
    let fits = count
        .checked_mul(size_of::<LUID_AND_ATTRIBUTES>())
        .and_then(|n| n.checked_add(first))
        .is_some_and(|n| n <= bytes);
    if !fits {
        return Err("GetTokenInformation: privilege count larger than its buffer".to_owned());
    }
    // SAFETY: `count` entries start at the `Privileges` member and lie inside `buf` (checked
    // above); `buf` is not otherwise borrowed while the slice lives.
    let privileges = unsafe {
        std::slice::from_raw_parts_mut(
            (&raw mut (*base).Privileges).cast::<LUID_AND_ATTRIBUTES>(),
            count,
        )
    };
    let mut removed = 0;
    for p in privileges.iter_mut() {
        if p.Luid.LowPart == SE_CHANGE_NOTIFY_LUID && p.Luid.HighPart == 0 {
            p.Attributes = SE_PRIVILEGE_ENABLED;
        } else {
            p.Attributes = SE_PRIVILEGE_REMOVED;
            removed += 1;
        }
    }
    // SAFETY: `token` was opened with TOKEN_ADJUST_PRIVILEGES; `base` points to a complete
    // TOKEN_PRIVILEGES of `count` entries; no previous state is requested (null, 0).
    let ok = unsafe { AdjustTokenPrivileges(token.0, 0, base, 0, null_mut(), null_mut()) };
    // AdjustTokenPrivileges reports partial success through the last error.
    // SAFETY: `GetLastError` has no preconditions.
    if ok == 0 || unsafe { GetLastError() } == ERROR_NOT_ALL_ASSIGNED {
        return Err(last_error("AdjustTokenPrivileges"));
    }
    Ok(removed)
}

/// Gives `dir` a low mandatory label (no write up), inherited by new files and folders.
fn label_low(dir: &Path) -> Result<(), String> {
    let sddl = wide(OsStr::new(LOW_LABEL_SDDL));
    let mut sd: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: `sddl` is NUL-terminated UTF-16; `sd` is a valid out-pointer; the size
    // out-pointer may be null. The descriptor is freed by `Local`.
    let ok = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &raw mut sd,
            null_mut(),
        )
    };
    if ok == 0 {
        return Err(last_error(
            "ConvertStringSecurityDescriptorToSecurityDescriptorW",
        ));
    }
    let sd = Local(sd);
    let (mut present, mut defaulted) = (0, 0);
    let mut sacl: *mut ACL = null_mut();
    // SAFETY: `sd.0` is the valid descriptor made above; the out-pointers are valid. The SACL
    // pointer points into `sd`, which lives until the end of this function.
    let ok = unsafe {
        GetSecurityDescriptorSacl(sd.0, &raw mut present, &raw mut sacl, &raw mut defaulted)
    };
    if ok == 0 || present == 0 || sacl.is_null() {
        return Err(last_error("GetSecurityDescriptorSacl"));
    }
    let path = wide(dir.as_os_str());
    // SAFETY: `path` is NUL-terminated UTF-16; only the label is set (owner, group and DACL
    // null and not changed); `sacl` is valid while `sd` lives.
    let e = unsafe {
        SetNamedSecurityInfoW(
            path.as_ptr(),
            SE_FILE_OBJECT,
            LABEL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            null(),
            sacl,
        )
    };
    if e != 0 {
        return Err(format!(
            "SetNamedSecurityInfoW (low label on the job folder) failed (Windows error {e})"
        ));
    }
    Ok(())
}

/// Labels the job folder, `out.tmp` and the result cache's objects folder (ADR-0042) low,
/// then lowers this process to low integrity. Without the cache label every cache write was
/// refused ("no write up") and the cache never filled on Windows. The folders' DACLs are
/// unchanged, so other accounts still cannot write there.
/// When labelling fails the process stays at its level (it could not write its output).
fn low_integrity(policy: &Policy<'_>) -> Result<(), String> {
    for d in [policy.job_dir, policy.write_dir, policy.cache_dir]
        .into_iter()
        .flatten()
    {
        label_low(d)?;
    }
    let token = open_token(TOKEN_ADJUST_DEFAULT | TOKEN_QUERY)?;
    let sid_text = wide(OsStr::new(LOW_INTEGRITY_SID));
    let mut sid: PSID = null_mut();
    // SAFETY: `sid_text` is NUL-terminated UTF-16; `sid` is a valid out-pointer; the SID is
    // freed by `Local`.
    let ok = unsafe { ConvertStringSidToSidW(sid_text.as_ptr(), &raw mut sid) };
    if ok == 0 {
        return Err(last_error("ConvertStringSidToSidW"));
    }
    let sid = Local(sid);
    let label = TOKEN_MANDATORY_LABEL {
        Label: SID_AND_ATTRIBUTES {
            Sid: sid.0,
            Attributes: u32::try_from(SE_GROUP_INTEGRITY).unwrap_or(0x20),
        },
    };
    // SAFETY: `sid.0` is a valid SID made above.
    let sid_len = unsafe { GetLengthSid(sid.0) };
    // SAFETY: `token` was opened with TOKEN_ADJUST_DEFAULT; `label` is a valid
    // TOKEN_MANDATORY_LABEL whose SID (`sid`) lives across the call; the length covers the
    // structure and the SID, as the information class expects.
    let ok = unsafe {
        SetTokenInformation(
            token.0,
            TokenIntegrityLevel,
            (&raw const label).cast::<c_void>(),
            size_u32::<TOKEN_MANDATORY_LABEL>().saturating_add(sid_len),
        )
    };
    if ok == 0 {
        return Err(last_error("SetTokenInformation (low integrity)"));
    }
    Ok(())
}
