//! Small Win32 helpers: wide strings, COM initialization, handle guards.

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::Path;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx};
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::core::{PCWSTR, PWSTR};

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

/// UTF-16 text as the Win32 `W` functions take it: it ends with a NUL and has none before it. Such a function gets
/// a pointer without a length and reads up to the first NUL, so a missing one makes it read behind the buffer and
/// one in the middle makes it see a shorter text than the caller meant.
pub(crate) struct WideString(Vec<u16>);

impl WideString {
    /// Fails with `InvalidInput` when `text` contains a NUL.
    pub(crate) fn new(text: impl AsRef<OsStr>) -> io::Result<Self> {
        Self::from_units(text.as_ref().encode_wide().collect())
    }

    /// From UTF-16 units without the closing NUL. Fails with `InvalidInput` when they contain a NUL.
    pub(crate) fn from_units(mut units: Vec<u16>) -> io::Result<Self> {
        if units.contains(&0) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "text passed to Windows contains a NUL"));
        }
        units.push(0);
        Ok(Self(units))
    }

    /// The text up to the first NUL of a buffer a Win32 function filled (all of it when there is none).
    pub(crate) fn from_buffer(buf: &[u16]) -> Self {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Self(buf[..len].iter().copied().chain(std::iter::once(0)).collect())
    }

    /// Valid while `self` lives and is not moved out of.
    pub(crate) fn as_pcwstr(&self) -> PCWSTR {
        PCWSTR(self.0.as_ptr())
    }

    /// For parameters and fields declared as writable text. Valid while `self` lives.
    pub(crate) fn as_pwstr(&mut self) -> PWSTR {
        PWSTR(self.0.as_mut_ptr())
    }

    /// Size in bytes including the NUL, as the registry measures string data.
    pub(crate) fn byte_len(&self) -> u32 {
        (self.0.len() * 2) as u32
    }
}

/// Paths from this length on get the `\\?\` prefix: the Win32 file functions called directly have the classic
/// limit (GPUI's manifest declares no `longPathAware`, and a second manifest would be a duplicate resource; `std`
/// adds the prefix by itself). 248, not 260: creating a folder leaves room for an 8.3 name.
const LONG_PATH: usize = 248;

/// A path for the kernel's file functions (`CreateFileW`, `SetFileAttributesW`, `GetNamedSecurityInfoW`,
/// `GetDriveTypeW`, …): a long absolute path has the `\\?\` (or `\\?\UNC\`) prefix, made absolute and normalized
/// first (the prefix turns off the system's own handling of `/`, `.` and `..`). The shell's functions do not take
/// that prefix; they need a [`ShellPath`].
pub(crate) struct KernelPath(WideString);

impl KernelPath {
    /// Fails with `InvalidInput` when `path` contains a NUL.
    pub(crate) fn new(path: &Path) -> io::Result<Self> {
        let units = long_form(path).unwrap_or_else(|| path.as_os_str().encode_wide().collect());
        WideString::from_units(units).map(Self)
    }

    /// The path a kernel function wrote into `buf`, up to its NUL.
    pub(crate) fn from_buffer(buf: &[u16]) -> Self {
        Self(WideString::from_buffer(buf))
    }

    /// Valid while `self` lives.
    pub(crate) fn as_pcwstr(&self) -> PCWSTR {
        self.0.as_pcwstr()
    }
}

/// The units of `path` with the `\\?\` prefix (no closing NUL), `None` when it is short or cannot get one.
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
        return Some(units);
    }
    let (prefix, rest) = if slashes {
        (r"\\?\UNC\", &units[2..])
    } else if is(1, ':') {
        (r"\\?\", &units[..])
    } else {
        return None;
    };
    Some(prefix.encode_utf16().chain(rest.iter().copied()).collect())
}

/// A path as it is, for the shell's functions (`SHParseDisplayName`, `SHGetFileInfoW`, `ShellExecuteExW`, …),
/// which do not take the `\\?\` prefix a [`KernelPath`] may carry.
pub(crate) struct ShellPath(WideString);

impl ShellPath {
    /// Fails with `InvalidInput` when `path` contains a NUL.
    pub(crate) fn new(path: &Path) -> io::Result<Self> {
        WideString::new(path.as_os_str()).map(Self)
    }

    /// Valid while `self` lives.
    pub(crate) fn as_pcwstr(&self) -> PCWSTR {
        self.0.as_pcwstr()
    }
}

/// Text up to the first NUL of a fixed-size UTF-16 buffer.
pub(crate) fn from_wide(buf: &[u16]) -> OsString {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    OsString::from_wide(&buf[..len])
}

pub(crate) fn from_wide_string(buf: &[u16]) -> String {
    from_wide(buf).to_string_lossy().into_owned()
}

thread_local! {
    // SAFETY: no memory is passed in; COM stays initialized for the life of the thread.
    static COM: bool = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok() };
}

/// Initializes COM (single-threaded apartment, like the `trash` crate) once per thread.
pub(crate) fn ensure_com() -> bool {
    COM.with(|ok| *ok)
}

/// OLE (single-threaded COM apartment plus drag & drop and the OLE clipboard) initialized on the current thread
/// until dropped. For own threads only: GPUI initializes OLE on the UI thread.
pub(crate) struct Ole;

impl Ole {
    pub(super) fn init() -> io::Result<Self> {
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
pub(crate) struct OwnedHandle(pub HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: the wrapper owns the handle and closes it only here.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
