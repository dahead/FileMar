//! The copying half of copy and move: one file, link or folder tree to a new path (on this computer with the
//! platform's copy, across file systems streamed), a file over an existing one (under a temporary name first, so
//! the old file stays until the new one is complete), and the source's removal after a move by copying.

use super::Engine;
use crate::control::{Cancelled, Control};
use crate::file_ops::scan::is_link;
use crate::file_ops::temp_sibling;
use crate::i18n::t;
use crate::vfs::{Entry, EntryKind, LocalFs};
use std::ffi::OsStr;
use std::fs::Metadata;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

/// Bytes per read and write of a streamed copy.
const CHUNK: usize = 256 * 1024;

/// A name for a file that takes another one's place once complete, unused by any other copy of this process.
pub(crate) fn temp_name() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    format!(".filemar-{:x}-{n:x}.tmp", std::process::id())
}

impl Engine<'_> {
    /// Copies `src` over the existing `dest` (`old`): to a temporary name next to it, which then takes its place.
    /// Until then – an error, a cancelled copy – `dest` is untouched.
    pub(super) fn replace(&mut self, src: &Path, dest: &Path, meta: &Entry, old: &Entry) -> bool {
        let dst = self.pair.dst;
        let temp = match dst.local() {
            Some(_) => temp_sibling(dest),
            None => dst.join(dst.parent(dest).unwrap_or(dest), OsStr::new(&temp_name())),
        };
        if !self.copy_one(src, &temp, meta) {
            return false;
        }
        if let (Some(local), Some(old)) = (dst.local(), old.std()) {
            local.files().unlock(dest, old);
        }
        let Err(e) = dst.replace(&temp, dest) else { return true };
        if dst.local().is_some() || matches!(dst.stat(dest), Ok(Some(_))) {
            let _ = dst.remove(&temp, EntryKind::Link); // a file or a link
            self.outcome.error(dest, e.to_string());
        } else {
            // The old file is gone: the new content under its temporary name is now the only copy, so it stays,
            // named in the error.
            self.outcome.error(dest, format!("{e} ({})", temp.display()));
        }
        false
    }

    /// Copies the file or link `src` to the new path `dest`; true if it was copied. Pipes, sockets and devices
    /// are reported and left out: reading them would block or never end.
    pub(super) fn copy_one(&mut self, src: &Path, dest: &Path, meta: &Entry) -> bool {
        let result = match (self.pair.local(), meta.std()) {
            (Some(local), Some(std)) => self.copy_local(local, src, dest, std),
            _ => self.copy_across(src, dest, meta),
        };
        match result {
            Ok(()) => {
                self.progress.add_items(1);
                self.copied(src, meta.kind());
                true
            }
            Err(e) if Cancelled::is(&e) => false,
            Err(e) => {
                self.outcome.error(src, e.to_string());
                false
            }
        }
    }

    /// One item on this computer through the platform's copy: a link as a link, a file with what the file system
    /// keeps with it.
    fn copy_local(&self, local: &LocalFs, src: &Path, dest: &Path, meta: &Metadata) -> io::Result<()> {
        let files = local.files();
        if is_link(meta) {
            files.copy_link(src, dest, meta).map_err(|e| match e.kind() {
                io::ErrorKind::Unsupported => io::Error::other(t("ops.link_symlink_junction_skipped")),
                _ => e,
            })
        } else if !meta.is_file() {
            self.progress.add_items(1);
            Err(io::Error::other(t("ops.special_file_pipe_socket")))
        } else {
            let (control, progress) = (self.control, self.progress);
            files.copy_file(src, dest, meta, self.moving, &mut |bytes| {
                progress.add_bytes(bytes);
                control.checkpoint()
            })
        }
    }

    /// One item to another file system: a link's target streamed (a link to a folder is left out: it could lead
    /// in circles).
    fn copy_across(&self, src: &Path, dest: &Path, meta: &Entry) -> io::Result<()> {
        match meta.kind() {
            EntryKind::Link if self.pair.src.link_to_dir(src, meta) => {
                self.progress.add_items(1);
                Err(io::Error::other(t("remote.folder_link_skipped")))
            }
            EntryKind::Special => {
                self.progress.add_items(1);
                Err(io::Error::other(t("ops.special_file_pipe_socket")))
            }
            _ => self.stream(src, dest, meta),
        }
    }

    /// The content of `src` into the new file `dest` with its modification time, with progress, pause and cancel;
    /// nothing stays at `dest` after an error.
    fn stream(&self, src: &Path, dest: &Path, meta: &Entry) -> io::Result<()> {
        let mut input = self.pair.src.open_read(src)?;
        let mut output = self.pair.dst.create(dest)?;
        let mut buf = vec![0u8; CHUNK];
        loop {
            self.control.checkpoint()?;
            let n = match input.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            output.write_all(&buf[..n])?;
            self.progress.add_bytes(n as u64);
        }
        output.finish()?;
        self.pair.dst.set_modified(dest, meta.modified());
        Ok(())
    }

    /// Copies `src` (file, link or folder) to the new path `dest`; true if everything was copied.
    pub(super) fn copy_tree(&mut self, src: &Path, dest: &Path, meta: &Entry) -> bool {
        if self.control.is_cancelled() {
            return false;
        }
        self.progress.set_current(src);
        if !meta.is_dir() {
            return self.copy_one(src, dest, meta);
        }
        let made = match self.pair.local() {
            Some(local) => local.files().create_folder(dest),
            None => self.pair.dst.make_dir(dest),
        };
        if let Err(e) = made {
            self.outcome.error(dest, e.to_string());
            return false;
        }
        self.progress.add_items(1);
        let (src_fs, dst_fs, control) = (self.pair.src, self.pair.dst, self.control);
        // On this computer a cancel stops each remaining item at its start (above), not the listing, so an item
        // that cannot be read is still reported.
        let list_control = if self.pair.local().is_some() { Control::never() } else { control };
        let mut all = true;
        let listed = src_fs.list(
            src,
            &mut |path, entry| {
                all &= match entry {
                    Ok(m) => self.copy_tree(path, &dst_fs.join(dest, path.file_name().unwrap_or_default()), &m),
                    Err(e) => {
                        self.outcome.error(path, e.to_string());
                        false
                    }
                };
            },
            list_control,
        );
        if let Err(e) = listed {
            if !Cancelled::is(&e) {
                self.outcome.error(src, e.to_string());
            }
            all = false;
        }
        all &= !control.is_cancelled();
        if let (Some(local), Some(std)) = (self.pair.local(), meta.std()) {
            local.files().finish_folder(src, dest, std);
        }
        self.copied(src, EntryKind::Dir);
        all
    }

    /// Notes `src` (`kind`) as copied by a move, for [`Engine::delete_source`].
    fn copied(&mut self, src: &Path, kind: EntryKind) {
        if self.moving {
            self.copied.push(src.to_path_buf());
            if self.pair.src.local().is_none() {
                self.copied_kinds.push(kind);
            }
        }
    }

    pub(super) fn clear_copied(&mut self) {
        self.copied.clear();
        self.copied_kinds.clear();
    }

    /// After a move by copying: removes what was copied of `src` (never what appeared in it meanwhile; a folder
    /// that is not empty then stays) and records the move when `src` is gone.
    pub(super) fn delete_source(&mut self, src: &Path, dest: &Path) {
        let fs = self.pair.src;
        let mut first_error = None;
        let mut kinds = std::mem::take(&mut self.copied_kinds).into_iter();
        for path in std::mem::take(&mut self.copied) {
            let removed = match fs.local() {
                Some(local) => {
                    let Ok(meta) = path.symlink_metadata() else { continue };
                    local.files().unlock(&path, &meta);
                    fs.remove(&path, Entry::local(meta).kind())
                }
                None => {
                    let Some(kind) = kinds.next() else { break };
                    fs.remove(&path, kind)
                }
            };
            if let Err(e) = removed {
                first_error.get_or_insert(e.to_string());
            }
        }
        if let Some(detail) = first_error {
            self.outcome.error(src, crate::tf!("ops.copied_but_source_not", detail));
        }
        if !matches!(fs.stat(src), Ok(Some(_))) {
            self.outcome.moved.push((src.to_path_buf(), dest.to_path_buf()));
        }
    }
}
