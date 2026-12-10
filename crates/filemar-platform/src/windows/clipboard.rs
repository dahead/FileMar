//! File lists on the clipboard: `CF_HDROP` plus "Preferred DropEffect" (move = cut, copy | link = copy), the
//! formats Explorer reads and writes.

use super::hdrop::{global_from, hdrop_bytes, paths_from_hdrop, read_u32};
use crate::types::{ClipboardFiles, ClipboardIntent};
use crate::windows::util::{WinIo, win32_error};
use std::io;
use std::path::PathBuf;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Ole::CF_HDROP;
use windows::Win32::UI::Shell::HDROP;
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
            // SAFETY: opening the clipboard passes no memory; a window that is already gone only makes the call fail.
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
        // SAFETY: this guard exists only while this thread has the clipboard open.
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

/// Hidden message-only window: `SetClipboardData` needs a clipboard owner.
struct OwnerWindow(HWND);

impl OwnerWindow {
    fn new() -> io::Result<Self> {
        // SAFETY: the class is the system's own `STATIC` and all strings are static; the window is destroyed by
        // `OwnerWindow`.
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
        // SAFETY: the window was created by this wrapper on this thread and is destroyed only here.
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

fn set_data(format: u32, bytes: &[u8]) -> io::Result<()> {
    let global = global_from(bytes)?;
    // SAFETY: the caller has the clipboard open as its owner; `global` was just allocated here, and the clipboard owns
    // it once the call succeeds.
    if let Err(e) = unsafe { SetClipboardData(format, Some(HANDLE(global.0))) } {
        // SAFETY: the clipboard did not take the block, so it is still ours to free.
        unsafe {
            let _ = GlobalFree(Some(global));
        }
        return Err(win32_error(&e));
    }
    Ok(())
}

pub(crate) fn set_files(paths: &[PathBuf], intent: ClipboardIntent) -> io::Result<()> {
    let owner = OwnerWindow::new()?;
    let _open = OpenClipboardGuard::open(Some(owner.0))?;
    // SAFETY: the clipboard is open (`_open`) with our window as its owner.
    unsafe { EmptyClipboard() }.io()?;
    set_data(CF_HDROP.0 as u32, &hdrop_bytes(paths))?;
    let effect = match intent {
        ClipboardIntent::Cut => DROPEFFECT_MOVE,
        ClipboardIntent::Copy => DROPEFFECT_COPY | DROPEFFECT_LINK,
    };
    set_data(drop_effect_format(), &effect.to_le_bytes())
}

pub(super) fn files() -> io::Result<Option<ClipboardFiles>> {
    // SAFETY: a plain query of the clipboard's formats.
    if unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32) }.is_err() {
        return virtual_files();
    }
    let _open = OpenClipboardGuard::open(None)?;
    // SAFETY: the clipboard is open (`_open`); the handle stays the clipboard's and is only read while it is open.
    let Ok(handle) = (unsafe { GetClipboardData(CF_HDROP.0 as u32) }) else { return Ok(None) };
    let paths = paths_from_hdrop(HDROP(handle.0));
    let moved = read_drop_effect().is_some_and(|e| e & DROPEFFECT_MOVE != 0);
    Ok(Some(ClipboardFiles { paths, intent: if moved { ClipboardIntent::Cut } else { ClipboardIntent::Copy } }))
}

/// Virtual files on the clipboard (an Outlook attachment copied with Ctrl+C): written to a temporary folder and
/// pasted from there (always a copy). Runs on the paste worker, which needs OLE for the clipboard's data object.
fn virtual_files() -> io::Result<Option<ClipboardFiles>> {
    use super::dnd::virtual_files;
    // SAFETY: registering a clipboard format with a static NUL-terminated name has no preconditions.
    let format = unsafe { RegisterClipboardFormatW(windows::core::w!("FileGroupDescriptorW")) };
    // SAFETY: a plain query of the clipboard's formats.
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
        let unwritten = crate::Unwritten::Files(failed);
        if paths.is_empty() {
            return Err(io::Error::other(unwritten));
        }
        crate::common::report(crate::PlatformFailure::VirtualFilesNotWritten {
            how: crate::Offered::Pasted,
            unwritten,
        });
    }
    Ok(Some(ClipboardFiles { paths, intent: ClipboardIntent::Copy }))
}

fn read_drop_effect() -> Option<u32> {
    // SAFETY: the only caller has the clipboard open; the handle stays the clipboard's and is only read while it is
    // open.
    let handle = unsafe { GetClipboardData(drop_effect_format()) }.ok()?;
    read_u32(HGLOBAL(handle.0))
}
