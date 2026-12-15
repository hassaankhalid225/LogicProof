//! Property tests: canonical serialisation is deterministic, independent of member insertion
//! order, idempotent, and agrees with `serde_json` where the two must agree.
#![allow(clippy::unwrap_used, reason = "test code")]

use lp_canon::{
    HashKind, Int, Object, Value, hash_value, is_canonical, semantic_hash, to_canonical_bytes,
};
use proptest::prelude::*;

/// Member names restricted to characters below U+D800, where UTF-8 byte order and UTF-16
/// code-unit order agree (so `serde_json`'s sorted map is a valid oracle).
fn bmp_low_key() -> impl Strategy<Value = String> + Clone {
    "[ -~äöüß€\u{80}\u{7f}\n\t\"\\\\]{0,6}"
}

/// Any key, including characters above U+FFFF and in U+E000..U+FFFF.
fn any_key() -> impl Strategy<Value = String> + Clone {
    any::<String>().prop_map(|s| s.chars().take(6).collect())
}

fn leaf() -> impl Strategy<Value = Value> {
    prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        (Int::MIN..=Int::MAX).prop_map(|i| Value::Int(Int::new(i).unwrap())),
        prop_oneof![Just(Int::MIN), Just(Int::MAX), Just(0), Just(-1)]
            .prop_map(|i| Value::Int(Int::new(i).unwrap())),
        any::<String>().prop_map(Value::String),
    ]
}

fn value_with(
    key: impl Strategy<Value = String> + Clone + 'static,
) -> impl Strategy<Value = Value> {
    leaf().prop_recursive(4, 64, 8, move |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..8).prop_map(Value::Array),
            prop::collection::vec((key.clone(), inner), 0..8)
                .prop_map(|members| Value::Object(members.into_iter().collect())),
        ]
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn serialisation_is_deterministic(v in value_with(any_key())) {
        let a = to_canonical_bytes(&v);
        let b = to_canonical_bytes(&v.clone());
        prop_assert_eq!(&a, &b);
        prop_assert_eq!(hash_value(HashKind::Analysis, &v), semantic_hash(HashKind::Analysis, &a));
    }

    #[test]
    fn member_insertion_order_does_not_matter(
        members in prop::collection::btree_map(any_key(), value_with(any_key()), 0..12)
            .prop_map(|m| m.into_iter().collect::<Vec<_>>())
            .prop_flat_map(|m| (Just(m.clone()), Just(m).prop_shuffle())),
    ) {
        let (original, shuffled) = members;
        let a: Object = original.into_iter().collect();
        let b: Object = shuffled.into_iter().collect();
        prop_assert_eq!(to_canonical_bytes(&a.into()), to_canonical_bytes(&b.into()));
    }

    #[test]
    fn output_is_canonical_and_round_trips(v in value_with(any_key())) {
        let bytes = to_canonical_bytes(&v);
        prop_assert_eq!(is_canonical(&bytes), Ok(true));
        let parsed: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let back = Value::from_json(&parsed).unwrap();
        prop_assert_eq!(&back, &v);
        prop_assert_eq!(to_canonical_bytes(&back), bytes);
    }

    /// Differential oracle: for names below U+D800, `serde_json` (sorted map, compact output,
    /// ECMAScript-compatible escapes) must produce exactly our bytes.
    #[test]
    fn agrees_with_serde_json_for_low_bmp_keys(v in value_with(bmp_low_key())) {
        let ours = to_canonical_bytes(&v);
        let parsed: serde_json::Value = serde_json::from_slice(&ours).unwrap();
        let theirs = serde_json::to_vec(&parsed).unwrap();
        prop_assert_eq!(ours, theirs);
    }

    #[test]
    fn pretty_printed_input_is_not_canonical(v in value_with(bmp_low_key())) {
        let pretty = serde_json::to_vec_pretty(&serde_json::from_slice::<serde_json::Value>(&to_canonical_bytes(&v)).unwrap()).unwrap();
        let compact = to_canonical_bytes(&v);
        prop_assert_eq!(is_canonical(&pretty).unwrap(), pretty == compact);
    }
}
