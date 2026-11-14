//! [`Host`]'s virtual file systems (API 0.9, [`crate::abi::vfs`]): naming levels, answers that come later, changed
//! entries and the levels filemar holds.

use super::{Error, Host, check, string_sink, strs};
use crate::abi::{FmStatus, FmStr, FmStrList};
use crate::{Entry, Provided};
use std::ffi::c_void;

impl Host {
    /// The path of the level `segments` of the plugin's virtual folder `folder` (its id; the folder needs a
    /// scheme): for [`Host::navigate`], navigation pane entries, [`Host::refresh`] and
    /// [`Host::entries_changed`]. Never parse it; the chain comes back in [`crate::ProvideRequest::segments`].
    pub fn entries_path(&self, folder: &str, segments: &[&str]) -> Result<String, Error> {
        let list = strs(segments);
        let mut out: Option<String> = None;
        // SAFETY: valid table; `list` and the strings live for the call; `out` is what `string_sink` writes to.
        let status = unsafe {
            (self.api.entries_path)(
                self.api.host,
                FmStr::new(folder),
                FmStrList::new(&list),
                (&raw mut out).cast(),
                string_sink,
            )
        };
        check(status)?;
        out.ok_or(Error(FmStatus::FAILED))
    }

    /// Hands over a batch of the entries of the read `job` that answered [`Provided::Pending`]: an
    /// [`Provided::Entries`] (the first batch's status, address, title, columns and selection count; later ones add
    /// entries), or a [`Provided::Message`] / [`Provided::Error`] that ends the read. `done`: the last batch.
    /// Callable from any thread. [`FmStatus::NOT_FOUND`]: no list waits for the read any more.
    pub fn set_entries(&self, job: u64, batch: &Provided, done: bool) -> Result<(), Error> {
        let status = crate::provide::with_raw(batch, |raw| {
            // SAFETY: valid table; `raw` and what it points to live for the call.
            unsafe { (self.api.set_entries)(self.api.host, job, raw, u32::from(done)) }
        });
        check(status.unwrap_or(FmStatus::INVALID_ARGUMENT))
    }

    /// Answers the [`crate::ProvideReason::Resolve`] request `job` that answered [`Provided::Pending`]:
    /// [`Provided::Path`] or [`Provided::Error`]. Callable from any thread.
    pub fn resolved(&self, job: u64, answer: &Provided) -> Result<(), Error> {
        let status = crate::provide::with_raw(answer, |raw| {
            // SAFETY: as `set_entries`.
            unsafe { (self.api.resolved)(self.api.host, job, raw) }
        });
        check(status.unwrap_or(FmStatus::INVALID_ARGUMENT))
    }

    /// Entries of the level `path` ([`Host::entries_path`]) were added, changed (matched by id) or removed (by id):
    /// lists showing it and levels filemar caches change in place. Callable from any thread.
    pub fn entries_changed(
        &self,
        path: &str,
        added: &[Entry],
        changed: &[Entry],
        removed: &[&str],
    ) -> Result<(), Error> {
        let (added, changed, removed) =
            (crate::vfs::raw_entries(added), crate::vfs::raw_entries(changed), strs(removed));
        // SAFETY: valid table; the entries, their strings and `removed` live for the call.
        check(unsafe {
            (self.api.entries_changed)(
                self.api.host,
                FmStr::new(path),
                added.entries.as_ptr(),
                added.entries.len(),
                changed.entries.as_ptr(),
                changed.entries.len(),
                FmStrList::new(&removed),
            )
        })
    }

    /// The paths of every level of the plugin's virtual folders that a list shows or filemar caches. Blocks until
    /// filemar answered.
    pub fn held_folders(&self) -> Result<Vec<String>, Error> {
        let mut out: Vec<String> = Vec::new();
        // SAFETY: valid table; `out` outlives the call and is what `list_sink` writes to.
        check(unsafe { (self.api.get_held_folders)(self.api.host, (&raw mut out).cast(), list_sink) })?;
        Ok(out)
    }
}

/// Copies the paths into `*user` (a `Vec<String>`).
unsafe extern "C" fn list_sink(user: *mut c_void, paths: FmStrList) {
    // SAFETY: `user` is the caller's `Vec<String>`; the list is borrowed for the call.
    unsafe {
        let out = &mut *user.cast::<Vec<String>>();
        out.extend(paths.as_slice().iter().map(|p| p.as_str().unwrap_or_default().to_owned()));
    }
}
