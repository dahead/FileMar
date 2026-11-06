//! Linux enumeration: `getdents64` with a large buffer delivers names and types; size and
//! modification time come from `statx`, run in parallel for each batch.

use super::{BATCH_SIZE, Sink};
use crate::listing::{ATTR_DIRECTORY, ATTR_HIDDEN, ATTR_REPARSE, Listing};
use rayon::prelude::*;
use rustix::fd::{AsFd, OwnedFd};
use rustix::fs::{AtFlags, CWD, FileType, Mode, OFlags, RawDir, StatxFlags, openat, statx};
use std::ffi::CStr;
use std::mem::MaybeUninit;
use std::path::Path;

/// Buffer for getdents64. Larger buffers mean fewer kernel round trips.
const DIR_BUFFER_BYTES: usize = 1024 * 1024;

/// A name read by getdents64 (stored NUL-terminated in the batch arena), waiting for statx.
struct Pending {
    name_off: u32,
    name_len: u32,
    attrs: u32,
    size: u64,
    mtime: i64,
}

/// Names of one batch, each NUL-terminated so statx can use them without copying.
struct Batch {
    names: Vec<u8>,
    items: Vec<Pending>,
}

pub fn enumerate_getdents(dir: &Path, on_batch: &mut dyn FnMut(Listing)) -> std::io::Result<()> {
    let fd: OwnedFd = openat(CWD, dir, OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC, Mode::empty())?;
    let mut buf = vec![MaybeUninit::<u8>::uninit(); DIR_BUFFER_BYTES];
    let mut raw = RawDir::new(fd.as_fd(), &mut buf);
    let mut sink = Sink::new(on_batch);
    let mut batch = Batch { names: Vec::with_capacity(BATCH_SIZE * 24), items: Vec::with_capacity(BATCH_SIZE) };
    while let Some(entry) = raw.next() {
        let entry = entry?;
        let name = entry.file_name();
        let bytes = name.to_bytes();
        if bytes == b"." || bytes == b".." {
            continue;
        }
        let mut attrs = match entry.file_type() {
            FileType::Directory => ATTR_DIRECTORY,
            FileType::Symlink => ATTR_REPARSE,
            _ => 0,
        };
        if bytes.first() == Some(&b'.') {
            attrs |= ATTR_HIDDEN;
        }
        let name_off = batch.names.len() as u32;
        batch.names.extend_from_slice(bytes);
        batch.names.push(0);
        batch.items.push(Pending { name_off, name_len: bytes.len() as u32, attrs, size: 0, mtime: 0 });
        if batch.items.len() >= sink.limit() {
            sink.batch = stat_batch(&fd, &mut batch);
            sink.flush();
        }
    }
    if !batch.items.is_empty() {
        sink.batch = stat_batch(&fd, &mut batch);
        sink.flush();
    }
    Ok(())
}

/// Fills size and mtime of all pending entries in parallel and converts them into a listing.
fn stat_batch(dir: &OwnedFd, batch: &mut Batch) -> Listing {
    let mask = StatxFlags::TYPE | StatxFlags::SIZE | StatxFlags::MTIME;
    let flags = AtFlags::SYMLINK_NOFOLLOW | AtFlags::STATX_DONT_SYNC;
    let Batch { names, items } = batch;
    items.par_iter_mut().with_min_len(128).for_each(|p| {
        let end = (p.name_off + p.name_len) as usize;
        let name = CStr::from_bytes_with_nul(&names[p.name_off as usize..=end]).unwrap();
        if let Ok(st) = statx(dir.as_fd(), name, flags, mask) {
            if FileType::from_raw_mode(st.stx_mode as _) == FileType::Directory {
                p.attrs |= ATTR_DIRECTORY;
            } else {
                p.size = st.stx_size;
            }
            p.mtime = st.stx_mtime.tv_sec;
        }
    });
    let mut listing = Listing::with_capacity(items.len());
    for p in items.iter() {
        let start = p.name_off as usize;
        let bytes = &names[start..start + p.name_len as usize];
        listing.push_str(&String::from_utf8_lossy(bytes), p.attrs, p.size, p.mtime);
    }
    items.clear();
    names.clear();
    listing
}
