//! What differs between the systems: which items are hidden, and the identity of a file. Two names of one file
//! are not duplicates: hard links (deleting one frees nothing), and one file reached by two paths – a bind mount,
//! a `subst` drive, a folder link – where deleting "the copy" deletes the file. So the identity is recorded for
//! every file, not only for those with several links. Linux learns it from the metadata the walk reads anyway,
//! Windows from the handle the first read opens.

use std::fs::{DirEntry, File, Metadata};
use std::path::PathBuf;

/// A file's identity (device / volume, file number).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileId(pub u64, pub u128);

/// The identity of a file the walk found, from its metadata.
#[cfg(unix)]
pub fn entry_id(meta: &Metadata) -> Option<FileId> {
    use std::os::unix::fs::MetadataExt;
    Some(FileId(meta.dev(), u128::from(meta.ino())))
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
    ok.then(|| FileId(u64::from(info.dwVolumeSerialNumber), index))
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

/// File systems whose files are no data but kernel interfaces (some endless, some blocking) or copies of files
/// found elsewhere (the document portal).
#[cfg(target_os = "linux")]
const PSEUDO: &[&str] = &[
    "proc",
    "sysfs",
    "devtmpfs",
    "devpts",
    "cgroup",
    "cgroup2",
    "securityfs",
    "debugfs",
    "tracefs",
    "pstore",
    "bpf",
    "configfs",
    "fusectl",
    "mqueue",
    "hugetlbfs",
    "efivarfs",
    "binfmt_misc",
    "rpc_pipefs",
    "nsfs",
    "selinuxfs",
    "fuse.portal",
];

/// Mount points of such file systems (Linux: `/proc`, `/sys`, `/dev`, …), sorted; the walk does not enter them.
#[cfg(target_os = "linux")]
pub fn pseudo_mounts() -> Vec<PathBuf> {
    let text = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    let mut out = pseudo_in(&text);
    out.sort_unstable();
    out
}

#[cfg(not(target_os = "linux"))]
pub fn pseudo_mounts() -> Vec<PathBuf> {
    Vec::new()
}

/// The mount points of pseudo file systems in a `mountinfo` text: the fifth field, the type after " - ".
#[cfg(target_os = "linux")]
fn pseudo_in(mountinfo: &str) -> Vec<PathBuf> {
    mountinfo
        .lines()
        .filter_map(|line| {
            let (fields, rest) = line.split_once(" - ")?;
            let kind = rest.split(' ').next()?;
            let point = fields.split(' ').nth(4)?;
            PSEUDO.contains(&kind).then(|| unescape(point))
        })
        .collect()
}

/// A `mountinfo` path: space, tab, newline and backslash come as three octal digits (`\040`).
#[cfg(target_os = "linux")]
fn unescape(field: &str) -> PathBuf {
    use std::os::unix::ffi::OsStringExt;
    let bytes = field.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let octal = (bytes[i] == b'\\')
            .then(|| bytes.get(i + 1..i + 4))
            .flatten()
            .filter(|d| d.iter().all(u8::is_ascii_digit))
            .and_then(|d| u8::from_str_radix(std::str::from_utf8(d).ok()?, 8).ok());
        match octal {
            Some(byte) => {
                out.push(byte);
                i += 4;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    PathBuf::from(std::ffi::OsString::from_vec(out))
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn pseudo_mounts_come_from_their_type() {
        let info = "22 1 0:21 / /proc rw,nosuid shared:5 - proc proc rw\n\
                    23 1 0:22 / /sys rw shared:6 - sysfs sysfs rw\n\
                    30 1 8:1 / / rw shared:1 - ext4 /dev/sda1 rw\n\
                    40 30 8:2 / /mnt/my\\040disk rw shared:9 - ext4 /dev/sdb1 rw\n\
                    41 30 0:50 / /run/user/1000/doc rw shared:10 - fuse.portal portal rw\n";
        assert_eq!(pseudo_in(info), [PathBuf::from("/proc"), "/sys".into(), "/run/user/1000/doc".into()]);
        assert_eq!(unescape("/mnt/my\\040disk"), PathBuf::from("/mnt/my disk"));
    }
}
