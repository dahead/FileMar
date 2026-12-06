//! What the engine asks about paths on one file system: the name an item gets in a target folder, what is in the
//! way there, free names, and the path as the outcome and the errors name it.

use crate::path::{CopyMark, NameShape, free_name};
use crate::transfer::file_ops::cause::OpCause;
use crate::transfer::file_ops::op::OpError;
use crate::vfs::{EntryKind, Vfs, VfsPath};
use std::ffi::OsStr;
use std::io;
use std::path::PathBuf;

/// `path` of `fs` as the outcome, the errors and the progress name it.
pub(super) fn shown<F: Vfs>(fs: &F, path: &F::Path) -> PathBuf {
    fs.item_path(path).into_path_buf()
}

/// The error `cause` at `path` of `fs`.
pub(super) fn error_at<F: Vfs>(fs: &F, path: &F::Path, cause: impl Into<OpCause>) -> OpError {
    OpError::new(shown(fs, path), cause)
}

/// The path the item `src` (of any file system) gets in `folder`.
pub(super) fn dest_in<P: VfsPath, Q: VfsPath>(src: &P, folder: &Q) -> io::Result<Q> {
    folder.child(src.leaf().ok_or(io::ErrorKind::InvalidInput)?)
}

/// The folder `path` lies in, as an error where it has none (a root).
pub(super) fn folder_of<P: VfsPath>(path: &P) -> io::Result<P> {
    path.folder().ok_or_else(|| io::ErrorKind::InvalidInput.into())
}

/// Something is at `path`.
pub(super) fn exists<F: Vfs>(fs: &F, path: &F::Path) -> bool {
    matches!(fs.stat(path), Ok(Some(_)))
}

/// `path` is a folder or a link to one.
pub(super) fn is_folder<F: Vfs>(fs: &F, path: &F::Path) -> bool {
    match fs.stat(path) {
        Ok(Some(e)) => e.is_dir() || e.kind() == EntryKind::Link && fs.link_to_dir(path, &e),
        _ => false,
    }
}

/// The first free name for `name` in `folder`, as a full path.
pub(super) fn free_dest<F: Vfs>(
    fs: &F,
    folder: &F::Path,
    name: &OsStr,
    shape: NameShape,
    mark: Option<CopyMark>,
) -> io::Result<F::Path> {
    let free = free_name(name, shape, mark, |n| folder.child(n).is_ok_and(|path| exists(fs, &path)));
    folder.child(&free)
}
