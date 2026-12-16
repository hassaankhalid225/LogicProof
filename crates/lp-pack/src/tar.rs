//! Deterministic POSIX ustar archives of a pack (PK-07) and a strict reader for verification.
//!
//! Writer: one regular-file entry per pack file under `<top>/`, sorted by path, mode `0644`,
//! owner and group `0`, empty user and group names, a fixed modification time (the release
//! time), no directory entries, two zero blocks at the end. The same files always give the
//! same bytes. Standard `tar -xf` extracts it.
//!
//! Reader: accepts only what the writer produces (ustar magic, valid header checksums,
//! regular files and directories, one top folder, pack paths, no duplicates, size limits) and
//! refuses links, devices, extended headers and anything else, so that a hostile archive can
//! neither escape the folder nor smuggle content past the manifest.

use std::collections::BTreeMap;

use lp_evidence::pack::{
    MANIFEST_DSSE, MANIFEST_JSON, MAX_PACK_FILE_BYTES, MAX_PACK_FILES, is_pack_path,
};

/// Largest archive [`read_tar`] accepts (2 GiB).
pub const MAX_TAR_BYTES: u64 = 2 * 1024 * 1024 * 1024;

const BLOCK: usize = 512;

fn octal(field: &mut [u8], value: u64) {
    // Width-1 octal digits, zero-padded, then NUL.
    let w = field.len() - 1;
    let s = format!("{value:0w$o}");
    field[..w].copy_from_slice(&s.as_bytes()[s.len() - w..]);
    field[w] = 0;
}

fn header(path: &str, size: u64, mtime: u64) -> Result<[u8; BLOCK], String> {
    let mut h = [0u8; BLOCK];
    let (prefix, name) = if path.len() <= 100 {
        ("", path)
    } else {
        // Split at a '/' so that name ≤ 100 and prefix ≤ 155.
        let cut = path
            .char_indices()
            .filter(|(i, c)| *c == '/' && *i <= 155 && path.len() - i - 1 <= 100)
            .map(|(i, _)| i)
            .next_back()
            .ok_or_else(|| format!("{path:?}: too long for a ustar header"))?;
        (&path[..cut], &path[cut + 1..])
    };
    h[..name.len()].copy_from_slice(name.as_bytes());
    octal(&mut h[100..108], 0o644);
    octal(&mut h[108..116], 0);
    octal(&mut h[116..124], 0);
    octal(&mut h[124..136], size);
    octal(&mut h[136..148], mtime);
    h[148..156].copy_from_slice(b"        ");
    h[156] = b'0';
    h[257..263].copy_from_slice(b"ustar\0");
    h[263..265].copy_from_slice(b"00");
    h[345..345 + prefix.len()].copy_from_slice(prefix.as_bytes());
    let sum: u32 = h.iter().map(|b| u32::from(*b)).sum();
    let s = format!("{sum:06o}\0 ");
    h[148..156].copy_from_slice(s.as_bytes());
    Ok(h)
}

/// Writes `files` (relative path → bytes) as a ustar archive below the folder `top`.
///
/// # Errors
/// A path that does not fit a ustar header.
pub fn write_tar(
    top: &str,
    files: &BTreeMap<String, Vec<u8>>,
    mtime: u64,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    for (path, bytes) in files {
        let full = format!("{top}/{path}");
        out.extend_from_slice(&header(&full, bytes.len() as u64, mtime)?);
        out.extend_from_slice(bytes);
        let pad = (BLOCK - bytes.len() % BLOCK) % BLOCK;
        out.extend(std::iter::repeat_n(0u8, pad));
    }
    out.extend(std::iter::repeat_n(0u8, 2 * BLOCK));
    Ok(out)
}

fn parse_octal(field: &[u8]) -> Option<u64> {
    let s: Vec<u8> = field
        .iter()
        .copied()
        .take_while(|b| *b != 0)
        .filter(|b| *b != b' ')
        .collect();
    if s.is_empty() || !s.iter().all(|b| (b'0'..=b'7').contains(b)) {
        return None;
    }
    u64::from_str_radix(std::str::from_utf8(&s).ok()?, 8).ok()
}

fn cstr(field: &[u8]) -> Option<&str> {
    let end = field.iter().position(|b| *b == 0).unwrap_or(field.len());
    std::str::from_utf8(&field[..end]).ok()
}

