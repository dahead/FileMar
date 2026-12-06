//! File hashes (SHA-256, SHA-1, MD5, SHA-384, SHA-512) for "Copy hash", the properties dialog and the update
//! check. Reads the file in large chunks and checks the [`Control`] between them, so a hash of a big file can be
//! cancelled. The RustCrypto SHA-2 code uses the CPU's SHA instructions where present.

use crate::control::Control;
use serde::{Deserialize, Serialize};
use sha2::Digest as _;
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

    /// Bytes of a digest.
    fn len(self) -> usize {
        match self {
            HashAlgorithm::Sha256 => 32,
            HashAlgorithm::Sha1 => 20,
            HashAlgorithm::Md5 => 16,
            HashAlgorithm::Sha384 => 48,
            HashAlgorithm::Sha512 => 64,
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

    fn finish(self) -> Digest {
        let (algorithm, bytes): (HashAlgorithm, Box<[u8]>) = match self {
            Hasher::Sha256(h) => (HashAlgorithm::Sha256, h.finalize().to_vec().into()),
            Hasher::Sha1(h) => (HashAlgorithm::Sha1, h.digest().bytes().into()),
            Hasher::Md5(h) => (HashAlgorithm::Md5, h.finalize().to_vec().into()),
            Hasher::Sha384(h) => (HashAlgorithm::Sha384, h.finalize().to_vec().into()),
            Hasher::Sha512(h) => (HashAlgorithm::Sha512, h.finalize().to_vec().into()),
        };
        Digest { algorithm, bytes }
    }
}

/// The hash of a file's content, with the algorithm that made it; shown and copied as hex.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Digest {
    algorithm: HashAlgorithm,
    bytes: Box<[u8]>,
}

impl Digest {
    pub fn algorithm(&self) -> HashAlgorithm {
        self.algorithm
    }

    /// A digest of `algorithm` as a manifest or a user writes it: hex digits in any letter case, blanks around them;
    /// `None` for text that is no digest of that algorithm (other characters, a wrong length).
    pub fn from_hex(algorithm: HashAlgorithm, hex: &str) -> Option<Digest> {
        let hex = hex.trim().as_bytes();
        if hex.len() != algorithm.len() * 2 {
            return None;
        }
        let digit = |c: u8| char::from(c).to_digit(16).map(|d| d as u8);
        let bytes = hex.chunks(2).map(|pair| Some(digit(pair[0])? << 4 | digit(pair[1])?)).collect::<Option<_>>()?;
        Some(Digest { algorithm, bytes })
    }
}

/// Shown as lowercase hex, as tools print it.
impl std::fmt::Display for Digest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&to_hex(&self.bytes))
    }
}

/// Opens `path` for reading if it is a regular file: a named pipe (FIFO) or a device would block the reader until
/// something writes to it, or never end.
pub(crate) fn open_regular(path: &Path) -> io::Result<std::fs::File> {
    if !std::fs::metadata(path)?.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, filemar_i18n::t("common.not_regular_file")));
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

/// SHA-256 of a file; `progress` gets the bytes read so far.
pub fn sha256_file(path: &Path, control: &Control, progress: &mut dyn FnMut(u64)) -> io::Result<Digest> {
    file_hash(path, HashAlgorithm::Sha256, control, progress)
}

/// Hash of a file with `algorithm`; `progress` gets the bytes read so far.
pub fn file_hash(
    path: &Path,
    algorithm: HashAlgorithm,
    control: &Control,
    progress: &mut dyn FnMut(u64),
) -> io::Result<Digest> {
    let mut file = open_regular(path)?;
    let mut buf = vec![0u8; 1 << 20];
    let mut hasher = algorithm.hasher();
    let mut done = 0u64;
    loop {
        control.checkpoint()?;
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
    Ok(hasher.finish())
}
