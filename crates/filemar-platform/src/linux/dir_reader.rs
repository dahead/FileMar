//! Fast folder enumeration: `getdents64` with a large buffer delivers names and types; size, times and mode come
//! from `statx`, run in parallel for each chunk. The first chunk is small so the first rows appear early.

use filemar_core::dir_reader::DirReader;
use filemar_core::listing::{ATTR_DIRECTORY, ATTR_HIDDEN, ATTR_LINK, ATTR_READONLY, ATTR_REPARSE, ItemMeta};
use rayon::prelude::*;
use rustix::fd::{AsFd, OwnedFd};
use rustix::fs::{AtFlags, CWD, FileType, Mode, OFlags, RawDir, StatxFlags, openat, statx};
use std::ffi::{CStr, OsStr, OsString};
use std::io;
use std::mem::MaybeUninit;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// Buffer for getdents64; larger buffers mean fewer kernel round trips.
const DIR_BUFFER_BYTES: usize = 1024 * 1024;
const FIRST_CHUNK: usize = 1024;
const CHUNK: usize = 16 * 1024;

#[derive(Clone, Copy, Debug, Default)]
pub struct LinuxDirReader;

/// A name read by getdents64 (NUL-terminated in the chunk arena), waiting for statx.
struct Pending {
    name_off: u32,
    name_len: u32,
    meta: ItemMeta,
}

#[derive(Default)]
struct Chunk {
    names: Vec<u8>,
    items: Vec<Pending>,
}

impl DirReader for LinuxDirReader {
    fn volumes(&self, root: &Path) -> filemar_core::dir_reader::Volumes {
        super::locations::volumes(root)
    }

    fn read_dir_labeled(
        &self,
        dir: &Path,
        visit: &mut dyn FnMut(&OsStr, ItemMeta),
        label: &mut dyn FnMut(&OsStr, &str),
    ) -> io::Result<()> {
        if filemar_core::virtual_folder::is_this_pc(dir) {
            crate::virtual_folders::list_drives(&super::locations::mounts(), visit, label);
            return Ok(());
        }
        self.read_dir(dir, visit)
    }

    fn read_dir(&self, dir: &Path, visit: &mut dyn FnMut(&OsStr, ItemMeta)) -> io::Result<()> {
        if filemar_core::virtual_folder::is_this_pc(dir) {
            crate::virtual_folders::list_drives(&super::locations::mounts(), visit, &mut |_, _| {});
            return Ok(());
        }
        let fd: OwnedFd = openat(CWD, dir, OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC, Mode::empty())?;
        let mut buf = vec![MaybeUninit::<u8>::uninit(); DIR_BUFFER_BYTES];
        let mut raw = RawDir::new(fd.as_fd(), &mut buf);
        let mut chunk = Chunk::default();
        let mut limit = FIRST_CHUNK;
        while let Some(entry) = raw.next() {
            let entry = entry?;
            let bytes = entry.file_name().to_bytes();
            if bytes == b"." || bytes == b".." {
                continue;
            }
            let mut attrs = match entry.file_type() {
                FileType::Directory => ATTR_DIRECTORY,
                FileType::Symlink => ATTR_REPARSE | ATTR_LINK,
                _ => 0,
            };
            if bytes.first() == Some(&b'.') {
                attrs |= ATTR_HIDDEN;
            }
            let name_off = chunk.names.len() as u32;
            chunk.names.extend_from_slice(bytes);
            chunk.names.push(0);
            let meta = ItemMeta { attrs, ..Default::default() };
            chunk.items.push(Pending { name_off, name_len: bytes.len() as u32, meta });
            if chunk.items.len() >= limit {
                deliver(&fd, &mut chunk, visit);
                limit = CHUNK;
            }
        }
        deliver(&fd, &mut chunk, visit);
        Ok(())
    }

    fn stat_names(&self, dir: &Path, names: &[OsString], out: &mut dyn FnMut(&OsStr, Option<ItemMeta>)) {
        let Ok(fd) = openat(CWD, dir, OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC, Mode::empty()) else {
            for name in names {
                out(name, None);
            }
            return;
        };
        let mut c_name = Vec::with_capacity(256);
        for name in names {
            c_name.clear();
            c_name.extend_from_slice(name.as_bytes());
            c_name.push(0);
            let Ok(c) = CStr::from_bytes_with_nul(&c_name) else {
                out(name, None);
                continue;
            };
            let mut meta = ItemMeta::default();
            if name.as_bytes().first() == Some(&b'.') {
                meta.attrs |= ATTR_HIDDEN;
            }
            out(name, stat_into(&fd, c, &mut meta).then_some(meta));
        }
    }
}

