//! Removing a job folder tree without recursion, without long paths and with a fixed number
//! of open file descriptors (M8 security re-check N-03; ADR-0032).
//!
//! `std::fs::remove_dir_all` keeps one descriptor (or one path component) per level, so a
//! tree deeper than the server's `RLIMIT_NOFILE` or `PATH_MAX` is left behind and fills the
//! spool. Here, on Unix, one walk keeps at most three descriptors open whatever the depth:
//!
//! - the current folder is opened with `O_DIRECTORY | O_NOFOLLOW` relative to its parent;
//!   entries are listed with `getdents` and removed with `unlinkat` relative to it, so no path
//!   is ever longer than one name;
//! - going down replaces the current descriptor with the child's; the names on the way down
//!   are kept on the heap, with the device and inode of each parent;
//! - going up opens `..` and checks that it is the same parent (device and inode) before the
//!   emptied child is removed by name; a tree that was moved meanwhile stops the walk, so it
//!   never removes anything outside the folder it was asked to remove;
//! - symbolic links are removed, never followed. A folder without read or search permission
//!   for its owner is given `0700` once (the analyzer cannot change modes, but a tree left by
//!   an older version could).
//!
//! On other systems the standard library's `remove_dir_all` is used.

use std::path::Path;

/// Removes `path` and everything below it. A missing `path` is not an error; a link at `path`
/// is removed, not followed.
///
/// # Errors
/// The first I/O error that stops the walk (the tree may then be partly removed).
pub fn remove_tree(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        imp::remove_tree(path)
    }
    #[cfg(not(unix))]
    {
        match std::fs::symlink_metadata(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Ok(m) if !m.is_dir() => std::fs::remove_file(path),
            _ => std::fs::remove_dir_all(path),
        }
    }
}

#[cfg(unix)]
mod imp {
    use std::ffi::CString;
    use std::os::fd::OwnedFd;
    use std::path::Path;

    use rustix::fs::{AtFlags, FileType, Mode, OFlags, Stat};
    use rustix::io::Errno;

    const DIR_FLAGS: OFlags = OFlags::RDONLY
        .union(OFlags::DIRECTORY)
        .union(OFlags::NOFOLLOW)
        .union(OFlags::CLOEXEC);

    /// Names read from one folder per pass (the rest is read in the next pass).
    const BATCH: usize = 256;

    fn io(e: Errno) -> std::io::Error {
        std::io::Error::from_raw_os_error(e.raw_os_error())
    }

