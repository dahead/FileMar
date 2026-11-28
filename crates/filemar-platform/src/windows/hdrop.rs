//! File lists as `CF_HDROP` blocks and the global memory blocks they travel in, shared by the clipboard and by
//! drag & drop.

use super::util::from_wide;
use crate::windows::util::WinIo;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use windows::Win32::Foundation::{GlobalFree, HGLOBAL};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::UI::Shell::{DROPFILES, DragQueryFileW, HDROP};

/// Copies `bytes` into a movable global memory block (ownership passes to the clipboard on success).
pub(crate) fn global_from(bytes: &[u8]) -> io::Result<HGLOBAL> {
    let global = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) }.io()?;
    let ptr = unsafe { GlobalLock(global) };
    if ptr.is_null() {
        unsafe {
            let _ = GlobalFree(Some(global));
        }
        return Err(io::Error::last_os_error());
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast::<u8>(), bytes.len());
        let _ = GlobalUnlock(global);
    }
    Ok(global)
}

/// `DROPFILES` header followed by the NUL-separated wide paths and a final NUL.
pub(crate) fn hdrop_bytes(paths: &[PathBuf]) -> Vec<u8> {
    let header = DROPFILES { pFiles: size_of::<DROPFILES>() as u32, fWide: true.into(), ..Default::default() };
    let mut bytes =
        unsafe { std::slice::from_raw_parts((&raw const header).cast::<u8>(), size_of::<DROPFILES>()).to_vec() };
    for path in paths {
        bytes.extend(path.as_os_str().encode_wide().chain([0]).flat_map(u16::to_le_bytes));
    }
    bytes.extend([0, 0]);
    bytes
}

/// The file list of a `CF_HDROP` block (clipboard or drag & drop data object).
pub(crate) fn paths_from_hdrop(drop: HDROP) -> Vec<PathBuf> {
    // SAFETY: `drop` is a valid HDROP owned by the caller for the duration of this call; the buffer passed to
    // `DragQueryFileW` is sized to the length it reported plus the NUL.
    unsafe {
        let count = DragQueryFileW(drop, u32::MAX, None);
        let mut paths = Vec::with_capacity(count as usize);
        let mut buf = Vec::new();
        for i in 0..count {
            let len = DragQueryFileW(drop, i, None) as usize;
            buf.resize(len + 1, 0);
            DragQueryFileW(drop, i, Some(&mut buf));
            paths.push(PathBuf::from(from_wide(&buf)));
        }
        paths
    }
}

/// The first 32-bit value of a global memory block (drop effect formats).
pub(crate) fn read_u32(global: HGLOBAL) -> Option<u32> {
    if unsafe { GlobalSize(global) } < 4 {
        return None;
    }
    let ptr = unsafe { GlobalLock(global) };
    if ptr.is_null() {
        return None;
    }
    let value = unsafe { ptr.cast::<u32>().read_unaligned() };
    unsafe {
        let _ = GlobalUnlock(global);
    }
    Some(value)
}

/// A `CF_HDROP` memory block listing `paths` (the caller or the receiver of the medium frees it).
pub(crate) fn hdrop_global(paths: &[PathBuf]) -> io::Result<HGLOBAL> {
    global_from(&hdrop_bytes(paths))
}
