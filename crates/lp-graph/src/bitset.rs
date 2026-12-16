//! A small fixed-size bitset over dense `u32` indices (ARCHITECTURE §21: "bitsets").
//!
//! Written here instead of taking a dependency (POLICIES §2.1 allows MIT/Apache crates, but a
//! 100-line bitset is cheaper to review than a dependency). Iteration is always in ascending
//! index order, so results never depend on hashing (D-01).

/// A set of indices `0..len`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct BitSet {
    words: Vec<u64>,
    len: usize,
}

impl BitSet {
    /// An empty set over `0..len`.
    pub fn new(len: usize) -> Self {
        Self {
            words: vec![0; len.div_ceil(64)],
            len,
        }
    }

    /// The set `{ i in 0..len : f(i) }`, built a word at a time.
    pub fn from_fn(len: usize, mut f: impl FnMut(usize) -> bool) -> Self {
        let mut words = vec![0_u64; len.div_ceil(64)];
        for (wi, w) in words.iter_mut().enumerate() {
            let base = wi * 64;
            let mut x = 0_u64;
            for b in 0..64.min(len - base) {
                x |= u64::from(f(base + b)) << b;
            }
            *w = x;
        }
        Self { words, len }
    }

    /// The universe size.
    pub const fn universe(&self) -> usize {
        self.len
    }

    /// Adds `i`; returns `true` if it was not in the set. Indices outside the universe are
    /// ignored (returns `false`).
    pub fn insert(&mut self, i: usize) -> bool {
        let Some(w) = self.words.get_mut(i / 64) else {
            return false;
        };
        let bit = 1_u64 << (i % 64);
        let new = *w & bit == 0;
        *w |= bit;
        new
    }

    /// Removes `i`.
    pub fn remove(&mut self, i: usize) {
        if let Some(w) = self.words.get_mut(i / 64) {
            *w &= !(1_u64 << (i % 64));
        }
    }

    /// `true` if `i` is in the set.
    pub fn contains(&self, i: usize) -> bool {
        self.words
            .get(i / 64)
            .is_some_and(|w| w & (1_u64 << (i % 64)) != 0)
    }

    /// Number of elements.
    pub fn count(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    /// `true` if empty.
    pub fn is_empty(&self) -> bool {
        self.words.iter().all(|w| *w == 0)
    }

    /// `self |= other`; returns `true` if `self` changed. Universes must match (the shorter
    /// one wins otherwise).
    pub fn union_with(&mut self, other: &Self) -> bool {
        let mut changed = false;
        for (a, b) in self.words.iter_mut().zip(&other.words) {
            let n = *a | *b;
            changed |= n != *a;
            *a = n;
        }
        changed
    }

    /// `self &= !other`.
    pub fn subtract(&mut self, other: &Self) {
        for (a, b) in self.words.iter_mut().zip(&other.words) {
            *a &= !*b;
        }
    }

    /// `self &= other`.
    pub fn intersect_with(&mut self, other: &Self) {
        for (a, b) in self.words.iter_mut().zip(&other.words) {
            *a &= *b;
        }
    }

    /// `true` if every element of `self` is in `other`.
    pub fn is_subset(&self, other: &Self) -> bool {
        self.words
            .iter()
            .zip(other.words.iter().chain(std::iter::repeat(&0)))
            .all(|(a, b)| a & !b == 0)
    }

    /// Adds every index of the universe.
    pub fn fill(&mut self) {
        for w in &mut self.words {
            *w = u64::MAX;
        }
        let rem = self.len % 64;
        if rem != 0
            && let Some(last) = self.words.last_mut()
        {
            *last = (1_u64 << rem) - 1;
        }
    }

    /// The elements in ascending order.
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.words.iter().enumerate().flat_map(|(wi, &w)| {
            let mut w = w;
            std::iter::from_fn(move || {
                if w == 0 {
                    return None;
                }
                let tz = w.trailing_zeros() as usize;
                w &= w - 1;
                Some(wi * 64 + tz)
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_operations() {
        let mut a = BitSet::new(130);
        assert!(a.insert(0));
        assert!(a.insert(64));
        assert!(a.insert(129));
        assert!(!a.insert(129));
        assert!(!a.insert(500));
        assert_eq!(a.iter().collect::<Vec<_>>(), vec![0, 64, 129]);
        assert_eq!(a.count(), 3);
        let mut b = BitSet::new(130);
        b.insert(64);
        assert!(b.is_subset(&a));
        assert!(!a.is_subset(&b));
        a.subtract(&b);
        assert!(!a.contains(64));
        assert!(a.union_with(&b));
        assert!(!a.union_with(&b));
        a.intersect_with(&b);
        assert_eq!(a.iter().collect::<Vec<_>>(), vec![64]);
        a.remove(64);
        assert!(a.is_empty());
        let odd = BitSet::from_fn(130, |i| i % 2 == 1);
        assert_eq!(odd.count(), 65);
        assert!(odd.contains(129) && !odd.contains(128));
        assert_eq!(odd.universe(), 130);
        assert!(BitSet::from_fn(0, |_| true).is_empty());
        let mut f = BitSet::new(70);
        f.fill();
        assert_eq!(f.count(), 70);
        assert_eq!(f.universe(), 70);
    }
}
