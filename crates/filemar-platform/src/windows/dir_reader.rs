//! Fast folder enumeration: `GetFileInformationByHandleEx(FileFullDirectoryInfo)` returns name, size, times and
//! attributes of hundreds of entries per call – no per-file system calls (see `docs/spike.md`).

use super::util::{OwnedHandle, wide_path};
use crate::windows::util::{WinIo, win32_error};
use filemar_core::dir_reader::DirReader;
use filemar_core::listing::{ATTR_LINK, ATTR_REPARSE, ItemMeta};
use std::ffi::{OsStr, OsString};
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::path::Path;
use windows::Win32::Foundation::ERROR_NO_MORE_FILES;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_TAG_INFO, FILE_BASIC_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FILE_STANDARD_INFO, FIND_FIRST_EX_FLAGS, FileAttributeTagInfo, FileBasicInfo, FileFullDirectoryInfo,
    FileStandardInfo, FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW,
    GetFileInformationByHandleEx, OPEN_EXISTING, WIN32_FIND_DATAW,
};
use windows::core::PCWSTR;

/// NTFS fills at most ~64 KB per call; larger buffers do not help (measured in the spike).
const DIR_BUFFER_BYTES: usize = 64 * 1024;

/// Seconds between 1601-01-01 (FILETIME epoch) and 1970-01-01.
const FILETIME_UNIX_DIFF_SECS: i64 = 11_644_473_600;

/// FILE_FULL_DIR_INFO field offsets (the struct has a variable length and is parsed from raw bytes).
const NEXT_ENTRY_OFFSET: usize = 0;
const CREATION_TIME: usize = 8;
const LAST_ACCESS_TIME: usize = 16;
const LAST_WRITE_TIME: usize = 24;
const CHANGE_TIME: usize = 32;
const END_OF_FILE: usize = 40;
const ALLOCATION_SIZE: usize = 48;
const FILE_ATTRIBUTES: usize = 56;
const FILE_NAME_LENGTH: usize = 60;
/// `EaSize`: holds the reparse tag for reparse points.
const EA_SIZE: usize = 64;
const FILE_NAME: usize = 68;

#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsDirReader;

pub fn filetime_to_unix(ft: i64) -> i64 {
    if ft == 0 { 0 } else { ft.div_euclid(10_000_000) - FILETIME_UNIX_DIFF_SECS }
}

fn read_u32(buf: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(buf[at..at + 4].try_into().unwrap())
}

fn read_i64(buf: &[u8], at: usize) -> i64 {
    i64::from_le_bytes(buf[at..at + 8].try_into().unwrap())
}

fn open(path: &Path, access: u32, flags: u32) -> io::Result<OwnedHandle> {
    let wide = wide_path(path);
    let handle = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(flags),
            None,
        )
    }
    .io()?;
    Ok(OwnedHandle(handle))
}

impl DirReader for WindowsDirReader {
    fn read_dir_labeled(
        &self,
        dir: &Path,
        visit: &mut dyn FnMut(&OsStr, ItemMeta),
        label: &mut dyn FnMut(&OsStr, &str),
    ) -> io::Result<()> {
        if filemar_core::virtual_folder::is_this_pc(dir) {
            crate::virtual_folders::list_drives(&super::drives::drives(), visit, label);
            return Ok(());
        }
        self.read_dir(dir, visit)
    }

    fn read_dir(&self, dir: &Path, visit: &mut dyn FnMut(&OsStr, ItemMeta)) -> io::Result<()> {
        self.read_dir_until(dir, visit, &|| false)
    }

