//! Reading update files (the manifest of a release) and their signatures from the web or a share, and the size
//! limit of downloads.

use filemar_core::control::Control;
use filemar_core::i18n::t;
use filemar_core::update::signature::{self, PublicKey};
use filemar_core::update::{self, UpdateError};
use filemar_platform::Platform;
use std::io::{self, Read, Write};

/// Manifests, release descriptions and update files are small; anything larger is not one.
pub const MAX_TEXT: u64 = 4 << 20;
/// A signature is a few hundred bytes.
const MAX_SIGNATURE: u64 = 1 << 16;

/// The text at `location`: a https address or a file path. At most `limit` bytes.
pub fn read_text(platform: &dyn Platform, location: &str, limit: u64) -> Result<String, UpdateError> {
    update::check_address(location)?;
    let mut bytes = Vec::new();
    if update::is_web(location) {
        let mut out = Limited::new(&mut bytes, limit);
        platform.download(location, &mut out, &Control::new())?;
    } else {
        let file = std::fs::File::open(location)?;
        file.take(limit + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > limit {
            return Err(UpdateError::Io(too_large()));
        }
    }
    String::from_utf8(bytes).map_err(UpdateError::NotText)
}

/// Checks `text`, read from `location`, against its signature at `signature_location` and the publisher's `keys`.
/// Call it before anything in `text` is trusted (package addresses, checksums).
pub fn verify_signed(
    platform: &dyn Platform,
    text: &str,
    signature_location: Option<&str>,
    keys: &[PublicKey],
) -> Result<(), UpdateError> {
    if keys.is_empty() {
        return Err(signature::SignatureError::NoKey.into());
    }
    let location = signature_location.ok_or(UpdateError::Unsigned(None))?;
    let signature =
        read_text(platform, location, MAX_SIGNATURE).map_err(|e| UpdateError::Unsigned(Some(Box::new(e))))?;
    Ok(signature::verify(text.as_bytes(), &signature, keys)?)
}

/// Where the signature of the file at `location` lies: the same address with `.sig`.
pub fn signature_location(location: &str) -> String {
    match location.split_once(['?', '#']) {
        Some((address, _)) => format!("{address}{}", signature::SUFFIX),
        None => format!("{location}{}", signature::SUFFIX),
    }
}

fn too_large() -> io::Error {
    io::Error::other(t("update.download_larger_than_announced"))
}

/// Passes at most `limit` bytes on: a server cannot fill the disk or the memory.
pub struct Limited<W> {
    out: W,
    left: u64,
}

impl<W: Write> Limited<W> {
    pub fn new(out: W, limit: u64) -> Limited<W> {
        Limited { out, left: limit }
    }
}

impl<W: Write> Write for Limited<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.len() as u64 > self.left {
            return Err(too_large());
        }
        let n = self.out.write(buf)?;
        self.left -= n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}
