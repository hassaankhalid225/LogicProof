//! SCL/ST line diff with intra-line highlights (FR-051; `DESIGN_NOTES.md` RD-08, RD-09).
//!
//! Lines: Myers' O((N+M)D) shortest edit script (Myers 1986), with a deterministic tie rule
//! (prefer deletion before insertion) and an edit-distance cap; above the cap the differing
//! middle is shown as one replaced block. Within a replaced block the k-th removed line is
//! paired with the k-th added line and their tokens are compared with a longest common
//! subsequence, so the changed part of a line is marked.

/// One token run of a line: unchanged or changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seg {
    /// The text.
    pub text: String,
    /// Changed (removed on the old side, added on the new side).
    pub changed: bool,
}

/// One row of a side-by-side line diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineRow {
    /// The same line on both sides (old and new line numbers).
    Same {
        /// Old line number (1-based).
        old: usize,
        /// New line number (1-based).
        new: usize,
        /// Text.
        text: String,
    },
    /// A changed line pair, or a line only on one side.
    Change {
        /// Old line number and segments, if the old side has a line here.
        old: Option<(usize, Vec<Seg>)>,
        /// New line number and segments, if the new side has a line here.
        new: Option<(usize, Vec<Seg>)>,
    },
}

/// A side-by-side line diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextDiff {
    /// Rows in order.
    pub rows: Vec<LineRow>,
    /// Lines removed (old side only or changed).
    pub removed: usize,
    /// Lines added.
    pub added: usize,
    /// Lines unchanged.
    pub same: usize,
    /// The edit distance exceeded the cap: the differing middle is one block.
    pub coarse: bool,
}

/// Edit-distance cap of the line diff.
pub const MAX_EDITS: usize = 1000;
/// Token cap per line pair for intra-line highlights.
const MAX_TOKENS: usize = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Keep,
    Del,
    Ins,
}

fn iz(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX / 4)
}

fn uz(n: i64) -> usize {
    usize::try_from(n).unwrap_or(0)
}

/// Myers' algorithm; `None` above `max_d` edits. Memory O(D²): each round keeps only the
/// diagonals it can reach.
fn myers<T: PartialEq>(a: &[T], b: &[T], max_d: usize) -> Option<Vec<Op>> {
    let (n, m) = (iz(a.len()), iz(b.len()));
    if n + m == 0 {
        return Some(Vec::new());
    }
    let limit = uz(n + m).min(max_d);
    // `v` is indexed by diagonal k + off; `trace[d]` holds v[k] for k in -d-1..=d+1 as it was
    // before round d.
    let off = iz(limit) + 2;
    let mut v = vec![0i64; uz(2 * off + 1)];
    let mut trace: Vec<Vec<i64>> = Vec::new();
    let at = |k: i64| uz(k + off);
    for d in 0..=iz(limit) {
        trace.push(v[at(-d - 1)..=at(d + 1)].to_vec());
        let mut k = -d;
        while k <= d {
            let mut x = if k == -d || (k != d && v[at(k - 1)] < v[at(k + 1)]) {
                v[at(k + 1)]
            } else {
                v[at(k - 1)] + 1
            };
            let mut y = x - k;
            while x < n && y < m && a[uz(x)] == b[uz(y)] {
                x += 1;
                y += 1;
            }
            v[at(k)] = x;
            if x >= n && y >= m {
                return Some(backtrack(&trace, n, m));
            }
            k += 2;
        }
    }
    None
}

fn backtrack(trace: &[Vec<i64>], n: i64, m: i64) -> Vec<Op> {
    let mut ops = Vec::new();
    let (mut x, mut y) = (n, m);
    for (d, v) in trace.iter().enumerate().rev() {
        let d = iz(d);
        let k = x - y;
        let get = |k: i64| v.get(uz(k + d + 1)).copied().unwrap_or(0);
        let prev_k = if k == -d || (k != d && get(k - 1) < get(k + 1)) {
            k + 1
        } else {
            k - 1
        };
        let (prev_x, prev_y) = if d == 0 {
            (0, 0)
        } else {
            let px = get(prev_k);
            (px, px - prev_k)
        };
        while x > prev_x && y > prev_y {
            ops.push(Op::Keep);
            x -= 1;
            y -= 1;
        }
        if d > 0 {
            ops.push(if x == prev_x { Op::Ins } else { Op::Del });
        }
        x = prev_x;
        y = prev_y;
    }
    ops.reverse();
    ops
}

