//! Copying on Linux ([`Files`]): a reflink where the file system can share the blocks, else `copy_file_range`
//! (the kernel copies, no round trip through this process), else the portable loop. The permission bits, the times
//! and the extended attributes (tags, comments, download origin, ACLs) travel with files and folders; links are
//! copied as links; a file is recognized by device and inode number. Owner and group travel where the system lets
//! this process set them (like `cp -p`: the owner only for root, a group the user belongs to), and the set-user-id /
//! set-group-id bits only together with that owner / group. Nothing is ever opened wider than the source: a copy
//! starts with the owner's bits alone and gets its mode at the end.

use filemar_core::file_ops::{CopyError, FileIdentity, Files, Tick, copy_data};
use rustix::fs::{AtFlags, CWD, Mode, OFlags, Timespec, Timestamps, XattrFlags};
use rustix::io::Errno;
use std::fs::{self, DirBuilder, File, Metadata, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

/// Bytes per `copy_file_range` call: the pause / cancel checkpoint and the progress step of a large file.
const RANGE_CHUNK: usize = 16 << 20;
/// The longest value an extended attribute can have (`XATTR_SIZE_MAX`).
const XATTR_SIZE_MAX: usize = 64 << 10;
/// Read, write and search for the owner: what a folder needs while it is filled or emptied.
const OWNER_ALL: u32 = 0o700;
const OWNER_WRITE: u32 = 0o200;

pub struct LinuxFiles;

impl Files for LinuxFiles {
    fn identity(&self, path: &Path) -> Option<FileIdentity> {
        let meta = fs::metadata(path).ok()?;
        Some((meta.dev(), u128::from(meta.ino())))
    }

    fn copy_file(
        &self,
        src: &Path,
        dst: &Path,
        meta: &Metadata,
        _keep_created: bool,
        tick: &mut Tick,
    ) -> Result<(), CopyError> {
        // Never through a link, never waiting for the other end of a pipe that took the file's place meanwhile.
        let flags = (OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32;
        let mut input = OpenOptions::new().read(true).custom_flags(flags).open(src)?;
        if !input.metadata()?.is_file() {
            return Err(
                io::Error::new(io::ErrorKind::InvalidInput, filemar_core::i18n::t("common.not_regular_file")).into()
            );
        }
        // The owner's write bit is needed for the extended attributes; the real mode follows (also undoing the
        // umask), after the owner: changing it clears the set-id bits.
        let mut output =
            OpenOptions::new().write(true).create_new(true).mode((meta.mode() & 0o777) | OWNER_WRITE).open(dst)?;
        if let Err(e) = copy_content(&mut input, &mut output, meta.len(), tick) {
            drop(output);
            let _ = fs::remove_file(dst);
            return Err(e);
        }
        if std::os::unix::fs::fchown(&output, Some(meta.uid()), Some(meta.gid())).is_err() {
            let _ = std::os::unix::fs::fchown(&output, None, Some(meta.gid()));
        }
        copy_xattrs(&input, &output);
        let mode = output.metadata().map_or(meta.mode() & 0o1777, |now| owned_mode(meta, &now));
        let _ = rustix::fs::fchmod(&output, Mode::from_raw_mode(mode));
        let _ = rustix::fs::futimens(&output, &times(meta));
        Ok(())
    }

    fn copy_link(&self, src: &Path, dst: &Path, meta: &Metadata) -> io::Result<()> {
        std::os::unix::fs::symlink(fs::read_link(src)?, dst)?;
        if std::os::unix::fs::lchown(dst, Some(meta.uid()), Some(meta.gid())).is_err() {
            let _ = std::os::unix::fs::lchown(dst, None, Some(meta.gid()));
        }
        let _ = rustix::fs::utimensat(CWD, dst, &times(meta), AtFlags::SYMLINK_NOFOLLOW);
        Ok(())
    }

    fn make_link(&self, target: &Path, dst: &Path) -> io::Result<()> {
        std::os::unix::fs::symlink(target, dst)
    }

    /// Like `chmod +X` under the process' file mode mask: whoever may read the file may execute it.
    fn set_executable(&self, path: &Path) {
        if let Ok(meta) = fs::symlink_metadata(path)
            && meta.is_file()
        {
            let mode = meta.mode() & 0o7777;
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode | ((mode & 0o444) >> 2)));
        }
    }

    fn create_folder(&self, dst: &Path) -> io::Result<()> {
        DirBuilder::new().mode(OWNER_ALL).create(dst)
    }

    fn finish_folder(&self, src: &Path, dst: &Path, meta: &Metadata) {
        let mut mode = meta.mode() & 0o1777;
        if let Ok(to) = File::open(dst) {
            if std::os::unix::fs::fchown(&to, Some(meta.uid()), Some(meta.gid())).is_err() {
                let _ = std::os::unix::fs::fchown(&to, None, Some(meta.gid()));
            }
            if let Ok(from) = File::open(src) {
                copy_xattrs(&from, &to);
            }
            mode = to.metadata().map_or(mode, |now| owned_mode(meta, &now));
        }
        let _ = fs::set_permissions(dst, fs::Permissions::from_mode(mode));
        let _ = rustix::fs::utimensat(CWD, dst, &times(meta), AtFlags::empty());
    }

    /// Files and links need nothing: deleting and replacing is the folder's permission. A folder its owner cannot
    /// change gets the owner's bits, so its content can be removed.
    fn unlock(&self, path: &Path, meta: &Metadata) {
        if meta.is_dir() && meta.mode() & OWNER_ALL != OWNER_ALL {
            let _ = fs::set_permissions(path, fs::Permissions::from_mode((meta.mode() & 0o7777) | OWNER_ALL));
        }
    }
}

