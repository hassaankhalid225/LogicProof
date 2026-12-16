//! Strict standard Base64 (RFC 4648 §4, with padding), as DSSE envelopes and PEM files use it.
//!
//! The decoder accepts exactly one encoding per byte string (EV-07): padding is required,
//! unused bits of the last symbol must be zero, and no whitespace or URL-safe symbols are
//! allowed. So a changed character in an envelope can never decode to the same bytes.

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Encodes bytes as standard Base64 with padding.
pub fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        let sym = |v: u8| char::from(ALPHABET[usize::from(v & 0x3f)]);
        out.push(sym(b0 >> 2));
        out.push(sym((b0 << 4) | (b1 >> 4)));
        if chunk.len() > 1 {
            out.push(sym((b1 << 2) | (b2 >> 6)));
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(sym(b2));
        } else {
            out.push('=');
        }
    }
    out
}

fn value(c: u8) -> Option<u8> {
    match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Decodes strict standard Base64 with padding.
///
/// # Errors
/// A message if the text is not the canonical Base64 encoding of some byte string.
pub fn decode(text: &str) -> Result<Vec<u8>, String> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return Err("base64: length is not a multiple of 4".to_owned());
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    let quads = bytes.len() / 4;
    for (i, q) in bytes.chunks_exact(4).enumerate() {
        let last = i + 1 == quads;
        let pad = if last {
            q.iter().rev().take_while(|c| **c == b'=').count()
        } else {
            0
        };
        if pad > 2 {
            return Err("base64: too much padding".to_owned());
        }
        let mut v = [0_u8; 4];
        for (j, c) in q.iter().take(4 - pad).enumerate() {
            v[j] =
                value(*c).ok_or_else(|| format!("base64: invalid symbol {:?}", char::from(*c)))?;
        }
        out.push((v[0] << 2) | (v[1] >> 4));
        match pad {
            0 => {
                out.push((v[1] << 4) | (v[2] >> 2));
                out.push((v[2] << 6) | v[3]);
            }
            1 => {
                if v[2] & 0x03 != 0 {
                    return Err("base64: non-zero unused bits".to_owned());
                }
                out.push((v[1] << 4) | (v[2] >> 2));
            }
            _ => {
                if v[1] & 0x0f != 0 {
                    return Err("base64: non-zero unused bits".to_owned());
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn rfc4648_vectors() {
        for (plain, enc) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(encode(plain.as_bytes()), enc);
            assert_eq!(decode(enc).unwrap(), plain.as_bytes());
        }
    }

    #[test]
    fn rejects_non_canonical_forms() {
        for bad in [
            "Zg", "Zh==", "Zm9=", "Zm8", "Zg=a", "Z===", "Zm9v\n", "Zm-v", "Zm_v", "=Zm9",
            "Zg==Zg==",
        ] {
            assert!(decode(bad).is_err(), "{bad}");
        }
    }

    proptest! {
        #[test]
        fn round_trip_and_unique(bytes in proptest::collection::vec(any::<u8>(), 0..64)) {
            let e = encode(&bytes);
            prop_assert_eq!(decode(&e).unwrap(), bytes);
        }

        #[test]
        fn any_changed_symbol_changes_or_fails(
            bytes in proptest::collection::vec(any::<u8>(), 1..48),
            pos in any::<prop::sample::Index>(),
            sym in any::<prop::sample::Index>(),
        ) {
            let e = encode(&bytes);
            let mut b = e.clone().into_bytes();
            let i = pos.index(b.len());
            let all = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/=";
            let c = all[sym.index(all.len())];
            prop_assume!(c != b[i]);
            b[i] = c;
            let changed = String::from_utf8(b).unwrap();
            if let Ok(d) = decode(&changed) {
                prop_assert_ne!(d, bytes);
            }
        }
    }
}
