//! Fast folder enumeration: `getdents64` with a large buffer delivers names and types; size, times and mode come
//! from `statx`, run in parallel for each chunk on a pool of their own (a hanging network mount blocks those
//! threads, not rayon's shared pool that sorts and filters), a small folder's on the reading thread. The first chunk
//! is small so the first rows appear early. The getdents buffer is kept per thread, so recursive walks do not
//! allocate it per folder.

use filemar_fs::control::{Cancelled, Control};
use filemar_fs::listing::{Attr, Attrs, HardLinkId, ItemKind, ItemMeta};
use filemar_fs::listing::{DirReader, Hidden};
use filemar_fs::path::{PlaceKind, Rules};
use filemar_fs::time::Timestamp;
use rayon::prelude::*;
use rustix::fd::{AsFd, OwnedFd};
use rustix::fs::{AtFlags, CWD, FileType, Mode, OFlags, RawDir, StatxFlags, openat, statx};
use std::cell::RefCell;
use std::ffi::{CStr, OsStr, OsString};
use std::io;
use std::mem::MaybeUninit;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::OnceLock;

/// Buffer for getdents64. Larger buffers mean fewer kernel round trips, but the first call fills the whole buffer
/// before the first entry is delivered (1 MB: 5.7 ms until the first entry of 100k files, 256 KB: 1.7 ms, the
/// whole listing equally fast), and each thread keeps its buffer.
const DIR_BUFFER_BYTES: usize = 256 * 1024;
const FIRST_CHUNK: usize = 1024;
const CHUNK: usize = 16 * 1024;
/// Most threads of the `statx` pool.
const MAX_STAT_THREADS: usize = 16;
/// Entries per pool task, and the fewest a chunk needs to go to the pool at all.
const PARALLEL_STAT_MIN: usize = 128;

thread_local! {
    /// The getdents buffer of this thread (taken while a read runs, so a nested read gets a new one).
    static DIR_BUFFER: RefCell<Option<Box<[MaybeUninit<u8>]>>> = const { RefCell::new(None) };
}

/// The threads that run `statx` for the chunks.
fn stat_pool() -> Option<&'static rayon::ThreadPool> {
    // Made on first use; one pool for every reader of the process.
    static POOL: OnceLock<Option<rayon::ThreadPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(MAX_STAT_THREADS));
        rayon::ThreadPoolBuilder::new().num_threads(threads).thread_name(|i| format!("statx {i}")).build().ok()
    })
    .as_ref()
}

/// How this system writes places (`Capabilities::slash_share_lists` is taken from it), for telling This PC.
pub(crate) const PLACE_RULES: Rules = Rules { slash_share_lists: false };

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LinuxDirReader;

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
    fn volumes(&self, root: &Path) -> filemar_fs::listing::Volumes {
        super::locations::volumes(root)
    }

    fn read_dir_labeled(
        &self,
        dir: &Path,
        visit: &mut dyn FnMut(&OsStr, ItemMeta),
        label: &mut dyn FnMut(&OsStr, &str),
    ) -> io::Result<()> {
        if PlaceKind::of(dir, &PLACE_RULES).is_this_pc() {
            crate::common::virtual_folders::list_drives(&super::locations::mounts(), visit, label);
            return Ok(());
        }
        self.read_dir(dir, visit)
    }

    fn read_dir(&self, dir: &Path, visit: &mut dyn FnMut(&OsStr, ItemMeta)) -> io::Result<()> {
        self.read_dir_until(dir, visit, Control::never())
    }

    fn read_dir_until(&self, dir: &Path, visit: &mut dyn FnMut(&OsStr, ItemMeta), control: &Control) -> io::Result<()> {
        if PlaceKind::of(dir, &PLACE_RULES).is_this_pc() {
            crate::common::virtual_folders::list_drives(&super::locations::mounts(), visit, &mut |_, _| {});
            return Ok(());
        }
        let fd: OwnedFd = openat(CWD, dir, OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC, Mode::empty())?;
        let mut buf = DIR_BUFFER
            .with_borrow_mut(Option::take)
            .unwrap_or_else(|| vec![MaybeUninit::<u8>::uninit(); DIR_BUFFER_BYTES].into_boxed_slice());
        let result = read_entries(&fd, &mut buf, visit, control);
        DIR_BUFFER.with_borrow_mut(|kept| *kept = Some(buf));
        result
    }

    /// getdents64 delivers the type of each entry, so only links (and entries of file systems that do not report
    /// types) cost a `statx`.
    fn read_subfolders(&self, dir: &Path, hidden: Hidden, visit: &mut dyn FnMut(&OsStr)) -> io::Result<()> {
        if PlaceKind::of(dir, &PLACE_RULES).is_this_pc() {
            return filemar_fs::listing::subfolders_of(self, dir, hidden, visit);
        }
        let fd: OwnedFd = openat(CWD, dir, OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC, Mode::empty())?;
        let mut buf = DIR_BUFFER
            .with_borrow_mut(Option::take)
            .unwrap_or_else(|| vec![MaybeUninit::<u8>::uninit(); DIR_BUFFER_BYTES].into_boxed_slice());
        let result = read_subfolder_entries(&fd, &mut buf, hidden, visit);
        DIR_BUFFER.with_borrow_mut(|kept| *kept = Some(buf));
        result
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
            let mut meta = ItemMeta { attrs: Attrs::NONE.with_unix_name(name.as_bytes()), ..ItemMeta::default() };
            out(name, stat_into(&fd, c, &mut meta).then_some(meta));
        }
    }
}

