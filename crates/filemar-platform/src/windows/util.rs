//! Small Win32 helpers: wide strings, COM initialization, handle guards.

use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::Path;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx};
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};

/// A Windows error as an `io::Error`. A Win32 error inside the HRESULT keeps its code and so its kind
/// (`AlreadyExists` for `ERROR_FILE_EXISTS`, which a copy onto a file in the way needs); any other HRESULT keeps its
/// message only. The `windows` crate's own conversion (`?`, `into`) makes the HRESULT the OS code: no kind, and the
/// user reads "os error -2147024891".
pub(crate) fn win32_error(e: &windows::core::Error) -> io::Error {
    let code = e.code().0 as u32;
    if code & 0xFFFF_0000 == 0x8007_0000 {
        return io::Error::from_raw_os_error((code & 0xFFFF) as i32);
    }
    let message = e.message();
    io::Error::other(if message.is_empty() { format!("{}", e.code()) } else { message })
}

/// `windows::core::Result` into `io::Result` through [`win32_error`]; use it instead of a bare `?`.
pub(crate) trait WinIo<T> {
    fn io(self) -> io::Result<T>;
}

impl<T> WinIo<T> for windows::core::Result<T> {
    fn io(self) -> io::Result<T> {
        self.map_err(|e| win32_error(&e))
    }
}

/// NUL-terminated UTF-16 copy of a path or string.
pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(std::iter::once(0)).collect()
}

/// Paths from this length on get the `\\?\` prefix: the Win32 file functions called directly have the classic
/// limit (GPUI's manifest declares no `longPathAware`, and a second manifest would be a duplicate resource; `std`
/// adds the prefix by itself). 248, not 260: creating a folder leaves room for an 8.3 name.
const LONG_PATH: usize = 248;

/// NUL-terminated UTF-16 form of `path` for the kernel's file functions (`CreateFileW`, `SetFileAttributesW`,
/// `GetNamedSecurityInfoW`, …): a long absolute path gets the `\\?\` (or `\\?\UNC\`) prefix, made absolute and
/// normalized first (the prefix turns off the system's own handling of `/`, `.` and `..`).
pub fn wide_path(path: &Path) -> Vec<u16> {
    long_form(path).unwrap_or_else(|| wide(path.as_os_str()))
}

fn long_form(path: &Path) -> Option<Vec<u16>> {
    let raw = path.as_os_str();
    if raw.len() < LONG_PATH {
        return None;
    }
    // `absolute` normalizes through `GetFullPathNameW`, which has no length limit.
    let full = std::path::absolute(path).ok()?;
    let units: Vec<u16> = full.as_os_str().encode_wide().collect();
    let is = |index: usize, c: char| units.get(index) == Some(&(c as u16));
    let slashes = is(0, '\\') && is(1, '\\');
    if units.len() < LONG_PATH || (slashes && (is(2, '?') || is(2, '.'))) {
        return Some(wide(full.as_os_str()));
    }
    let (prefix, rest) = if slashes {
        (r"\\?\UNC\", &units[2..])
    } else if is(1, ':') {
        (r"\\?\", &units[..])
    } else {
        return None;
    };
    Some(prefix.encode_utf16().chain(rest.iter().copied()).chain(std::iter::once(0)).collect())
}

/// NUL-terminated UTF-16 form of `path` as it is, for the shell's functions (`SHParseDisplayName`,
/// `SHGetFileInfoW`, `ShellExecuteExW`, …), which do not take the `\\?\` prefix.
pub fn wide_shell(path: &Path) -> Vec<u16> {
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
        unsafe { OleInitialize(None) }.io()?;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn text(units: &[u16]) -> String {
        String::from_utf16_lossy(&units[..units.len() - 1])
    }

    #[test]
    fn long_paths_get_the_prefix() {
        let short = Path::new(r"C:\Users\me\a.txt");
        assert_eq!(text(&wide_path(short)), r"C:\Users\me\a.txt");
        let name = "x".repeat(250);
        let long = format!(r"C:\data\..\data/{name}");
        assert_eq!(text(&wide_path(Path::new(&long))), format!(r"\\?\C:\data\{name}"), "normalized first");
        let share = format!(r"\\server\share\{name}");
        assert_eq!(text(&wide_path(Path::new(&share))), format!(r"\\?\UNC\server\share\{name}"));
        let verbatim = format!(r"\\?\C:\{name}");
        assert_eq!(text(&wide_path(Path::new(&verbatim))), verbatim);
        assert_eq!(text(&wide_shell(Path::new(&long))), long, "the shell gets the path as it is");
    }

    #[test]
    fn windows_errors_keep_win32_codes_and_show_no_hresult() {
        let denied = win32_error(&windows::core::Error::from(windows::Win32::Foundation::E_ACCESSDENIED));
        assert_eq!(denied.raw_os_error(), Some(5));
        assert_eq!(denied.kind(), io::ErrorKind::PermissionDenied);
        let failed = win32_error(&windows::core::Error::from(windows::Win32::Foundation::E_FAIL)).to_string();
        assert!(!failed.contains("0x") && !failed.contains("os error"), "{failed}");
    }
}