    /// Stops between buffers of entries (each one call to the file system, the slow part on a network share).
    fn read_dir_until(
        &self,
        dir: &Path,
        visit: &mut dyn FnMut(&OsStr, ItemMeta),
        stop: &(dyn Fn() -> bool + Sync),
    ) -> io::Result<()> {
        if filemar_core::virtual_folder::is_this_pc(dir) {
            crate::virtual_folders::list_drives(&super::drives::drives(), visit, &mut |_, _| {});
            return Ok(());
        }
        if let Some(server) = filemar_core::virtual_folder::server_root(dir) {
            return super::network::list_shares(server, visit);
        }
        let handle = open(dir, FILE_LIST_DIRECTORY.0, FILE_FLAG_BACKUP_SEMANTICS.0)?;
        // u64 storage keeps the buffer 8-byte aligned as the API requires.
        let mut storage = vec![0u64; DIR_BUFFER_BYTES / 8];
        let mut wide_name: Vec<u16> = Vec::with_capacity(260);
        let mut name = String::with_capacity(260);
        loop {
            if stop() {
                return Ok(());
            }
            let result = unsafe {
                GetFileInformationByHandleEx(
                    handle.0,
                    FileFullDirectoryInfo,
                    storage.as_mut_ptr().cast(),
                    DIR_BUFFER_BYTES as u32,
                )
            };
            if let Err(e) = result {
                if e.code() == ERROR_NO_MORE_FILES.to_hresult() {
                    return Ok(());
                }
                return Err(win32_error(&e));
            }
            let buf: &[u8] = unsafe { std::slice::from_raw_parts(storage.as_ptr().cast(), DIR_BUFFER_BYTES) };
            let mut at = 0usize;
            loop {
                let next = read_u32(buf, at + NEXT_ENTRY_OFFSET) as usize;
                let name_bytes = read_u32(buf, at + FILE_NAME_LENGTH) as usize;
                let name_at = at + FILE_NAME;
                wide_name.clear();
                wide_name.extend(
                    buf[name_at..name_at + name_bytes]
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|c| u16::from_le_bytes([c[0], c[1]])),
                );
                if !matches!(wide_name.as_slice(), [0x2E] | [0x2E, 0x2E]) {
                    let mut attrs = read_u32(buf, at + FILE_ATTRIBUTES);
                    if attrs & ATTR_REPARSE != 0 && is_link_tag(read_u32(buf, at + EA_SIZE)) {
                        attrs |= ATTR_LINK;
                    }
                    let is_dir = attrs & filemar_core::listing::ATTR_DIRECTORY != 0;
                    let meta = ItemMeta {
                        attrs,
                        size: if is_dir { 0 } else { read_i64(buf, at + END_OF_FILE) as u64 },
                        modified: filetime_to_unix(read_i64(buf, at + LAST_WRITE_TIME)),
                        created: filetime_to_unix(read_i64(buf, at + CREATION_TIME)),
                        accessed: filetime_to_unix(read_i64(buf, at + LAST_ACCESS_TIME)),
                        changed: filetime_to_unix(read_i64(buf, at + CHANGE_TIME)),
                        allocated: if is_dir { 0 } else { read_i64(buf, at + ALLOCATION_SIZE) as u64 },
                        // The directory listing has no link count: hard links count once per name (as in
                        // Explorer).
                        hard_link_id: 0,
                    };
                    // Reused buffer: no allocation for valid UTF-16 names (unpaired surrogates are rare).
                    name.clear();
                    if char::decode_utf16(wide_name.iter().copied()).all(|c| c.map(|c| name.push(c)).is_ok()) {
                        visit(OsStr::new(&name), meta);
                    } else {
                        visit(&OsString::from_wide(&wide_name), meta);
                    }
                }
                if next == 0 {
                    break;
                }
                at += next;
            }
        }
    }

    fn stat_names(&self, dir: &Path, names: &[OsString], out: &mut dyn FnMut(&OsStr, Option<ItemMeta>)) {
        use std::os::windows::fs::MetadataExt;
        for name in names {
            let meta = dir.join(name).symlink_metadata().ok().map(|m| {
                let mut attrs = m.file_attributes();
                if attrs & ATTR_REPARSE != 0 && reparse_tag(&dir.join(name)).is_some_and(is_link_tag) {
                    attrs |= ATTR_LINK;
                }
                let is_dir = attrs & filemar_core::listing::ATTR_DIRECTORY != 0;
                ItemMeta {
                    attrs,
                    size: if is_dir { 0 } else { m.file_size() },
                    modified: filetime_to_unix(m.last_write_time() as i64),
                    created: filetime_to_unix(m.creation_time() as i64),
                    accessed: filetime_to_unix(m.last_access_time() as i64),
                    changed: change_time(&dir.join(name)),
                    allocated: if is_dir { 0 } else { allocation_size(&dir.join(name)) },
                    hard_link_id: 0,
                }
            });
            // A case-only rename reports the old and the new spelling, and both are found on a case-insensitive
            // file system: the spelling that is not the one on disk is gone, or the list shows a second row.
            let meta = meta.filter(|_| disk_name(&dir.join(name)).is_none_or(|on_disk| on_disk == *name));
            out(name, meta);
        }
    }

    /// Enters cloud folders (OneDrive / cloud-files placeholders are reparse points), but not symbolic links or
    /// junctions.
    fn enter_link(&self, path: &Path) -> bool {
        reparse_tag(path).is_some_and(is_cloud_tag)
    }
}

