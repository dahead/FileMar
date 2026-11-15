//! Copying on Windows ([`Files`]): `CopyFileEx` copies a file with its named streams, attributes (hidden, system,
//! read-only) and modification time, like Explorer does; the creation time follows for moves across volumes. Links
//! are copied as links, folders get their attributes and times, a file is recognized by volume serial and file
//! index, and the read-only attribute is taken off before an item is deleted or replaced.

use super::attributes::SETTABLE;
use super::util::wide;
use filemar_core::file_ops::{CopyError, FileIdentity, Files, Tick};
use std::ffi::c_void;
use std::fs::{self, FileTimes, Metadata, OpenOptions};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{FileTimesExt, FileTypeExt, MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use windows::Win32::Foundation::{ERROR_REQUEST_ABORTED, HANDLE};
use windows::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, COPY_FILE_FAIL_IF_EXISTS, COPYPROGRESSROUTINE_PROGRESS, CopyFileExW,
    FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAGS_AND_ATTRIBUTES,
    FILE_WRITE_ATTRIBUTES, GetFileInformationByHandle, LPPROGRESS_ROUTINE_CALLBACK_REASON, PROGRESS_CANCEL,
    PROGRESS_CONTINUE, SetFileAttributesW,
};
use windows::core::PCWSTR;

/// Paths from this length on get the `\\?\` prefix: the Win32 calls made here directly have the classic limit
/// (`std` adds the prefix by itself).
const LONG_PATH: usize = 248;

/// The Win32 error inside an HRESULT as an `io::Error` with its kind (`AlreadyExists` for `ERROR_FILE_EXISTS`):
/// the `windows` crate's own conversion keeps the HRESULT as the OS code, whose kind is unknown, so a copy onto a
/// file in the way removed that file as if it were its own partial copy.
pub(crate) fn win32_error(e: &windows::core::Error) -> io::Error {
    let code = e.code().0 as u32;
    if code & 0xFFFF_0000 == 0x8007_0000 {
        io::Error::from_raw_os_error((code & 0xFFFF) as i32)
    } else {
        io::Error::other(e.clone())
    }
}

pub struct WindowsFiles;

impl Files for WindowsFiles {
    fn identity(&self, path: &Path) -> Option<FileIdentity> {
        // No access rights are needed to ask; folders open only with backup semantics. Links are followed.
        let file = OpenOptions::new().access_mode(0).custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0).open(path).ok()?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the handle is open for the call, `info` is a valid place to write to.
        unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }.ok()?;
        let index = (u128::from(info.nFileIndexHigh) << 32) | u128::from(info.nFileIndexLow);
        Some((u64::from(info.dwVolumeSerialNumber), index))
    }

    fn copy_file(
        &self,
        src: &Path,
        dst: &Path,
        meta: &Metadata,
        keep_created: bool,
        tick: &mut Tick,
    ) -> Result<(), CopyError> {
        if !tick(0) {
            return Err(CopyError::Cancelled);
        }
        let mut state = CopyState { tick, reported: 0, len: meta.len() };
        let (from, to) = (long_wide(src), long_wide(dst));
        // SAFETY: both paths are NUL-terminated and live for the call; `state` outlives the call, which is the
        // only time the routine runs (on this thread).
        let result = unsafe {
            CopyFileExW(
                PCWSTR(from.as_ptr()),
                PCWSTR(to.as_ptr()),
                Some(copy_progress),
                Some((&raw mut state).cast::<c_void>().cast_const()),
                None,
                COPY_FILE_FAIL_IF_EXISTS,
            )
        };
        if let Err(e) = result {
            // `dst` was created by this call unless it was in the way; a partial file does not stay.
            let error = win32_error(&e);
            if error.kind() != io::ErrorKind::AlreadyExists {
                let _ = fs::remove_file(dst);
            }
            return Err(if e.code() == ERROR_REQUEST_ABORTED.to_hresult() {
                CopyError::Cancelled
            } else {
                CopyError::Io(error)
            });
        }
        let rest = state.len.saturating_sub(state.reported);
        (state.tick)(rest);
        if keep_created && let Ok(created) = meta.created() {
            set_times(dst, FileTimes::new().set_created(created));
        }
        Ok(())
    }

    fn copy_link(&self, src: &Path, dst: &Path, meta: &Metadata) -> io::Result<()> {
        let target = fs::read_link(src)?;
        let result = if meta.file_type().is_symlink_dir() {
            std::os::windows::fs::symlink_dir(target, dst)
        } else {
            std::os::windows::fs::symlink_file(target, dst)
        };
        result.map_err(super::links::symlink_error)
    }

    /// A link of an archive: Windows wants to know whether it leads to a folder, which shows only when the target
    /// is there already (seen from the link's folder); a link to a file otherwise.
    fn make_link(&self, target: &Path, dst: &Path) -> io::Result<()> {
        let from_link = dst.parent().map(|dir| dir.join(target)).unwrap_or_else(|| target.to_path_buf());
        let result = if from_link.is_dir() {
            std::os::windows::fs::symlink_dir(target, dst)
        } else {
            std::os::windows::fs::symlink_file(target, dst)
        };
        result.map_err(super::links::symlink_error)
    }

    fn finish_folder(&self, _src: &Path, dst: &Path, meta: &Metadata) {
        let mut times = FileTimes::new();
        if let Ok(time) = meta.created() {
            times = times.set_created(time);
        }
        if let Ok(time) = meta.modified() {
            times = times.set_modified(time);
        }
        if let Ok(time) = meta.accessed() {
            times = times.set_accessed(time);
        }
        set_times(dst, times);
        let attributes = meta.file_attributes() & SETTABLE;
        if attributes != 0 {
            set_attributes(dst, attributes);
        }
    }

    fn unlock(&self, path: &Path, meta: &Metadata) {
        let attributes = meta.file_attributes();
        if attributes & FILE_ATTRIBUTE_READONLY.0 != 0 {
            set_attributes(path, attributes & SETTABLE & !FILE_ATTRIBUTE_READONLY.0);
        }
    }
}