/// Reads the entries of the open folder `fd` into chunks and delivers them; stops between chunks (and before
/// each `statx`) once `control` is cancelled, with [`Cancelled`] in the error: what was delivered is partial.
fn read_entries(
    fd: &OwnedFd,
    buf: &mut [MaybeUninit<u8>],
    visit: &mut dyn FnMut(&OsStr, ItemMeta),
    control: &Control,
) -> io::Result<()> {
    let mut raw = RawDir::new(fd.as_fd(), buf);
    let mut chunk = Chunk::default();
    let mut limit = FIRST_CHUNK;
    while let Some(entry) = raw.next() {
        let entry = entry?;
        let bytes = entry.file_name().to_bytes();
        if bytes == b"." || bytes == b".." {
            continue;
        }
        let (kind, attrs) = match entry.file_type() {
            FileType::Directory => (ItemKind::Folder, Attrs::NONE),
            FileType::Symlink => (ItemKind::Link { to_folder: false }, Attrs::NONE.with(Attr::Reparse)),
            _ => (ItemKind::File, Attrs::NONE),
        };
        let attrs = attrs.with_unix_name(bytes);
        let name_off = chunk.names.len() as u32;
        chunk.names.extend_from_slice(bytes);
        chunk.names.push(0);
        let meta = ItemMeta { kind, attrs, ..Default::default() };
        chunk.items.push(Pending { name_off, name_len: bytes.len() as u32, meta });
        if chunk.items.len() >= limit {
            if !deliver(fd, &mut chunk, visit, control) {
                return Err(Cancelled.into());
            }
            limit = CHUNK;
        }
    }
    if !deliver(fd, &mut chunk, visit, control) {
        return Err(Cancelled.into());
    }
    Ok(())
}

/// The subfolders of the open folder `fd` that `hidden` lets through (dot names are hidden).
fn read_subfolder_entries(
    fd: &OwnedFd,
    buf: &mut [MaybeUninit<u8>],
    hidden: Hidden,
    visit: &mut dyn FnMut(&OsStr),
) -> io::Result<()> {
    let mut raw = RawDir::new(fd.as_fd(), buf);
    while let Some(entry) = raw.next() {
        let entry = entry?;
        let bytes = entry.file_name().to_bytes();
        if bytes == b"." || bytes == b".." || !hidden.shows(bytes.first() == Some(&b'.')) {
            continue;
        }
        let is_dir = match entry.file_type() {
            FileType::Directory => true,
            // A link to a folder counts as a folder; some file systems report no type at all.
            FileType::Symlink | FileType::Unknown => {
                statx(fd.as_fd(), entry.file_name(), AtFlags::STATX_DONT_SYNC, StatxFlags::TYPE)
                    .is_ok_and(|st| FileType::from_raw_mode(st.stx_mode as _) == FileType::Directory)
            }
            _ => false,
        };
        if is_dir {
            visit(OsStr::from_bytes(bytes));
        }
    }
    Ok(())
}

