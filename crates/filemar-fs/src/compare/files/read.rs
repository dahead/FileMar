//! Reading for the comparison: two files side by side in large blocks, and BLAKE3 hashes of a file's start or
//! whole. Every block checks the control (pause, cancel) and reports its bytes.

use crate::control::Control;
use crate::transfer::Progress;
use std::io::{self, Read};
use std::path::Path;

/// A BLAKE3 hash.
pub type Hash = [u8; 32];

/// Bytes read per file and step.
const BLOCK: usize = 1 << 20;

/// The outcome of comparing two files of one size.
pub(super) enum Pair {
    /// Equal; the first file's hash.
    Same(Hash),
    /// Different from this offset on.
    DifferentAt(u64),
    Cancelled,
}

/// Compares `a` and `b` (both `size` bytes by their metadata) block by block, hashing `a` on the way. An error
/// names the file (0 = `a`, 1 = `b`).
pub(super) fn compare_pair(
    a: &Path,
    b: &Path,
    size: u64,
    control: &Control,
    progress: &Progress,
) -> Result<Pair, (u8, io::Error)> {
    let mut fa = crate::usage::open_regular(a).map_err(|e| (0, e))?;
    let mut fb = crate::usage::open_regular(b).map_err(|e| (1, e))?;
    let block = BLOCK.min(usize::try_from(size).unwrap_or(BLOCK)).max(1);
    let (mut ba, mut bb) = (vec![0u8; block], vec![0u8; block]);
    let mut hasher = blake3::Hasher::new();
    let mut offset = 0u64;
    loop {
        if control.checkpoint().is_err() {
            return Ok(Pair::Cancelled);
        }
        let na = fill(&mut fa, &mut ba).map_err(|e| (0, e))?;
        let nb = fill(&mut fb, &mut bb).map_err(|e| (1, e))?;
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
            return Ok(Pair::Same(*hasher.finalize().as_bytes()));
        }
        hasher.update(&ba[..na]);
        offset += na as u64;
    }
}

/// The BLAKE3 hash of the first `limit` bytes of `path` (`None`: cancelled). Bytes before `count_from` are not
/// reported to `progress` (an earlier pass counted them).
pub(super) fn hash_file(
    path: &Path,
    limit: u64,
    count_from: u64,
    control: &Control,
    progress: &Progress,
) -> io::Result<Option<Hash>> {
    let mut file = crate::usage::open_regular(path)?.take(limit);
    let mut buf = vec![0u8; BLOCK.min(usize::try_from(limit).unwrap_or(BLOCK)).max(1)];
    let mut hasher = blake3::Hasher::new();
    let mut offset = 0u64;
    loop {
        if control.checkpoint().is_err() {
            return Ok(None);
        }
        let n = fill(&mut file, &mut buf)?;
        if n == 0 {
            return Ok(Some(*hasher.finalize().as_bytes()));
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
