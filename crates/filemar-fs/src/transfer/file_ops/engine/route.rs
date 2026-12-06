//! The way the items of one top-level source take to their target ([`Route`]): within this computer ([`Local`]),
//! within one server ([`OneServer`]), or from one file system to another ([`Across`]). Within one file system a move
//! is a rename and two paths may be one item; on this computer the platform's copy, links and folder metadata do the
//! work, and file identities find the same item and folders reached through links. Between two file systems the
//! content is streamed.

use super::copier::{CopyError, copy_local, copy_streamed};
use super::cx::Cx;
use super::planner::Planner;
use crate::control::Control;
use crate::path::{LocalPath, ServerPath};
use crate::server::RemoteVfs;
use crate::transfer::file_ops::conflict::ConflictPlace;
use crate::vfs::{Entry, LocalFs, Vfs, VfsPath};
use std::io;

/// A path of a route's source side.
pub(super) type SrcPath<R> = <<R as Route>::Src as Vfs>::Path;
/// A path of a route's target side.
pub(super) type DstPath<R> = <<R as Route>::Dst as Vfs>::Path;

/// How a move gets its items to the target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Moves {
    /// One file system: a rename (where the file system cannot, it says `CrossesDevices`, then as `ByCopy`).
    ByRename,
    /// Two file systems: a copy, then the source's removal.
    ByCopy,
}

pub(super) trait Route: Copy {
    type Src: Vfs;
    type Dst: Vfs;

    fn src(&self) -> &Self::Src;

    fn dst(&self) -> &Self::Dst;

    fn moves(&self) -> Moves;

    /// Renames `from` to the missing `to` ([`Moves::ByRename`] only).
    fn rename(&self, from: &SrcPath<Self>, to: &DstPath<Self>) -> io::Result<()>;

    /// Puts the file `from` in the place of the existing file or link `to` ([`Moves::ByRename`] only).
    fn replace(&self, from: &SrcPath<Self>, to: &DstPath<Self>) -> io::Result<()>;

    /// A move of `src` into `target` will be a rename: one file system, and nothing in the way (or it is the
    /// source's own folder).
    fn will_rename(&self, src: &SrcPath<Self>, target: &DstPath<Self>) -> bool;

    /// Both paths lead to one file or folder.
    fn same_item(&self, a: &SrcPath<Self>, b: &DstPath<Self>) -> bool;

    /// `target` is the folder `src` lies in.
    fn same_folder(&self, planner: &mut Planner, src: &SrcPath<Self>, target: &DstPath<Self>) -> bool;

    /// The folder `src` (`meta`) would go into `folder` inside itself.
    fn inside_itself(&self, planner: &mut Planner, src: &SrcPath<Self>, meta: &Entry, folder: &DstPath<Self>) -> bool;

    /// Copies the file or link `src` (`meta`) to the new path `dest`.
    fn copy_item(&self, cx: Cx<'_>, src: &SrcPath<Self>, dest: &DstPath<Self>, meta: &Entry) -> Result<(), CopyError>;

    /// Creates the folder `dest` for a copy.
    fn make_folder(&self, dest: &DstPath<Self>) -> io::Result<()>;

    /// After the content of the folder `src` (`meta`) was copied to `dest`: what the folder itself keeps.
    fn finish_folder(&self, src: &SrcPath<Self>, dest: &DstPath<Self>, meta: &Entry);

    /// What a listing of a folder being copied stops with.
    fn listing_control<'c>(&self, control: &'c Control) -> &'c Control;

    /// Where the two files of a conflict are.
    fn place(&self) -> ConflictPlace;
}

/// A move of `src` into `target` on `fs` that will be a rename (see [`Route::will_rename`]).
fn renames_on<F: Vfs>(fs: &F, src: &F::Path, target: &F::Path) -> bool {
    let (Some(parent), Some(name)) = (src.folder(), src.leaf()) else { return false };
    fs.same_path(&parent, target) || target.child(name).is_ok_and(|dest| matches!(fs.stat(&dest), Ok(None)))
}

/// Both sides are this computer.
#[derive(Clone, Copy)]
pub(super) struct Local<'a>(pub(super) &'a LocalFs);

