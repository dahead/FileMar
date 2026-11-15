//! Copy and move: per source the same-folder, into-itself and conflict rules, folder merging, rename
//! first for moves with copy + delete as fallback across volumes.

use super::copy::{CopyError, clear_readonly, copy_file};
use super::remove::remove_tree;
use super::scan::{Totals, is_link, totals};
use super::{Conflict, OpContext, OpKind, OpOutcome, OpRequest, Phase, Progress, Resolution};
use crate::control::Control;
use crate::dir_reader::meta_from_std;
use crate::naming::{unique_name, unique_os_name};
use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};

pub fn run(
    request: &OpRequest,
    target: &Path,
    ctx: &OpContext,
    control: &Control,
    progress: &Progress,
    outcome: &mut OpOutcome,
) {
    let sizes: Vec<Totals> = request.sources.iter().map(|s| totals(s, control)).collect();
    let total =
        sizes.iter().fold(Totals::default(), |a, t| Totals { bytes: a.bytes + t.bytes, items: a.items + t.items });
    progress.set_totals(total.bytes, total.items);
    progress.set_phase(Phase::Running);
    let mut t = Transfer { moving: request.kind == OpKind::Move, ctx, control, progress, outcome, for_all: None };
    for (src, size) in request.sources.iter().zip(sizes) {
        if control.checkpoint().is_err() {
            break;
        }
        t.top_level(src, target, size);
    }
}

/// Copies every `(source, destination)` pair: the destination is the new full path (another name, also in the
/// source's own folder). Conflicts, folder merging and the into-itself rule are as for a copy; a destination equal to
/// its source gets a free " - Copy" name. The destination's folder must exist.
pub fn copy_as(pairs: &[(PathBuf, PathBuf)], ctx: &OpContext, control: &Control, progress: &Progress) -> OpOutcome {
    let mut outcome = OpOutcome::default();
    let sizes: Vec<Totals> = pairs.iter().map(|(s, _)| totals(s, control)).collect();
    let total =
        sizes.iter().fold(Totals::default(), |a, t| Totals { bytes: a.bytes + t.bytes, items: a.items + t.items });
    progress.set_totals(total.bytes, total.items);
    progress.set_phase(Phase::Running);
    let mut t = Transfer { moving: false, ctx, control, progress, outcome: &mut outcome, for_all: None };
    for ((src, dest), size) in pairs.iter().zip(sizes) {
        if control.checkpoint().is_err() {
            break;
        }
        t.top_level_as(src, dest, size);
    }
    outcome
}

struct Transfer<'a> {
    moving: bool,
    ctx: &'a OpContext,
    control: &'a Control,
    progress: &'a Progress,
    outcome: &'a mut OpOutcome,
    /// Decision chosen with "for all".
    for_all: Option<Resolution>,
}

