//! Sorting and filtering on index vectors – entries are never moved.

use crate::listing::Listing;
use rayon::prelude::*;
use std::cmp::Ordering;

/// Above this many entries sorting and filtering run in parallel.
const PARALLEL_THRESHOLD: usize = 20_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Size,
    Modified,
    Type,
}

/// Natural, case-insensitive comparison of lowercase names ("file2" < "file10"),
/// close to Explorer's StrCmpLogicalW ordering.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        let (ca, cb) = (a[i], b[j]);
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            // Compare the numeric runs by value: skip leading zeros, then length, then digits.
            let si = i;
            let sj = j;
            while i < a.len() && a[i] == b'0' {
                i += 1;
            }
            while j < b.len() && b[j] == b'0' {
                j += 1;
            }
            let (ni, nj) = (i, j);
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let ord = (i - ni)
                .cmp(&(j - nj))
                .then_with(|| a[ni..i].cmp(&b[nj..j]))
                .then_with(|| (i - si).cmp(&(j - sj)));
            if ord != Ordering::Equal {
                return ord;
            }
        } else {
            if ca != cb {
                return ca.cmp(&cb);
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

fn compare(l: &Listing, x: u32, y: u32, key: SortKey) -> Ordering {
    let (ex, ey) = (&l.entries[x as usize], &l.entries[y as usize]);
    // Folders always first, independent of the sort direction.
    let by_kind = ey.is_dir().cmp(&ex.is_dir());
    if by_kind != Ordering::Equal {
        return by_kind;
    }
    let by_name = || natural_cmp(l.lower(x as usize), l.lower(y as usize));
    match key {
        SortKey::Name => by_name(),
        SortKey::Size => ex.size.cmp(&ey.size).then_with(by_name),
        SortKey::Modified => ex.mtime.cmp(&ey.mtime).then_with(by_name),
        SortKey::Type => l.ext(x as usize).cmp(l.ext(y as usize)).then_with(by_name),
    }
}

/// Returns the entry indices of `l` sorted by `key`.
pub fn sorted_indices(l: &Listing, key: SortKey, descending: bool) -> Vec<u32> {
    let mut idx: Vec<u32> = (0..l.len() as u32).collect();
    let cmp = |a: &u32, b: &u32| {
        let ord = compare(l, *a, *b, key);
        let ord = if descending && l.entries[*a as usize].is_dir() == l.entries[*b as usize].is_dir() {
            ord.reverse()
        } else {
            ord
        };
        ord.then_with(|| a.cmp(b))
    };
    if idx.len() >= PARALLEL_THRESHOLD {
        idx.par_sort_unstable_by(cmp);
    } else {
        idx.sort_unstable_by(cmp);
    }
    idx
}

/// A compiled filter: plain substring or wildcard pattern (`*`, `?`), case-insensitive.
pub enum Filter {
    Substring(memchr::memmem::Finder<'static>),
    Wildcard(Vec<u8>),
}

impl Filter {
    pub fn new(text: &str) -> Option<Self> {
        let lower = text.trim().to_lowercase();
        if lower.is_empty() {
            return None;
        }
        if lower.contains(['*', '?']) {
            Some(Filter::Wildcard(lower.into_bytes()))
        } else {
            Some(Filter::Substring(memchr::memmem::Finder::new(lower.as_bytes()).into_owned()))
        }
    }

    pub fn matches(&self, name_lower: &str) -> bool {
        match self {
            Filter::Substring(f) => f.find(name_lower.as_bytes()).is_some(),
            Filter::Wildcard(p) => wildcard_match(p, name_lower.as_bytes()),
        }
    }
}

/// Iterative `*`/`?` matcher with single backtracking point (linear in practice).
fn wildcard_match(pattern: &[u8], text: &[u8]) -> bool {
    let (mut p, mut t) = (0, 0);
    let (mut star, mut mark) = (usize::MAX, 0);
    while t < text.len() {
        if p < pattern.len() && (pattern[p] == b'?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == b'*' {
            star = p;
            mark = t;
            p += 1;
        } else if star != usize::MAX {
            p = star + 1;
            mark += 1;
            t = mark;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == b'*' {
        p += 1;
    }
    p == pattern.len()
}

/// Keeps the order of `order`, returns only the indices whose name matches.
pub fn filter_indices(l: &Listing, order: &[u32], filter: &Filter) -> Vec<u32> {
    if order.len() >= PARALLEL_THRESHOLD {
        order.par_iter().copied().filter(|&i| filter.matches(l.lower(i as usize))).collect()
    } else {
        order.iter().copied().filter(|&i| filter.matches(l.lower(i as usize))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order() {
        let mut v = vec!["file10", "file2", "file1", "file02", "a", "file"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, ["a", "file", "file1", "file2", "file02", "file10"]);
    }

    #[test]
    fn wildcards() {
        assert!(wildcard_match(b"*.txt", b"notes.txt"));
        assert!(wildcard_match(b"f?le*", b"file_001.rs"));
        assert!(!wildcard_match(b"*.txt", b"notes.txt.bak"));
    }
}
