//! The copying half of copy and move: one file, link or folder tree to a new path (on this computer with the
//! platform's copy, across file systems streamed), a file over an existing one (under a temporary name first, so
//! the old file stays until the new one is complete). A move by copying notes what it copied, so only that is
//! removed from the source afterwards.

use super::cx::Cx;
use crate::control::{Cancelled, Control};
use crate::transfer::file_ops::op::{OpError, OpOutcome, TransferMode};
use crate::transfer::file_ops::scan::is_link;
use crate::vfs::{Entry, EntryKind, LocalFs};
use crate::vfs::{temp_name, temp_sibling};
use filemar_i18n::t;
use std::ffi::OsStr;
use std::fs::Metadata;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// Bytes per read and write of a streamed copy.
const CHUNK: usize = 256 * 1024;

#[derive(Default)]
pub(super) struct Copier {
    /// What a move by copying copied of the current item (files before their folders): all that may be removed from
    /// the source afterwards, so items that appeared in the source meanwhile stay.
    copied: Vec<PathBuf>,
    /// What each of `copied` is, for a source on a server (this computer looks at each item when it removes it).
    copied_kinds: Vec<EntryKind>,
}

impl Copier {
    /// Copies `src` over the existing `dest` (`old`): to a temporary name next to it, which then takes its place.
    /// Until then – an error, a cancelled copy – `dest` is untouched.
    pub(super) fn replace(
        &mut self,
        cx: Cx<'_>,
        outcome: &mut OpOutcome,
        src: &Path,
        dest: &Path,
        meta: &Entry,
        old: &Entry,
    ) -> bool {
        let dst = cx.pair.dst;
        let temp = match dst.local() {
            Some(_) => temp_sibling(dest),
            None => dst.join(dst.parent(dest).unwrap_or(dest), OsStr::new(&temp_name())),
        };
        if !self.copy_one(cx, outcome, src, &temp, meta) {
            return false;
        }
        if let (Some(local), Some(old)) = (dst.local(), old.std()) {
            local.files().unlock(dest, old);
        }
        let Err(e) = dst.replace(&temp, dest) else { return true };
        if dst.local().is_some() || matches!(dst.stat(dest), Ok(Some(_))) {
            let _ = dst.remove(&temp, EntryKind::Link); // a file or a link
            outcome.errors.push(OpError::at(dest, e.to_string()));
        } else {
            // The old file is gone: the new content under its temporary name is now the only copy, so it stays,
            // named in the error.
            outcome.errors.push(OpError::at(dest, format!("{e} ({})", temp.display())));
        }
        false
    }

    /// Copies the file or link `src` to the new path `dest`; true if it was copied. Pipes, sockets and devices
    /// are reported and left out: reading them would block or never end.
    pub(super) fn copy_one(
        &mut self,
        cx: Cx<'_>,
        outcome: &mut OpOutcome,
        src: &Path,
        dest: &Path,
        meta: &Entry,
    ) -> bool {
        let result = match (cx.pair.local(), meta.std()) {
            (Some(local), Some(std)) => copy_local(cx, local, src, dest, std),
            _ => copy_across(cx, src, dest, meta),
        };
        match result {
            Ok(()) => {
                cx.progress.add_items(1);
                self.note(cx, src, meta.kind());
                true
            }
            Err(e) if Cancelled::is(&e) => false,
            Err(e) => {
                outcome.errors.push(OpError::at(src, e.to_string()));
                false
            }
        }
    }

