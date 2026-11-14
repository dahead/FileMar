//! Stored secrets (API 0.9): passwords a plugin keeps in the user's credential store, see [`crate::abi::form`].

use super::{Error, Host, check, string_sink};
use crate::abi::{FmStatus, FmStr};

impl Host {
    /// Stores `value` (at most [`crate::abi::SECRET_MAX_BYTES`]) under `key` (an id) in the user's credential store,
    /// replacing what was stored there. Blocks – the store may ask the user to unlock it –: call it from a thread of
    /// your own. [`FmStatus::UNSUPPORTED`]: there is no store.
    pub fn secret_set(&self, key: &str, value: &str) -> Result<(), Error> {
        // SAFETY: valid table; the strings are borrowed for the call.
        check(unsafe { (self.api.secret_set)(self.api.host, FmStr::new(key), FmStr::new(value)) })
    }

    /// The value stored under `key` (`None`: nothing is stored). Overwrite it once it is used ([`wipe`]). Blocks like
    /// [`Host::secret_set`].
    pub fn secret_get(&self, key: &str) -> Result<Option<String>, Error> {
        let mut out: Option<String> = None;
        // SAFETY: valid table; `out` outlives the call and is what `string_sink` writes to.
        let status =
            unsafe { (self.api.secret_get)(self.api.host, FmStr::new(key), (&raw mut out).cast(), string_sink) };
        match status {
            FmStatus::NOT_FOUND => Ok(None),
            status => check(status).map(|()| out),
        }
    }

    /// Removes the value stored under `key`; nothing stored is no error. Blocks like [`Host::secret_set`].
    pub fn secret_delete(&self, key: &str) -> Result<(), Error> {
        // SAFETY: valid table; the string is borrowed for the call.
        check(unsafe { (self.api.secret_delete)(self.api.host, FmStr::new(key)) })
    }
}

/// Overwrites the bytes of `s` with zeros, then empties it: for a password once it is used.
pub fn wipe(s: &mut String) {
    let len = s.len();
    s.clear();
    // Into the same buffer: clearing keeps the allocation.
    s.extend(std::iter::repeat_n('\0', len));
    // The zeros are "read", so they are not left out as stores to memory freed next.
    std::hint::black_box(s.as_str());
    s.clear();
}