fn deliver(dir: &OwnedFd, chunk: &mut Chunk, visit: &mut dyn FnMut(&OsStr, ItemMeta)) {
    let Chunk { names, items } = chunk;
    items.par_iter_mut().with_min_len(128).for_each(|p| {
        let end = (p.name_off + p.name_len) as usize;
        let name = CStr::from_bytes_with_nul(&names[p.name_off as usize..=end]).unwrap();
        stat_into(dir, name, &mut p.meta);
    });
    for p in items.iter() {
        let start = p.name_off as usize;
        visit(OsStr::from_bytes(&names[start..start + p.name_len as usize]), p.meta);
    }
    items.clear();
    names.clear();
}

/// Fills `meta` from `statx`; false if the entry does not exist (any more).
fn stat_into(dir: &OwnedFd, name: &CStr, meta: &mut ItemMeta) -> bool {
    // Access and change times come with the same call (part of the basic stats every file system fills).
    let mask = StatxFlags::TYPE
        | StatxFlags::MODE
        | StatxFlags::SIZE
        | StatxFlags::MTIME
        | StatxFlags::BTIME
        | StatxFlags::ATIME
        | StatxFlags::CTIME;
    let flags = AtFlags::SYMLINK_NOFOLLOW | AtFlags::STATX_DONT_SYNC;
    let Ok(st) = statx(dir.as_fd(), name, flags, mask) else { return false };
    let file_type = FileType::from_raw_mode(st.stx_mode as _);
    if file_type == FileType::Directory {
        meta.attrs |= ATTR_DIRECTORY;
    } else if file_type == FileType::Symlink {
        meta.attrs |= ATTR_REPARSE | ATTR_LINK;
        // A link to a folder counts as a folder (not followed by recursive walks, see `DirReader`).
        let follows = statx(dir.as_fd(), name, AtFlags::STATX_DONT_SYNC, StatxFlags::TYPE);
        if follows.is_ok_and(|t| FileType::from_raw_mode(t.stx_mode as _) == FileType::Directory) {
            meta.attrs |= ATTR_DIRECTORY;
        }
    } else {
        meta.size = st.stx_size;
    }
    if st.stx_mode as u32 & 0o222 == 0 {
        meta.attrs |= ATTR_READONLY;
    }
    meta.modified = st.stx_mtime.tv_sec;
    let filled = StatxFlags::from_bits_retain(st.stx_mask);
    // File systems without a birth time (ext3, tmpfs on old kernels, many network mounts) leave Created empty.
    if filled.contains(StatxFlags::BTIME) {
        meta.created = st.stx_btime.tv_sec;
    }
    if filled.contains(StatxFlags::ATIME) {
        meta.accessed = st.stx_atime.tv_sec;
    }
    if filled.contains(StatxFlags::CTIME) {
        meta.changed = st.stx_ctime.tv_sec;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use filemar_core::dir_reader::StdDirReader;

    fn read(reader: &dyn DirReader, dir: &Path) -> Vec<(Vec<u8>, ItemMeta)> {
        let mut seen = Vec::new();
        reader.read_dir(dir, &mut |n, m| seen.push((n.as_bytes().to_vec(), m))).unwrap();
        seen.sort_by(|a, b| a.0.cmp(&b.0));
        seen
    }

    #[test]
    fn matches_std_reader() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "hello").unwrap();
        std::fs::write(dir.path().join(".hidden"), "").unwrap();
        std::fs::write(dir.path().join(OsStr::from_bytes(b"raw\xff")), "xy").unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        std::os::unix::fs::symlink(dir.path().join("sub"), dir.path().join("link")).unwrap();
        for i in 0..3000 {
            std::fs::write(dir.path().join(format!("f{i:05}")), "").unwrap();
        }
        let fast = read(&LinuxDirReader, dir.path());
        let std = read(&StdDirReader, dir.path());
        assert_eq!(fast.len(), 3005);
        for ((name, meta), (std_name, std_meta)) in fast.iter().zip(&std) {
            assert_eq!(name, std_name);
            assert_eq!(meta.size, std_meta.size);
            assert_eq!(meta.modified, std_meta.modified);
            assert_eq!(meta.attrs & (ATTR_DIRECTORY | ATTR_HIDDEN | ATTR_REPARSE), std_meta.attrs & 0x412);
        }
        assert!(LinuxDirReader.read_dir(&dir.path().join("missing"), &mut |_, _| {}).is_err());
    }
}
