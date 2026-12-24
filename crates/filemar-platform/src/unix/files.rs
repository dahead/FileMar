//! Copying on Unix systems ([`Files`]); how the bytes and the attributes get across fastest is the system's
//! ([`ContentCopy`]). The permission bits, the times and the extended attributes (tags, comments, download origin, ACLs) travel with files and folders; links are
//! copied as links; a file is recognized by device and inode number. Owner and group travel where the system lets
//! this process set them (like `cp -p`: the owner only for root, a group the user belongs to), and the set-user-id /
//! set-group-id bits only together with that owner / group. Nothing is ever opened wider than the source: a copy
//! starts with the owner's bits alone and gets its mode at the end.

use filemar_fs::transfer::TransferMode;
use filemar_fs::vfs::{FileIdentity, Files, Tick};
use rustix::fs::{AtFlags, CWD, OFlags, Timespec, Timestamps};
use std::fs::{self, DirBuilder, File, Metadata, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

/// Read, write and search for the owner: what a folder needs while it is filled or emptied.
const OWNER_ALL: u32 = 0o700;
const OWNER_WRITE: u32 = 0o200;

/// How a system copies what is in a file and what hangs on it.
pub(crate) trait ContentCopy: Send + Sync {
    /// Copies the `len` bytes of `input` into the empty file `output`, reporting them to `tick`.
    fn copy_content(&self, input: &mut File, output: &mut File, len: u64, tick: &mut Tick) -> io::Result<()>;

    /// Copies every extended attribute `to` accepts from the file or folder `from`; the others stay behind.
    fn copy_attributes(&self, from: &File, to: &File);
}

/// The file operations of a system that copies contents as `C` does.
pub(crate) struct UnixFiles<C>(pub(crate) C);

impl<C: ContentCopy> Files for UnixFiles<C> {
    fn identity(&self, path: &Path) -> Option<FileIdentity> {
        let meta = fs::metadata(path).ok()?;
        Some(FileIdentity { volume: meta.dev(), file: u128::from(meta.ino()) })
    }

    fn copy_file(
        &self,
        src: &Path,
        dst: &Path,
        meta: &Metadata,
        _mode: TransferMode,
        tick: &mut Tick,
    ) -> io::Result<()> {
        // Never through a link, never waiting for the other end of a pipe that took the file's place meanwhile.
        let flags = (OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32;
        let mut input = OpenOptions::new().read(true).custom_flags(flags).open(src)?;
        if !input.metadata()?.is_file() {
            return Err(crate::PlatformError::NotRegularFile.into());
        }
        // The owner's write bit is needed for the extended attributes; the real mode follows (also undoing the
        // umask), after the owner: changing it clears the set-id bits.
        let mut output =
            OpenOptions::new().write(true).create_new(true).mode((meta.mode() & 0o777) | OWNER_WRITE).open(dst)?;
        if let Err(e) = self.0.copy_content(&mut input, &mut output, meta.len(), tick) {
            drop(output);
            let _ = fs::remove_file(dst);
            return Err(e);
        }
        if std::os::unix::fs::fchown(&output, Some(meta.uid()), Some(meta.gid())).is_err() {
            let _ = std::os::unix::fs::fchown(&output, None, Some(meta.gid()));
        }
        self.0.copy_attributes(&input, &output);
        let mode = output.metadata().map_or(meta.mode() & 0o1777, |now| owned_mode(meta, &now));
        let _ = output.set_permissions(fs::Permissions::from_mode(mode));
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
                self.0.copy_attributes(&from, &to);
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