/// What the progress routine of one `CopyFileEx` call works with.
struct CopyState<'a, 'b> {
    tick: &'a mut Tick<'b>,
    /// Bytes handed to `tick` so far; never more than `len` (named streams are not part of the operation's total).
    reported: u64,
    len: u64,
}

/// `CopyFileEx` calls this after every chunk: progress, pause (the tick blocks) and cancel.
unsafe extern "system" fn copy_progress(
    _total: i64,
    transferred: i64,
    _stream_size: i64,
    _stream_transferred: i64,
    _stream: u32,
    _reason: LPPROGRESS_ROUTINE_CALLBACK_REASON,
    _source: HANDLE,
    _destination: HANDLE,
    data: *const c_void,
) -> COPYPROGRESSROUTINE_PROGRESS {
    // SAFETY: `data` is the `CopyState` of the `CopyFileExW` call that is running on this thread.
    let state = unsafe { &mut *data.cast_mut().cast::<CopyState>() };
    let now = u64::try_from(transferred).unwrap_or(0).min(state.len);
    let step = now.saturating_sub(state.reported);
    state.reported += step;
    if (state.tick)(step) { PROGRESS_CONTINUE } else { PROGRESS_CANCEL }
}

/// Sets times on a file or folder; works on read-only items too (`FILE_WRITE_ATTRIBUTES`). Best effort.
fn set_times(path: &Path, times: FileTimes) {
    let (access, flags) = (FILE_WRITE_ATTRIBUTES.0, FILE_FLAG_BACKUP_SEMANTICS.0);
    if let Ok(file) = OpenOptions::new().access_mode(access).custom_flags(flags).open(path) {
        let _ = file.set_times(times);
    }
}

/// Sets the settable attributes of `path` to exactly `attributes`. Best effort.
fn set_attributes(path: &Path, attributes: u32) {
    let value = FILE_FLAGS_AND_ATTRIBUTES(if attributes == 0 { FILE_ATTRIBUTE_NORMAL.0 } else { attributes });
    let wide = long_wide(path);
    // SAFETY: `wide` is a NUL-terminated UTF-16 path that lives for the call.
    let _ = unsafe { SetFileAttributesW(PCWSTR(wide.as_ptr()), value) };
}

/// The NUL-terminated UTF-16 form of `path`, with the `\\?\` prefix when it is too long for the classic limit.
fn long_wide(path: &Path) -> Vec<u16> {
    let units: Vec<u16> = path.as_os_str().encode_wide().collect();
    let is = |index: usize, c: char| units.get(index) == Some(&(c as u16));
    let slashes = is(0, '\\') && is(1, '\\');
    if units.len() < LONG_PATH || (slashes && (is(2, '?') || is(2, '.'))) {
        return wide(path.as_os_str());
    }
    let (prefix, rest) = if slashes {
        (r"\\?\UNC\", &units[2..])
    } else if is(1, ':') {
        (r"\\?\", &units[..])
    } else {
        ("", &units[..]) // relative: left as it is
    };
    prefix.encode_utf16().chain(rest.iter().copied()).chain(std::iter::once(0)).collect()
}
