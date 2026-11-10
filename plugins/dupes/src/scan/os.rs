//! What differs between the systems: which items are hidden, and the identity of a file with several hard links
//! (two names of one file are not duplicates – deleting one frees nothing). Linux learns it from the metadata the
//! walk reads anyway, Windows from the handle the first read opens.

use std::fs::{DirEntry, File, Metadata};

/// A file's identity (device / volume, file number); only known for files with more than one hard link.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileId(pub u64, pub u128);

/// The identity of a file the walk found, from its metadata.
#[cfg(unix)]
pub fn entry_id(meta: &Metadata) -> Option<FileId> {
    use std::os::unix::fs::MetadataExt;
    (meta.nlink() > 1).then(|| FileId(meta.dev(), u128::from(meta.ino())))
}

#[cfg(not(unix))]
pub fn entry_id(_meta: &Metadata) -> Option<FileId> {
    None
}

/// The identity of an opened file; only where [`entry_id`] cannot tell.
#[cfg(windows)]
pub fn file_id(file: &File) -> Option<FileId> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle};
    // SAFETY: a zeroed struct is a valid out parameter; the handle is open for the call.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `file` owns a valid handle, `info` is writable.
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } != 0;
    let index = (u128::from(info.nFileIndexHigh) << 32) | u128::from(info.nFileIndexLow);
    (ok && info.nNumberOfLinks > 1).then(|| FileId(u64::from(info.dwVolumeSerialNumber), index))
}

#[cfg(not(windows))]
pub fn file_id(_file: &File) -> Option<FileId> {
    None
}

/// Whether [`file_id`] must be asked: [`entry_id`] does not know.
pub const IDS_FROM_HANDLE: bool = cfg!(windows);

/// Whether an item is hidden: Linux names starting with a dot, Windows the hidden attribute.
#[cfg(windows)]
pub fn hidden(_name: &str, entry: &DirEntry) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 2;
    // Free on Windows: the enumeration brought the attributes along.
    entry.metadata().is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0)
}

#[cfg(not(windows))]
pub fn hidden(name: &str, _entry: &DirEntry) -> bool {
    name.starts_with('.')
}