/// The source's mode (`src`) for the copy (`now`: as it is): a set-id bit only where the copy has the same owner
/// / group, so a copy never runs as someone else than whoever owns it.
fn owned_mode(src: &Metadata, now: &Metadata) -> u32 {
    let mut mode = src.mode() & 0o7777;
    if now.uid() != src.uid() {
        mode &= !0o4000;
    }
    if now.gid() != src.gid() {
        mode &= !0o2000;
    }
    mode
}

fn times(meta: &Metadata) -> Timestamps {
    Timestamps {
        last_access: Timespec { tv_sec: meta.atime(), tv_nsec: meta.atime_nsec() as _ },
        last_modification: Timespec { tv_sec: meta.mtime(), tv_nsec: meta.mtime_nsec() as _ },
    }
}

fn copy_content(input: &mut File, output: &mut File, len: u64, tick: &mut Tick) -> Result<(), CopyError> {
    // A length of 0 may be a lie (files of /proc): those are read.
    if len > 0 {
        if !tick(0) {
            return Err(CopyError::Cancelled);
        }
        if rustix::fs::ioctl_ficlone(&*output, &*input).is_ok() {
            return if tick(len) { Ok(()) } else { Err(CopyError::Cancelled) };
        }
        let mut copied = false;
        loop {
            match rustix::fs::copy_file_range(&*input, None, &*output, None, RANGE_CHUNK) {
                Ok(0) if copied => return Ok(()),
                Ok(0) => break,
                Ok(n) => {
                    copied = true;
                    if !tick(n as u64) {
                        return Err(CopyError::Cancelled);
                    }
                }
                Err(Errno::INTR) => {}
                // Not between these two file systems, not for this kind of file: the loop below can.
                Err(_) if !copied => break,
                Err(e) => return Err(io::Error::from(e).into()),
            }
        }
    }
    copy_data(input, output, len, tick)
}

/// Copies every extended attribute `to` accepts; the ones it refuses (another file system, a namespace only root
/// may write) stay behind without an error, as with `cp --preserve=xattr`.
fn copy_xattrs(from: &File, to: &File) {
    let Ok(size) = rustix::fs::flistxattr_query(from) else { return };
    if size == 0 {
        return;
    }
    let mut names = vec![0u8; size];
    let Ok(len) = rustix::fs::flistxattr(from, &mut names[..]) else { return };
    let mut value = vec![0u8; XATTR_SIZE_MAX];
    for name in names[..len].split(|&b| b == 0).filter(|name| !name.is_empty()) {
        if let Ok(n) = rustix::fs::fgetxattr(from, name, &mut value[..]) {
            let _ = rustix::fs::fsetxattr(to, name, &value[..n], XattrFlags::empty());
        }
    }
}
