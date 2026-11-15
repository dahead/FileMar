//! File hashes (SHA-256, SHA-1, MD5, SHA-384, SHA-512) for "Copy hash", the properties dialog and the update
//! check. Reads the file in large chunks and checks the [`Control`] between them, so a hash of a big file can be
//! cancelled. The RustCrypto SHA-2 code uses the CPU's SHA instructions where present.

use crate::control::Control;
use serde::{Deserialize, Serialize};
use sha2::Digest;
use std::io::{self, Read};
use std::path::Path;

/// Hash algorithm for "Copy hash" and the properties dialog (setting).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HashAlgorithm {
    #[default]
    Sha256,
    Sha1,
    Md5,
    Sha384,
    Sha512,
}

impl HashAlgorithm {
    pub const ALL: [HashAlgorithm; 5] =
        [HashAlgorithm::Sha256, HashAlgorithm::Sha1, HashAlgorithm::Md5, HashAlgorithm::Sha384, HashAlgorithm::Sha512];

    /// Name as tools print it ("SHA-256"); the same in every language.
    pub fn name(self) -> &'static str {
        match self {
            HashAlgorithm::Sha256 => "SHA-256",
            HashAlgorithm::Sha1 => "SHA-1",
            HashAlgorithm::Md5 => "MD5",
            HashAlgorithm::Sha384 => "SHA-384",
            HashAlgorithm::Sha512 => "SHA-512",
        }
    }

    fn hasher(self) -> Hasher {
        match self {
            HashAlgorithm::Sha256 => Hasher::Sha256(Box::default()),
            HashAlgorithm::Sha1 => Hasher::Sha1(Box::default()),
            HashAlgorithm::Md5 => Hasher::Md5(Box::default()),
            HashAlgorithm::Sha384 => Hasher::Sha384(Box::default()),
            HashAlgorithm::Sha512 => Hasher::Sha512(Box::default()),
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
            Hasher::Sha256(h) => to_hex(&h.finalize()),
            Hasher::Sha1(h) => to_hex(&h.digest().bytes()),
            Hasher::Md5(h) => to_hex(&h.finalize()),
            Hasher::Sha384(h) => to_hex(&h.finalize()),
            Hasher::Sha512(h) => to_hex(&h.finalize()),
        }
    }
}

/// Incremental SHA-256 (update packages).
#[derive(Default)]
pub struct Sha256(sha2::Sha256);

impl Sha256 {
    pub fn update(&mut self, data: &[u8]) {
        self.0.update(data);
    }

    pub fn finish(self) -> [u8; 32] {
        self.0.finalize().into()
    }
}

/// Opens `path` for reading if it is a regular file: a named pipe (FIFO) or a device would block the reader until
/// something writes to it, or never end.
pub fn open_regular(path: &Path) -> io::Result<std::fs::File> {
    if !std::fs::metadata(path)?.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, crate::i18n::t("common.not_regular_file")));
    }
    std::fs::File::open(path)
}

/// Lowercase hex of `bytes`.
pub fn to_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(DIGITS[(b >> 4) as usize] as char);
        s.push(DIGITS[(b & 15) as usize] as char);
    }
    s
}

/// SHA-256 of a file as lowercase hex; `progress` gets the bytes read so far.
pub fn sha256_file(path: &Path, control: &Control, progress: &mut dyn FnMut(u64)) -> io::Result<String> {
    file_hash(path, HashAlgorithm::Sha256, control, progress)
}

/// Hash of a file with `algorithm` as lowercase hex; `progress` gets the bytes read so far.
pub fn file_hash(
    path: &Path,
    algorithm: HashAlgorithm,
    control: &Control,
    progress: &mut dyn FnMut(u64),
) -> io::Result<String> {
    let mut file = open_regular(path)?;
    let mut buf = vec![0u8; 1 << 20];
    let mut hasher = algorithm.hasher();
    let mut done = 0u64;
    loop {
        if control.checkpoint().is_err() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        done += n as u64;
        progress(done);
    }
    Ok(hasher.finish_hex())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_named_pipe_is_refused_instead_of_blocking() {
        let dir = tempfile::tempdir().unwrap();
        let fifo = dir.path().join("pipe");
        // Only where `mkfifo` exists (not on Windows, which has no named pipes in folders).
        if !std::process::Command::new("mkfifo").arg(&fifo).status().is_ok_and(|s| s.success()) {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(file_hash(&fifo, HashAlgorithm::Sha256, &Control::new(), &mut |_| {}).is_err());
        });
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(true), "hashing a FIFO blocked or succeeded");
    }

    fn hash_of(algorithm: HashAlgorithm, data: &[u8]) -> String {
        let mut h = algorithm.hasher();
        h.update(data);
        h.finish_hex()
    }

    #[test]
    fn known_digests_of_abc() {
        assert_eq!(hash_of(HashAlgorithm::Md5, b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(hash_of(HashAlgorithm::Sha1, b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(
            hash_of(HashAlgorithm::Sha256, b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(hash_of(HashAlgorithm::Sha384, b"abc").starts_with("cb00753f45a35e8bb5a03d699ac65007"));
        assert!(hash_of(HashAlgorithm::Sha512, b"abc").starts_with("ddaf35a193617abacc417349ae204131"));
    }
}