impl Transfer<'_> {
    fn top_level(&mut self, src: &Path, target: &Path, size: Totals) {
        let Ok(meta) = src.symlink_metadata() else { return self.outcome.error(src, crate::i18n::t("Not found")) };
        let Some(name) = src.file_name() else {
            return self.outcome.error(src, crate::i18n::t("Cannot copy or move a root folder"));
        };
        let case = self.ctx.case;
        if meta.is_dir() && case.is_under(target, src) {
            return self.outcome.error(src, crate::i18n::t("Cannot copy or move a folder into itself"));
        }
        let same_folder = src.parent().is_some_and(|p| case.path_key(p) == case.path_key(target));
        if same_folder {
            if self.moving {
                self.done(size); // moving into its own folder does nothing
                return;
            }
            let dest = unique_os_name(target, &name.to_owned(), meta.is_dir(), " - Copy");
            if self.copy_tree(src, &dest, &meta) || dest.exists() {
                self.outcome.created.push(dest);
            }
            return;
        }
        self.item(src, &target.join(name), &meta, Some(size));
    }

    fn top_level_as(&mut self, src: &Path, dest: &Path, size: Totals) {
        let Ok(meta) = src.symlink_metadata() else { return self.outcome.error(src, crate::i18n::t("Not found")) };
        let case = self.ctx.case;
        let (Some(folder), Some(name)) = (dest.parent().filter(|p| p.is_dir()), dest.file_name()) else {
            self.done(size);
            return self.outcome.error(src, crate::i18n::t("Target folder not found"));
        };
        if case.path_key(src) == case.path_key(dest) {
            let dest = unique_os_name(folder, &name.to_owned(), meta.is_dir(), " - Copy");
            if self.copy_tree(src, &dest, &meta) || dest.exists() {
                self.outcome.created.push(dest);
            }
            return;
        }
        if meta.is_dir() && case.is_under(dest, src) {
            self.done(size);
            return self.outcome.error(src, crate::i18n::t("Cannot copy or move a folder into itself"));
        }
        self.item(src, dest, &meta, Some(size));
    }

    fn done(&self, size: Totals) {
        self.progress.add_bytes(size.bytes);
        self.progress.add_items(size.items);
    }

    /// Copies or moves `src` to `dest`. `size` is known for top-level items.
    fn item(&mut self, src: &Path, dest: &Path, meta: &Metadata, size: Option<Totals>) {
        self.progress.set_current(src);
        let Ok(dest_meta) = dest.symlink_metadata() else {
            return self.transfer_new(src, dest, meta, size);
        };
        if meta.is_dir() && !is_link(meta) && dest_meta.is_dir() && !is_link(&dest_meta) {
            return self.merge(src, dest);
        }
        if meta.is_dir() != dest_meta.is_dir() {
            self.done(size.unwrap_or_else(|| totals(src, self.control)));
            return self.outcome.error(src, "A file and a folder have the same name");
        }
        let conflict = Conflict {
            source: src.to_path_buf(),
            target: dest.to_path_buf(),
            source_meta: meta_from_std(meta),
            target_meta: meta_from_std(&dest_meta),
        };
        let Some(resolution) = self.decide(&conflict) else { return };
        match resolution {
            Resolution::Skip => self.done(size.unwrap_or(Totals { bytes: meta.len(), items: 1 })),
            Resolution::Replace => self.file(src, dest, meta, true),
            Resolution::KeepBoth => {
                let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let free = unique_name(dest.parent().unwrap_or(dest), &name, false, "");
                self.file(src, &free, meta, false);
                if !self.moving && free.exists() {
                    self.outcome.created.push(free);
                }
            }
        }
    }

    fn decide(&mut self, conflict: &Conflict) -> Option<Resolution> {
        if let Some(r) = self.for_all {
            return Some(r);
        }
        self.progress.set_phase(Phase::Conflict);
        let decision = self.ctx.conflicts.resolve(conflict);
        self.progress.set_phase(Phase::Running);
        match decision {
            Some(d) => {
                if d.for_all {
                    self.for_all = Some(d.resolution);
                }
                Some(d.resolution)
            }
            None => {
                self.control.cancel();
                None
            }
        }
    }

    /// `dest` does not exist: rename (moves) or copy the whole subtree.
    fn transfer_new(&mut self, src: &Path, dest: &Path, meta: &Metadata, size: Option<Totals>) {
        if self.moving {
            match fs::rename(src, dest) {
                Ok(()) => {
                    self.done(size.unwrap_or_else(|| totals(dest, self.control)));
                    self.outcome.moved.push((src.to_path_buf(), dest.to_path_buf()));
                    return;
                }
                Err(e) if e.kind() != io::ErrorKind::CrossesDevices => return self.outcome.error(src, e.to_string()),
                Err(_) => {} // other volume: copy, then delete
            }
        }
        let copied = self.copy_tree(src, dest, meta);
        if !self.moving {
            if copied || dest.symlink_metadata().is_ok() {
                self.outcome.created.push(dest.to_path_buf());
            }
        } else if copied {
            self.delete_source(src);
            if src.symlink_metadata().is_err() {
                self.outcome.moved.push((src.to_path_buf(), dest.to_path_buf()));
            }
        }
    }

    /// Both are folders: move or copy the children one by one, then remove the emptied source (moves).
    fn merge(&mut self, src: &Path, dest: &Path) {
        self.progress.add_items(1);
        let entries = match fs::read_dir(src) {
            Ok(entries) => entries,
            Err(e) => return self.outcome.error(src, e.to_string()),
        };
        for entry in entries.filter_map(Result::ok) {
            if self.control.checkpoint().is_err() {
                return;
            }
            let path = entry.path();
            match path.symlink_metadata() {
                Ok(meta) => self.item(&path, &dest.join(entry.file_name()), &meta, None),
                Err(e) => self.outcome.error(&path, e.to_string()),
            }
        }
        if self.moving {
            let _ = fs::remove_dir(src); // only succeeds when everything was moved
        }
    }

    /// One file onto `dest` (`replace`: overwrite).
    fn file(&mut self, src: &Path, dest: &Path, meta: &Metadata, replace: bool) {
        if self.moving {
            if replace {
                clear_readonly(dest);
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
        match copy_file(src, dest, replace, self.control, self.progress) {
            Ok(()) => {
                self.progress.add_items(1);
                if self.moving {
                    self.delete_source(src);
                    if src.symlink_metadata().is_err() {
                        self.outcome.moved.push((src.to_path_buf(), dest.to_path_buf()));
                    }
                }
            }
            Err(CopyError::Cancelled) => {}
            Err(CopyError::Io(e)) => self.outcome.error(src, e.to_string()),
        }
    }

    /// Copies `src` (file or folder) to the new path `dest`; true if everything was copied.
    fn copy_tree(&mut self, src: &Path, dest: &Path, meta: &Metadata) -> bool {
        if self.control.is_cancelled() {
            return false;
        }
        self.progress.set_current(src);
        if is_link(meta) && src.metadata().is_ok_and(|m| m.is_dir()) {
            self.progress.add_items(1);
            self.outcome.error(src, crate::i18n::t("Linked folder (junction/symlink) – skipped"));
            return false;
        }
        if !meta.is_dir() {
            return match copy_file(src, dest, false, self.control, self.progress) {
                Ok(()) => {
                    self.progress.add_items(1);
                    true
                }
                Err(CopyError::Cancelled) => false,
                Err(CopyError::Io(e)) => {
                    self.outcome.error(src, e.to_string());
                    false
                }
            };
        }
        if let Err(e) = fs::create_dir(dest) {
            self.outcome.error(dest, e.to_string());
            return false;
        }
        self.progress.add_items(1);
        let entries = match fs::read_dir(src) {
            Ok(entries) => entries,
            Err(e) => {
                self.outcome.error(src, e.to_string());
                return false;
            }
        };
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
        let _ = filetime::set_file_mtime(dest, filetime::FileTime::from_last_modification_time(meta));
        all
    }

    fn delete_source(&mut self, src: &Path) {
        let mut errors = OpOutcome::default();
        if !remove_tree(src, self.control, None, &mut errors) {
            let detail = errors.errors.first().map_or_else(String::new, |e| e.message.clone());
            self.outcome.error(src, crate::tf!("Copied, but source not deleted: {}", detail));
        }
    }
}
