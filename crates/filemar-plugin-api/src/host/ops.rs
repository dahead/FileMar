//! [`Host`]'s file operations of API 0.5: running every kind, cancelling, undo and redo, and the trash.

use super::info::owned;
use super::{Error, FileOperation, Host, OperationId, OperationOptions, TrashId, TrashItem, check};
use crate::abi::elements;
use crate::abi::{FmStatus, FmStr, FmTrashItem};
use std::ffi::c_void;

impl Host {
    /// Runs a file operation with filemar's engine (operations panel, conflicts, undo); [`crate::Event::Operation`]
    /// with the returned id tells the result, [`crate::Event::OperationProgress`] the progress (when subscribed).
    pub fn file_operation(
        &self,
        operation: &FileOperation<'_>,
        options: &OperationOptions<'_>,
    ) -> Result<OperationId, Error> {
        // SAFETY: valid table; the raw operation and everything it points to live for the call.
        let id = operation.with_raw(options, |raw| unsafe { (self.api.file_operation)(self.api.host, raw) });
        if id == 0 { Err(Error(FmStatus::INVALID_ARGUMENT)) } else { Ok(OperationId(id)) }
    }

    /// Cancels one of the plugin's running file operations. Blocks until filemar answered.
    pub fn cancel_operation(&self, id: OperationId) -> Result<(), Error> {
        // SAFETY: valid table.
        check(unsafe { (self.api.cancel_operation)(self.api.host, id.0) })
    }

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
