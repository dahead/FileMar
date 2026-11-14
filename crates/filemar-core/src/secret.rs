//! Texts that must not linger: passwords and the other values of plugin forms. [`wipe`] overwrites a string's bytes
//! before it is emptied, [`Secret`] does so when it is dropped and never shows its text in `Debug` output (so it
//! cannot end up in a log). Best effort: copies the allocator or the OS made meanwhile (a string that grew, socket
//! buffers) are out of reach.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::ops::Deref;

/// Overwrites the bytes of `s` with zeros, then empties it (its capacity stays).
pub fn wipe(s: &mut String) {
    let len = s.len();
    s.clear();
    // Writes the zeros into the same buffer: clearing keeps the allocation.
    s.extend(std::iter::repeat_n('\0', len));
    // The zeros are "read", so they are not left out as stores to memory that is freed next.
    std::hint::black_box(s.as_str());
    s.clear();
}

/// Overwrites `bytes` with zeros, then empties it (its capacity stays).
pub fn wipe_bytes(bytes: &mut Vec<u8>) {
    bytes.fill(0);
    std::hint::black_box(bytes.as_slice());
    bytes.clear();
}

/// A text that is overwritten when it is dropped and shows as `…` in `Debug` output.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl Secret {
    pub fn new(text: impl Into<String>) -> Secret {
        Secret(text.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Deref for Secret {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl From<String> for Secret {
    fn from(text: String) -> Secret {
        Secret(text)
    }
}

impl From<&str> for Secret {
    fn from(text: &str) -> Secret {
        Secret(text.to_owned())
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(…)")
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::{Secret, wipe, wipe_bytes};

    #[test]
    fn wiping_overwrites_the_same_buffer() {
        let mut s = String::from("hunter2");
        let (ptr, capacity) = (s.as_ptr(), s.capacity());
        wipe(&mut s);
        assert!(s.is_empty());
        assert_eq!((s.as_ptr(), s.capacity()), (ptr, capacity), "no new allocation");
        // SAFETY: the buffer is still allocated (same capacity) and holds the 7 bytes written last.
        let old = unsafe { std::slice::from_raw_parts(ptr, 7) };
        assert_eq!(old, [0; 7]);
        let mut bytes = b"secret".to_vec();
        wipe_bytes(&mut bytes);
        assert!(bytes.is_empty());
    }

    #[test]
    fn a_secret_never_shows_in_debug_output() {
        let s = Secret::new("hunter2");
        assert_eq!(format!("{s:?}"), "Secret(…)");
        assert_eq!(&*s, "hunter2");
    }
}
