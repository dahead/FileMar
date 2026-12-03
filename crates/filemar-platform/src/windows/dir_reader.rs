//! Fast folder enumeration: `GetFileInformationByHandleEx(FileFullDirectoryInfo)` returns name, size, times and
//! attributes of hundreds of entries per call – no per-file system calls.

use super::util::{OwnedHandle, wide_path};
use crate::windows::util::{WinIo, win32_error};
use filemar_fs::control::{Cancelled, Control};
use filemar_fs::listing::DirReader;
use filemar_fs::listing::{Attrs, ItemKind, ItemMeta};
use filemar_fs::path::{PlaceKind, Rules};
use filemar_fs::time::Timestamp;
use std::ffi::{OsStr, OsString};
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::path::Path;
use windows::Win32::Foundation::ERROR_NO_MORE_FILES;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_TAG_INFO, FILE_BASIC_INFO,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_STANDARD_INFO, FIND_FIRST_EX_FLAGS,
    FileAttributeTagInfo, FileBasicInfo, FileFullDirectoryInfo, FileStandardInfo, FindClose, FindExInfoBasic,
    FindExSearchNameMatch, FindFirstFileExW, GetFileInformationByHandleEx, OPEN_EXISTING, WIN32_FIND_DATAW,
};
use windows::core::PCWSTR;

/// The kind of an entry with the Windows attribute word `raw`; `link` says whether its reparse point is a link
/// (asked only for reparse points: Windows marks cloud placeholders as reparse points too).
fn item_kind(raw: u32, link: impl FnOnce() -> bool) -> ItemKind {
    let folder = raw & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
    if raw & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 && link() {
        ItemKind::Link { to_folder: folder }
    } else if folder {
        ItemKind::Folder
    } else {
        ItemKind::File
    }
}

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

/// How this system writes places (`Capabilities::slash_share_lists` is taken from it), for telling This PC.
pub(crate) const PLACE_RULES: Rules = Rules { slash_share_lists: true };

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WindowsDirReader;

/// The instant of a `FILETIME` (100 ns since 1601); `None` for 0, which Windows writes for "not recorded".
fn file_time(ft: i64) -> Option<Timestamp> {
    if ft == 0 { None } else { Timestamp::from_unix(ft.div_euclid(10_000_000) - FILETIME_UNIX_DIFF_SECS) }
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
        if PlaceKind::of(dir, &PLACE_RULES).is_this_pc() {
            crate::common::virtual_folders::list_drives(&super::drives::drives(), visit, label);
            return Ok(());
        }
        self.read_dir(dir, visit)
    }

    fn read_dir(&self, dir: &Path, visit: &mut dyn FnMut(&OsStr, ItemMeta)) -> io::Result<()> {
        self.read_dir_until(dir, visit, Control::never())
    }

    /// Stops between buffers of entries (each one call to the file system, the slow part on a network share).
    fn read_dir_until(&self, dir: &Path, visit: &mut dyn FnMut(&OsStr, ItemMeta), control: &Control) -> io::Result<()> {
        let kind = PlaceKind::of(dir, &PLACE_RULES);
        if kind.is_this_pc() {
            crate::common::virtual_folders::list_drives(&super::drives::drives(), visit, &mut |_, _| {});
            return Ok(());
        }
        if let Some(server) = kind.name_in(dir).filter(|_| kind == PlaceKind::Shares) {
            return super::network::list_shares(server, visit);
        }
        let handle = open(dir, FILE_LIST_DIRECTORY.0, FILE_FLAG_BACKUP_SEMANTICS.0)?;
        // u64 storage keeps the buffer 8-byte aligned as the API requires.
        let mut storage = vec![0u64; DIR_BUFFER_BYTES / 8];
        let mut wide_name: Vec<u16> = Vec::with_capacity(260);
        let mut name = String::with_capacity(260);
        loop {
            if control.is_cancelled() {
                return Err(Cancelled.into());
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
                    let raw = read_u32(buf, at + FILE_ATTRIBUTES);
                    let kind = item_kind(raw, || is_link_tag(read_u32(buf, at + EA_SIZE)));
                    let is_dir = kind.is_folder();
                    let meta = ItemMeta {
                        kind,
                        attrs: Attrs::from_windows(raw),
                        size: if is_dir { 0 } else { read_i64(buf, at + END_OF_FILE) as u64 },
                        modified: file_time(read_i64(buf, at + LAST_WRITE_TIME)),
                        created: file_time(read_i64(buf, at + CREATION_TIME)),
                        accessed: file_time(read_i64(buf, at + LAST_ACCESS_TIME)),
                        changed: file_time(read_i64(buf, at + CHANGE_TIME)),
                        allocated: if is_dir { 0 } else { read_i64(buf, at + ALLOCATION_SIZE) as u64 },
                        // The directory listing has no link count: hard links count once per name (as in
                        // Explorer).
                        hard_link_id: None,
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
                let raw = m.file_attributes();
                let kind = item_kind(raw, || reparse_tag(&dir.join(name)).is_some_and(is_link_tag));
                let is_dir = kind.is_folder();
                ItemMeta {
                    kind,
                    attrs: Attrs::from_windows(raw),
                    size: if is_dir { 0 } else { m.file_size() },
                    modified: file_time(m.last_write_time() as i64),
                    created: file_time(m.creation_time() as i64),
                    accessed: file_time(m.last_access_time() as i64),
                    changed: change_time(&dir.join(name)),
                    allocated: if is_dir { 0 } else { allocation_size(&dir.join(name)) },
                    hard_link_id: None,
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
fn change_time(path: &Path) -> Option<Timestamp> {
    let flags = FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0;
    let Ok(handle) = open(path, FILE_READ_ATTRIBUTES.0, flags) else { return None };
    let mut info = FILE_BASIC_INFO::default();
    let ok = unsafe {
        GetFileInformationByHandleEx(
            handle.0,
            FileBasicInfo,
            (&raw mut info).cast(),
            size_of::<FILE_BASIC_INFO>() as u32,
        )
    };
    if ok.is_ok() { file_time(info.ChangeTime) } else { None }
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
