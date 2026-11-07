//! Updates on Windows: downloads over WinHTTP (system proxy settings, automatic logon on intranet servers), the
//! program's memory use for the self-test.

use super::util::wide;
use filemar_core::control::Control;
use std::ffi::c_void;
use std::io::{self, Write};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::core::{PCWSTR, PWSTR};

/// A WinHTTP handle, closed on drop.
struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void) -> io::Result<Handle> {
        if raw.is_null() { Err(io::Error::last_os_error()) } else { Ok(Handle(raw)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle came from WinHTTP and is closed exactly once.
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

fn os_error(e: windows::core::Error) -> io::Error {
    io::Error::other(e.message())
}

pub fn download(url: &str, out: &mut dyn Write, control: &Control) -> io::Result<()> {
    let url_wide: Vec<u16> = url.encode_utf16().collect();
    // Null pointers with a non-zero length: WinHttpCrackUrl points into `url_wide`.
    let mut parts = URL_COMPONENTS {
        dwStructSize: size_of::<URL_COMPONENTS>() as u32,
        dwHostNameLength: 1,
        dwUrlPathLength: 1,
        dwExtraInfoLength: 1,
        ..Default::default()
    };
    // SAFETY: `parts` is a valid URL_COMPONENTS; the returned pointers point into `url_wide`, which outlives them.
    unsafe { WinHttpCrackUrl(&url_wide, 0, &mut parts) }.map_err(os_error)?;
    let slice = |ptr: PWSTR, len: u32| -> Vec<u16> {
        if ptr.is_null() {
            return Vec::new();
        }
        // SAFETY: WinHttpCrackUrl set `ptr`/`len` to a range inside `url_wide`.
        unsafe { std::slice::from_raw_parts(ptr.0, len as usize) }.to_vec()
    };
    let mut host = slice(parts.lpszHostName, parts.dwHostNameLength);
    host.push(0);
    let mut object = slice(parts.lpszUrlPath, parts.dwUrlPathLength);
    object.extend(slice(parts.lpszExtraInfo, parts.dwExtraInfoLength));
    if object.is_empty() {
        object.push(u16::from(b'/'));
    }
    object.push(0);
    let secure = parts.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS;

    let agent = wide(format!("filemar/{}", filemar_core::VERSION));
    // SAFETY: plain WinHTTP calls with NUL-terminated strings that live until the call returns; every handle is
    // owned by a `Handle` and closed in reverse order.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        let connect = Handle::new(WinHttpConnect(session.0, PCWSTR(host.as_ptr()), parts.nPort, 0))?;
        let flags = if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let verb = wide("GET");
        let request = Handle::new(WinHttpOpenRequest(
            connect.0,
            PCWSTR(verb.as_ptr()),
            PCWSTR(object.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        ))?;
        let headers: Vec<u16> = "Cache-Control: no-cache\r\n".encode_utf16().collect();
        WinHttpSendRequest(request.0, Some(&headers), None, 0, 0, 0).map_err(os_error)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(os_error)?;
        let mut status = 0u32;
        let mut size = size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut c_void),
            &mut size,
            std::ptr::null_mut(),
        )
        .map_err(os_error)?;
        if !(200..300).contains(&status) {
            return Err(io::Error::other(format!("HTTP {status}")));
        }
        let mut buf = vec![0u8; 1 << 16];
        loop {
            if control.is_cancelled() {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
            }
            let mut read = 0u32;
            WinHttpReadData(request.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut read).map_err(os_error)?;
            if read == 0 {
                return Ok(());
            }
            out.write_all(&buf[..read as usize])?;
        }
    }
}

/// Working set and its peak in bytes.
pub fn memory_usage() -> Option<(u64, u64)> {
    let mut counters =
        PROCESS_MEMORY_COUNTERS { cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
    // SAFETY: `counters` is a valid, correctly sized PROCESS_MEMORY_COUNTERS.
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) }.ok()?;
    Some((counters.WorkingSetSize as u64, counters.PeakWorkingSetSize as u64))
}

/// Private working set in bytes (Task Manager's "Memory (private working set)"); older systems without
/// `PROCESS_MEMORY_COUNTERS_EX2` report the private commit (`PrivateUsage`) instead.
pub fn private_memory() -> Option<u64> {
    let mut counters =
        PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
    // SAFETY: `counters` is a valid PROCESS_MEMORY_COUNTERS_EX2 whose size is passed along; the function reads `cb`
    // and fills at most that many bytes.
    unsafe {
        GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(), counters.cb)
    }
    .ok()?;
    let private =
        if counters.PrivateWorkingSetSize != 0 { counters.PrivateWorkingSetSize } else { counters.PrivateUsage };
    Some(private as u64)
}