/// Tokens: identifier-like runs, whitespace runs, single other characters.
fn tokens(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let class = |c: char| {
        if c.is_alphanumeric() || c == '_' || c == '#' {
            1
        } else if c.is_whitespace() {
            2
        } else {
            3
        }
    };
    let mut last = 0;
    for c in s.chars() {
        let k = class(c);
        match out.last_mut() {
            Some(t) if k == last && k != 3 => t.push(c),
            _ => out.push(c.to_string()),
        }
        last = k;
    }
    out
}

fn merge(segs: Vec<Seg>) -> Vec<Seg> {
    let mut out: Vec<Seg> = Vec::new();
    for s in segs {
        match out.last_mut() {
            Some(l) if l.changed == s.changed => l.text.push_str(&s.text),
            _ => out.push(s),
        }
    }
    out
}

/// Intra-line highlights of a line pair: (old segments, new segments).
pub fn intra(old: &str, new: &str) -> (Vec<Seg>, Vec<Seg>) {
    let a = tokens(old);
    let b = tokens(new);
    let whole = |s: &str| {
        vec![Seg {
            text: s.to_owned(),
            changed: true,
        }]
    };
    if a.len() > MAX_TOKENS || b.len() > MAX_TOKENS {
        return (whole(old), whole(new));
    }
    let Some(ops) = myers(&a, &b, MAX_TOKENS) else {
        return (whole(old), whole(new));
    };
    let (mut i, mut j) = (0, 0);
    let (mut so, mut sn) = (Vec::new(), Vec::new());
    for op in ops {
        match op {
            Op::Keep => {
                so.push(Seg {
                    text: a[i].clone(),
                    changed: false,
                });
                sn.push(Seg {
                    text: b[j].clone(),
                    changed: false,
                });
                i += 1;
                j += 1;
            }
            Op::Del => {
                so.push(Seg {
                    text: a[i].clone(),
                    changed: true,
                });
                i += 1;
            }
            Op::Ins => {
                sn.push(Seg {
                    text: b[j].clone(),
                    changed: true,
                });
                j += 1;
            }
        }
    }
    (merge(so), merge(sn))
}

impl TextDiff {
    /// Diffs two texts line by line.
    pub fn new(old: &str, new: &str) -> Self {
        let a: Vec<&str> = old.lines().collect();
        let b: Vec<&str> = new.lines().collect();
        // Common prefix and suffix first: cheap, and keeps the cap for the real middle.
        let pre = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
        let suf = a[pre..]
            .iter()
            .rev()
            .zip(b[pre..].iter().rev())
            .take_while(|(x, y)| x == y)
            .count();
        let (ma, mb) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
        let (ops, coarse) = if let Some(o) = myers(ma, mb, MAX_EDITS) {
            (o, false)
        } else {
            let mut o = vec![Op::Del; ma.len()];
            o.extend(std::iter::repeat_n(Op::Ins, mb.len()));
            (o, true)
        };
        let mut all = vec![Op::Keep; pre];
        all.extend(ops);
        all.extend(std::iter::repeat_n(Op::Keep, suf));
        let mut d = Self {
            rows: Vec::new(),
            removed: 0,
            added: 0,
            same: 0,
            coarse,
        };
        let (mut i, mut j, mut k) = (0usize, 0usize, 0usize);
        while k < all.len() {
            if all[k] == Op::Keep {
                d.rows.push(LineRow::Same {
                    old: i + 1,
                    new: j + 1,
                    text: a[i].to_owned(),
                });
                d.same += 1;
                i += 1;
                j += 1;
                k += 1;
                continue;
            }
            // A block of deletions and insertions: pair them in order.
            let mut dels = Vec::new();
            let mut inss = Vec::new();
            while k < all.len() && all[k] != Op::Keep {
                if all[k] == Op::Del {
                    dels.push(i);
                    i += 1;
                } else {
                    inss.push(j);
                    j += 1;
                }
                k += 1;
            }
            d.removed += dels.len();
            d.added += inss.len();
            for r in 0..dels.len().max(inss.len()) {
                let (o, n) = (dels.get(r), inss.get(r));
                let row = match (o, n) {
                    (Some(&oi), Some(&ni)) => {
                        let (so, sn) = intra(a[oi], b[ni]);
                        LineRow::Change {
                            old: Some((oi + 1, so)),
                            new: Some((ni + 1, sn)),
                        }
                    }
                    (Some(&oi), None) => LineRow::Change {
                        old: Some((
                            oi + 1,
                            vec![Seg {
                                text: a[oi].to_owned(),
                                changed: true,
                            }],
                        )),
                        new: None,
                    },
                    (None, Some(&ni)) => LineRow::Change {
                        old: None,
                        new: Some((
                            ni + 1,
                            vec![Seg {
                                text: b[ni].to_owned(),
                                changed: true,
                            }],
                        )),
                    },
                    (None, None) => continue,
                };
                d.rows.push(row);
            }
        }
        d
    }

