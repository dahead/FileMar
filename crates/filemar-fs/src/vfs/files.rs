//! What copying, moving and deleting need from the file system beyond `std`, provided by the platform layer
//! ([`Files`]): the identity of a file (two paths, one file), a copy that keeps everything the file system stores
//! with a file (permission bits, times, extended attributes or named streams, the hidden flag), links copied as
//! links, and read-only items made deletable without giving anyone else access. The methods have portable
//! defaults built on `std`, the base the platforms improve on.

use super::copy::{Tick, copy_portable};
use crate::transfer::TransferMode;
use std::fs::{self, Metadata};
use std::io;
use std::path::Path;

/// What a path leads to, as its volume tells files apart: equal for two paths that lead to one file (hard links,
/// through links, another spelling).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileIdentity {
    /// The volume (Linux: the device number; Windows: the volume serial).
    pub volume: u64,
    /// The file on its volume (Linux: the inode; Windows: the file id).
    pub file: u128,
}

pub trait Files: Send + Sync {
    /// The identity of what `path` leads to (links are followed); `None` when it is missing or unknown.
    fn identity(&self, _path: &Path) -> Option<FileIdentity> {
        None
    }

    /// Copies the regular file `src` (`meta`) to `dst`, which must not exist: content, permission bits (never
    /// wider than the source's), times and what else the file system keeps with a file. For a
    /// [`TransferMode::Move`] (the copy is one half of one) it also carries the creation time over where it can be
    /// set. Nothing is left at `dst` after an error or a cancelled copy.
    fn copy_file(
        &self,
        src: &Path,
        dst: &Path,
        meta: &Metadata,
        _mode: TransferMode,
        tick: &mut Tick,
    ) -> io::Result<()> {
        copy_portable(src, dst, meta, tick)
    }

    /// Creates `dst` (which must not exist) as a link to the same target as the link `src` (`meta`: of the link
    /// itself). `ErrorKind::Unsupported` where links cannot be made.
    fn copy_link(&self, _src: &Path, _dst: &Path, _meta: &Metadata) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// Creates the folder `dst` for a copy, open to nobody else until [`Files::finish_folder`] gives it the
    /// source's permissions.
    fn create_folder(&self, dst: &Path) -> io::Result<()> {
        fs::create_dir(dst)
    }

    /// After the content of the folder `src` (`meta`) was copied to `dst`: permissions, times and attributes of
    /// the folder itself. Best effort.
    fn finish_folder(&self, _src: &Path, dst: &Path, meta: &Metadata) {
        let _ = fs::set_permissions(dst, meta.permissions());
        let _ = filetime::set_file_mtime(dst, filetime::FileTime::from_last_modification_time(meta));
    }

    /// Creates `dst` (which must not exist) as a symbolic link with the target text `target`, as an archive
    /// stores it. `ErrorKind::Unsupported` where links cannot be made.
    fn make_link(&self, _target: &Path, _dst: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// Makes the file at `path` executable for everyone who may read it (a file an archive marks as executable).
    /// Nothing where files have no such mark. Best effort.
    fn set_executable(&self, _path: &Path) {}

    /// Makes the item at `path` (`meta`: of the item itself, not of a link's target) deletable and replaceable
    /// when a read-only flag stands in the way, without opening it to other users. Best effort.
    fn unlock(&self, _path: &Path, _meta: &Metadata) {}
}