/// The name of `path`'s item as it is spelled on disk (`None` when it cannot be found).
fn disk_name(path: &Path) -> Option<OsString> {
    let wide = wide_path(path);
    let mut data = WIN32_FIND_DATAW::default();
    // SAFETY: NUL-terminated path; `data` is a WIN32_FIND_DATAW, as FindExInfoBasic writes; the handle is closed.
    let handle = unsafe {
        FindFirstFileExW(
            PCWSTR(wide.as_ptr()),
            FindExInfoBasic,
            (&raw mut data).cast(),
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_FLAGS(0),
        )
    }
    .ok()?;
    // SAFETY: the handle came from FindFirstFileExW and is closed once.
    let _ = unsafe { FindClose(handle) };
    let len = data.cFileName.iter().position(|&c| c == 0).unwrap_or(data.cFileName.len());
    Some(OsString::from_wide(&data.cFileName[..len]))
}

/// `IO_REPARSE_TAG_SYMLINK` and `IO_REPARSE_TAG_MOUNT_POINT` (junctions): items shown with the link arrow.
fn is_link_tag(tag: u32) -> bool {
    matches!(tag, 0xA000_000C | 0xA000_0003)
}

/// `IO_REPARSE_TAG_CLOUD` and its variants `IO_REPARSE_TAG_CLOUD_1` .. `_F` (0x9000_x01A).
fn is_cloud_tag(tag: u32) -> bool {
    tag & 0xFFFF_0FFF == 0x9000_001A
}

fn reparse_tag(path: &Path) -> Option<u32> {
    let flags = FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0;
    let handle = open(path, FILE_READ_ATTRIBUTES.0, flags).ok()?;
    let mut info = FILE_ATTRIBUTE_TAG_INFO::default();
    unsafe {
        GetFileInformationByHandleEx(
            handle.0,
            FileAttributeTagInfo,
            (&raw mut info).cast(),
            size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
        )
    }
    .ok()?;
    Some(info.ReparseTag)
}

/// `ChangeTime` of one entry (not in std's metadata): only for the few entries a watcher reports.
fn change_time(path: &Path) -> i64 {
    let flags = FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0;
    let Ok(handle) = open(path, FILE_READ_ATTRIBUTES.0, flags) else { return 0 };
    let mut info = FILE_BASIC_INFO::default();
    let ok = unsafe {
        GetFileInformationByHandleEx(
            handle.0,
            FileBasicInfo,
            (&raw mut info).cast(),
            size_of::<FILE_BASIC_INFO>() as u32,
        )
    };
    if ok.is_ok() { filetime_to_unix(info.ChangeTime) } else { 0 }
}

