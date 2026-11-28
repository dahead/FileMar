//! Reading and writing the formats of an OLE data object that drag & drop needs: the file list (`CF_HDROP`) and
//! the shell's drop effect values.

use crate::windows::hdrop::{paths_from_hdrop, read_u32};
use std::path::PathBuf;
use windows::Win32::Foundation::HGLOBAL;
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Ole::{CF_HDROP, ReleaseStgMedium};
use windows::Win32::UI::Shell::HDROP;
use windows::core::{PCWSTR, w};

/// "Logical Performed DropEffect": the effect as the user sees it, `MOVE` also for an optimized move.
pub(crate) const LOGICAL_PERFORMED: PCWSTR = w!("Logical Performed DropEffect");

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
pub(super) fn paths(data: &IDataObject) -> Option<Vec<PathBuf>> {
    with_hglobal(data, CF_HDROP.0, |global| paths_from_hdrop(HDROP(global.0))).filter(|paths| !paths.is_empty())
}

/// A registered 32-bit value format such as [`LOGICAL_PERFORMED`].
pub(crate) fn get_u32(data: &IDataObject, name: PCWSTR) -> Option<u32> {
    with_hglobal(data, registered(name)?, read_u32).flatten()
}