/// Reads a pack archive: returns the top folder name and the files below it.
///
/// # Errors
/// A message naming the first problem (the archive is then not read further).
pub fn read_tar(bytes: &[u8]) -> Result<(String, BTreeMap<String, Vec<u8>>), String> {
    if bytes.len() as u64 > MAX_TAR_BYTES {
        return Err(format!("archive larger than {MAX_TAR_BYTES} bytes"));
    }
    let mut files = BTreeMap::new();
    let mut top: Option<String> = None;
    let mut pos = 0;
    loop {
        let Some(h) = bytes.get(pos..pos + BLOCK) else {
            return Err("archive ends without the end-of-archive blocks".to_owned());
        };
        if h.iter().all(|b| *b == 0) {
            break;
        }
        let stored = parse_octal(&h[148..156]).ok_or("header checksum field is not octal")?;
        let sum: u64 = h
            .iter()
            .enumerate()
            .map(|(i, b)| {
                if (148..156).contains(&i) {
                    32
                } else {
                    u64::from(*b)
                }
            })
            .sum();
        if sum != stored {
            return Err(format!("header at byte {pos}: checksum does not match"));
        }
        if &h[257..263] != b"ustar\0" || &h[263..265] != b"00" {
            return Err(format!("header at byte {pos}: not a POSIX ustar header"));
        }
        let name = cstr(&h[0..100]).ok_or("entry name is not UTF-8")?;
        let prefix = cstr(&h[345..500]).ok_or("entry prefix is not UTF-8")?;
        let full = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix}/{name}")
        };
        let size = parse_octal(&h[124..136]).ok_or("entry size is not octal")?;
        let kind = h[156];
        pos += BLOCK;
        let body_len = usize::try_from(size).map_err(|_| "entry too large")?;
        let padded = body_len.div_ceil(BLOCK) * BLOCK;
        match kind {
            b'5' => {
                if size != 0 {
                    return Err(format!("{full:?}: a folder entry with content"));
                }
                continue;
            }
            b'0' | 0 => {}
            other => {
                return Err(format!(
                    "{full:?}: entry type {:?} refused (only regular files and folders)",
                    char::from(other)
                ));
            }
        }
        let Some((t, rest)) = full.split_once('/') else {
            return Err(format!("{full:?}: not below a pack folder"));
        };
        match &top {
            None => top = Some(t.to_owned()),
            Some(x) if x == t => {}
            Some(x) => return Err(format!("{full:?}: a second top folder (first: {x:?})")),
        }
        if !(is_pack_path(rest) || rest == MANIFEST_JSON || rest == MANIFEST_DSSE) {
            return Err(format!("{full:?}: not a valid pack path"));
        }
        if size > MAX_PACK_FILE_BYTES {
            return Err(format!("{full:?}: larger than {MAX_PACK_FILE_BYTES} bytes"));
        }
        let body = bytes
            .get(pos..pos + body_len)
            .ok_or_else(|| format!("{full:?}: archive ends inside the entry"))?;
        if files.insert(rest.to_owned(), body.to_vec()).is_some() {
            return Err(format!("{full:?}: listed twice"));
        }
        if files.len() > MAX_PACK_FILES + 2 {
            return Err("too many entries".to_owned());
        }
        pos += padded;
    }
    let top = top.ok_or("the archive has no files")?;
    Ok((top, files))
}

/// Seconds since 1970-01-01T00:00:00Z of an RFC 3339 time (as checked by
/// `lp_evidence::check_rfc3339`); `0` for times before 1970 or texts it cannot read.
pub fn epoch_seconds(text: &str) -> u64 {
    fn num(s: &str, a: usize, b: usize) -> Option<i64> {
        s.get(a..b)?.parse().ok()
    }
    let s = text;
    let (Some(y), Some(mo), Some(d), Some(h), Some(mi), Some(se)) = (
        num(s, 0, 4),
        num(s, 5, 7),
        num(s, 8, 10),
        num(s, 11, 13),
        num(s, 14, 16),
        num(s, 17, 19),
    ) else {
        return 0;
    };
    // Days from civil (H. Hinnant's algorithm).
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (mo + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let mut secs = days * 86_400 + h * 3600 + mi * 60 + se.min(59);
    // Offset after the seconds and an optional fraction.
    let rest = s.get(19..).unwrap_or("");
    let rest = rest.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    if let Some(sign) = rest.chars().next().filter(|c| *c == '+' || *c == '-')
        && let (Some(oh), Some(om)) = (num(rest, 1, 3), num(rest, 4, 6))
    {
        let off = oh * 3600 + om * 60;
        secs -= if sign == '+' { off } else { -off };
    }
    u64::try_from(secs).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_determinism() {
        let mut f = BTreeMap::new();
        f.insert("manifest.json".to_owned(), b"{}".to_vec());
        f.insert("elements/EP-01-header.json".to_owned(), vec![7; 1000]);
        let long = format!("logic/{}/x.svg", "a".repeat(120));
        f.insert(long.clone(), b"<svg/>".to_vec());
        let a = write_tar("lp-pack-1", &f, 1_765_000_000).unwrap();
        let b = write_tar("lp-pack-1", &f, 1_765_000_000).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.len() % 512, 0);
        let (top, back) = read_tar(&a).unwrap();
        assert_eq!(top, "lp-pack-1");
        assert_eq!(back, f);
    }

    #[test]
    fn hostile_archives_are_refused() {
        let mut f = BTreeMap::new();
        f.insert("manifest.json".to_owned(), b"{}".to_vec());
        let good = write_tar("p", &f, 0).unwrap();
        // Link entry.
        let mut link = good.clone();
        link[156] = b'2';
        let sum: u32 = link[..512]
            .iter()
            .enumerate()
            .map(|(i, b)| {
                if (148..156).contains(&i) {
                    32
                } else {
                    u32::from(*b)
                }
            })
            .sum();
        link[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        assert!(read_tar(&link).unwrap_err().contains("refused"));
        // Bad checksum.
        let mut bad = good.clone();
        bad[0] = b'q';
        assert!(read_tar(&bad).is_err());
        // Path escape.
        let mut esc = BTreeMap::new();
        esc.insert("../x".to_owned(), b"x".to_vec());
        assert!(read_tar(&write_tar("p", &esc, 0).unwrap()).is_err());
        // Truncated.
        assert!(read_tar(&good[..600]).is_err());
        assert!(read_tar(&[]).is_err());
    }

    #[test]
    fn epoch() {
        assert_eq!(epoch_seconds("1970-01-01T00:00:00Z"), 0);
        assert_eq!(epoch_seconds("2026-12-16T09:30:00Z"), 1_797_413_400);
        assert_eq!(
            epoch_seconds("2026-12-16T10:30:00+01:00"),
            epoch_seconds("2026-12-16T09:30:00Z")
        );
        assert_eq!(epoch_seconds("2000-02-29T00:00:00.5Z"), 951_782_400);
    }
}
