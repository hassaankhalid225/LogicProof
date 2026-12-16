//! The bytes of one cache entry (`DESIGN_NOTES.md` IN-03) and their integrity check.
//!
//! Layout (all integers little-endian):
//!
//! ```text
//! magic        8 bytes   "LPINCR\0\1"
//! key id      32 bytes   SHA-256 of the key document
//! query len    2 bytes,  query name (UTF-8)
//! doc len      4 bytes,  key document (canonical JSON)
//! part count   4 bytes
//! per part:    name len 2 bytes, name (UTF-8), data len 8 bytes
//! part data    concatenated, in part order (names strictly ascending)
//! trailer     32 bytes   SHA-256 of every byte before it
//! ```
//!
//! [`decode`] accepts an entry only if the trailer matches, every length is consistent with
//! the file size (no byte missing, none left over), the key id is the SHA-256 of the stored
//! key document, and that document is the one the caller asked for. A truncated, extended,
//! bit-flipped or misplaced entry is therefore refused, never trusted.

use std::collections::BTreeMap;

use lp_canon::{Sha256Digest, sha256};

use crate::key::Key;

/// First bytes of every entry (format version 1).
pub const MAGIC: &[u8; 8] = b"LPINCR\0\x01";

const DIGEST: usize = 32;

/// The value of a query: named byte strings ("parts"), e.g. `out` and `findings`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Record {
    parts: BTreeMap<String, Vec<u8>>,
}

impl Record {
    /// An empty record.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds (or replaces) a part.
    #[must_use]
    pub fn with(mut self, name: &str, data: impl Into<Vec<u8>>) -> Self {
        self.parts.insert(name.to_owned(), data.into());
        self
    }

    /// A part's bytes.
    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.parts.get(name).map(Vec::as_slice)
    }

    /// A part as UTF-8 text.
    pub fn text(&self, name: &str) -> Option<&str> {
        self.get(name).and_then(|b| std::str::from_utf8(b).ok())
    }

    /// Part names in order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.parts.keys().map(String::as_str)
    }
}

/// Why an entry was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Corrupt(pub String);

impl std::fmt::Display for Corrupt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn len_u16(n: usize, what: &str) -> Result<[u8; 2], Corrupt> {
    u16::try_from(n)
        .map(u16::to_le_bytes)
        .map_err(|_| Corrupt(format!("{what} too long")))
}

fn len_u32(n: usize, what: &str) -> Result<[u8; 4], Corrupt> {
    u32::try_from(n)
        .map(u32::to_le_bytes)
        .map_err(|_| Corrupt(format!("{what} too long")))
}

/// The entry bytes of `record` under `key`.
///
/// # Errors
/// A part name or the key document is longer than the format allows.
pub fn encode(key: &Key, record: &Record) -> Result<Vec<u8>, Corrupt> {
    let data_len: usize = record.parts.values().map(Vec::len).sum();
    let mut out = Vec::with_capacity(data_len + key.document().len() + 256);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(key.id().as_bytes());
    out.extend_from_slice(&len_u16(key.query().len(), "query name")?);
    out.extend_from_slice(key.query().as_bytes());
    out.extend_from_slice(&len_u32(key.document().len(), "key document")?);
    out.extend_from_slice(key.document());
    out.extend_from_slice(&len_u32(record.parts.len(), "part list")?);
    for (name, data) in &record.parts {
        out.extend_from_slice(&len_u16(name.len(), "part name")?);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&u64::try_from(data.len()).unwrap_or(u64::MAX).to_le_bytes());
    }
    for data in record.parts.values() {
        out.extend_from_slice(data);
    }
    let trailer = sha256(&out);
    out.extend_from_slice(trailer.as_bytes());
    Ok(out)
}

/// What an entry says about itself, after its integrity check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    /// The key id.
    pub id: Sha256Digest,
    /// The query name.
    pub query: String,
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize, what: &str) -> Result<&'a [u8], Corrupt> {
        let end = self
            .at
            .checked_add(n)
            .filter(|e| *e <= self.b.len())
            .ok_or_else(|| Corrupt(format!("truncated at {what}")))?;
        let s = &self.b[self.at..end];
        self.at = end;
        Ok(s)
    }
    fn u16(&mut self, what: &str) -> Result<usize, Corrupt> {
        let s = self.take(2, what)?;
        Ok(usize::from(u16::from_le_bytes([s[0], s[1]])))
    }
    fn u32(&mut self, what: &str) -> Result<usize, Corrupt> {
        let s = self.take(4, what)?;
        usize::try_from(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
            .map_err(|_| Corrupt(format!("{what} out of range")))
    }
    fn u64(&mut self, what: &str) -> Result<usize, Corrupt> {
        let s = self.take(8, what)?;
        let mut a = [0_u8; 8];
        a.copy_from_slice(s);
        usize::try_from(u64::from_le_bytes(a)).map_err(|_| Corrupt(format!("{what} out of range")))
    }
    fn text(&mut self, n: usize, what: &str) -> Result<&'a str, Corrupt> {
        std::str::from_utf8(self.take(n, what)?).map_err(|_| Corrupt(format!("{what} not UTF-8")))
    }
}