    /// Copies `src` (file, link or folder) to the new path `dest`; true if everything was copied.
    pub(super) fn copy_tree(
        &mut self,
        cx: Cx<'_>,
        outcome: &mut OpOutcome,
        src: &Path,
        dest: &Path,
        meta: &Entry,
    ) -> bool {
        if cx.control.is_cancelled() {
            return false;
        }
        cx.progress.set_current(src);
        if !meta.is_dir() {
            return self.copy_one(cx, outcome, src, dest, meta);
        }
        let made = match cx.pair.local() {
            Some(local) => local.files().create_folder(dest),
            None => cx.pair.dst.make_dir(dest),
        };
        if let Err(e) = made {
            outcome.errors.push(OpError::at(dest, e.to_string()));
            return false;
        }
        cx.progress.add_items(1);
        let (src_fs, dst_fs, control) = (cx.pair.src, cx.pair.dst, cx.control);
        // On this computer a cancel stops each remaining item at its start (above), not the listing, so an item
        // that cannot be read is still reported.
        let list_control = if cx.pair.local().is_some() { Control::never() } else { control };
        let mut all = true;
        let listed = src_fs.list(
            src,
            &mut |path, entry| {
                all &= match entry {
                    Ok(m) => {
                        let dest = dst_fs.join(dest, path.file_name().unwrap_or_default());
                        self.copy_tree(cx, outcome, path, &dest, &m)
                    }
                    Err(e) => {
                        outcome.errors.push(OpError::at(path, e.to_string()));
                        false
                    }
                };
            },
            list_control,
        );
        if let Err(e) = listed {
            if !Cancelled::is(&e) {
                outcome.errors.push(OpError::at(src, e.to_string()));
            }
            all = false;
        }
        all &= !control.is_cancelled();
        if let (Some(local), Some(std)) = (cx.pair.local(), meta.std()) {
            local.files().finish_folder(src, dest, std);
        }
        self.note(cx, src, EntryKind::Dir);
        all
    }

    /// Notes `src` (`kind`) as copied by a move, for the source's removal ([`Copier::take`]).
    fn note(&mut self, cx: Cx<'_>, src: &Path, kind: EntryKind) {
        match cx.mode {
            TransferMode::Copy => {}
            TransferMode::Move => {
                self.copied.push(src.to_path_buf());
                if cx.pair.src.local().is_none() {
                    self.copied_kinds.push(kind);
                }
            }
        }
    }

    /// Forgets what was copied (a new item starts).
    pub(super) fn clear(&mut self) {
        self.copied.clear();
        self.copied_kinds.clear();
    }

    /// What a move copied of the current item, and (server sources) what each one is; the record starts empty.
    pub(super) fn take(&mut self) -> (Vec<PathBuf>, Vec<EntryKind>) {
        (std::mem::take(&mut self.copied), std::mem::take(&mut self.copied_kinds))
    }
}

/// One item on this computer through the platform's copy: a link as a link, a file with what the file system
/// keeps with it.
fn copy_local(cx: Cx<'_>, local: &LocalFs, src: &Path, dest: &Path, meta: &Metadata) -> io::Result<()> {
    let files = local.files();
    if is_link(meta) {
        files.copy_link(src, dest, meta).map_err(|e| match e.kind() {
            io::ErrorKind::Unsupported => io::Error::other(t("ops.link_symlink_junction_skipped")),
            _ => e,
        })
    } else if !meta.is_file() {
        cx.progress.add_items(1);
        Err(io::Error::other(t("ops.special_file_pipe_socket")))
    } else {
        let (control, progress) = (cx.control, cx.progress);
        files.copy_file(src, dest, meta, cx.mode, &mut |bytes| {
            progress.add_bytes(bytes);
            control.checkpoint()
        })
    }
}

/// One item to another file system: a link's target streamed (a link to a folder is left out: it could lead
/// in circles).
fn copy_across(cx: Cx<'_>, src: &Path, dest: &Path, meta: &Entry) -> io::Result<()> {
    match meta.kind() {
        EntryKind::Link if cx.pair.src.link_to_dir(src, meta) => {
            cx.progress.add_items(1);
            Err(io::Error::other(t("remote.folder_link_skipped")))
        }
        EntryKind::Special => {
            cx.progress.add_items(1);
            Err(io::Error::other(t("ops.special_file_pipe_socket")))
        }
        _ => stream(cx, src, dest, meta),
    }
}

/// The content of `src` into the new file `dest` with its modification time, with progress, pause and cancel;
/// nothing stays at `dest` after an error.
fn stream(cx: Cx<'_>, src: &Path, dest: &Path, meta: &Entry) -> io::Result<()> {
    let mut input = cx.pair.src.open_read(src)?;
    let mut output = cx.pair.dst.create(dest)?;
    let mut buf = vec![0u8; CHUNK];
    loop {
        cx.control.checkpoint()?;
        let n = match input.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        output.write_all(&buf[..n])?;
        cx.progress.add_bytes(n as u64);
    }
    output.finish()?;
    if let Some(modified) = meta.modified() {
        cx.pair.dst.set_modified(dest, modified);
    }
    Ok(())
}
