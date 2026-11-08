//! Small Win32 helpers: wide strings, COM initialization, handle guards.

use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::Path;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx};
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};

/// NUL-terminated UTF-16 copy of a path or string.
pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(std::iter::once(0)).collect()
}

pub fn wide_path(path: &Path) -> Vec<u16> {
    wide(path.as_os_str())
}

/// Text up to the first NUL of a fixed-size UTF-16 buffer.
pub fn from_wide(buf: &[u16]) -> OsString {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    OsString::from_wide(&buf[..len])
}

pub fn from_wide_string(buf: &[u16]) -> String {
    from_wide(buf).to_string_lossy().into_owned()
}

thread_local! {
    static COM: bool = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok() };
}

/// Initializes COM (single-threaded apartment, like the `trash` crate) once per thread.
pub fn ensure_com() -> bool {
    COM.with(|ok| *ok)
}

/// OLE (single-threaded COM apartment plus drag & drop and the OLE clipboard) initialized on the current thread
/// until dropped. For own threads only: GPUI initializes OLE on the UI thread.
pub struct Ole;

impl Ole {
    pub fn init() -> io::Result<Self> {
        // SAFETY: called once per thread, balanced by `OleUninitialize` in `drop`.
        unsafe { OleInitialize(None) }?;
        Ok(Self)
    }
}

impl Drop for Ole {
    fn drop(&mut self) {
        // SAFETY: balances the successful `OleInitialize` of `init` on the same thread.
        unsafe { OleUninitialize() };
    }
}

/// Closes a kernel handle on drop.
pub struct OwnedHandle(pub HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