    fn id(st: &Stat) -> (u64, u64) {
        #[allow(
            clippy::useless_conversion,
            clippy::unnecessary_cast,
            reason = "st_dev/st_ino widths differ between targets"
        )]
        (st.st_dev as u64, st.st_ino as u64)
    }

    fn is_dir(st: &Stat) -> bool {
        FileType::from_raw_mode(st.st_mode) == FileType::Directory
    }

    /// Opens folder `name` in `dir`; a folder its owner cannot read or search gets `0700` once.
    fn open_dir(dir: &OwnedFd, name: &CString) -> Result<OwnedFd, Errno> {
        match rustix::fs::openat(dir, name.as_c_str(), DIR_FLAGS, Mode::empty()) {
            Err(Errno::ACCESS) => {
                rustix::fs::chmodat(dir, name.as_c_str(), Mode::RWXU, AtFlags::empty())?;
                rustix::fs::openat(dir, name.as_c_str(), DIR_FLAGS, Mode::empty())
            }
            r => r,
        }
    }

    /// Removes the non-folder entries of `dir` and answers the first sub-folder met, or `None`
    /// once `dir` is empty. Reads at most [`BATCH`] names per listing.
    fn sweep(dir: &OwnedFd) -> Result<Option<CString>, Errno> {
        loop {
            let mut names = Vec::new();
            let mut d = rustix::fs::Dir::read_from(dir)?;
            while let Some(e) = d.read() {
                let e = e?;
                let n = e.file_name().to_bytes();
                if n == b"." || n == b".." {
                    continue;
                }
                names.push(e.file_name().to_owned());
                if names.len() == BATCH {
                    break;
                }
            }
            drop(d);
            let full = names.len() == BATCH;
            if names.is_empty() {
                return Ok(None);
            }
            for n in names {
                match rustix::fs::statat(dir, n.as_c_str(), AtFlags::SYMLINK_NOFOLLOW) {
                    Ok(st) if is_dir(&st) => return Ok(Some(n)),
                    Ok(_) => match rustix::fs::unlinkat(dir, n.as_c_str(), AtFlags::empty()) {
                        Ok(()) | Err(Errno::NOENT) => {}
                        Err(e) => return Err(e),
                    },
                    Err(Errno::NOENT) => {}
                    Err(e) => return Err(e),
                }
            }
            if !full {
                return Ok(None);
            }
        }
    }

    pub(super) fn remove_tree(path: &Path) -> std::io::Result<()> {
        let top = match rustix::fs::lstat(path) {
            Err(Errno::NOENT) => return Ok(()),
            Err(e) => return Err(io(e)),
            Ok(st) => st,
        };
        if !is_dir(&top) {
            return std::fs::remove_file(path);
        }
        let mut cur = match rustix::fs::open(path, DIR_FLAGS, Mode::empty()) {
            Ok(fd) => fd,
            // Swapped for a link or a file after the lstat: remove that, follow nothing.
            Err(Errno::LOOP | Errno::NOTDIR) => return std::fs::remove_file(path),
            Err(e) => return Err(io(e)),
        };
        // The way down: (name of the folder in its parent, device and inode of the parent).
        let mut way: Vec<(CString, (u64, u64))> = Vec::new();
        loop {
            if let Some(child) = sweep(&cur).map_err(io)? {
                let parent = id(&rustix::fs::fstat(&cur).map_err(io)?);
                let next = open_dir(&cur, &child).map_err(io)?;
                way.push((child, parent));
                cur = next;
                continue;
            }
            // `cur` is empty: go up and remove it by name.
            let Some((name, parent_id)) = way.pop() else {
                break;
            };
            let up = rustix::fs::openat(&cur, c"..", DIR_FLAGS, Mode::empty()).map_err(io)?;
            if id(&rustix::fs::fstat(&up).map_err(io)?) != parent_id {
                return Err(std::io::Error::other(
                    "the folder tree was moved while it was being removed; stopped",
                ));
            }
            cur = up;
            match rustix::fs::unlinkat(&cur, name.as_c_str(), AtFlags::REMOVEDIR) {
                Ok(()) | Err(Errno::NOENT) => {}
                Err(e) => return Err(io(e)),
            }
        }
        drop(cur);
        match std::fs::remove_dir(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            r => r,
        }
    }
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::remove_tree;
    use rustix::fs::{Mode, OFlags};

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("lp-spool-remove-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Builds a chain `depth` folders deep below `root`, relative to descriptors (a path that
    /// long could not be created by name), with a file at every 1000th level.
    fn deep_chain(root: &std::path::Path, depth: usize) {
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
        let mut fd = rustix::fs::open(root, flags, Mode::empty()).unwrap();
        for i in 0..depth {
            rustix::fs::mkdirat(&fd, c"dddddddddd", Mode::RWXU).unwrap();
            if i % 1000 == 0 {
                let f = rustix::fs::openat(
                    &fd,
                    c"f",
                    OFlags::WRONLY | OFlags::CREATE | OFlags::CLOEXEC,
                    Mode::RUSR | Mode::WUSR,
                )
                .unwrap();
                rustix::io::write(&f, b"x").unwrap();
            }
            fd = rustix::fs::openat(&fd, c"dddddddddd", flags, Mode::empty()).unwrap();
        }
    }

    #[test]
    fn a_tree_deeper_than_path_max_and_the_fd_limit_is_removed() {
        let root = tmp("deep");
        let job = root.join("job");
        std::fs::create_dir(&job).unwrap();
        // 20 000 levels of 11 bytes: a path of 220 000 bytes (PATH_MAX is 4096) and far more
        // levels than RLIMIT_NOFILE (1024 or 4096).
        deep_chain(&job, 20_000);
        // A wide folder too (more than one listing batch) and a folder without permissions.
        let wide = job.join("wide");
        std::fs::create_dir(&wide).unwrap();
        for i in 0..600 {
            std::fs::write(wide.join(format!("{i:04}")), b"").unwrap();
        }
        std::fs::create_dir(wide.join("sub")).unwrap();
        let locked = job.join("locked");
        std::fs::create_dir(&locked).unwrap();
        std::fs::write(locked.join("f"), b"x").unwrap();
        std::fs::set_permissions(&locked, std::os::unix::fs::PermissionsExt::from_mode(0o000))
            .unwrap();
        // A link to a file and to a folder outside: removed, never followed.
        let outside = root.join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("keep"), b"keep").unwrap();
        std::os::unix::fs::symlink(&outside, job.join("link-dir")).unwrap();
        std::os::unix::fs::symlink(outside.join("keep"), wide.join("link-file")).unwrap();

        remove_tree(&job).unwrap();
        assert!(std::fs::symlink_metadata(&job).is_err(), "job folder left");
        assert_eq!(std::fs::read(outside.join("keep")).unwrap(), b"keep");
        // Missing: fine. A link at the top: the link goes, the target stays.
        remove_tree(&job).unwrap();
        std::os::unix::fs::symlink(&outside, &job).unwrap();
        remove_tree(&job).unwrap();
        assert!(std::fs::symlink_metadata(&job).is_err());
        assert_eq!(std::fs::read(outside.join("keep")).unwrap(), b"keep");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