/// Fills in the chunk's metadata and hands its entries to `visit`; false (nothing delivered) once cancelled.
fn deliver(dir: &OwnedFd, chunk: &mut Chunk, visit: &mut dyn FnMut(&OsStr, ItemMeta), control: &Control) -> bool {
    let Chunk { names, items } = chunk;
    let stat_one = |p: &mut Pending| {
        if control.is_cancelled() {
            return;
        }
        let end = (p.name_off + p.name_len) as usize;
        let name = CStr::from_bytes_with_nul(&names[p.name_off as usize..=end]).unwrap();
        stat_into(dir, name, &mut p.meta);
    };
    // A small folder is stat'ed on this thread: handing it to the pool costs more than its statx calls (a walk
    // over hundreds of small folders spent more time waking pool threads than reading).
    if items.len() < PARALLEL_STAT_MIN {
        items.iter_mut().for_each(stat_one);
    } else {
        let stat_all = |items: &mut Vec<Pending>| {
            items.par_iter_mut().with_min_len(PARALLEL_STAT_MIN).for_each(stat_one);
        };
        match stat_pool() {
            Some(pool) => pool.install(|| stat_all(items)),
            None => stat_all(items),
        }
    }
    if control.is_cancelled() {
        return false;
    }
    for p in items.iter() {
        let start = p.name_off as usize;
        visit(OsStr::from_bytes(&names[start..start + p.name_len as usize]), p.meta);
    }
    items.clear();
    names.clear();
    true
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
        | StatxFlags::CTIME
        | StatxFlags::BLOCKS
        | StatxFlags::NLINK
        | StatxFlags::INO;
    let flags = AtFlags::SYMLINK_NOFOLLOW | AtFlags::STATX_DONT_SYNC;
    let Ok(st) = statx(dir.as_fd(), name, flags, mask) else { return false };
    let file_type = FileType::from_raw_mode(st.stx_mode as _);
    if file_type == FileType::Directory {
        meta.kind = ItemKind::Folder;
    } else if file_type == FileType::Symlink {
        meta.attrs.insert(Attr::Reparse);
        // A link to a folder counts as a folder (not followed by recursive walks, see `DirReader`).
        let follows = statx(dir.as_fd(), name, AtFlags::STATX_DONT_SYNC, StatxFlags::TYPE);
        let to_folder = follows.is_ok_and(|t| FileType::from_raw_mode(t.stx_mode as _) == FileType::Directory);
        meta.kind = ItemKind::Link { to_folder };
    } else {
        meta.size = st.stx_size;
        if st.stx_nlink > 1 {
            meta.hard_link_id = HardLinkId::new(st.stx_ino);
        }
    }
    if st.stx_mode as u32 & 0o222 == 0 {
        meta.attrs.insert(Attr::ReadOnly);
    }
    meta.modified = Timestamp::from_unix(st.stx_mtime.tv_sec);
    let filled = StatxFlags::from_bits_retain(st.stx_mask);
    if !meta.kind.is_folder() && filled.contains(StatxFlags::BLOCKS) {
        // `stx_blocks` counts 512-byte units, whatever the file system's block size.
        meta.allocated = Some(st.stx_blocks.saturating_mul(512));
    }
    // File systems without a birth time (ext3, tmpfs on old kernels, many network mounts) leave Created empty.
    if filled.contains(StatxFlags::BTIME) {
        meta.created = Timestamp::from_unix(st.stx_btime.tv_sec);
    }
    if filled.contains(StatxFlags::ATIME) {
        meta.accessed = Timestamp::from_unix(st.stx_atime.tv_sec);
    }
    if filled.contains(StatxFlags::CTIME) {
        meta.changed = Timestamp::from_unix(st.stx_ctime.tv_sec);
    }
    true
}
