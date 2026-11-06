//! Windows enumeration: one system call returns name, size, times and attributes for
//! hundreds of entries at once – no per-file calls.

use super::Sink;
use crate::listing::Listing;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_NO_MORE_FILES, GetLastError, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, FIND_FIRST_EX_LARGE_FETCH, FindClose, FindExInfoBasic, FindExSearchNameMatch,
    FindFirstFileExW, FindNextFileW, FileFullDirectoryInfo, GetFileInformationByHandleEx, OPEN_EXISTING,
    WIN32_FIND_DATAW,
};

/// Buffer for GetFileInformationByHandleEx. NTFS fills at most ~64 KB per call, larger buffers do not help.
const DIR_BUFFER_BYTES: usize = 64 * 1024;

/// Spike experiment: buffer size of the first call (smaller = earlier first batch) and of the
/// following calls, from FILEMAR_DIRBUF="<first KB>,<rest KB>"; FILEMAR_SPIKE_PROFILE=1 prints call times.
fn buffer_sizes() -> (usize, usize) {
    std::env::var("FILEMAR_DIRBUF")
        .ok()
        .and_then(|v| {
            let (a, b) = v.split_once(',')?;
            Some((a.parse::<usize>().ok()? * 1024, b.parse::<usize>().ok()? * 1024))
        })
        .unwrap_or((DIR_BUFFER_BYTES, DIR_BUFFER_BYTES))
}

/// Seconds between 1601-01-01 (FILETIME epoch) and 1970-01-01.
const FILETIME_UNIX_DIFF_SECS: i64 = 11_644_473_600;

fn filetime_to_unix(ft: i64) -> i64 {
    ft / 10_000_000 - FILETIME_UNIX_DIFF_SECS
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

fn is_dot_or_dotdot(name: &[u16]) -> bool {
    matches!(name, [0x2E] | [0x2E, 0x2E])
}

struct Handle(windows_sys::Win32::Foundation::HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// FILE_FULL_DIR_INFO field offsets (the struct is variable-length, parsed from raw bytes).
mod full_dir_info {
    pub const NEXT_ENTRY_OFFSET: usize = 0;
    pub const LAST_WRITE_TIME: usize = 24;
    pub const END_OF_FILE: usize = 40;
    pub const FILE_ATTRIBUTES: usize = 56;
    pub const FILE_NAME_LENGTH: usize = 60;
    pub const FILE_NAME: usize = 68;
}

fn read_u32(buf: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(buf[at..at + 4].try_into().unwrap())
}

fn read_i64(buf: &[u8], at: usize) -> i64 {
    i64::from_le_bytes(buf[at..at + 8].try_into().unwrap())
}

pub fn enumerate_full_dir_info(dir: &Path, on_batch: &mut dyn FnMut(Listing)) -> std::io::Result<()> {
    use full_dir_info::*;
    let path = wide(dir);
    let raw = unsafe {
        CreateFileW(
            path.as_ptr(),
            FILE_LIST_DIRECTORY,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            std::ptr::null_mut(),
        )
    };
    if raw == INVALID_HANDLE_VALUE {
        return Err(std::io::Error::last_os_error());
    }
    let handle = Handle(raw);
    // u64 storage keeps the buffer 8-byte aligned as the API requires.
    let (first_size, rest_size) = buffer_sizes();
    let profile = std::env::var("FILEMAR_SPIKE_PROFILE").is_ok();
    let mut storage = vec![0u64; first_size.max(rest_size) / 8];
    let mut call_size = first_size;
    let mut sink = Sink::new(on_batch);
    let mut name_buf: Vec<u16> = Vec::with_capacity(260);
    let (mut kernel, mut parse) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
    let mut calls = 0;
    loop {
        let t = std::time::Instant::now();
        let ok = unsafe {
            GetFileInformationByHandleEx(
                handle.0,
                FileFullDirectoryInfo,
                storage.as_mut_ptr().cast(),
                call_size as u32,
            )
        };
        let call_time = t.elapsed();
        kernel += call_time;
        calls += 1;
        if profile && calls <= 3 {
            eprintln!("  call {calls}: {:.2} ms ({} KB)", call_time.as_secs_f64() * 1000.0, call_size / 1024);
        }
        call_size = rest_size;
        let t = std::time::Instant::now();
        if ok == 0 {
            let err = unsafe { GetLastError() };
            if err == ERROR_NO_MORE_FILES {
                break;
            }
            return Err(std::io::Error::from_raw_os_error(err as i32));
        }
        let buf: &[u8] = unsafe { std::slice::from_raw_parts(storage.as_ptr().cast(), storage.len() * 8) };
        let mut at = 0usize;
        loop {
            let next = read_u32(buf, at + NEXT_ENTRY_OFFSET) as usize;
            let name_bytes = read_u32(buf, at + FILE_NAME_LENGTH) as usize;
            let name_at = at + FILE_NAME;
            name_buf.clear();
            name_buf.extend(
                buf[name_at..name_at + name_bytes]
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]])),
            );
            if !is_dot_or_dotdot(&name_buf) {
                let attrs = read_u32(buf, at + FILE_ATTRIBUTES);
                let size = read_i64(buf, at + END_OF_FILE) as u64;
                let mtime = filetime_to_unix(read_i64(buf, at + LAST_WRITE_TIME));
                sink.batch.push_utf16(&name_buf, attrs, size, mtime);
                sink.maybe_flush();
            }
            if next == 0 {
                break;
            }
            at += next;
        }
        // Each kernel call can be followed by a slow one: hand out what we have.
        if calls == 1 {
            sink.flush();
        }
        parse += t.elapsed();
    }
    if profile {
        eprintln!(
            "  {calls} calls, kernel {:.2} ms, parse+batches {:.2} ms",
            kernel.as_secs_f64() * 1000.0,
            parse.as_secs_f64() * 1000.0
        );
    }
    sink.flush();
    Ok(())
}

pub fn enumerate_find_first_ex(dir: &Path, on_batch: &mut dyn FnMut(Listing)) -> std::io::Result<()> {
    let pattern = wide(&dir.join("*"));
    let mut data: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };
    let find = unsafe {
        FindFirstFileExW(
            pattern.as_ptr(),
            FindExInfoBasic,
            (&raw mut data).cast(),
            FindExSearchNameMatch,
            std::ptr::null(),
            FIND_FIRST_EX_LARGE_FETCH,
        )
    };
    if find == INVALID_HANDLE_VALUE {
        return Err(std::io::Error::last_os_error());
    }
    let mut sink = Sink::new(on_batch);
    loop {
        let len = data.cFileName.iter().position(|&c| c == 0).unwrap_or(data.cFileName.len());
        let name = &data.cFileName[..len];
        if !is_dot_or_dotdot(name) {
            let size = ((data.nFileSizeHigh as u64) << 32) | data.nFileSizeLow as u64;
            let ft = ((data.ftLastWriteTime.dwHighDateTime as i64) << 32) | data.ftLastWriteTime.dwLowDateTime as i64;
            sink.batch.push_utf16(name, data.dwFileAttributes, size, filetime_to_unix(ft));
            sink.maybe_flush();
        }
        if unsafe { FindNextFileW(find, &mut data) } == 0 {
            break;
        }
    }
    unsafe { FindClose(find) };
    sink.flush();
    Ok(())
}
