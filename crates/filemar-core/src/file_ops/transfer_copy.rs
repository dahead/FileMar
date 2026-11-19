//! The copying half of copy and move: one file, link or folder tree to a new path, a file over an existing one
//! (under a temporary name first, so the old file stays until the new one is complete), and the source's removal
//! after a move across volumes.

use super::copy::{CopyError, remove_entry, temp_sibling};
use super::scan::{Totals, is_link};
use super::transfer::Transfer;
use crate::i18n::t;
use std::fs::{self, Metadata};
use std::io;
use std::path::Path;

impl Transfer<'_> {
    /// One file or link onto `dest`; `replace` is the metadata of the item that is there and has to go.
    pub(super) fn file(&mut self, src: &Path, dest: &Path, meta: &Metadata, replace: Option<&Metadata>) {
        if self.moving {
            if let Some(old) = replace {
                self.ctx.files.unlock(dest, old);
            }
            match fs::rename(src, dest) {
                Ok(()) => {
                    self.done(Totals { bytes: meta.len(), items: 1 });
                    self.outcome.moved.push((src.to_path_buf(), dest.to_path_buf()));
                    return;
                }
                Err(e) if e.kind() != io::ErrorKind::CrossesDevices => return self.outcome.error(src, e.to_string()),
                Err(_) => {}
            }
        }
        self.copied.clear();
        let copied = match replace {
            Some(old) => self.replace(src, dest, meta, old),
            None => self.copy_one(src, dest, meta),
        };
        if copied && self.moving {
            self.delete_source(src, dest);
        }
    }

    /// Copies `src` over the existing `dest`: to a temporary name next to it, which then takes its place. Until
    /// then – an error, a cancelled copy – `dest` is untouched.
    fn replace(&mut self, src: &Path, dest: &Path, meta: &Metadata, old: &Metadata) -> bool {
        let temp = temp_sibling(dest);
        if !self.copy_one(src, &temp, meta) {
            return false;
        }
        self.ctx.files.unlock(dest, old);
        match fs::rename(&temp, dest) {
            Ok(()) => true,
            Err(e) => {
                let _ = remove_entry(&temp);
                self.outcome.error(dest, e.to_string());
                false
            }
        }
    }

    /// Copies the file or link `src` to the new path `dest`; true if it was copied. Pipes, sockets and devices
    /// are reported and left out: reading them would block or never end.
    fn copy_one(&mut self, src: &Path, dest: &Path, meta: &Metadata) -> bool {
        let files = &self.ctx.files;
        let result = if is_link(meta) {
            files.copy_link(src, dest, meta).map_err(|e| match e.kind() {
                io::ErrorKind::Unsupported => CopyError::Io(io::Error::other(t("ops.link_symlink_junction_skipped"))),
                _ => CopyError::Io(e),
            })
        } else if !meta.is_file() {
            self.progress.add_items(1);
            Err(CopyError::Io(io::Error::other(t("ops.special_file_pipe_socket"))))
        } else {
            let (control, progress) = (self.control, self.progress);
            files.copy_file(src, dest, meta, self.moving, &mut |bytes| {
                progress.add_bytes(bytes);
                control.checkpoint().is_ok()
            })
        };
        match result {
            Ok(()) => {
                self.progress.add_items(1);
                if self.moving {
                    self.copied.push(src.to_path_buf());
                }
                true
            }
            Err(CopyError::Cancelled) => false,
            Err(CopyError::Io(e)) => {
                self.outcome.error(src, e.to_string());
                false
            }
        }
    }

    /// Copies `src` (file, link or folder) to the new path `dest`; true if everything was copied.
    pub(super) fn copy_tree(&mut self, src: &Path, dest: &Path, meta: &Metadata) -> bool {
        if self.control.is_cancelled() {
            return false;
        }
        self.progress.set_current(src);
        if is_link(meta) || !meta.is_dir() {
            return self.copy_one(src, dest, meta);
        }
        if let Err(e) = self.ctx.files.create_folder(dest) {
            self.outcome.error(dest, e.to_string());
            return false;
        }
        self.progress.add_items(1);
        let mut all = match fs::read_dir(src) {
            Ok(entries) => {
                let mut all = true;
                for entry in entries.filter_map(Result::ok) {
                    let path = entry.path();
                    all &= match path.symlink_metadata() {
                        Ok(m) => self.copy_tree(&path, &dest.join(entry.file_name()), &m),
                        Err(e) => {
                            self.outcome.error(&path, e.to_string());
                            false
                        }
                    };
                }
                all
            }
            Err(e) => {
                self.outcome.error(src, e.to_string());
                false
            }
        };
        all &= !self.control.is_cancelled();
        self.ctx.files.finish_folder(src, dest, meta);
        if self.moving {
            self.copied.push(src.to_path_buf());
        }
        all
    }

    /// After a move by copying: removes what was copied of `src` (never what appeared in it meanwhile; a folder
    /// that is not empty then stays) and records the move when `src` is gone.
    pub(super) fn delete_source(&mut self, src: &Path, dest: &Path) {
        let mut first_error = None;
        for path in std::mem::take(&mut self.copied) {
            let Ok(meta) = path.symlink_metadata() else { continue };
            self.ctx.files.unlock(&path, &meta);
            let removed = if meta.is_dir() && !is_link(&meta) {
                fs::remove_dir(&path)
            } else if is_link(&meta) {
                // A link to a folder is a directory entry on Windows and a file on Linux.
                remove_entry(&path)
            } else {
                fs::remove_file(&path)
            };
            if let Err(e) = removed {
                first_error.get_or_insert(e.to_string());
            }
        }
        if let Some(detail) = first_error {
            self.outcome.error(src, crate::tf!("ops.copied_but_source_not", detail));
        }
        if src.symlink_metadata().is_err() {
            self.outcome.moved.push((src.to_path_buf(), dest.to_path_buf()));
        }
    }
}
