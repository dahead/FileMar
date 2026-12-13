//! What changes between an old and a new name, for the preview's highlights: a character diff (longest common
//! subsequence after the common start and end are cut off), with single kept characters between changes counted as
//! changed, so "a_b_c" → "x-y-z" shows one change and not five.

use std::ops::Range;

/// The changed parts of a name pair as byte ranges: in the old name what is dropped or replaced, in the new name
/// what is new. Both are empty when the names are equal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NameDiff {
    pub removed: Vec<Range<usize>>,
    pub added: Vec<Range<usize>>,
}

/// One step of the alignment of the middle parts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    /// A character of both names.
    Kept,
    /// A character only of the old name.
    Removed,
    /// A character only of the new name.
    Added,
}

/// Beyond this many cells (old × new characters of the middle parts) the whole middle counts as changed.
const MAX_CELLS: usize = 250_000;

/// The changes from `old` to `new`.
pub fn diff(old: &str, new: &str) -> NameDiff {
    let a: Vec<(usize, char)> = old.char_indices().collect();
    let b: Vec<(usize, char)> = new.char_indices().collect();
    let prefix = a.iter().zip(&b).take_while(|(x, y)| x.1 == y.1).count();
    let rest = a.len().min(b.len()) - prefix;
    let suffix = a.iter().rev().zip(b.iter().rev()).take(rest).take_while(|(x, y)| x.1 == y.1).count();
    let (ma, mb) = (&a[prefix..a.len() - suffix], &b[prefix..b.len() - suffix]);
    let mut steps = align(ma, mb);
    absorb_islands(&mut steps);
    let end = |chars: &[(usize, char)], text: &str, i: usize| chars.get(i).map_or(text.len(), |c| c.0);
    let mut out = NameDiff::default();
    let (mut i, mut j) = (prefix, prefix);
    for step in steps {
        match step {
            Step::Kept => {
                i += 1;
                j += 1;
            }
            Step::Removed => {
                push(&mut out.removed, a[i].0..end(&a, old, i + 1));
                i += 1;
            }
            Step::Added => {
                push(&mut out.added, b[j].0..end(&b, new, j + 1));
                j += 1;
            }
        }
    }
    out
}

/// Adds `range`, merged with the last one when they touch.
fn push(ranges: &mut Vec<Range<usize>>, range: Range<usize>) {
    match ranges.last_mut() {
        Some(last) if last.end == range.start => last.end = range.end,
        _ => ranges.push(range),
    }
}

/// The steps from `a` to `b` along a longest common subsequence.
fn align(a: &[(usize, char)], b: &[(usize, char)]) -> Vec<Step> {
    let (n, m) = (a.len(), b.len());
    if n == 0 || m == 0 || n * m > MAX_CELLS {
        return std::iter::repeat_n(Step::Removed, n).chain(std::iter::repeat_n(Step::Added, m)).collect();
    }
    // lcs[i][j]: length of the longest common subsequence of a[i..] and b[j..].
    let w = m + 1;
    let mut lcs = vec![0u16; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i * w + j] = if a[i].1 == b[j].1 {
                lcs[(i + 1) * w + j + 1] + 1
            } else {
                lcs[(i + 1) * w + j].max(lcs[i * w + j + 1])
            };
        }
    }
    let mut steps = Vec::with_capacity(n + m);
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if a[i].1 == b[j].1 {
            steps.push(Step::Kept);
            i += 1;
            j += 1;
        } else if lcs[(i + 1) * w + j] >= lcs[i * w + j + 1] {
            steps.push(Step::Removed);
            i += 1;
        } else {
            steps.push(Step::Added);
            j += 1;
        }
    }
    steps.extend(std::iter::repeat_n(Step::Removed, n - i));
    steps.extend(std::iter::repeat_n(Step::Added, m - j));
    steps
}

/// A single kept character with changes on both sides becomes a change (removed and added again).
fn absorb_islands(steps: &mut Vec<Step>) {
    let mut out = Vec::with_capacity(steps.len());
    for (k, &step) in steps.iter().enumerate() {
        let island = step == Step::Kept
            && k > 0
            && steps[k - 1] != Step::Kept
            && steps.get(k + 1).is_some_and(|s| *s != Step::Kept);
        if island {
            out.extend([Step::Removed, Step::Added]);
        } else {
            out.push(step);
        }
    }
    *steps = out;
}
