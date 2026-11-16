//! File lists on the clipboard: `CF_HDROP` plus "Preferred DropEffect" (move = cut, copy | link = copy), the
//! formats Explorer reads and writes.

use super::util::from_wide;
use crate::ClipboardFiles;
use crate::windows::util::{WinIo, win32_error};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::CF_HDROP;
use windows::Win32::UI::Shell::{DROPFILES, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WS_POPUP,
};
use windows::core::w;

const DROPEFFECT_COPY: u32 = 1;
const DROPEFFECT_MOVE: u32 = 2;
const DROPEFFECT_LINK: u32 = 4;

fn drop_effect_format() -> u32 {
    // SAFETY: registering a clipboard format with a static NUL-terminated name has no preconditions.
    unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) }
}

/// Holds the clipboard open; another application may have it open for a moment, so opening is retried.
struct OpenClipboardGuard;

impl OpenClipboardGuard {
    fn open(owner: Option<HWND>) -> io::Result<Self> {
        for attempt in 0.. {
            match unsafe { OpenClipboard(owner) } {
                Ok(()) => return Ok(Self),
                Err(e) if attempt >= 10 => return Err(win32_error(&e)),
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(20)),
            }
        }
        unreachable!()
    }
}

impl Drop for OpenClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

/// Hidden message-only window: `SetClipboardData` needs a clipboard owner.
struct OwnerWindow(HWND);

impl OwnerWindow {
    fn new() -> io::Result<Self> {
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!(""),
                WS_POPUP,
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        }
        .io()?;
        Ok(Self(hwnd))
    }
}

impl Drop for OwnerWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

/// Copies `bytes` into a movable global memory block (ownership passes to the clipboard on success).
pub(super) fn global_from(bytes: &[u8]) -> io::Result<HGLOBAL> {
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

fn set_data(format: u32, bytes: &[u8]) -> io::Result<()> {
    let global = global_from(bytes)?;
    if let Err(e) = unsafe { SetClipboardData(format, Some(HANDLE(global.0))) } {
        unsafe {
            let _ = GlobalFree(Some(global));
        }
        return Err(win32_error(&e));
    }
    Ok(())
}

/// `DROPFILES` header followed by the NUL-separated wide paths and a final NUL.
pub(super) fn hdrop_bytes(paths: &[PathBuf]) -> Vec<u8> {
    let header = DROPFILES { pFiles: size_of::<DROPFILES>() as u32, fWide: true.into(), ..Default::default() };
    let mut bytes =
        unsafe { std::slice::from_raw_parts((&raw const header).cast::<u8>(), size_of::<DROPFILES>()).to_vec() };
    for path in paths {
        bytes.extend(path.as_os_str().encode_wide().chain([0]).flat_map(u16::to_le_bytes));
    }
    bytes.extend([0, 0]);
    bytes
}

pub fn set_files(paths: &[PathBuf], cut: bool) -> io::Result<()> {
    let owner = OwnerWindow::new()?;
    let _open = OpenClipboardGuard::open(Some(owner.0))?;
    unsafe { EmptyClipboard() }.io()?;
    set_data(CF_HDROP.0 as u32, &hdrop_bytes(paths))?;
    let effect = if cut { DROPEFFECT_MOVE } else { DROPEFFECT_COPY | DROPEFFECT_LINK };
    set_data(drop_effect_format(), &effect.to_le_bytes())
}

pub fn files() -> io::Result<Option<ClipboardFiles>> {
    if unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32) }.is_err() {
        return virtual_files();
    }
    let _open = OpenClipboardGuard::open(None)?;
    let Ok(handle) = (unsafe { GetClipboardData(CF_HDROP.0 as u32) }) else { return Ok(None) };
    let paths = paths_from_hdrop(HDROP(handle.0));
    Ok(Some(ClipboardFiles { paths, cut: read_drop_effect().is_some_and(|e| e & DROPEFFECT_MOVE != 0) }))
}

/// Virtual files on the clipboard (an Outlook attachment copied with Ctrl+C): written to a temporary folder and
/// pasted from there (always a copy). Runs on the paste worker, which needs OLE for the clipboard's data object.
fn virtual_files() -> io::Result<Option<ClipboardFiles>> {
    use super::dnd::virtual_files;
    let format = unsafe { RegisterClipboardFormatW(windows::core::w!("FileGroupDescriptorW")) };
    if format == 0 || unsafe { IsClipboardFormatAvailable(format) }.is_err() {
        return Ok(None);
    }
    let _ole = super::util::Ole::init()?;
    // SAFETY: OLE is initialized on this thread for the lifetime of `_ole`.
    let data = unsafe { windows::Win32::System::Ole::OleGetClipboard() }.io()?;
    let Some(found) = virtual_files::describe(&data) else { return Ok(None) };
    let failed = virtual_files::write(&data, &found.dir)?;
    // What was written still pastes (one item the source cannot deliver does not cancel the others); the user
    // learns which items failed and why, instead of a "not found" for each of them when they are copied.
    let paths: Vec<PathBuf> = found.paths.into_iter().filter(|p| p.symlink_metadata().is_ok()).collect();
    if !failed.is_empty() {
        let list: Vec<String> = failed.iter().map(|(path, e)| format!("{} ({e})", path.display())).collect();
        let list = list.join(", ");
        if paths.is_empty() {
            return Err(io::Error::other(list));
        }
        crate::failure::report(filemar_core::tf!("platform.pasted_files_cannot_written", list));
    }
    Ok(Some(ClipboardFiles { paths, cut: false }))
}

/// The file list of a `CF_HDROP` block (clipboard or drag & drop data object).
pub(super) fn paths_from_hdrop(drop: HDROP) -> Vec<PathBuf> {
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

fn read_drop_effect() -> Option<u32> {
    let handle = unsafe { GetClipboardData(drop_effect_format()) }.ok()?;
    read_u32(HGLOBAL(handle.0))
}

/// The first 32-bit value of a global memory block (drop effect formats).
pub(super) fn read_u32(global: HGLOBAL) -> Option<u32> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hdrop_layout() {
        let bytes = hdrop_bytes(&[PathBuf::from("C:\\a"), PathBuf::from("D:\\b")]);
        let header = size_of::<DROPFILES>();
        assert_eq!(u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize, header);
        let wide: Vec<u16> =
            bytes[header..].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        assert_eq!(String::from_utf16(&wide).unwrap(), "C:\\a\0D:\\b\0\0");
    }

    /// Replaces the user's clipboard content, therefore not run by default:
    /// `cargo test -p filemar-platform clipboard -- --ignored`.
    #[test]
    #[ignore]
    fn round_trip() {
        let paths = vec![PathBuf::from("C:\\Windows\\notepad.exe"), PathBuf::from("C:\\Ärger ü")];
        set_files(&paths, true).unwrap();
        assert_eq!(files().unwrap(), Some(ClipboardFiles { paths: paths.clone(), cut: true }));
        set_files(&paths, false).unwrap();
        assert!(!files().unwrap().unwrap().cut);
    }
}
