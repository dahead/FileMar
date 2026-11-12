//! Signatures of update files. The update manifest of a release and a plugin's update file name the SHA-256 of
//! every package, so one signature over the file covers the packages too. The publisher signs with
//! `ssh-keygen -Y sign -n filemar-update` (an Ed25519 SSH key made for releases only); the result is the detached
//! file `<name>.sig` next to the signed one. filemar knows the public key (`assets/update-key.pub`, compiled in;
//! a plugin names its own in `plugin.toml`) and refuses an update whose signature does not match.
//!
//! The format is OpenSSH's `PROTOCOL.sshsig`: a base64 block holding the public key, the namespace, the hash
//! algorithm and an Ed25519 signature over `"SSHSIG" ‖ namespace ‖ reserved ‖ hash algorithm ‖ hash(file)`.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256, Sha512};
use std::fmt;

/// What the signature is for; one made for another purpose (git commits, files) does not count.
pub const NAMESPACE: &str = "filemar-update";
/// Appended to a file's name or address: where its signature lies.
pub const SUFFIX: &str = ".sig";

const KEY_TYPE: &[u8] = b"ssh-ed25519";
const MAGIC: &[u8] = b"SSHSIG";
const BEGIN: &str = "-----BEGIN SSH SIGNATURE-----";
const END: &str = "-----END SSH SIGNATURE-----";

/// The public keys of filemar's releases, one per line as in an OpenSSH `.pub` file.
const RELEASE_KEYS: &str = include_str!("../../../../assets/update-key.pub");

/// An Ed25519 public key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PublicKey([u8; 32]);

impl PublicKey {
    /// A line of an OpenSSH public key file: `ssh-ed25519 <base64> [comment]`.
    pub fn parse(line: &str) -> Option<PublicKey> {
        let mut words = line.split_whitespace();
        (words.next()? == "ssh-ed25519").then_some(())?;
        let blob = STANDARD.decode(words.next()?).ok()?;
        PublicKey::from_blob(&blob)
    }

    /// The SSH wire form: the key type and the 32 key bytes, each with its length.
    fn from_blob(blob: &[u8]) -> Option<PublicKey> {
        let mut blob = Fields(blob);
        (blob.next()? == KEY_TYPE).then_some(())?;
        let key = blob.next()?.try_into().ok()?;
        blob.0.is_empty().then_some(PublicKey(key))
    }
}

/// Every key in `text` (lines; empty ones and `#` comments are skipped, as are lines that are no Ed25519 key).
pub fn parse_keys(text: &str) -> Vec<PublicKey> {
    text.lines().map(str::trim).filter(|l| !l.starts_with('#')).filter_map(PublicKey::parse).collect()
}

/// The keys filemar's own releases are signed with.
pub fn release_keys() -> Vec<PublicKey> {
    parse_keys(RELEASE_KEYS)
}

/// Why an update file is not accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignatureError {
    /// There is no key to check against (this build has none, or the plugin names none).
    NoKey,
    /// The signature file is not an SSH signature for updates.
    Malformed,
    /// Signed with a key that is not the publisher's.
    UnknownKey,
    /// The file is not the one that was signed.
    Mismatch,
}

impl fmt::Display for SignatureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use crate::i18n::t;
        f.write_str(match self {
            SignatureError::NoKey => t("There is no key to check the update's signature with – update rejected."),
            SignatureError::Malformed => t("The update's signature cannot be read – update rejected."),
            SignatureError::UnknownKey => t("The update is not signed by its publisher – update rejected."),
            SignatureError::Mismatch => t("The update was changed after it was signed – update rejected."),
        })
    }
}

/// Checks that `signature` (the text of a `.sig` file) is a signature over `file` made with one of `keys`.
pub fn verify(file: &[u8], signature: &str, keys: &[PublicKey]) -> Result<(), SignatureError> {
    if keys.is_empty() {
        return Err(SignatureError::NoKey);
    }
    let blob = unarmor(signature).ok_or(SignatureError::Malformed)?;
    let parsed = Parsed::read(&blob).ok_or(SignatureError::Malformed)?;
    if !keys.contains(&parsed.key) {
        return Err(SignatureError::UnknownKey);
    }
    let hash = match parsed.hash {
        b"sha512" => Sha512::digest(file).to_vec(),
        b"sha256" => Sha256::digest(file).to_vec(),
        _ => return Err(SignatureError::Malformed),
    };
    let mut signed = Vec::with_capacity(160);
    signed.extend_from_slice(MAGIC);
    for field in [NAMESPACE.as_bytes(), b"", parsed.hash, &hash] {
        signed.extend_from_slice(&(field.len() as u32).to_be_bytes());
        signed.extend_from_slice(field);
    }
    let key = VerifyingKey::from_bytes(&parsed.key.0).map_err(|_| SignatureError::Malformed)?;
    key.verify_strict(&signed, &Signature::from_bytes(&parsed.signature)).map_err(|_| SignatureError::Mismatch)
}

/// The fields of a signature blob.
struct Parsed<'a> {
    key: PublicKey,
    hash: &'a [u8],
    signature: [u8; 64],
}

