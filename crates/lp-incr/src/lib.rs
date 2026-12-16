//! Incremental re-analysis: memoised pure queries keyed by input hashes (ADR-0019, ADR-0042).
//!
//! A query's result is stored in a persistent, content-addressed [`Store`] under a [`Key`]
//! whose canonical document names the query, **every** tool, schema and data version that
//! shapes the result (including the running executable's own SHA-256, [`executable_id`]) and
//! the hashes of its inputs. A different input or a different tool can therefore never reuse
//! a stored result. Every read runs a full integrity check; a refused entry is a miss.
//!
//! The cache is an accelerator only: an answer from the store is byte-identical to the
//! answer computed again (the differential tests in `lp-cli` and `lp-analyzer` check this),
//! entries are never part of evidence, and any cache failure falls back to computing.
//! Design: `DESIGN_NOTES.md`.
#![forbid(unsafe_code)]

pub mod entry;
pub mod key;
pub mod store;

use std::io::Read as _;
use std::sync::OnceLock;

use lp_canon::Sha256Digest;
use sha2::{Digest as _, Sha256};

pub use entry::{Corrupt, Record};
pub use key::{Key, KeyBuilder, KeyError};
pub use store::{Counters, Evicted, Lookup, Options, Stats, Store, Verified};

/// How a memoised query was answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// No store: computed.
    Off,
    /// From the store.
    Hit,
    /// Not in the store: computed (and stored if the write succeeded).
    Miss,
    /// A stored entry was refused (integrity check or undecodable): computed and replaced.
    Corrupt,
}

impl Source {
    /// Lower-case name (`off`, `hit`, `miss`, `corrupt`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Hit => "hit",
            Self::Miss => "miss",
            Self::Corrupt => "corrupt",
        }
    }
}

/// Answers `key` from `store` if it holds a record that `decode` accepts; otherwise runs
/// `compute`, stores the record it returns (write errors are ignored: the cache is optional)
/// and returns its value. `decode` returning `None` for a record that passed the integrity
/// check (an unexpected layout) counts as corrupt.
///
/// # Errors
/// The error of `compute` (never stored).
pub fn memo<T, E>(
    store: Option<&Store>,
    key: &Key,
    decode: impl FnOnce(&Record) -> Option<T>,
    compute: impl FnOnce() -> Result<(T, Record), E>,
) -> Result<(T, Source), E> {
    let Some(store) = store else {
        return compute().map(|(v, _)| (v, Source::Off));
    };
    let source = match store.get(key) {
        Lookup::Hit(r) => match decode(&r) {
            Some(v) => return Ok((v, Source::Hit)),
            None => Source::Corrupt,
        },
        Lookup::Miss => Source::Miss,
        Lookup::Corrupt(_) => Source::Corrupt,
    };
    let (v, rec) = compute()?;
    let _ = store.put(key, &rec);
    Ok((v, source))
}

/// SHA-256 of the running executable: the build id in every key, so that two builds that
/// differ in any byte (also development builds with the same version numbers) never share
/// entries. Computed once per process.
///
/// # Errors
/// The executable cannot be located or read (then the caller runs without a cache).
pub fn executable_id() -> Result<Sha256Digest, String> {
    static ID: OnceLock<Result<Sha256Digest, String>> = OnceLock::new();
    ID.get_or_init(|| {
        let exe = std::env::current_exe().map_err(|e| format!("current executable: {e}"))?;
        file_sha256(&exe).map_err(|e| format!("{}: {e}", exe.display()))
    })
    .clone()
}

/// Streaming SHA-256 of a file.
///
/// # Errors
/// The file cannot be read.
pub fn file_sha256(path: &std::path::Path) -> std::io::Result<Sha256Digest> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0_u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(Sha256Digest::from_bytes(h.finalize().into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(x: &str) -> Key {
        KeyBuilder::new("test.memo/1")
            .version("tool", "1")
            .input("x", x)
            .build()
            .unwrap()
    }

    #[test]
    fn memo_computes_once_then_answers_from_the_store() {
        let d = std::env::temp_dir().join(format!("lp-incr-memo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let s = Store::create(&d, Options::default()).unwrap();
        let runs = std::cell::Cell::new(0);
        let q = |store: Option<&Store>, x: &str| {
            memo(
                store,
                &key(x),
                |r| r.text("v").map(str::to_owned),
                || -> Result<_, String> {
                    runs.set(runs.get() + 1);
                    let v = format!("value of {x}");
                    Ok((v.clone(), Record::new().with("v", v)))
                },
            )
            .unwrap()
        };
        assert_eq!(q(Some(&s), "a"), ("value of a".to_owned(), Source::Miss));
        assert_eq!(q(Some(&s), "a"), ("value of a".to_owned(), Source::Hit));
        assert_eq!(q(None, "a"), ("value of a".to_owned(), Source::Off));
        assert_eq!(q(Some(&s), "b").1, Source::Miss);
        assert_eq!(runs.get(), 3);
        // A record the decoder does not accept is recomputed and replaced.
        s.put(&key("c"), &Record::new().with("other", "x")).unwrap();
        assert_eq!(q(Some(&s), "c").1, Source::Corrupt);
        assert_eq!(q(Some(&s), "c").1, Source::Hit);
        // Errors are never stored.
        let e: Result<(String, Source), String> =
            memo(Some(&s), &key("e"), |_| None, || Err("boom".to_owned()));
        assert_eq!(e, Err("boom".to_owned()));
        assert_eq!(s.get(&key("e")), Lookup::Miss);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_executable_id_is_stable_within_a_process() {
        let a = executable_id().unwrap();
        assert_eq!(executable_id().unwrap(), a);
        let exe = std::env::current_exe().unwrap();
        assert_eq!(a, lp_canon::sha256(&std::fs::read(exe).unwrap()));
    }
}