/// Checks an entry's integrity and structure; returns its header, its key document and its
/// record.
fn parse(bytes: &[u8]) -> Result<(Header, &[u8], Record), Corrupt> {
    let body_len = bytes
        .len()
        .checked_sub(DIGEST)
        .ok_or_else(|| Corrupt("shorter than the trailer".to_owned()))?;
    let (body, trailer) = bytes.split_at(body_len);
    if sha256(body).as_bytes().as_slice() != trailer {
        return Err(Corrupt(
            "checksum mismatch (truncated or altered)".to_owned(),
        ));
    }
    let mut r = Reader { b: body, at: 0 };
    if r.take(MAGIC.len(), "magic")? != MAGIC {
        return Err(Corrupt("not an lp-incr entry (magic)".to_owned()));
    }
    let mut id = [0_u8; DIGEST];
    id.copy_from_slice(r.take(DIGEST, "key id")?);
    let id = Sha256Digest::from_bytes(id);
    let qlen = r.u16("query length")?;
    let query = r.text(qlen, "query name")?.to_owned();
    let dlen = r.u32("document length")?;
    let doc = r.take(dlen, "key document")?;
    if sha256(doc) != id {
        return Err(Corrupt("key id does not match the key document".to_owned()));
    }
    let n = r.u32("part count")?;
    let mut heads = Vec::new();
    for _ in 0..n {
        let l = r.u16("part name length")?;
        let name = r.text(l, "part name")?.to_owned();
        let len = r.u64("part length")?;
        if heads
            .last()
            .is_some_and(|(prev, _): &(String, usize)| *prev >= name)
        {
            return Err(Corrupt("part names not in ascending order".to_owned()));
        }
        heads.push((name, len));
    }
    let mut parts = BTreeMap::new();
    for (name, len) in heads {
        parts.insert(name, r.take(len, "part data")?.to_vec());
    }
    if r.at != body.len() {
        return Err(Corrupt("bytes after the last part".to_owned()));
    }
    Ok((Header { id, query }, doc, Record { parts }))
}

/// The record of an entry stored under `key`.
///
/// # Errors
/// The entry fails its integrity check, or it belongs to another key.
pub fn decode(bytes: &[u8], key: &Key) -> Result<Record, Corrupt> {
    let (h, doc, rec) = parse(bytes)?;
    if &h.id != key.id() || doc != key.document() || h.query != key.query() {
        return Err(Corrupt("entry belongs to another key".to_owned()));
    }
    Ok(rec)
}

/// The header of an entry, after the full integrity check (for `verify` and `stats`).
///
/// # Errors
/// The entry fails its integrity check.
pub fn check(bytes: &[u8]) -> Result<Header, Corrupt> {
    parse(bytes).map(|(h, _, _)| h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key::KeyBuilder;
    use proptest::prelude::*;

    fn key(x: &str) -> Key {
        KeyBuilder::new("test.q/1")
            .version("tool", "1")
            .input("x", x)
            .build()
            .unwrap()
    }

    fn record() -> Record {
        Record::new()
            .with("out", b"hello\nworld".to_vec())
            .with("findings", "1")
            .with("empty", Vec::new())
    }

    #[test]
    fn round_trip() {
        let k = key("a");
        let b = encode(&k, &record()).unwrap();
        assert_eq!(decode(&b, &k).unwrap(), record());
        assert_eq!(
            check(&b).unwrap(),
            Header {
                id: *k.id(),
                query: "test.q/1".to_owned()
            }
        );
        let r = decode(&b, &k).unwrap();
        assert_eq!(r.text("out"), Some("hello\nworld"));
        assert_eq!(r.names().collect::<Vec<_>>(), ["empty", "findings", "out"]);
        assert_eq!(
            encode(&k, &Record::new()).map(|b| decode(&b, &k)),
            Ok(Ok(Record::new()))
        );
    }

    #[test]
    fn another_key_is_refused() {
        let b = encode(&key("a"), &record()).unwrap();
        assert!(decode(&b, &key("b")).is_err());
    }

    #[test]
    fn a_consistent_forgery_with_a_wrong_id_is_refused() {
        // Rewrite the key id and the trailer: the id no longer matches the document.
        let k = key("a");
        let mut b = encode(&k, &record()).unwrap();
        b[8] ^= 1;
        let n = b.len() - DIGEST;
        let t = sha256(&b[..n]);
        b[n..].copy_from_slice(t.as_bytes());
        assert_eq!(
            check(&b).unwrap_err().0,
            "key id does not match the key document"
        );
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(256))]

        /// Every truncation and every extension of an entry is refused.
        #[test]
        fn truncated_or_extended_entries_are_refused(
            data in proptest::collection::vec(any::<u8>(), 0..300),
            cut in any::<prop::sample::Index>(),
            extra in proptest::collection::vec(any::<u8>(), 1..8),
        ) {
            let k = key("p");
            let b = encode(&k, &Record::new().with("d", data)).unwrap();
            let at = cut.index(b.len());
            prop_assert!(decode(&b[..at], &k).is_err());
            let mut longer = b.clone();
            longer.extend_from_slice(&extra);
            prop_assert!(decode(&longer, &k).is_err());
        }

        /// Every single-bit flip anywhere in an entry is refused.
        #[test]
        fn bit_flips_are_refused(
            data in proptest::collection::vec(any::<u8>(), 0..300),
            pos in any::<prop::sample::Index>(),
            bit in 0_u8..8,
        ) {
            let k = key("p");
            let mut b = encode(&k, &Record::new().with("d", data)).unwrap();
            let i = pos.index(b.len());
            b[i] ^= 1 << bit;
            prop_assert!(decode(&b, &k).is_err());
        }

        /// Arbitrary bytes never decode.
        #[test]
        fn random_bytes_are_refused(b in proptest::collection::vec(any::<u8>(), 0..400)) {
            prop_assert!(check(&b).is_err());
        }
    }
}
