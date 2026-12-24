//! The mounted file systems, from the kernel's table (`getfsstat`), which is read without asking any file system, so a
//! network server that does not answer holds nothing up.

use crate::types::DevicePath;
use filemar_fs::listing::Volumes;
use filemar_fs::server::{NetworkSource, ServerAddress};
use percent_encoding::percent_decode_str;
use std::ffi::{CStr, OsStr, c_char, c_int};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

/// File systems of CDs, DVDs and Blu-ray discs.
const OPTICAL_FS: &[&str] = &["cd9660", "udf", "cddafs"];
/// File systems that show the kernel's state as files.
const PSEUDO_FS: &[&str] = &["devfs"];
/// File systems whose source is an address "Connect to server" takes: `//me@server/share` and `https://server/path`.
const ADDRESSED_FS: &[&str] = &["smbfs", "webdav"];
/// Room for file systems mounted between counting them and reading the table.
const SPARE_ENTRIES: usize = 8;

/// A mounted file system.
pub(super) struct Mount {
    /// The folder it appears in.
    pub(super) point: PathBuf,
    /// What is mounted: a device (`/dev/disk3s1`) or a server's share (`//me@server/share`).
    source: String,
    /// The kind of file system (`apfs`, `smbfs`).
    fs: String,
    flags: u32,
}

impl Mount {
    fn of(entry: &libc::statfs) -> Mount {
        Mount {
            point: PathBuf::from(OsStr::from_bytes(field(&entry.f_mntonname))),
            source: String::from_utf8_lossy(field(&entry.f_mntfromname)).into_owned(),
            fs: String::from_utf8_lossy(field(&entry.f_fstypename)).into_owned(),
            flags: entry.f_flags,
        }
    }

    fn has(&self, flag: c_int) -> bool {
        self.flags & flag as u32 != 0
    }

    /// The volume the system started from.
    pub(super) fn is_root(&self) -> bool {
        self.point == Path::new("/")
    }

    /// The Finder shows it too: not one of the system's own volumes (`/System/Volumes/…`, `/dev`).
    pub(super) fn browsable(&self) -> bool {
        !self.has(libc::MNT_DONTBROWSE)
    }

    pub(super) fn is_network(&self) -> bool {
        !self.has(libc::MNT_LOCAL)
    }

    /// The server's folder a network mount shows.
    pub(super) fn network_source(&self) -> NetworkSource {
        // Such an address has spaces and umlauts in their percent form.
        let address = || ServerAddress::parse(&percent_decode_str(&self.source).decode_utf8_lossy()).ok();
        let address = ADDRESSED_FS.contains(&self.fs.as_str()).then(address).flatten();
        address.map_or_else(|| NetworkSource::Mount(self.source.clone()), NetworkSource::Address)
    }

    /// The device a local volume lies on.
    pub(super) fn device(&self) -> Option<DevicePath> {
        DevicePath::of_mount_source(&self.source)
    }

    pub(super) fn is_optical(&self) -> bool {
        OPTICAL_FS.contains(&self.fs.as_str())
    }

    /// Its file sizes are invented.
    fn is_pseudo(&self) -> bool {
        PSEUDO_FS.contains(&self.fs.as_str())
    }
}

/// The text in a field of fixed length, up to its first NUL.
fn field(chars: &[c_char]) -> &[u8] {
    // SAFETY: `c_char` and `u8` have the same size and alignment, and the slice covers the same memory.
    let bytes = unsafe { std::slice::from_raw_parts(chars.as_ptr().cast::<u8>(), chars.len()) };
    CStr::from_bytes_until_nul(bytes).map_or(bytes, CStr::to_bytes)
}

/// Every mounted file system, in the order they were mounted; none when the table cannot be read.
pub(super) fn mounts() -> Vec<Mount> {
    // SAFETY: without a buffer the call only counts.
    let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
    let Ok(count) = usize::try_from(count) else { return Vec::new() };
    let mut table: Vec<libc::statfs> = Vec::with_capacity(count + SPARE_ENTRIES);
    let Ok(bytes) = c_int::try_from(table.capacity() * size_of::<libc::statfs>()) else { return Vec::new() };
    // SAFETY: the buffer has room for `bytes` bytes.
    let filled = unsafe { libc::getfsstat(table.as_mut_ptr(), bytes, libc::MNT_NOWAIT) };
    let Ok(filled) = usize::try_from(filled) else { return Vec::new() };
    // SAFETY: the kernel filled that many entries, never more than fit.
    unsafe { table.set_len(filled.min(table.capacity())) };
    table.iter().map(Mount::of).collect()
}

/// The file systems at and below `root`: the mount points below it, and whether `root` itself lies in a file system
/// with invented sizes (the mount with the longest path that holds it).
pub(super) fn volumes(root: &Path) -> Volumes {
    let mut volumes = Volumes::default();
    let mut holder = 0;
    for mount in mounts() {
        if root.starts_with(&mount.point) {
            let depth = mount.point.components().count();
            if depth >= holder {
                holder = depth;
                volumes.no_sizes = mount.is_pseudo();
            }
        } else if mount.point.starts_with(root) {
            volumes.mount_points.insert(mount.point);
        }
    }
    volumes
}