impl Parsed<'_> {
    fn read(blob: &[u8]) -> Option<Parsed<'_>> {
        let rest = blob.strip_prefix(MAGIC)?;
        let (version, rest) = rest.split_at_checked(4)?;
        (version == 1u32.to_be_bytes()).then_some(())?;
        let mut fields = Fields(rest);
        let key = PublicKey::from_blob(fields.next()?)?;
        (fields.next()? == NAMESPACE.as_bytes()).then_some(())?;
        // Reserved, empty today; it is part of what was signed, so anything else would not verify anyway.
        fields.next()?.is_empty().then_some(())?;
        let hash = fields.next()?;
        let mut inner = Fields(fields.next()?);
        (inner.next()? == KEY_TYPE).then_some(())?;
        let signature = inner.next()?.try_into().ok()?;
        (inner.0.is_empty() && fields.0.is_empty()).then_some(Parsed { key, hash, signature })
    }
}

/// SSH strings one after the other: a big-endian `u32` length, then that many bytes.
struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn next(&mut self) -> Option<&'a [u8]> {
        let (len, rest) = self.0.split_at_checked(4)?;
        let len = u32::from_be_bytes(len.try_into().ok()?) as usize;
        let (field, rest) = rest.split_at_checked(len)?;
        self.0 = rest;
        Some(field)
    }
}

/// The bytes between the BEGIN and END lines.
fn unarmor(text: &str) -> Option<Vec<u8>> {
    let body = text.trim().strip_prefix(BEGIN)?.strip_suffix(END)?;
    let base64: String = body.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    STANDARD.decode(base64).ok()
}

/// A file and its signature made with `ssh-keygen -Y sign -n filemar-update` and a key that was thrown away.
#[cfg(test)]
pub(crate) mod fixture {
    pub const KEY: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAILYBqMFX6Mh3fYbvbfzhmrhHccVOnCQ8mKirRCTGd0fB filemar test key";
    pub const FILE: &[u8] = b"{\"version\":\"9.0.0\"}\n";
    pub const SIGNATURE: &str = "-----BEGIN SSH SIGNATURE-----
U1NIU0lHAAAAAQAAADMAAAALc3NoLWVkMjU1MTkAAAAgtgGowVfoyHd9hu9t/OGauEdxxU
6cJDyYqKtEJMZ3R8EAAAAOZmlsZW1hci11cGRhdGUAAAAAAAAABnNoYTUxMgAAAFMAAAAL
c3NoLWVkMjU1MTkAAABAYN+y+ES0lksm8HrmiBskxeYW3drpWUJmaa4tHbHSa2Yf+exIxZ
CdxiXd+y9I6Y81H6AEkg8eWvJDIb7NmoWrBA==
-----END SSH SIGNATURE-----
";
}

#[cfg(test)]
mod tests {
    use super::fixture::{FILE, KEY, SIGNATURE};
    use super::*;

    fn keys() -> Vec<PublicKey> {
        parse_keys(&format!("# release key\n\n{KEY}\n"))
    }

    #[test]
    fn a_signature_of_ssh_keygen_is_accepted() {
        assert_eq!(keys().len(), 1);
        assert_eq!(verify(FILE, SIGNATURE, &keys()), Ok(()));
        // Windows line ends in the signature file do not matter.
        assert_eq!(verify(FILE, &SIGNATURE.replace('\n', "\r\n"), &keys()), Ok(()));
    }

    #[test]
    fn a_changed_file_is_refused() {
        let changed = String::from_utf8_lossy(FILE).replace("9.0.0", "9.0.1");
        assert_eq!(verify(changed.as_bytes(), SIGNATURE, &keys()), Err(SignatureError::Mismatch));
    }

    #[test]
    fn another_key_is_refused() {
        // The same key with one bit changed.
        let other = KEY.replace("AAAAILYB", "AAAAILYC");
        let other = parse_keys(&other);
        assert_eq!(other.len(), 1);
        assert_eq!(verify(FILE, SIGNATURE, &other), Err(SignatureError::UnknownKey));
        assert_eq!(verify(FILE, SIGNATURE, &[]), Err(SignatureError::NoKey));
    }

    #[test]
    fn a_signature_for_another_purpose_is_refused() {
        // As made with another `-n`: the blob names its namespace.
        let mut blob = unarmor(SIGNATURE).unwrap();
        assert!(Parsed::read(&blob).is_some());
        let at = blob.windows(NAMESPACE.len()).position(|w| w == NAMESPACE.as_bytes()).unwrap();
        blob[at] = b'g';
        assert!(Parsed::read(&blob).is_none());
    }

    #[test]
    fn damaged_signature_files_are_refused() {
        for text in ["", "not a signature", &SIGNATURE[..120], &SIGNATURE.replace("U1NIU0lH", "V1NIU0lH")] {
            assert_eq!(verify(FILE, text, &keys()), Err(SignatureError::Malformed), "{text:?}");
        }
        // Cut off inside the blob: every length is checked against what is left.
        let blob = unarmor(SIGNATURE).unwrap();
        for len in 0..blob.len() {
            assert!(Parsed::read(&blob[..len]).is_none(), "{len}");
        }
    }

    #[test]
    fn only_ed25519_keys_count() {
        assert!(PublicKey::parse("ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQ== x").is_none());
        assert!(PublicKey::parse("ssh-ed25519 AAAA").is_none());
        assert!(PublicKey::parse("").is_none());
    }

    #[test]
    fn the_release_key_file_holds_keys_only() {
        // Every line that is not a comment must be a key: a typo would silently disable updates.
        for line in RELEASE_KEYS.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            assert!(PublicKey::parse(line).is_some(), "not an Ed25519 public key: {line}");
        }
    }
}