    /// `true` if the texts are equal line by line.
    pub fn is_empty(&self) -> bool {
        self.removed == 0 && self.added == 0
    }

    /// Plain-text form with markers (`-`/`+` lines; `[-…-]` and `{+…+}` around changed parts),
    /// readable without colour.
    pub fn to_marked_text(&self) -> String {
        let mut out = String::new();
        let segs = |v: &[Seg], open: &str, close: &str| {
            let mut s = String::new();
            for g in v {
                if g.changed {
                    s.push_str(open);
                    s.push_str(&g.text);
                    s.push_str(close);
                } else {
                    s.push_str(&g.text);
                }
            }
            s
        };
        for r in &self.rows {
            match r {
                LineRow::Same { text, .. } => {
                    out.push_str("  ");
                    out.push_str(text);
                    out.push('\n');
                }
                LineRow::Change { old, new } => {
                    if let Some((_, v)) = old {
                        out.push_str("- ");
                        out.push_str(&segs(v, "[-", "-]"));
                        out.push('\n');
                    }
                    if let Some((_, v)) = new {
                        out.push_str("+ ");
                        out.push_str(&segs(v, "{+", "+}"));
                        out.push('\n');
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_texts_have_no_changes() {
        let d = TextDiff::new("a\nb\n", "a\nb\n");
        assert!(d.is_empty());
        assert_eq!(d.same, 2);
    }

    #[test]
    fn changed_line_is_paired_with_intra_line_marks() {
        let d = TextDiff::new(
            "x := 1;\n\"Q\" := \"a\" AND \"b\";\ny := 2;\n",
            "x := 1;\n\"Q\" := \"a\" OR \"b\";\ny := 2;\n",
        );
        assert_eq!((d.removed, d.added, d.same), (1, 1, 2));
        let t = d.to_marked_text();
        assert!(t.contains("- \"Q\" := \"a\" [-AND-] \"b\";"), "{t}");
        assert!(t.contains("+ \"Q\" := \"a\" {+OR+} \"b\";"), "{t}");
    }

    #[test]
    fn insertions_and_deletions() {
        let d = TextDiff::new("a\nb\nc\n", "a\nc\nd\n");
        assert_eq!((d.removed, d.added, d.same), (1, 1, 2));
        let t = d.to_marked_text();
        assert_eq!(t, "  a\n- [-b-]\n  c\n+ {+d+}\n");
        let e = TextDiff::new("", "x\n");
        assert_eq!(e.to_marked_text(), "+ {+x+}\n");
        let f = TextDiff::new("x\n", "");
        assert_eq!(f.to_marked_text(), "- [-x-]\n");
    }

    #[test]
    fn myers_gives_a_shortest_script() {
        let a: Vec<char> = "ABCABBA".chars().collect();
        let b: Vec<char> = "CBABAC".chars().collect();
        let ops = myers(&a, &b, 100).unwrap();
        let edits = ops.iter().filter(|o| **o != Op::Keep).count();
        assert_eq!(edits, 5);
        assert!(myers(&a, &b, 2).is_none());
    }

    #[test]
    fn coarse_above_the_cap() {
        let old: String = (0..1500)
            .map(|i| ["a", &i.to_string(), "\n"].concat())
            .collect();
        let new: String = (0..1500)
            .map(|i| ["b", &i.to_string(), "\n"].concat())
            .collect();
        let d = TextDiff::new(&old, &new);
        assert!(d.coarse);
        assert_eq!((d.removed, d.added), (1500, 1500));
    }
}