impl Route for Local<'_> {
    type Src = LocalFs;
    type Dst = LocalFs;

    fn src(&self) -> &LocalFs {
        self.0
    }

    fn dst(&self) -> &LocalFs {
        self.0
    }

    fn moves(&self) -> Moves {
        Moves::ByRename
    }

    fn rename(&self, from: &LocalPath, to: &LocalPath) -> io::Result<()> {
        self.0.rename(from, to)
    }

    fn replace(&self, from: &LocalPath, to: &LocalPath) -> io::Result<()> {
        self.0.replace(from, to)
    }

    fn will_rename(&self, src: &LocalPath, target: &LocalPath) -> bool {
        renames_on(self.0, src, target)
    }

    /// A hard link, a link in the path, a link to the other one.
    fn same_item(&self, a: &LocalPath, b: &LocalPath) -> bool {
        self.0.identity(a).is_some_and(|id| self.0.identity(b) == Some(id))
    }

    /// By the paths' text, or reached through a link.
    fn same_folder(&self, planner: &mut Planner, src: &LocalPath, target: &LocalPath) -> bool {
        let Some(parent) = src.folder() else { return false };
        self.0.same_path(&parent, target) || planner.is_folder(self.0, target, &parent)
    }

    /// By the paths' text, or because `folder` leads into `src` through a link.
    fn inside_itself(&self, planner: &mut Planner, src: &LocalPath, meta: &Entry, folder: &LocalPath) -> bool {
        meta.is_dir() && (self.0.is_under(folder, src) || planner.leads_into(self.0, folder, src))
    }

    fn copy_item(&self, cx: Cx<'_>, src: &LocalPath, dest: &LocalPath, meta: &Entry) -> Result<(), CopyError> {
        match meta.std() {
            Some(std) => copy_local(cx, self.0, src, dest, std),
            None => copy_streamed(cx, self.0, self.0, src, dest, meta),
        }
    }

    fn make_folder(&self, dest: &LocalPath) -> io::Result<()> {
        self.0.files().create_folder(dest)
    }

    fn finish_folder(&self, src: &LocalPath, dest: &LocalPath, meta: &Entry) {
        if let Some(std) = meta.std() {
            self.0.files().finish_folder(src, dest, std);
        }
    }

    /// Never stops: a cancel stops each remaining item at its start, so an item that cannot be read is still
    /// reported.
    fn listing_control<'c>(&self, _control: &'c Control) -> &'c Control {
        Control::never()
    }

    fn place(&self) -> ConflictPlace {
        ConflictPlace::ThisComputer
    }
}

/// Both sides are one server.
#[derive(Clone, Copy)]
pub(super) struct OneServer<'a>(pub(super) &'a RemoteVfs);

impl Route for OneServer<'_> {
    type Src = RemoteVfs;
    type Dst = RemoteVfs;

    fn src(&self) -> &RemoteVfs {
        self.0
    }

    fn dst(&self) -> &RemoteVfs {
        self.0
    }

    fn moves(&self) -> Moves {
        Moves::ByRename
    }

    fn rename(&self, from: &ServerPath, to: &ServerPath) -> io::Result<()> {
        self.0.rename(from, to)
    }

    fn replace(&self, from: &ServerPath, to: &ServerPath) -> io::Result<()> {
        self.0.replace(from, to)
    }

    fn will_rename(&self, src: &ServerPath, target: &ServerPath) -> bool {
        renames_on(self.0, src, target)
    }

    fn same_item(&self, a: &ServerPath, b: &ServerPath) -> bool {
        self.0.same_path(a, b)
    }

    fn same_folder(&self, _planner: &mut Planner, src: &ServerPath, target: &ServerPath) -> bool {
        src.folder().is_some_and(|parent| self.0.same_path(&parent, target))
    }

    fn inside_itself(&self, _planner: &mut Planner, src: &ServerPath, meta: &Entry, folder: &ServerPath) -> bool {
        meta.is_dir() && self.0.is_under(folder, src)
    }

    fn copy_item(&self, cx: Cx<'_>, src: &ServerPath, dest: &ServerPath, meta: &Entry) -> Result<(), CopyError> {
        copy_streamed(cx, self.0, self.0, src, dest, meta)
    }

    fn make_folder(&self, dest: &ServerPath) -> io::Result<()> {
        self.0.make_dir(dest)
    }

    fn finish_folder(&self, _src: &ServerPath, _dest: &ServerPath, _meta: &Entry) {}

    fn listing_control<'c>(&self, control: &'c Control) -> &'c Control {
        control
    }

    fn place(&self) -> ConflictPlace {
        ConflictPlace::Server
    }
}

/// From one file system to another (at least one of them a server).
pub(super) struct Across<'a, S, D> {
    pub(super) src: &'a S,
    pub(super) dst: &'a D,
}

impl<S, D> Clone for Across<'_, S, D> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S, D> Copy for Across<'_, S, D> {}

impl<S: Vfs, D: Vfs> Route for Across<'_, S, D> {
    type Src = S;
    type Dst = D;

    fn src(&self) -> &S {
        self.src
    }

    fn dst(&self) -> &D {
        self.dst
    }

    fn moves(&self) -> Moves {
        Moves::ByCopy
    }

    fn rename(&self, _from: &S::Path, _to: &D::Path) -> io::Result<()> {
        Err(io::ErrorKind::CrossesDevices.into())
    }

    fn replace(&self, _from: &S::Path, _to: &D::Path) -> io::Result<()> {
        Err(io::ErrorKind::CrossesDevices.into())
    }

    fn will_rename(&self, _src: &S::Path, _target: &D::Path) -> bool {
        false
    }

    fn same_item(&self, _a: &S::Path, _b: &D::Path) -> bool {
        false
    }

    fn same_folder(&self, _planner: &mut Planner, _src: &S::Path, _target: &D::Path) -> bool {
        false
    }

    fn inside_itself(&self, _planner: &mut Planner, _src: &S::Path, _meta: &Entry, _folder: &D::Path) -> bool {
        false
    }

    fn copy_item(&self, cx: Cx<'_>, src: &S::Path, dest: &D::Path, meta: &Entry) -> Result<(), CopyError> {
        copy_streamed(cx, self.src, self.dst, src, dest, meta)
    }

    fn make_folder(&self, dest: &D::Path) -> io::Result<()> {
        self.dst.make_dir(dest)
    }

    fn finish_folder(&self, _src: &S::Path, _dest: &D::Path, _meta: &Entry) {}

    fn listing_control<'c>(&self, control: &'c Control) -> &'c Control {
        control
    }

    fn place(&self) -> ConflictPlace {
        ConflictPlace::Server
    }
}
