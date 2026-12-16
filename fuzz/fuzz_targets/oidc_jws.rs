//! Fuzz target: lp-oidc's compact JWS parser (three base64url parts, header JSON, algorithm
//! allow-list) and the ID-token claim check that reads the payload. A token comes from the
//! identity provider's token endpoint; parsing happens before the signature is checked, so the
//! parser sees attacker-chosen bytes. Must never panic; any accepted algorithm must be one of
//! the allowed ones.
//!
//! Input: byte 0 selects the allowed algorithms (bit i = `Alg::ALL[i]`, plus bit 7 = all); the
//! rest is the token (lossy UTF-8, as the client only handles `&str`).
#![no_main]

use libfuzzer_sys::fuzz_target;
use lp_oidc::claims::{self, Expect};
use lp_oidc::jose::{self, Alg, Jwk, PublicKey};

fuzz_target!(|data: &[u8]| {
    let Some((&sel, rest)) = data.split_first() else {
        return;
    };
    let allowed: Vec<Alg> = Alg::ALL
        .into_iter()
        .enumerate()
        .filter(|(i, _)| sel & 0x80 != 0 || sel & (1u8 << (i % 7)) != 0)
        .map(|(_, a)| a)
        .collect();
    let token = String::from_utf8_lossy(rest);
    let _ = jose::b64url_decode(&token);
    if let Ok(jws) = jose::parse(&token, &allowed) {
        assert!(allowed.contains(&jws.alg), "algorithm outside the allow-list");
        // Signature check against fixed, well-formed but unrelated keys: must not panic and
        // must not verify.
        let keys = [
            Jwk {
                kid: jws.kid.clone(),
                alg: None,
                key: PublicKey::Ed25519(vec![0x42; 32]),
            },
            Jwk {
                kid: jws.kid.clone(),
                alg: None,
                key: PublicKey::Rsa {
                    n: vec![0xC1; 256],
                    e: vec![1, 0, 1],
                },
            },
        ];
        let _ = jws.candidates(&keys);
        let _ = jws.verify(&keys);
        let e = Expect {
            issuer: "https://idp.example.test",
            client_id: "logicproof",
            nonce: "n-0S6_WzA2Mj",
            now: 1_765_000_000,
            skew: claims::MAX_CLOCK_SKEW_SECS,
        };
        let _ = claims::validate(&jws.payload, &e);
    }
    // The claim check also on the raw bytes (payload JSON directly).
    let e = Expect {
        issuer: "https://idp.example.test",
        client_id: "logicproof",
        nonce: "n-0S6_WzA2Mj",
        now: u64::from(sel) * 1_000_000_000 / 255,
        skew: 300,
    };
    let _ = claims::validate(rest, &e);
});
