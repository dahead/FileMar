//! The copying half of copy and move: one file, link or folder tree to a new path (on this computer with the
//! platform's copy, across file systems streamed), a file over an existing one (under a temporary name first, so
//! the old file stays until the new one is complete). A move by copying notes what it copied, so only that is
//! removed from the source afterwards.

use super::cx::Cx;
use super::paths::{dest_in, error_at, folder_of, shown};
use super::route::{DstPath, Route, SrcPath};
use crate::control::Cancelled;
use crate::transfer::file_ops::cause::OpCause;
use crate::transfer::file_ops::op::{OpOutcome, TransferMode};
use crate::transfer::file_ops::scan::is_link;
use crate::vfs::{Entry, EntryKind, LocalFs, Vfs, VfsPath, VfsWriter, temp_name};
use std::ffi::OsStr;
use std::fs::Metadata;
use std::io::{self, Read};
use std::path::Path;

/// Bytes per read and write of a streamed copy.
const CHUNK: usize = 256 * 1024;

/// Why one item was not copied.
pub(super) enum CopyError {
    Cancelled,
    Failed(OpCause),
}

impl From<io::Error> for CopyError {
    fn from(e: io::Error) -> Self {
        if Cancelled::is(&e) { CopyError::Cancelled } else { CopyError::Failed(e.into()) }
    }
}

/// An item a move copied, and what it was then.
pub(super) struct Copied<P> {
    pub(super) path: P,
    pub(super) kind: EntryKind,
}

pub(super) struct Copier<R: Route> {
    route: R,
    /// What a move by copying copied of the current item (files before their folders): all that may be removed from
    /// the source afterwards, so items that appeared in the source meanwhile stay.
    copied: Vec<Copied<SrcPath<R>>>,
}

impl<R: Route> Copier<R> {
    pub(super) fn new(route: R) -> Self {
        Copier { route, copied: Vec::new() }
    }

    /// Copies `src` over the existing `dest` (`old`): to a temporary name next to it, which then takes its place.
    /// Until then – an error, a cancelled copy – `dest` is untouched.
    pub(super) fn replace(
        &mut self,
        cx: Cx<'_>,
        outcome: &mut OpOutcome,
        src: &SrcPath<R>,
        dest: &DstPath<R>,
        meta: &Entry,
        old: &Entry,
    ) -> bool {
        let route = self.route;
        let dst = route.dst();
        let temp = match folder_of(dest).and_then(|folder| folder.child(OsStr::new(&temp_name()))) {
            Ok(temp) => temp,
            Err(e) => {
                outcome.errors.push(error_at(dst, dest, e));
                return false;
            }
        };
        if !self.copy_one(cx, outcome, src, &temp, meta) {
            return false;
        }
        dst.unlock(dest, old);
        let Err(e) = dst.replace(&temp, dest) else { return true };
        if matches!(dst.stat(dest), Ok(Some(_))) {
            // The temporary copy is what `src` is: a file, or on this computer a link.
            let _ = dst.remove(&temp, meta.kind());
            outcome.errors.push(error_at(dst, dest, e));
        } else {
            // The old file is gone: the new content under its temporary name is now the only copy, so it stays,
            // named in the error.
            outcome.errors.push(error_at(dst, dest, OpCause::TempKept { error: e.into(), temp: shown(dst, &temp) }));
        }
        false
    }

    /// Copies the file or link `src` to the new path `dest`; true if it was copied. Pipes, sockets and devices
    /// are reported and left out: reading them would block or never end.
    pub(super) fn copy_one(
        &mut self,
        cx: Cx<'_>,
        outcome: &mut OpOutcome,
        src: &SrcPath<R>,
        dest: &DstPath<R>,
        meta: &Entry,
    ) -> bool {
        match self.route.copy_item(cx, src, dest, meta) {
            Ok(()) => {
                cx.progress.add_items(1);
                self.note(cx, src, meta.kind());
                true
            }
            Err(CopyError::Cancelled) => false,
            Err(CopyError::Failed(cause)) => {
                outcome.errors.push(error_at(self.route.src(), src, cause));
                false
            }
        }
    }

