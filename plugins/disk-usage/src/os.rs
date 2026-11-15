//! What differs between the systems while scanning: which folders are entered and which files are one file under
//! several names. A scan stays on the file system of its folder: Linux compares the device of every subfolder with
//! the folder's (other partitions, network mounts, `/proc` and the like are not entered); Windows does not follow
//! links, junctions and mounted volumes (reparse points that stand for another name) but enters cloud folders
//! (OneDrive), whose reparse points are no such names.

use std::fs::{DirEntry, Metadata};

/// The device of a folder (Linux); the scan enters only subfolders on the same one.
#[cfg(unix)]
pub fn device(meta: &Metadata) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    Some(meta.dev())
}

#[cfg(not(unix))]
pub fn device(_meta: &Metadata) -> Option<u64> {
    None
}

/// Whether the scan enters the subfolder `entry` (a folder, not a link, as the enumeration says).
#[cfg(unix)]
pub fn enters(entry: &DirEntry, device: Option<u64>) -> bool {
    use std::os::unix::fs::MetadataExt;
    device.is_none() || entry.metadata().is_ok_and(|m| Some(m.dev()) == device)
}

#[cfg(windows)]
pub fn enters(entry: &DirEntry, _device: Option<u64>) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    // Free on Windows: the enumeration brought the attributes along.
    let Ok(meta) = entry.metadata() else { return false };
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 || !name_surrogate(&entry.path())
}

/// Whether the reparse point at `path` stands for another name (a link, a junction, a mounted volume).
#[cfg(windows)]
fn name_surrogate(path: &std::path::Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{FindClose, FindFirstFileW, WIN32_FIND_DATAW};
    /// `IsReparseTagNameSurrogate`.
    const NAME_SURROGATE: u32 = 0x2000_0000;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: a zeroed struct is a valid out parameter.
    let mut data: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };
    // SAFETY: `wide` ends with a 0 and lives for the call, `data` is writable.
    let find = unsafe { FindFirstFileW(wide.as_ptr(), &mut data) };
    if find == INVALID_HANDLE_VALUE {
        // Unreadable: not entered.
        return true;
    }
    // SAFETY: `find` is the open search of the call above.
    unsafe { FindClose(find) };
    // For a reparse point `dwReserved0` holds its tag.
    data.dwReserved0 & NAME_SURROGATE != 0
}

/// The identity of a file with several names (hard links), counted once; `None` for a file with one name or where
/// the enumeration does not tell (Windows: it would take opening every file).
#[cfg(unix)]
pub fn link_id(meta: &Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    (meta.nlink() > 1).then(|| (meta.dev(), meta.ino()))
}

#[cfg(not(unix))]
pub fn link_id(_meta: &Metadata) -> Option<(u64, u64)> {
    None
}
