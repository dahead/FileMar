//! Comparing the contents of two files: byte by byte (stops at the first difference) or by a checksum of each.
//! Both read in large chunks and ask `go_on` (with the bytes read so far) between them, so the user can cancel.

use sha2::Digest;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

/// Bytes read from a file at a time.
const CHUNK: usize = 1 << 20;

/// Why a comparison ended without a result.
#[derive(Debug, PartialEq, Eq)]
pub enum Stop {
    Cancelled,
    /// The file that could not be read, and why.
    Failed(String, String),
}

/// Checksum algorithms, in the order the dialog lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algorithm {
    Sha256,
    Sha1,
    Md5,
    Sha384,
    Sha512,
}

impl Algorithm {
    pub const ALL: [Algorithm; 5] =
        [Algorithm::Sha256, Algorithm::Sha1, Algorithm::Md5, Algorithm::Sha384, Algorithm::Sha512];

    /// Name as tools print it; the same in every language.
    pub fn name(self) -> &'static str {
        match self {
            Algorithm::Sha256 => "SHA-256",
            Algorithm::Sha1 => "SHA-1",
            Algorithm::Md5 => "MD5",
            Algorithm::Sha384 => "SHA-384",
            Algorithm::Sha512 => "SHA-512",
        }
    }
}

enum Hasher {
    Sha256(Box<sha2::Sha256>),
    Sha1(Box<sha1_smol::Sha1>),
    Md5(Box<md5::Md5>),
    Sha384(Box<sha2::Sha384>),
    Sha512(Box<sha2::Sha512>),
}

impl Hasher {
    fn new(algorithm: Algorithm) -> Hasher {
        match algorithm {
            Algorithm::Sha256 => Hasher::Sha256(Box::default()),
            Algorithm::Sha1 => Hasher::Sha1(Box::default()),
            Algorithm::Md5 => Hasher::Md5(Box::default()),
            Algorithm::Sha384 => Hasher::Sha384(Box::default()),
            Algorithm::Sha512 => Hasher::Sha512(Box::default()),
        }
    }

    fn update(&mut self, data: &[u8]) {
        match self {
            Hasher::Sha256(h) => h.update(data),
            Hasher::Sha1(h) => h.update(data),
            Hasher::Md5(h) => h.update(data),
            Hasher::Sha384(h) => h.update(data),
            Hasher::Sha512(h) => h.update(data),
        }
    }

    fn finish_hex(self) -> String {
        match self {
            Hasher::Sha256(h) => hex(&h.finalize()),
            Hasher::Sha1(h) => hex(&h.digest().bytes()),
            Hasher::Md5(h) => hex(&h.finalize()),
            Hasher::Sha384(h) => hex(&h.finalize()),
            Hasher::Sha512(h) => hex(&h.finalize()),
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Opens `path` if it is a regular file: a named pipe or a device would block the reader or never end.
fn open(path: &Path) -> Result<File, Stop> {
    let failed = |e: io::Error| Stop::Failed(path.to_string_lossy().into_owned(), e.to_string());
    if !std::fs::metadata(path).map_err(failed)?.is_file() {
        return Err(failed(io::Error::new(io::ErrorKind::InvalidInput, "not a regular file")));
    }
    File::open(path).map_err(failed)
}

/// Reads until `buf` is full or the file ends; returns the bytes read.
fn fill(file: &mut File, buf: &mut [u8], path: &Path) -> Result<usize, Stop> {
    let mut n = 0;
    while n < buf.len() {
        match file.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(Stop::Failed(path.to_string_lossy().into_owned(), e.to_string())),
        }
    }
    Ok(n)
}

/// The offset of the first byte in which `a` and `b` differ (where the shorter one ends, if one is the start of
/// the other), or `None` when they are the same.
pub fn first_difference(a: &Path, b: &Path, go_on: &mut dyn FnMut(u64) -> bool) -> Result<Option<u64>, Stop> {
    let (mut fa, mut fb) = (open(a)?, open(b)?);
    let (mut ba, mut bb) = (vec![0u8; CHUNK], vec![0u8; CHUNK]);
    let mut offset = 0u64;
    loop {
        if !go_on(offset) {
            return Err(Stop::Cancelled);
        }
        let (na, nb) = (fill(&mut fa, &mut ba, a)?, fill(&mut fb, &mut bb, b)?);
        if let Some(i) = ba[..na.min(nb)].iter().zip(&bb[..na.min(nb)]).position(|(x, y)| x != y) {
            return Ok(Some(offset + i as u64));
        }
        if na != nb {
            return Ok(Some(offset + na.min(nb) as u64));
        }
        if na == 0 {
            return Ok(None);
        }
        offset += na as u64;
    }
}

/// The checksum of `path` as lowercase hex.
pub fn checksum(path: &Path, algorithm: Algorithm, go_on: &mut dyn FnMut(u64) -> bool) -> Result<String, Stop> {
    let mut file = open(path)?;
    let mut hasher = Hasher::new(algorithm);
    let mut buf = vec![0u8; CHUNK];
    let mut done = 0u64;
    loop {
        if !go_on(done) {
            return Err(Stop::Cancelled);
        }
        let n = fill(&mut file, &mut buf, path)?;
        if n == 0 {
            return Ok(hasher.finish_hex());
        }
        hasher.update(&buf[..n]);
        done += n as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, data: &[u8]) -> std::path::PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, data).unwrap();
        path
    }

    #[test]
    fn finds_the_first_difference() {
        let dir = tempfile::tempdir().unwrap();
        let big: Vec<u8> = (0..CHUNK * 2 + 10).map(|i| i as u8).collect();
        let mut other = big.clone();
        other[CHUNK + 5] ^= 1;
        let (a, b, c) = (write(dir.path(), "a", &big), write(dir.path(), "b", &other), write(dir.path(), "c", &big));
        let go_on = &mut |_| true;
        assert_eq!(first_difference(&a, &b, go_on), Ok(Some(CHUNK as u64 + 5)));
        assert_eq!(first_difference(&a, &c, go_on), Ok(None));
        let short = write(dir.path(), "short", &big[..100]);
        assert_eq!(first_difference(&a, &short, go_on), Ok(Some(100)));
        let empty = write(dir.path(), "empty", b"");
        assert_eq!(first_difference(&empty, &empty, go_on), Ok(None));
    }

    #[test]
    fn stops_when_cancelled_or_unreadable() {
        let dir = tempfile::tempdir().unwrap();
        let a = write(dir.path(), "a", b"abc");
        assert_eq!(first_difference(&a, &a, &mut |_| false), Err(Stop::Cancelled));
        assert_eq!(checksum(&a, Algorithm::Md5, &mut |_| false), Err(Stop::Cancelled));
        let missing = dir.path().join("missing");
        assert!(
            matches!(first_difference(&a, &missing, &mut |_| true), Err(Stop::Failed(p, _)) if p.ends_with("missing"))
        );
        // A folder is not a file to compare.
        assert!(matches!(checksum(dir.path(), Algorithm::Sha256, &mut |_| true), Err(Stop::Failed(..))));
    }

    #[test]
    fn checksums_match_known_values() {
        let dir = tempfile::tempdir().unwrap();
        let a = write(dir.path(), "a", b"abc");
        let sum = |algorithm| checksum(&a, algorithm, &mut |_| true).unwrap();
        assert_eq!(sum(Algorithm::Sha256), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(sum(Algorithm::Sha1), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(sum(Algorithm::Md5), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(sum(Algorithm::Sha384).len(), 96);
        assert_eq!(sum(Algorithm::Sha512).len(), 128);
    }
}
