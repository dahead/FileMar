//! Reading what a plugin passes: its host pointer, strings, ids, lists, structs by pointer and list references,
//! and writing its out parameters.

use super::HostContext;
use crate::protocol::ListRef;
use filemar_plugin_api::abi::{FmListRef, FmStatus, FmStr, FmStrList, PANE_SECOND};
use std::ffi::c_void;

/// # Safety
/// `host` must be a pointer from [`HostContext::table`] whose context is alive.
pub(super) unsafe fn context<'a>(host: *mut c_void) -> &'a HostContext {
    // SAFETY: guaranteed by the caller; the context lives until after the plugin's `shutdown`.
    unsafe { &*host.cast::<HostContext>() }
}

/// # Safety
/// As [`FmStr::as_str`].
pub(super) unsafe fn text<'a>(s: FmStr) -> Result<&'a str, FmStatus> {
    // SAFETY: forwarded.
    unsafe { s.as_str() }.map_err(|_| FmStatus::INVALID_ARGUMENT)
}

/// # Safety
/// As [`FmStr::as_str`]; the id must also be valid ([`crate::valid_id`]).
pub(super) unsafe fn id<'a>(s: FmStr) -> Result<&'a str, FmStatus> {
    // SAFETY: forwarded.
    let id = unsafe { text(s) }?;
    if crate::valid_id(id) { Ok(id) } else { Err(FmStatus::INVALID_ARGUMENT) }
}

/// # Safety
/// As [`FmStr::as_str`]; empty or a valid id.
pub(super) unsafe fn optional_id<'a>(s: FmStr) -> Result<&'a str, FmStatus> {
    // SAFETY: forwarded.
    let id = unsafe { text(s) }?;
    if id.is_empty() || crate::valid_id(id) { Ok(id) } else { Err(FmStatus::INVALID_ARGUMENT) }
}

/// # Safety
/// As [`FmStrList::as_slice`] with strings as [`FmStr::as_str`].
pub(super) unsafe fn texts(list: FmStrList) -> Result<Vec<String>, FmStatus> {
    // SAFETY: forwarded.
    unsafe { list.as_slice().iter().map(|&s| text(s).map(str::to_owned)).collect() }
}

/// Copies a struct the plugin passed by pointer; its `size` (the first field) must cover the whole struct.
///
/// # Safety
/// `ptr` must be null or point to `size` readable bytes starting with a `usize` size.
pub(in crate::runtime) unsafe fn read<T: Copy>(ptr: *const T) -> Result<T, FmStatus> {
    if ptr.is_null() {
        return Err(FmStatus::INVALID_ARGUMENT);
    }
    // SAFETY: the caller guarantees a leading `usize`; the whole `T` is read only when `size` covers it.
    unsafe {
        if ptr.cast::<usize>().read_unaligned() < size_of::<T>() {
            return Err(FmStatus::INVALID_ARGUMENT);
        }
        Ok(ptr.read_unaligned())
    }
}

/// Copies a list reference the plugin passed by pointer; null: the focused list of the window the user works in.
///
/// # Safety
/// As [`read`], with the window as [`FmStr::as_str`].
pub(super) unsafe fn list_ref(ptr: *const FmListRef) -> Result<ListRef, FmStatus> {
    if ptr.is_null() {
        return Ok(ListRef::default());
    }
    // SAFETY: forwarded.
    unsafe { list_ref_value(read(ptr)?) }
}

/// Copies a list reference embedded in another struct (its `size` is covered by the outer struct's and not checked:
/// an all-zero reference is the focused list).
///
/// # Safety
/// The window as [`FmStr::as_str`].
pub(super) unsafe fn list_ref_value(list: FmListRef) -> Result<ListRef, FmStatus> {
    if list.pane > PANE_SECOND {
        return Err(FmStatus::UNSUPPORTED);
    }
    // SAFETY: forwarded.
    Ok(ListRef { window: unsafe { text(list.window) }?.to_owned(), tab: list.tab, pane: list.pane })
}

/// A string that must not be empty.
///
/// # Safety
/// As [`FmStr::as_str`].
pub(super) unsafe fn required<'a>(s: FmStr) -> Result<&'a str, FmStatus> {
    // SAFETY: forwarded.
    let s = unsafe { text(s) }?;
    if s.is_empty() { Err(FmStatus::INVALID_ARGUMENT) } else { Ok(s) }
}

/// Strings of which none may be empty.
///
/// # Safety
/// As [`texts`].
pub(super) unsafe fn required_texts(list: FmStrList) -> Result<Vec<String>, FmStatus> {
    // SAFETY: forwarded.
    let texts = unsafe { texts(list) }?;
    if texts.iter().any(String::is_empty) { Err(FmStatus::INVALID_ARGUMENT) } else { Ok(texts) }
}

/// Writes `value` to the plugin's out pointer when it gave one.
///
/// # Safety
/// `out` must be null or writable.
pub(super) unsafe fn write_out<T>(out: *mut T, value: T) {
    if !out.is_null() {
        // SAFETY: guaranteed by the caller.
        unsafe { out.write_unaligned(value) };
    }
}

pub(super) fn status(result: Result<(), FmStatus>) -> FmStatus {
    result.err().unwrap_or(FmStatus::OK)
}
