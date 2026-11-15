//! [`Host`]'s undo and redo, and the trash. File operations are jobs ([`super::job`]).

use super::info::owned;
use super::{Error, Host, TrashId, TrashItem, check};
use crate::abi::elements;
use crate::abi::{FmStatus, FmStr, FmTrashItem};
use std::ffi::c_void;

impl Host {
    /// Undoes the last step of `window`'s undo stack (`None`: the window the user works in), like Ctrl+Z. Blocks.
    pub fn undo(&self, window: Option<&str>) -> Result<(), Error> {
        // SAFETY: valid table; the string is borrowed for the call.
        check(unsafe { (self.api.undo)(self.api.host, FmStr::new(window.unwrap_or(""))) })
    }

    /// Redoes the last undone step of `window`, like Ctrl+Y. Blocks.
    pub fn redo(&self, window: Option<&str>) -> Result<(), Error> {
        // SAFETY: as `undo`.
        check(unsafe { (self.api.redo)(self.api.host, FmStr::new(window.unwrap_or(""))) })
    }

    /// The items of the trash, newest first. Blocks.
    pub fn trash(&self) -> Result<Vec<TrashItem>, Error> {
        let mut out: Option<Vec<TrashItem>> = None;
        // SAFETY: valid table; `out` outlives the call and is what `trash_sink` writes to.
        check(unsafe { (self.api.get_trash)(self.api.host, (&raw mut out).cast(), trash_sink) })?;
        out.ok_or(Error(FmStatus::FAILED))
    }
}

/// Copies trash items into `*user` (an `Option<Vec<TrashItem>>`).
pub(crate) unsafe extern "C" fn trash_sink(user: *mut c_void, items: *const FmTrashItem, count: usize) {
    // SAFETY: `user` is the caller's `Option<Vec<TrashItem>>`; the host keeps the items valid for the call.
    unsafe {
        let Some(items) = elements(items, count) else { return };
        let items = items
            .map(|i| TrashItem {
                id: TrashId(owned(i.id)),
                original_path: owned(i.original_path),
                deleted: i.deleted,
                size: i.bytes,
                is_dir: i.directory != 0,
            })
            .collect();
        *user.cast::<Option<Vec<TrashItem>>>() = Some(items);
    }
}
