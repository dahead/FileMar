//! File tags as the NTFS alternate data stream `user.xdg.tags` (same name and content as the Linux attribute: tag
//! names separated by commas, UTF-8). Folders carry streams as well. Writing a stream would change the item's last
//! write time, so it is put back afterwards, as tagging on Linux leaves it alone. FAT / exFAT and most network
//! file systems have no streams.

use filemar_core::tags::{ATTRIBUTE, ItemTags, TagStore, unsupported};
use filemar_fs::path::LocalPath;
use std::ffi::OsString;
use std::fs::{FileTimes, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use windows::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_WRITE_ATTRIBUTES};

/// `ERROR_INVALID_NAME`: the file system knows no streams (FAT, exFAT).
const INVALID_NAME: i32 = 123;
/// `ERROR_INVALID_PARAMETER` and `ERROR_NOT_SUPPORTED`: network file systems without streams.
const NO_STREAMS: [i32; 2] = [87, 50];

pub(crate) struct StreamTags;

fn stream(path: &Path) -> OsString {
    let mut s = path.as_os_str().to_owned();
    s.push(":");
    s.push(ATTRIBUTE);
    s
}

fn no_streams(e: &io::Error) -> bool {
    e.raw_os_error().is_some_and(|c| c == INVALID_NAME || NO_STREAMS.contains(&c))
}

impl TagStore for StreamTags {
    fn read(&self, path: &LocalPath) -> io::Result<ItemTags> {
        match std::fs::read(stream(path)) {
            Ok(bytes) => Ok(ItemTags::parse(String::from_utf8_lossy(&bytes).trim_matches('\0'))),
            Err(e) if e.kind() == io::ErrorKind::NotFound || no_streams(&e) => Ok(ItemTags::default()),
            Err(e) => Err(e),
        }
    }

    fn write(&self, path: &LocalPath, tags: &ItemTags) -> io::Result<()> {
        let modified = std::fs::metadata(path)?.modified().ok();
        let result = match tags.stored() {
            Some(v) => std::fs::write(stream(path), v.as_bytes()),
            None => match std::fs::remove_file(stream(path)) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                other => other,
            },
        };
        match result {
            Err(e) if no_streams(&e) => return Err(unsupported()),
            Err(e) => return Err(e),
            Ok(()) => {}
        }
        if let Some(time) = modified {
            // Best effort: without the right to change attributes the new time stays.
            let item = OpenOptions::new()
                .access_mode(FILE_WRITE_ATTRIBUTES.0)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
                .open(path);
            if let Ok(item) = item {
                let _ = item.set_times(FileTimes::new().set_modified(time));
            }
        }
        Ok(())
    }
}

/// Copies the tags of folder `src` to its copy `dst` (`CopyFileEx` takes a file's streams along, a folder's not).
pub(super) fn copy_folder_tags(src: &Path, dst: &Path) {
    if let Ok(bytes) = std::fs::read(stream(src)) {
        let _ = std::fs::write(stream(dst), bytes);
    }
}
