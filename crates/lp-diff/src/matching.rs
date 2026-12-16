//! Matching helpers (`ANALYSIS_SPEC.md` §f.3, §j D-02, D-03, D-11): longest common
//! subsequence alignment with a count limit, the Dice coefficient as an exact fraction, and
//! greedy pairing with a total tie-break.

use std::cmp::Ordering;
use std::collections::BTreeMap;

/// An exact fraction `num / den` (D-02). `den > 0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frac {
    /// Numerator.
    pub num: u64,
    /// Denominator.
    pub den: u64,
}

impl Frac {
    /// `num / den`; a zero denominator gives `0/1`.
    pub const fn new(num: u64, den: u64) -> Self {
        if den == 0 {
            Self { num: 0, den: 1 }
        } else {
            Self { num, den }
        }
    }

    /// Compares by cross-multiplication (no floating point).
    pub fn cmp_frac(self, other: Self) -> Ordering {
        (u128::from(self.num) * u128::from(other.den))
            .cmp(&(u128::from(other.num) * u128::from(self.den)))
    }

    /// `self >= other`.
    pub fn at_least(self, other: Self) -> bool {
        self.cmp_frac(other) != Ordering::Less
    }
}

/// Dice coefficient of two multisets: `2·|A ∩ B| / (|A| + |B|)`. Two empty multisets give 1.
pub fn dice<T: Ord>(a: &[T], b: &[T]) -> Frac {
    if a.is_empty() && b.is_empty() {
        return Frac::new(1, 1);
    }
    let mut count: BTreeMap<&T, i64> = BTreeMap::new();
    for x in a {
        *count.entry(x).or_default() += 1;
    }
    let mut common = 0_u64;
    for y in b {
        if let Some(c) = count.get_mut(y)
            && *c > 0
        {
            *c -= 1;
            common += 1;
        }
    }
    let total = u64::try_from(a.len() + b.len()).unwrap_or(u64::MAX);
    Frac::new(2 * common, total)
}

/// One step of an alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// `a[i]` and `b[j]` are equal and aligned.
    Equal(usize, usize),
    /// `a[i]` is unaligned.
    Old(usize),
    /// `b[j]` is unaligned.
    New(usize),
}

