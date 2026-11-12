//! Reading update files (the manifest of a release, a plugin's update file) and their signatures from the web or
//! a share, and the size limit of downloads. Used by filemar's own updates and by the plugins'.

use filemar_core::control::Control;
use filemar_core::i18n::t;
use filemar_core::update;
use filemar_core::update::signature::{self, PublicKey};
use filemar_platform::Platform;
use std::io::{self, Read, Write};

/// Manifests, release descriptions and update files are small; anything larger is not one.
pub const MAX_TEXT: u64 = 4 << 20;
/// A signature is a few hundred bytes.
const MAX_SIGNATURE: u64 = 1 << 16;

/// The text at `location`: a https address or a file path. At most `limit` bytes.
pub fn read_text(platform: &dyn Platform, location: &str, limit: u64) -> Result<String, String> {
    update::check_address(location)?;
    let mut bytes = Vec::new();
    if update::is_web(location) {
        let mut out = Limited::new(&mut bytes, limit);
        platform.download(location, &mut out, &Control::new()).map_err(|e| e.to_string())?;
    } else {
        let file = std::fs::File::open(location).map_err(|e| e.to_string())?;
        file.take(limit + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        if bytes.len() as u64 > limit {
            return Err(too_large().to_string());
        }
    }
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

/// Checks `text`, read from `location`, against its signature at `signature_location` and the publisher's `keys`.
/// Call it before anything in `text` is trusted (package addresses, checksums).
pub fn verify_signed(
    platform: &dyn Platform,
    text: &str,
    signature_location: Option<&str>,
    keys: &[PublicKey],
) -> Result<(), String> {
    if keys.is_empty() {
        return Err(signature::SignatureError::NoKey.to_string());
    }
    let unsigned = || t("The update has no signature – update rejected.").to_owned();
    let signature = read_text(platform, signature_location.ok_or_else(unsigned)?, MAX_SIGNATURE).map_err(|e| {
        // Unreachable is not the same as unsigned, but the update is refused either way: say why.
        format!("{} ({e})", unsigned())
    })?;
    signature::verify(text.as_bytes(), &signature, keys).map_err(|e| e.to_string())
}

/// Where the signature of the file at `location` lies: the same address with `.sig`.
pub fn signature_location(location: &str) -> String {
    match location.split_once(['?', '#']) {
        Some((address, _)) => format!("{address}{}", signature::SUFFIX),
        None => format!("{location}{}", signature::SUFFIX),
    }
}

fn too_large() -> io::Error {
    io::Error::other(t("The download is larger than announced."))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_download_stops_at_its_limit() {
        let mut bytes = Vec::new();
        let mut out = Limited::new(&mut bytes, 5);
        out.write_all(b"abc").unwrap();
        assert!(out.write_all(b"def").is_err());
        out.write_all(b"de").unwrap();
        assert_eq!(bytes, b"abcde");
    }

    #[test]
    fn files_are_read_up_to_the_limit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("m.json");
        std::fs::write(&path, b"12345").unwrap();
        let platform = filemar_platform::current();
        let location = path.to_str().unwrap();
        assert_eq!(read_text(platform, location, 5).unwrap(), "12345");
        assert!(read_text(platform, location, 4).is_err());
        assert!(read_text(platform, "http://example.org/m.json", 5).is_err(), "not https");
    }

    #[test]
    fn the_signature_lies_next_to_the_file() {
        assert_eq!(signature_location("https://x.org/d/m.json?x=1"), "https://x.org/d/m.json.sig");
        assert_eq!(signature_location("/srv/up/m.json"), "/srv/up/m.json.sig");
    }

    #[test]
    fn a_file_without_a_valid_signature_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let platform = filemar_platform::current();
        let keys = fixture::keys();
        let text = fixture::MANIFEST;
        let sig = dir.path().join("m.json.sig");
        let location = sig.to_str().unwrap();
        assert!(verify_signed(platform, text, Some(location), &keys).is_err(), "no signature file");
        assert!(verify_signed(platform, text, None, &keys).is_err());
        std::fs::write(&sig, fixture::MANIFEST_SIGNATURE).unwrap();
        assert_eq!(verify_signed(platform, text, Some(location), &keys), Ok(()));
        assert!(verify_signed(platform, &text.replace("f.zip", "g.zip"), Some(location), &keys).is_err());
        assert!(verify_signed(platform, text, Some(location), &[]).is_err(), "no key");
        std::fs::write(&sig, fixture::PLUGIN_SIGNATURE).unwrap();
        assert!(verify_signed(platform, text, Some(location), &keys).is_err(), "the signature of another file");
    }
}

/// Update files signed with `ssh-keygen -Y sign -n filemar-update` and a key that was thrown away
/// (`fixtures/`; the files must keep their exact bytes).
#[cfg(test)]
pub mod fixture {
    use filemar_core::update::signature::{self, PublicKey};

    /// A release manifest of version 99.0.0 with every package kind.
    pub const MANIFEST: &str = include_str!("fixtures/manifest.json");
    pub const MANIFEST_SIGNATURE: &str = include_str!("fixtures/manifest.json.sig");
    /// A plugin's update file of version 99.0.0 with a package for every target.
    pub const PLUGIN: &str = include_str!("fixtures/plugin.json");
    pub const PLUGIN_SIGNATURE: &str = include_str!("fixtures/plugin.json.sig");

    pub fn keys() -> Vec<PublicKey> {
        signature::parse_keys(include_str!("fixtures/key.pub"))
    }
}
