//! Folder enumeration on macOS: names from `readdir`, size, times and mode of each from `fstatat`, delivered entry by
//! entry. An item is hidden by a dot in front of its name or by the Finder's hidden flag (`~/Library`, `/usr`).
//! macOS marks what lies only in the cloud (iCloud Drive and every client with a File Provider) as dataless.

use super::mounts;
use filemar_core::cloud::mark_placeholder;
use filemar_fs::control::{Cancelled, Control};
use filemar_fs::listing::{Attr, Attrs, CloudState, DirReader, HardLinkId, ItemKind, ItemMeta, Volumes};
use filemar_fs::path::LocalPath;
use filemar_fs::time::Timestamp;
use rustix::fd::{AsFd, BorrowedFd, OwnedFd};
use rustix::fs::{AtFlags, CWD, Dir, FileType, Mode, OFlags, openat, statat};
use std::ffi::{CStr, CString, OsStr, OsString};
use std::io;
use std::os::unix::ffi::OsStrExt;

/// The write bits of owner, group and others.
const ANY_WRITE: u32 = 0o222;
/// The unit of `st_blocks`, whatever the file system's block size.
const BLOCK_BYTES: u64 = 512;
/// The flag of a file or folder whose content is not on the disk (`SF_DATALESS` in `sys/stat.h`): reading it downloads
/// it, `fstatat` does not.
const DATALESS: u32 = 0x4000_0000;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct MacDirReader;

impl DirReader for MacDirReader {
    fn volumes(&self, root: &LocalPath) -> Volumes {
        mounts::volumes(root)
    }

    fn read_dir(&self, dir: &LocalPath, visit: &mut dyn FnMut(&OsStr, ItemMeta)) -> io::Result<()> {
        self.read_dir_until(dir, visit, Control::never())
    }

    fn read_dir_until(
        &self,
        dir: &LocalPath,
        visit: &mut dyn FnMut(&OsStr, ItemMeta),
        control: &Control,
    ) -> io::Result<()> {
        let fd = open_folder(dir)?;
        for entry in Dir::read_from(&fd)? {
            if control.is_cancelled() {
                return Err(Cancelled.into());
            }
            let entry = entry?;
            let name = entry.file_name();
            if name == c"." || name == c".." {
                continue;
            }
            // An entry deleted since it was listed is left out.
            if let Some(meta) = stat_entry(fd.as_fd(), name) {
                visit(OsStr::from_bytes(name.to_bytes()), meta);
            }
        }
        Ok(())
    }

    fn stat_names(&self, dir: &LocalPath, names: &[OsString], out: &mut dyn FnMut(&OsStr, Option<ItemMeta>)) {
        let folder = open_folder(dir).ok();
        for name in names {
            let meta = folder.as_ref().and_then(|fd| {
                let name = CString::new(name.as_bytes()).ok()?;
                stat_entry(fd.as_fd(), &name)
            });
            out(name, meta);
        }
    }
}

fn open_folder(dir: &LocalPath) -> io::Result<OwnedFd> {
    Ok(openat(CWD, dir.as_path(), OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC, Mode::empty())?)
}

/// The metadata of the entry `name` of the open folder `dir`; `None` if it does not exist (any more).
fn stat_entry(dir: BorrowedFd<'_>, name: &CStr) -> Option<ItemMeta> {
    let stat = statat(dir, name, AtFlags::SYMLINK_NOFOLLOW).ok()?;
    let mut meta = ItemMeta { attrs: Attrs::NONE.with_unix_name(name.to_bytes()), ..ItemMeta::default() };
    match FileType::from_raw_mode(stat.st_mode) {
        FileType::Directory => meta.kind = ItemKind::Folder,
        FileType::Symlink => {
            meta.attrs.insert(Attr::Reparse);
            // A link to a folder counts as a folder (not followed by recursive walks, see `DirReader`).
            let target = statat(dir, name, AtFlags::empty());
            let to_folder = target.is_ok_and(|t| FileType::from_raw_mode(t.st_mode) == FileType::Directory);
            meta.kind = ItemKind::Link { to_folder };
        }
        _ => {
            meta.kind = ItemKind::File;
            meta.size = u64::try_from(stat.st_size).unwrap_or(0);
            if stat.st_nlink > 1 {
                meta.hard_link_id = HardLinkId::new(stat.st_ino);
            }
        }
    }
    if stat.st_flags & libc::UF_HIDDEN != 0 {
        meta.attrs.insert(Attr::Hidden);
    }
    if stat.st_flags & DATALESS != 0 {
        meta.attrs = meta.attrs.with_cloud_state(CloudState::OnlineOnly);
    }
    mark_placeholder(name.to_bytes(), &mut meta);
    if u32::from(stat.st_mode) & ANY_WRITE == 0 {
        meta.attrs.insert(Attr::ReadOnly);
    }
    if !meta.kind.is_folder() {
        meta.allocated = u64::try_from(stat.st_blocks).ok().map(|blocks| blocks.saturating_mul(BLOCK_BYTES));
    }
    meta.modified = Timestamp::from_unix(stat.st_mtime);
    meta.created = Timestamp::from_unix(stat.st_birthtime);
    meta.accessed = Timestamp::from_unix(stat.st_atime);
    meta.changed = Timestamp::from_unix(stat.st_ctime);
    Some(meta)
}