/// Longest-common-subsequence alignment of `a` and `b` (Level 2 step 1, Level 3 text ops).
///
/// The common prefix and suffix are aligned first; the middle is aligned with a dynamic
/// program if it has at most `cell_limit` cells (D-03: a count, never time), otherwise the
/// whole middle is left unaligned (reported, more changes, never fewer). Backtracking prefers
/// a diagonal step, then an old-side step, so the result is unique (D-11).
pub fn lcs<T: Eq>(a: &[T], b: &[T], cell_limit: u64) -> (Vec<Step>, bool) {
    let mut pre = 0;
    while pre < a.len() && pre < b.len() && a[pre] == b[pre] {
        pre += 1;
    }
    let mut suf = 0;
    while suf < a.len() - pre && suf < b.len() - pre && a[a.len() - 1 - suf] == b[b.len() - 1 - suf]
    {
        suf += 1;
    }
    let mut steps: Vec<Step> = (0..pre).map(|i| Step::Equal(i, i)).collect();
    let (ma, mb) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
    let (n, m) = (ma.len(), mb.len());
    let cells =
        u64::try_from(n.saturating_add(1).saturating_mul(m.saturating_add(1))).unwrap_or(u64::MAX);
    let mut limited = false;
    if n > 0 && m > 0 && cells <= cell_limit {
        // dp[i][j] = LCS length of ma[i..] and mb[j..].
        let w = m + 1;
        let mut dp = vec![0_u32; (n + 1) * w];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                dp[i * w + j] = if ma[i] == mb[j] {
                    dp[(i + 1) * w + j + 1] + 1
                } else {
                    dp[(i + 1) * w + j].max(dp[i * w + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n && j < m {
            if ma[i] == mb[j] && dp[i * w + j] == dp[(i + 1) * w + j + 1] + 1 {
                steps.push(Step::Equal(pre + i, pre + j));
                i += 1;
                j += 1;
            } else if dp[(i + 1) * w + j] >= dp[i * w + j + 1] {
                steps.push(Step::Old(pre + i));
                i += 1;
            } else {
                steps.push(Step::New(pre + j));
                j += 1;
            }
        }
        steps.extend((i..n).map(|x| Step::Old(pre + x)));
        steps.extend((j..m).map(|x| Step::New(pre + x)));
    } else {
        limited = n > 0 && m > 0;
        steps.extend((0..n).map(|x| Step::Old(pre + x)));
        steps.extend((0..m).map(|x| Step::New(pre + x)));
    }
    steps.extend((0..suf).map(|k| Step::Equal(a.len() - suf + k, b.len() - suf + k)));
    (steps, limited)
}

/// The gaps of an alignment: maximal runs of unaligned old and new indices between two
/// aligned pairs, in order.
pub fn gaps(steps: &[Step]) -> Vec<(Vec<usize>, Vec<usize>)> {
    let mut out = Vec::new();
    let mut cur: (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
    for s in steps {
        match *s {
            Step::Equal(..) => {
                if !cur.0.is_empty() || !cur.1.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            Step::Old(i) => cur.0.push(i),
            Step::New(j) => cur.1.push(j),
        }
    }
    if !cur.0.is_empty() || !cur.1.is_empty() {
        out.push(cur);
    }
    out
}

/// Greedy pairing of candidates by similarity descending, then by the (old, new) keys
/// (`ANALYSIS_SPEC.md` §f.3 step 3, D-11). Only pairs with `sim >= theta` are kept; each old
/// and each new element is used at most once.
pub fn greedy<K: Ord + Clone>(mut cands: Vec<(Frac, K, K)>, theta: Frac) -> Vec<(K, K)> {
    cands.retain(|(s, _, _)| s.at_least(theta));
    cands.sort_by(|x, y| {
        y.0.cmp_frac(x.0)
            .then_with(|| x.1.cmp(&y.1))
            .then_with(|| x.2.cmp(&y.2))
    });
    let mut used_a = std::collections::BTreeSet::new();
    let mut used_b = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for (_, a, b) in cands {
        if used_a.contains(&a) || used_b.contains(&b) {
            continue;
        }
        used_a.insert(a.clone());
        used_b.insert(b.clone());
        out.push((a, b));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dice_is_exact() {
        assert_eq!(dice(&[1, 2, 3], &[1, 2, 4]), Frac::new(4, 6));
        assert_eq!(
            dice(&[1, 1], &[1]).cmp_frac(Frac::new(2, 3)),
            Ordering::Equal
        );
        assert_eq!(dice::<u8>(&[], &[]), Frac::new(1, 1));
        assert!(Frac::new(4, 5).at_least(Frac::new(8, 10)));
        assert!(!Frac::new(3, 5).at_least(Frac::new(4, 5)));
    }

    #[test]
    fn lcs_aligns_and_is_unique() {
        let (s, lim) = lcs(&[1, 2, 3, 4], &[1, 3, 4, 5], 1000);
        assert!(!lim);
        assert_eq!(
            s,
            vec![
                Step::Equal(0, 0),
                Step::Old(1),
                Step::Equal(2, 1),
                Step::Equal(3, 2),
                Step::New(3)
            ]
        );
        let (s2, _) = lcs(&[1, 2, 3, 4], &[1, 3, 4, 5], 1000);
        assert_eq!(s, s2);
        let (s3, lim3) = lcs(&[1, 2, 9, 3], &[1, 7, 8, 3], 1);
        assert!(lim3);
        assert_eq!(gaps(&s3), vec![(vec![1, 2], vec![1, 2])]);
    }

    #[test]
    fn greedy_is_deterministic() {
        let c = vec![
            (Frac::new(1, 2), "a", "x"),
            (Frac::new(1, 1), "a", "y"),
            (Frac::new(1, 1), "b", "y"),
            (Frac::new(1, 3), "b", "x"),
        ];
        assert_eq!(greedy(c, Frac::new(1, 2)), vec![("a", "y")]);
    }
}
