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
            return Err(io::Error::new(io::ErrorKind::Interrupted, crate::i18n::t("common.cancelled")));
        }
        let n = match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        hasher.update(&buf[..n]);
        done += n as u64;
        progress(done);
    }
    Ok(hasher.finish_hex())
}
