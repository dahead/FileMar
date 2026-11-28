//! One item onto its destination: a new one (rename or copy), folders merged, a file in the way a conflict.

use super::Engine;
use super::totals::totals;
use crate::control::Cancelled;
use crate::file_ops::scan::Totals;
use crate::file_ops::{Conflict, Resolution};
use crate::i18n::t;
use crate::vfs::{Entry, EntryKind};
use std::io;
use std::path::Path;

impl Engine<'_> {
    /// Copies or moves `src` to `dest`; `top`: the index of a top-level source.
    pub(super) fn item(&mut self, src: &Path, dest: &Path, meta: &Entry, top: Option<usize>) {
        self.progress.set_current(src);
        let dest_meta = match self.pair.dst.stat(dest) {
            Ok(Some(found)) => found,
            Ok(None) => return self.transfer_new(src, dest, meta, top),
            // This computer: what cannot be read is not in the way (the copy then says what fails).
            Err(_) if self.pair.dst.local().is_some() => return self.transfer_new(src, dest, meta, top),
            Err(e) => return self.outcome.error(dest, e.to_string()),
        };
        if self.same_item(src, dest) {
            // Replacing would destroy the only copy; merging would walk the folder into itself.
            self.done_uncopied(top, || self.source_totals(src));
            return self.outcome.error(src, t("ops.source_target_same_item"));
        }
        if meta.is_dir() && (dest_meta.is_dir() || self.server_folder_link(dest, &dest_meta)) {
            return self.merge(src, dest);
        }
        if meta.is_dir() != dest_meta.is_dir() {
            self.done_uncopied(top, || self.source_totals(src));
            return self.outcome.error(src, t("ops.file_folder_have_same"));
        }
        let conflict = Conflict {
            source: src.to_path_buf(),
            target: dest.to_path_buf(),
            source_meta: meta.item_meta(),
            target_meta: dest_meta.item_meta(),
            local: self.pair.local().is_some(),
        };
        let Some(resolution) = self.decide(&conflict) else { return };
        match resolution {
            Resolution::Skip => self.done_uncopied(top, || Totals { bytes: meta.size(), items: 1 }),
            Resolution::Replace => self.file(src, dest, meta, Some(&dest_meta)),
            Resolution::KeepBoth => {
                let name = dest.file_name().unwrap_or_default();
                let free = self.free_dest(self.pair.dst.parent(dest).unwrap_or(dest), name, false, None);
                self.file(src, &free, meta, None);
                if !self.moving && self.exists(&free) {
                    self.outcome.created.push(free);
                }
            }
        }
    }

    /// A link to a folder on a server: a folder merges into it (the server follows it), as servers always did.
    fn server_folder_link(&self, path: &Path, entry: &Entry) -> bool {
        let dst = self.pair.dst;
        dst.local().is_none() && entry.kind() == EntryKind::Link && dst.link_to_dir(path, entry)
    }

    /// `dest` does not exist: rename (moves on one file system) or copy the whole subtree.
    fn transfer_new(&mut self, src: &Path, dest: &Path, meta: &Entry, top: Option<usize>) {
        if self.moving && self.pair.same() {
            // A server folder's totals come from the listings kept by the count, read before they move.
            let before = (top.is_none() && self.pair.local().is_none()).then(|| self.source_totals(src));
            match self.pair.src.rename(src, dest) {
                Ok(()) => {
                    let (dst, control) = (self.pair.dst, self.control);
                    self.done_uncopied(top, || before.unwrap_or_else(|| totals(dst, dest, control)));
                    self.outcome.moved.push((src.to_path_buf(), dest.to_path_buf()));
                    return;
                }
                Err(e) if e.kind() != io::ErrorKind::CrossesDevices => return self.outcome.error(src, e.to_string()),
                Err(_) => {} // other volume: copy, then delete
            }
        }
        self.clear_copied();
        let copied = self.copy_tree(src, dest, meta);
        if !self.moving {
            if copied || self.exists(dest) {
                self.outcome.created.push(dest.to_path_buf());
            }
        } else if copied {
            self.delete_source(src, dest);
        }
    }

    /// Both are folders: move or copy the children one by one, then remove the emptied source (moves).
    fn merge(&mut self, src: &Path, dest: &Path) {
        self.progress.add_items(1);
        let (src_fs, dst_fs, control) = (self.pair.src, self.pair.dst, self.control);
        let mut stopped = false;
        let listed = src_fs.list(
            src,
            &mut |path, entry| {
                if stopped || control.checkpoint().is_err() {
                    stopped = true;
                    return;
                }
                match entry {
                    Ok(meta) => self.item(path, &dst_fs.join(dest, path.file_name().unwrap_or_default()), &meta, None),
                    Err(e) => self.outcome.error(path, e.to_string()),
                }
            },
            control,
        );
        match listed {
            Err(e) if !Cancelled::is(&e) => return self.outcome.error(src, e.to_string()),
            Err(_) => return,
            Ok(()) if stopped => return,
            Ok(()) => {}
        }
        if self.moving {
            let _ = src_fs.remove(src, EntryKind::Dir); // only succeeds when everything was moved
        }
    }

    /// One file or link onto `dest`; `replace` is what is there and has to go.
    pub(super) fn file(&mut self, src: &Path, dest: &Path, meta: &Entry, replace: Option<&Entry>) {
        if self.moving && self.pair.same() {
            if let (Some(local), Some(old)) = (self.pair.local(), replace.and_then(Entry::std)) {
                local.files().unlock(dest, old);
            }
            let moved = match replace {
                Some(_) => self.pair.src.replace(src, dest),
                None => self.pair.src.rename(src, dest),
            };
            match moved {
                Ok(()) => {
                    self.done(Totals { bytes: meta.size(), items: 1 });
                    self.outcome.moved.push((src.to_path_buf(), dest.to_path_buf()));
                    return;
                }
                Err(e) if e.kind() != io::ErrorKind::CrossesDevices => return self.outcome.error(src, e.to_string()),
                Err(_) => {}
            }
        }
        self.clear_copied();
        let copied = match replace {
            Some(old) => self.replace(src, dest, meta, old),
            None => self.copy_one(src, dest, meta),
        };
        if copied && self.moving {
            self.delete_source(src, dest);
        }
    }
}
