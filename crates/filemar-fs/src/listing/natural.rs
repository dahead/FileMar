//! Natural name order ("file2" < "file10", close to Explorer's `StrCmpLogicalW`): the comparison and the
//! 16-byte prefix key stored per item, which must agree with it, kept together.

use std::cmp::Ordering;

/// Natural, case-insensitive comparison of lowercase names ("file2" < "file10"), close to Explorer's
/// `StrCmpLogicalW`: digit runs compare by value, then by length (fewer leading zeros first).
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    // Equal prefixes compare equal, so skip them quickly; if the first difference is inside a digit run,
    // start at the beginning of that run so the numbers are compared as a whole.
    let mut start = common_prefix(a, b);
    while start > 0 && a[start - 1].is_ascii_digit() {
        start -= 1;
    }
    let (mut i, mut j) = (start, start);
    while i < a.len() && j < b.len() {
        let (ca, cb) = (a[i], b[j]);
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let (si, sj) = (i, j);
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
            let ord =
                (i - ni).cmp(&(j - nj)).then_with(|| a[ni..i].cmp(&b[nj..j])).then_with(|| (i - si).cmp(&(j - sj)));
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

/// Length of the common prefix of `a` and `b`, compared 8 bytes at a time.
fn common_prefix(a: &[u8], b: &[u8]) -> usize {
    let n = a.len().min(b.len());
    let mut i = 0;
    while i + 8 <= n {
        let x = u64::from_le_bytes(a[i..i + 8].try_into().expect("8 bytes"));
        let y = u64::from_le_bytes(b[i..i + 8].try_into().expect("8 bytes"));
        if x != y {
            return i + ((x ^ y).trailing_zeros() / 8) as usize;
        }
        i += 8;
    }
    while i < n && a[i] == b[i] {
        i += 1;
    }
    i
}

/// 16-byte prefix key (two `u64`, compared in order) whose order agrees with [`natural_cmp`]: if two keys differ, they compare like the
/// names. Encoding of the lowercase name: plain bytes as they are; a digit run as `0x30`, number of
/// significant digits + 1, the significant digits, number of leading zeros + 1; zero padding at the end.
pub(crate) fn natural_key(lower: &str) -> [u64; 2] {
    const LEN: usize = 16;
    let s = lower.as_bytes();
    let mut out = [0u8; LEN];
    let mut n = 0;
    let mut push = |b: u8, n: &mut usize| {
        if *n < LEN {
            out[*n] = b;
            *n += 1;
        }
    };
    let mut i = 0;
    while i < s.len() && n < LEN {
        if !s[i].is_ascii_digit() {
            push(s[i], &mut n);
            i += 1;
            continue;
        }
        let start = i;
        while i < s.len() && s[i] == b'0' {
            i += 1;
        }
        let significant = i;
        while i < s.len() && s[i].is_ascii_digit() {
            i += 1;
        }
        push(b'0', &mut n);
        push((i - significant + 1).min(255) as u8, &mut n);
        for &d in &s[significant..i] {
            push(d, &mut n);
        }
        push((significant - start + 1).min(255) as u8, &mut n);
    }
    let (hi, lo) = out.split_at(8);
    [u64::from_be_bytes(hi.try_into().expect("8 bytes")), u64::from_be_bytes(lo.try_into().expect("8 bytes"))]
}