    /// Copies `src` (file, link or folder) to the new path `dest`; true if everything was copied.
    pub(super) fn copy_tree(
        &mut self,
        cx: Cx<'_>,
        outcome: &mut OpOutcome,
        src: &SrcPath<R>,
        dest: &DstPath<R>,
        meta: &Entry,
    ) -> bool {
        if cx.control.is_cancelled() {
            return false;
        }
        let route = self.route;
        let src_fs = route.src();
        cx.progress.set_current(&shown(src_fs, src));
        if !meta.is_dir() {
            return self.copy_one(cx, outcome, src, dest, meta);
        }
        if let Err(e) = route.make_folder(dest) {
            outcome.errors.push(error_at(route.dst(), dest, e));
            return false;
        }
        cx.progress.add_items(1);
        let mut all = true;
        let listed = src_fs.list(
            src,
            &mut |path, entry| {
                all &= match entry.and_then(|m| Ok((dest_in(path, dest)?, m))) {
                    Ok((dest, m)) => self.copy_tree(cx, outcome, path, &dest, &m),
                    Err(e) => {
                        outcome.errors.push(error_at(src_fs, path, e));
                        false
                    }
                };
            },
            route.listing_control(cx.control),
        );
        if let Err(e) = listed {
            if !Cancelled::is(&e) {
                outcome.errors.push(error_at(src_fs, src, e));
            }
            all = false;
        }
        all &= !cx.control.is_cancelled();
        route.finish_folder(src, dest, meta);
        self.note(cx, src, EntryKind::Dir);
        all
    }

    /// Notes `src` (`kind`) as copied by a move, for the source's removal ([`Copier::take`]).
    fn note(&mut self, cx: Cx<'_>, src: &SrcPath<R>, kind: EntryKind) {
        match cx.mode {
            TransferMode::Copy => {}
            TransferMode::Move => self.copied.push(Copied { path: src.clone(), kind }),
        }
    }

    /// Forgets what was copied (a new item starts).
    pub(super) fn clear(&mut self) {
        self.copied.clear();
    }

    /// What a move copied of the current item; the record starts empty.
    pub(super) fn take(&mut self) -> Vec<Copied<SrcPath<R>>> {
        std::mem::take(&mut self.copied)
    }
}

/// One item on this computer through the platform's copy: a link as a link, a file with what the file system
/// keeps with it.
pub(super) fn copy_local(
    cx: Cx<'_>,
    local: &LocalFs,
    src: &Path,
    dest: &Path,
    meta: &Metadata,
) -> Result<(), CopyError> {
    let files = local.files();
    if is_link(meta) {
        files.copy_link(src, dest, meta).map_err(|e| match e.kind() {
            io::ErrorKind::Unsupported => CopyError::Failed(OpCause::LinkSkipped),
            _ => e.into(),
        })
    } else if !meta.is_file() {
        cx.progress.add_items(1);
        Err(CopyError::Failed(OpCause::SpecialFile))
    } else {
        let (control, progress) = (cx.control, cx.progress);
        files
            .copy_file(src, dest, meta, cx.mode, &mut |bytes| {
                progress.add_bytes(bytes);
                control.checkpoint()
            })
            .map_err(CopyError::from)
    }
}

/// One item from `src_fs` to `dst_fs` as a stream: a link's target (a link to a folder is left out: it could lead
/// in circles).
pub(super) fn copy_streamed<S: Vfs, D: Vfs>(
    cx: Cx<'_>,
    src_fs: &S,
    dst_fs: &D,
    src: &S::Path,
    dest: &D::Path,
    meta: &Entry,
) -> Result<(), CopyError> {
    match meta.kind() {
        EntryKind::Link if src_fs.link_to_dir(src, meta) => {
            cx.progress.add_items(1);
            Err(CopyError::Failed(OpCause::FolderLinkSkipped))
        }
        EntryKind::Special => {
            cx.progress.add_items(1);
            Err(CopyError::Failed(OpCause::SpecialFile))
        }
        EntryKind::File | EntryKind::Link | EntryKind::Dir => {
            let mut input = src_fs.open_read(src)?;
            let mut output = dst_fs.create(dest)?;
            match stream(cx, &mut *input, &mut *output) {
                Ok(()) => output.finish()?,
                Err(e) => {
                    output.abort();
                    return Err(e.into());
                }
            }
            if let Some(modified) = meta.modified() {
                dst_fs.set_modified(dest, modified);
            }
            Ok(())
        }
    }
}

/// The content of `input` into `output`, with progress, pause and cancel.
fn stream(cx: Cx<'_>, input: &mut (dyn Read + Send), output: &mut dyn VfsWriter) -> io::Result<()> {
    let mut buf = vec![0u8; CHUNK];
    loop {
        cx.control.checkpoint()?;
        let n = match input.read(&mut buf) {
            Ok(0) => return Ok(()),
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        output.write_all(&buf[..n])?;
        cx.progress.add_bytes(n as u64);
    }
}
