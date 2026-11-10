//! The last stage: files with the same checksum are compared byte by byte at random places – the same chunks of
//! every file of a group, at offsets drawn anew for every scan – so a checksum collision cannot make two different
//! files duplicates. Small files are compared whole.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

/// Bytes per chunk.
const CHUNK: u64 = 4096;
/// Chunks per file.
const CHUNKS: u64 = 8;

/// The (offset, length) pairs compared for files of `size` bytes, sorted.
pub(super) fn chunks(size: u64, seed: u64) -> Vec<(u64, u64)> {
    if size <= CHUNK * CHUNKS {
        return vec![(0, size)];
    }
    // xorshift64*, one stream per size and scan.
    let mut state = (seed ^ size.wrapping_mul(0x9E37_79B9_7F4A_7C15)) | 1;
    let mut next = || {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        state.wrapping_mul(0x2545_F491_4F6C_DD1D)
    };
    let span = size - CHUNK + 1;
    // The first and the last chunk always, the others at random.
    let mut out: Vec<(u64, u64)> = vec![(0, CHUNK), (size - CHUNK, CHUNK)];
    out.extend((2..CHUNKS).map(|_| (next() % span, CHUNK)));
    out.sort_unstable();
    out.dedup();
    out
}

/// The bytes of `chunks` of `path`; `None` when it cannot be read whole.
fn read_chunks(path: &str, chunks: &[(u64, u64)], buf: &mut Vec<u8>) -> Option<()> {
    let mut file = File::open(path).ok()?;
    buf.clear();
    for &(offset, len) in chunks {
        file.seek(SeekFrom::Start(offset)).ok()?;
        let start = buf.len();
        buf.resize(start + len as usize, 0);
        file.read_exact(&mut buf[start..]).ok()?;
    }
    Some(())
}

/// Splits the files `paths` (all of `size` bytes) into classes with equal chunks: indices into `paths`, only
/// classes of two files or more. Also returns how many files could not be read.
pub(super) fn split(paths: &[&str], size: u64, seed: u64) -> (Vec<Vec<usize>>, usize) {
    let chunks = chunks(size, seed);
    let mut classes: Vec<(Vec<u8>, Vec<usize>)> = Vec::new();
    let mut buf: Vec<u8> = Vec::new();
    let mut unreadable = 0;
    for (k, path) in paths.iter().enumerate() {
        if read_chunks(path, &chunks, &mut buf).is_none() {
            unreadable += 1;
            continue;
        }
        match classes.iter_mut().find(|(bytes, _)| *bytes == buf) {
            Some((_, members)) => members.push(k),
            None => classes.push((std::mem::take(&mut buf), vec![k])),
        }
    }
    let classes = classes.into_iter().map(|(_, m)| m).filter(|m| m.len() > 1).collect();
    (classes, unreadable)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_cover_both_ends_and_change_with_the_seed() {
        assert_eq!(chunks(100, 1), [(0, 100)]);
        let size = 1 << 20;
        let a = chunks(size, 1);
        assert!(a.len() >= 2 && a.len() as u64 <= CHUNKS);
        assert_eq!((a[0], *a.last().unwrap()), ((0, CHUNK), (size - CHUNK, CHUNK)));
        assert!(a.iter().all(|&(o, l)| o + l <= size));
        assert_eq!(a, chunks(size, 1), "the same seed, the same chunks");
        assert_ne!(a, chunks(size, 2));
    }

    #[test]
    fn split_separates_files_that_differ_in_a_chunk() {
        let dir = tempfile::tempdir().unwrap();
        let size = 64 * 1024u64;
        let data = vec![1u8; size as usize];
        let mut other = data.clone();
        other[(size - 1) as usize] = 2;
        let path = |n: &str| dir.path().join(n).to_string_lossy().into_owned();
        for (name, bytes) in [("a", &data), ("b", &other), ("c", &data), ("d", &other), ("e", &other)] {
            std::fs::write(path(name), bytes).unwrap();
        }
        let names = [path("a"), path("b"), path("c"), path("d"), path("e"), path("gone")];
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let (classes, unreadable) = split(&refs, size, 7);
        assert_eq!(classes, [vec![0, 2], vec![1, 3, 4]]);
        assert_eq!(unreadable, 1);
        let (classes, _) = split(&refs[..2], size, 7);
        assert!(classes.is_empty());
    }
}
