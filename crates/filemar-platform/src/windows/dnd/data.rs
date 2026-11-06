//! Reading and writing the formats of an OLE data object that drag & drop needs: the file list (`CF_HDROP`) and
//! the shell's drop effect values.

use super::super::clipboard::{global_from, paths_from_hdrop, read_u32};
use std::mem::ManuallyDrop;
use std::path::PathBuf;
use windows::Win32::Foundation::{GlobalFree, HGLOBAL};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Ole::{CF_HDROP, ReleaseStgMedium};
use windows::Win32::UI::Shell::HDROP;
use windows::core::{PCWSTR, w};

/// "Performed DropEffect" (`CFSTR_PERFORMEDDROPEFFECT`): what the target really did.
pub const PERFORMED: PCWSTR = w!("Performed DropEffect");
/// "Logical Performed DropEffect": the effect as the user sees it, `MOVE` also for an optimized move.
pub const LOGICAL_PERFORMED: PCWSTR = w!("Logical Performed DropEffect");

pub(super) fn hglobal_format(format: u16) -> FORMATETC {
    FORMATETC {
        cfFormat: format,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

pub(super) fn registered(name: PCWSTR) -> Option<u16> {
    // SAFETY: `name` is a static NUL-terminated string.
    let id = unsafe { RegisterClipboardFormatW(name) };
    u16::try_from(id).ok().filter(|&id| id != 0)
}

/// Calls `read` with the global memory block of `format`, if the data object has it as `TYMED_HGLOBAL`.
pub(super) fn with_hglobal<R>(data: &IDataObject, format: u16, read: impl FnOnce(HGLOBAL) -> R) -> Option<R> {
    // SAFETY: the FORMATETC is fully initialized; on success we own the medium and release it below.
    let mut medium = unsafe { data.GetData(&hglobal_format(format)) }.ok()?;
    let result = (medium.tymed == TYMED_HGLOBAL.0 as u32)
        // SAFETY: `tymed` says the union holds an HGLOBAL.
        .then(|| read(unsafe { medium.u.hGlobal }));
    // SAFETY: the medium came from `GetData` and is released exactly once.
    unsafe { ReleaseStgMedium(&mut medium) };
    result
}

/// The dragged file list, `None` if the data object carries no files.
pub fn paths(data: &IDataObject) -> Option<Vec<PathBuf>> {
    with_hglobal(data, CF_HDROP.0, |global| paths_from_hdrop(HDROP(global.0))).filter(|paths| !paths.is_empty())
}

/// A registered 32-bit value format such as [`PERFORMED`].
pub fn get_u32(data: &IDataObject, name: PCWSTR) -> Option<u32> {
    with_hglobal(data, registered(name)?, read_u32).flatten()
}

/// Stores a registered 32-bit value format in the data object (the source reads it after the drop).
pub fn set_u32(data: &IDataObject, name: PCWSTR, value: u32) {
    let Some(format) = registered(name) else { return };
    let Ok(global) = global_from(&value.to_le_bytes()) else { return };
    let medium = STGMEDIUM {
        tymed: TYMED_HGLOBAL.0 as u32,
        u: STGMEDIUM_0 { hGlobal: global },
        pUnkForRelease: ManuallyDrop::new(None),
    };
    // SAFETY: format and medium are valid; with `fRelease = true` the data object owns the memory on success.
    if unsafe { data.SetData(&hglobal_format(format), &medium, true) }.is_err() {
        // SAFETY: SetData failed, so the block is still ours and freed exactly once.
        unsafe {
            let _ = GlobalFree(Some(global));
        }
    }
}
