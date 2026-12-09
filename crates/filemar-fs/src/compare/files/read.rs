//! Reading for the comparison: two files side by side in large blocks, and BLAKE3 hashes of a file's start or
//! whole. Every block checks the control (pause, cancel) and reports its bytes.

use crate::control::Control;
use crate::transfer::Progress;
use std::io::{self, Read};
use std::path::Path;

/// The BLAKE3 hash of a file's content (or of its start).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ContentHash([u8; 32]);

/// Shown as lowercase hex of the whole hash.
impl std::fmt::Display for ContentHash {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&crate::usage::to_hex(&self.0))
    }
}

impl ContentHash {
    /// Lowercase hex of the hash's first `bytes` bytes, a short tag for display.
    pub fn short_hex(&self, bytes: usize) -> String {
        crate::usage::to_hex(&self.0[..bytes.min(self.0.len())])
    }

    /// The first eight bytes as a number: hashes in the order of their hex texts, as far as those bytes go.
    pub fn order_key(&self) -> u64 {
        self.0.iter().take(8).fold(0, |n, &b| n << 8 | u64::from(b))
    }
}

impl From<blake3::Hash> for ContentHash {
    fn from(hash: blake3::Hash) -> Self {
        ContentHash(*hash.as_bytes())
    }
}

/// One of the two files of a pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    A,
    B,
}

/// Hashing a file ran to its end or was cancelled.
pub(super) enum Hashed {
    Done(ContentHash),
    Cancelled,
}

/// Bytes read per file and step.
const BLOCK: usize = 1 << 20;

/// The outcome of comparing two files of one size.
pub(super) enum Pair {
    /// Equal; the first file's hash.
    Same(ContentHash),
    /// Different from this offset on.
    DifferentAt(u64),
    Cancelled,
}

/// Compares `a` and `b` (both `size` bytes by their metadata) block by block, hashing `a` on the way. An error
/// names the file it came from.
pub(super) fn compare_pair(
    a: &Path,
    b: &Path,
    size: u64,
    control: &Control,
    progress: &Progress,
) -> Result<Pair, (Side, io::Error)> {
    let mut fa = crate::usage::open_regular(a).map_err(|e| (Side::A, e))?;
    let mut fb = crate::usage::open_regular(b).map_err(|e| (Side::B, e))?;
    let block = BLOCK.min(usize::try_from(size).unwrap_or(BLOCK)).max(1);
    let (mut ba, mut bb) = (vec![0u8; block], vec![0u8; block]);
    let mut hasher = blake3::Hasher::new();
    let mut offset = 0u64;
    loop {
        if control.checkpoint().is_err() {
            return Ok(Pair::Cancelled);
        }
        let na = fill(&mut fa, &mut ba).map_err(|e| (Side::A, e))?;
        let nb = fill(&mut fb, &mut bb).map_err(|e| (Side::B, e))?;
        progress.add_bytes((na + nb) as u64);
        let n = na.min(nb);
        if let Some(i) = first_difference(&ba[..n], &bb[..n]) {
            return Ok(Pair::DifferentAt(offset + i as u64));
        }
        if na != nb {
            // One file ended earlier (it changed since its size was read).
            return Ok(Pair::DifferentAt(offset + n as u64));
        }
        if na == 0 {
            return Ok(Pair::Same(hasher.finalize().into()));
        }
        hasher.update(&ba[..na]);
        offset += na as u64;
    }
}

/// The BLAKE3 hash of the first `limit` bytes of `path`. Bytes before `count_from` are not
/// reported to `progress` (an earlier pass counted them).
pub(super) fn hash_file(
    path: &Path,
    limit: u64,
    count_from: u64,
    control: &Control,
    progress: &Progress,
) -> io::Result<Hashed> {
    let mut file = crate::usage::open_regular(path)?.take(limit);
    let mut buf = vec![0u8; BLOCK.min(usize::try_from(limit).unwrap_or(BLOCK)).max(1)];
    let mut hasher = blake3::Hasher::new();
    let mut offset = 0u64;
    loop {
        if control.checkpoint().is_err() {
            return Ok(Hashed::Cancelled);
        }
        let n = fill(&mut file, &mut buf)?;
        if n == 0 {
            return Ok(Hashed::Done(hasher.finalize().into()));
        }
        hasher.update(&buf[..n]);
        let end = offset + n as u64;
        progress.add_bytes(end.saturating_sub(offset.max(count_from)));
        offset = end;
    }
}

/// Reads until `buf` is full or the file ends; the bytes read.
fn fill(file: &mut impl Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match file.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}

/// The first offset where `a` and `b` (same length) differ: equal blocks cost one `memcmp`.
fn first_difference(a: &[u8], b: &[u8]) -> Option<usize> {
    if a == b { None } else { a.iter().zip(b).position(|(x, y)| x != y) }
}