/// `AllocationSize` of one file (not in std's metadata), 0 when unknown: only for the few entries a watcher reports
/// or Properties shows.
fn allocation_size(path: &Path) -> u64 {
    let flags = FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0;
    let Ok(handle) = open(path, FILE_READ_ATTRIBUTES.0, flags) else { return 0 };
    let mut info = FILE_STANDARD_INFO::default();
    let ok = unsafe {
        GetFileInformationByHandleEx(
            handle.0,
            FileStandardInfo,
            (&raw mut info).cast(),
            size_of::<FILE_STANDARD_INFO>() as u32,
        )
    };
    if ok.is_ok() { u64::try_from(info.AllocationSize).unwrap_or(0) } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use filemar_core::dir_reader::StdDirReader;
    use filemar_core::listing::{ATTR_DIRECTORY, ATTR_HIDDEN};

    fn read(reader: &dyn DirReader, dir: &Path) -> Vec<(String, ItemMeta)> {
        let mut seen = Vec::new();
        reader.read_dir(dir, &mut |n, m| seen.push((n.to_string_lossy().into_owned(), m))).unwrap();
        seen.sort_by(|a, b| a.0.cmp(&b.0));
        seen
    }

    #[test]
    fn matches_std_reader() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "hello").unwrap();
        std::fs::write(dir.path().join("Ärger ü.md"), "x".repeat(70_000)).unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        for i in 0..3000 {
            std::fs::write(dir.path().join(format!("f{i:05}.bin")), "").unwrap();
        }
        let fast = read(&WindowsDirReader, dir.path());
        let std = read(&StdDirReader, dir.path());
        assert_eq!(fast.len(), 3003);
        assert_eq!(fast.len(), std.len());
        for ((name, meta), (std_name, std_meta)) in fast.iter().zip(&std) {
            assert_eq!(name, std_name);
            assert_eq!(meta.size, std_meta.size, "{name}");
            assert_eq!(meta.modified, std_meta.modified, "{name}");
            assert_eq!(meta.created, std_meta.created, "{name}");
            assert_eq!(meta.attrs & ATTR_DIRECTORY, std_meta.attrs & ATTR_DIRECTORY, "{name}");
        }
    }

    /// A case-only rename names both spellings, and both would be found: only the one on disk is there.
    #[test]
    fn a_case_only_rename_reports_the_old_spelling_gone() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "x").unwrap();
        std::fs::rename(dir.path().join("a.txt"), dir.path().join("A.txt")).unwrap();
        let mut seen = Vec::new();
        let names = [OsString::from("a.txt"), OsString::from("A.txt")];
        WindowsDirReader.stat_names(dir.path(), &names, &mut |n, m| seen.push((n.to_owned(), m.is_some())));
        assert_eq!(seen, [(OsString::from("a.txt"), false), (OsString::from("A.txt"), true)]);
    }

    #[test]
    fn reports_hidden_attribute_and_errors() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("secret");
        std::fs::write(&file, "").unwrap();
        std::process::Command::new("attrib").arg("+h").arg(&file).status().unwrap();
        let seen = read(&WindowsDirReader, dir.path());
        assert!(seen[0].1.attrs & ATTR_HIDDEN != 0);
        assert!(WindowsDirReader.read_dir(&dir.path().join("missing"), &mut |_, _| {}).is_err());
        assert!(!WindowsDirReader.enter_link(dir.path()));
    }

    /// Folders, junctions to folders and hidden folders (attribute) are subfolders, files are not.
    #[test]
    fn reads_subfolders_with_hidden_attribute() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        std::fs::create_dir(d.join("sub")).unwrap();
        std::fs::create_dir(d.join("secret")).unwrap();
        std::fs::write(d.join("file.txt"), "").unwrap();
        std::process::Command::new("attrib").arg("+h").arg(d.join("secret")).status().unwrap();
        let junction = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(d.join("to sub"))
            .arg(d.join("sub"))
            .output()
            .unwrap();
        assert!(junction.status.success());
        let mut seen = Vec::new();
        WindowsDirReader
            .read_subfolders(d, &mut |n, hidden| seen.push((n.to_string_lossy().into_owned(), hidden)))
            .unwrap();
        seen.sort();
        let expected = [("secret", true), ("sub", false), ("to sub", false)];
        assert_eq!(seen, expected.map(|(n, h)| (n.to_owned(), h)));
    }

    /// No `\\?\` prefix was used: a folder deeper than 260 characters could not be listed.
    #[test]
    fn folders_with_long_paths_are_read() {
        let dir = tempfile::tempdir().unwrap();
        let mut deep = dir.path().to_path_buf();
        while deep.as_os_str().len() < 300 {
            deep.push("a folder with a rather long name");
        }
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("inside.txt"), "x").unwrap();
        let seen = read(&WindowsDirReader, &deep);
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].0, "inside.txt");
        assert_eq!(seen[0].1.size, 1);
    }

    #[test]
    fn cloud_tags() {
        assert!(is_cloud_tag(0x9000_001A));
        assert!(is_cloud_tag(0x9000_F01A));
        assert!(!is_cloud_tag(0xA000_000C)); // symbolic link
        assert!(!is_cloud_tag(0xA000_0003)); // junction
    }
}
