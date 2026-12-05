//! Copying on Windows ([`Files`]): `CopyFileEx` copies a file with its named streams, attributes (hidden, system,
//! read-only) and modification time, like Explorer does; the creation time follows for moves across volumes. Links
//! are copied as links, folders get their attributes and times, a file is recognized by volume serial and 128-bit
//! file id, and the read-only attribute is taken off before an item is deleted or replaced.

use super::util::{wide_path, win32_error};
use filemar_fs::control::Cancelled;
use filemar_fs::transfer::TransferMode;
use filemar_fs::vfs::{FileIdentity, Files, Tick};
use std::ffi::c_void;
use std::fs::{self, FileTimes, Metadata, OpenOptions};
use std::io;
use std::os::windows::fs::{FileTimesExt, FileTypeExt, MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use windows::Win32::Foundation::{ERROR_REQUEST_ABORTED, HANDLE};
use windows::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, COPY_FILE_FAIL_IF_EXISTS, COPYPROGRESSROUTINE_PROGRESS, CopyFileExW,
    FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAGS_AND_ATTRIBUTES,
    FILE_ID_INFO, FILE_WRITE_ATTRIBUTES, FileIdInfo, GetFileInformationByHandle, GetFileInformationByHandleEx,
    LPPROGRESS_ROUTINE_CALLBACK_REASON, PROGRESS_CANCEL, PROGRESS_CONTINUE, SetFileAttributesW,
};
use windows::core::PCWSTR;

/// The attributes `SetFileAttributesW` accepts (read-only, hidden, system, archive, temporary, offline, not
/// content indexed); the others (directory, reparse point, …) are not passed back.
const SETTABLE: u32 = 0x3127;

pub(crate) struct WindowsFiles;

impl Files for WindowsFiles {
    fn identity(&self, path: &Path) -> Option<FileIdentity> {
        // No access rights are needed to ask; folders open only with backup semantics. Links are followed.
        let file = OpenOptions::new().access_mode(0).custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0).open(path).ok()?;
        handle_identity(HANDLE(file.as_raw_handle()))
    }

    fn copy_file(
        &self,
        src: &Path,
        dst: &Path,
        meta: &Metadata,
        mode: TransferMode,
        tick: &mut Tick,
    ) -> io::Result<()> {
        tick(0)?;
        let mut state = CopyState { tick, reported: 0, len: meta.len(), created: None, cancelled: false };
        let (from, to) = (wide_path(src), wide_path(dst));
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
            // A partial file does not stay – but only the one this call created: the call may have failed before
            // it made `dst` (a sharing violation on the source), and another program may have made one since.
            let error = win32_error(&e);
            if let Some(created) = state.created
                && (created.is_none() || self.identity(dst) == created)
            {
                let _ = fs::remove_file(dst);
            }
            // Aborted is a cancel only when the tick asked for it; otherwise the system stopped the copy.
            return Err(if state.cancelled && e.code() == ERROR_REQUEST_ABORTED.to_hresult() {
                Cancelled.into()
            } else {
                error
            });
        }
        let rest = state.len.saturating_sub(state.reported);
        let _ = (state.tick)(rest);
        if mode == TransferMode::Move
            && let Ok(created) = meta.created()
        {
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

    fn finish_folder(&self, src: &Path, dst: &Path, meta: &Metadata) {
        // Before the times: writing the stream would change them.
        super::tags::copy_folder_tags(src, dst);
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
    /// Set once the routine saw the destination this call opened: its identity (`None` inside when unknown).
    created: Option<Option<FileIdentity>>,
    /// The tick cancelled the copy (the routine returned `PROGRESS_CANCEL`).
    cancelled: bool,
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
    destination: HANDLE,
    data: *const c_void,
) -> COPYPROGRESSROUTINE_PROGRESS {
    // SAFETY: `data` is the `CopyState` of the `CopyFileExW` call that is running on this thread.
    let state = unsafe { &mut *data.cast_mut().cast::<CopyState>() };
    if state.created.is_none() {
        // The first call comes when the destination is open (stream switch), before any data is written.
        state.created = Some(handle_identity(destination));
    }
    let now = u64::try_from(transferred).unwrap_or(0).min(state.len);
    let step = now.saturating_sub(state.reported);
    state.reported += step;
    match (state.tick)(step) {
        Ok(()) => PROGRESS_CONTINUE,
        Err(Cancelled) => {
            state.cancelled = true;
            PROGRESS_CANCEL
        }
    }
}

/// The identity of an open file: volume serial and 128-bit file id (`FileIdInfo`; the 64-bit file index is not
/// unique on ReFS and Dev Drives). Where that is not supported, the file index; an id of zero means the file system
/// has none (some redirectors), so the identity is unknown.
fn handle_identity(handle: HANDLE) -> Option<FileIdentity> {
    let mut id = FILE_ID_INFO::default();
    // SAFETY: the handle is open for the call; `id` is writable for the size passed.
    let ex = unsafe {
        GetFileInformationByHandleEx(handle, FileIdInfo, (&raw mut id).cast(), size_of::<FILE_ID_INFO>() as u32)
    };
    let (volume, file) = if ex.is_ok() {
        (id.VolumeSerialNumber, u128::from_le_bytes(id.FileId.Identifier))
    } else {
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the handle is open for the call, `info` is a valid place to write to.
        unsafe { GetFileInformationByHandle(handle, &mut info) }.ok()?;
        let index = (u128::from(info.nFileIndexHigh) << 32) | u128::from(info.nFileIndexLow);
        (u64::from(info.dwVolumeSerialNumber), index)
    };
    (file != 0).then_some(FileIdentity { volume, file })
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
    let wide = wide_path(path);
    // SAFETY: `wide` is a NUL-terminated UTF-16 path that lives for the call.
    let _ = unsafe { SetFileAttributesW(PCWSTR(wide.as_ptr()), value) };
}
