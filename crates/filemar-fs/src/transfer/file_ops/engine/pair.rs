//! The two file systems of one top-level source, and what they say about its paths: what is in the way, free
//! names, whether two paths are one item.

use crate::path::{CopyMark, NameShape, free_name};
use crate::vfs::{Entry, EntryKind, LocalFs, Vfs, same_fs};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// The file systems of a source and of its target.
#[derive(Clone, Copy)]
pub(super) struct Pair<'a> {
    pub(super) src: &'a dyn Vfs,
    pub(super) dst: &'a dyn Vfs,
}

impl<'a> Pair<'a> {
    /// Both sides are this computer.
    pub(super) fn local(&self) -> Option<&'a LocalFs> {
        match (self.src.local(), self.dst.local()) {
            (Some(src), Some(dst)) => {
                debug_assert!(std::ptr::eq(src, dst), "one LocalFs per operation");
                Some(dst)
            }
            _ => None,
        }
    }

    /// Both sides are one file system.
    pub(super) fn same(&self) -> bool {
        same_fs(self.src, self.dst)
    }

    /// Something is at `path` on the target side.
    pub(super) fn exists(&self, path: &Path) -> bool {
        matches!(self.dst.stat(path), Ok(Some(_)))
    }

    /// `path` on the target side is a folder or a link to one.
    pub(super) fn is_folder(&self, path: &Path) -> bool {
        let dst = self.dst;
        match dst.stat(path) {
            Ok(Some(e)) => e.is_dir() || e.kind() == EntryKind::Link && dst.link_to_dir(path, &e),
            _ => false,
        }
    }

    /// The first free name for `name` in the target side's `folder`, as a full path.
    pub(super) fn free_dest(&self, folder: &Path, name: &OsStr, shape: NameShape, mark: Option<CopyMark>) -> PathBuf {
        let dst = self.dst;
        let free = free_name(name, shape, mark, |n| matches!(dst.stat(&dst.join(folder, n)), Ok(Some(_))));
        dst.join(folder, &free)
    }

    /// Both paths lead to one file or folder (this computer: a hard link, a link in the path, a link to the other
    /// one; elsewhere: the same path).
    pub(super) fn same_item(&self, a: &Path, b: &Path) -> bool {
        match self.local() {
            Some(local) => local.identity(a).is_some_and(|id| local.identity(b) == Some(id)),
            None => self.same() && self.dst.same_path(a, b),
        }
    }

    /// A link to a folder on a server: a folder merges into it (the server follows it), as servers always did.
    pub(super) fn server_folder_link(&self, path: &Path, entry: &Entry) -> bool {
        let dst = self.dst;
        dst.local().is_none() && entry.kind() == EntryKind::Link && dst.link_to_dir(path, entry)
    }
}
