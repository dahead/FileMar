//! Undo (Ctrl+Z) and redo (Ctrl+Y, Ctrl+Shift+Z) with the window's undo stack. Both revert a step on a worker
//! (`filemar_core::undo::undo`): undoing hands back the step that redoes what was reverted, redoing hands back the
//! step that undoes it again. Folder colors and favorites follow renamed and moved folders; lists showing the
//! changed folders reload.

use super::Root;
use crate::shared::Shared;
use filemar_core::file_ops::OpError;
use filemar_core::i18n::t;
use filemar_core::undo::{self, UndoEntry};
use filemar_core::{tf, tn};
use gpui::{BorrowAppContext as _, Context, Window};
use std::path::{Path, PathBuf};

impl Root {
    pub fn can_undo(&self) -> bool {
        !self.fops.undo_running && !self.fops.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.fops.undo_running && self.fops.undo.can_redo()
    }

    /// Reverts the newest step on a worker; false when there is none or one is being reverted.
    pub(super) fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.can_undo() {
            return false;
        }
        let Some(entry) = self.fops.undo.pop() else { return false };
        self.fops.undo_top = None;
        self.revert(entry, false, window, cx);
        true
    }

    /// Does the newest undone step again on a worker; false when there is none or one is being reverted.
    pub(super) fn redo(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.can_redo() {
            return false;
        }
        let Some(entry) = self.fops.undo.pop_redo() else { return false };
        self.fops.undo_top = None;
        self.revert(entry, true, window, cx);
        true
    }

    fn revert(&mut self, entry: UndoEntry, redo: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.fops.undo_running = true;
        let platform = Shared::get(cx).platform;
        let (tx, rx) = futures::channel::oneshot::channel();
        let name = if redo { "redo" } else { "undo" };
        let _ = std::thread::Builder::new().name(name.into()).spawn(move || {
            let (attrs, tags) = (platform.attributes(), platform.tags());
            let stores = undo::Stores { attrs: &*attrs, tags: &*tags };
            let reverted = undo::undo(&entry, platform.path_case(), &platform.trash(), &platform.files(), stores, None);
            let _ = tx.send((entry, reverted));
        });
        cx.spawn_in(window, async move |root, cx| {
            let result = rx.await;
            let _ = root.update(cx, |root, cx| {
                root.fops.undo_running = false;
                if let Ok((entry, reverted)) = result {
                    root.reverted(entry, reverted, redo, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn reverted(&mut self, entry: UndoEntry, reverted: undo::Reverted, redo: bool, cx: &mut Context<Self>) {
        let errors = reverted.errors;
        if let Some(inverse) = reverted.redo {
            if redo {
                self.fops.undo.push_redone(inverse);
            } else {
                self.fops.undo.push_redo(inverse);
            }
        }
        // Folder colors and favorites go back with the renamed or moved folders that were reverted.
        let mut back = Vec::new();
        moved_back(&entry, &errors, &mut back);
        if !back.is_empty() {
            cx.update_global::<Shared, _>(|shared, _| {
                let colored = !shared.settings.folder_colors.is_empty();
                for (from, to) in back.iter().filter(|_| colored) {
                    shared.settings.folder_colors.move_path(from, to);
                }
                if super::file_ops::favorites_follow(shared, &back) || colored {
                    shared.save_settings();
                }
            });
            self.lists_follow(&back, cx);
        }
        if let UndoEntry::SavedSearch { before, after, index } = &entry {
            self.put_back_saved_search(before.as_deref(), after.as_deref(), *index, cx);
        }
        if let UndoEntry::Tags { previous } = &entry {
            let index = &Shared::get(cx).tag_index;
            for (path, value) in previous.iter().filter(|(p, _)| !errors.iter().any(|e| e.path == *p)) {
                index.send(crate::tag_index::Msg::Set(path.clone(), value.clone()));
            }
        }
        self.refresh_folders(&entry.folders(), cx);
        let text = match (redo, &errors[..]) {
            (false, []) => tf!("ops.undone", undo_what(&entry)),
            (false, [e]) => tf!("ops.could_not_undo", undo_what(&entry), e.path.display(), e.message),
            (false, [e, ..]) => {
                tn!("ops.could_not_undo_items", errors.len(), undo_what(&entry), errors.len(), e.message)
            }
            (true, []) => tf!("ops.redone", redo_what(&entry)),
            (true, [e]) => tf!("ops.could_not_redo", redo_what(&entry), e.path.display(), e.message),
            (true, [e, ..]) => {
                tn!("ops.could_not_redo_items", errors.len(), redo_what(&entry), errors.len(), e.message)
            }
        };
        self.show_message(text, !errors.is_empty(), cx);
    }
}

/// The (from, to) moves of the items `entry` renamed or moved that were put back (not those in `errors`).
fn moved_back(entry: &UndoEntry, errors: &[OpError], out: &mut Vec<(PathBuf, PathBuf)>) {
    let failed = |p: &Path| errors.iter().any(|e| e.path == p);
    match entry {
        UndoEntry::Rename { folder, pairs } => {
            let back = pairs.iter().map(|(old, new)| (folder.join(new), folder.join(old)));
            out.extend(back.filter(|(now, _)| !failed(now)));
        }
        UndoEntry::Move { pairs } => {
            out.extend(pairs.iter().filter(|(_, to)| !failed(to)).map(|(from, to)| (to.clone(), from.clone())));
        }
        UndoEntry::Batch(entries) => {
            for e in entries.iter().rev() {
                moved_back(e, errors, out);
            }
        }
        UndoEntry::Created { .. }
        | UndoEntry::Trashed { .. }
        | UndoEntry::Attributes { .. }
        | UndoEntry::Tags { .. }
        | UndoEntry::Linked { .. }
        | UndoEntry::Unlinked { .. }
        | UndoEntry::SavedSearch { .. } => {}
    }
}

/// "rename", "move", … for the undo message: what the step `entry` reverts did.
fn undo_what(entry: &UndoEntry) -> &'static str {
    match entry {
        UndoEntry::Rename { .. } => t("ops.kind_rename"),
        UndoEntry::Move { .. } => t("ops.kind_move"),
        UndoEntry::Created { .. } => t("ops.kind_copy"),
        UndoEntry::Trashed { .. } => t("ops.kind_delete"),
        UndoEntry::Batch(entries) => entries.first().map_or(t("ops.kind_rename"), undo_what),
        UndoEntry::Attributes { .. } => t("ops.kind_attribute_change"),
        UndoEntry::Tags { .. } => t("ops.kind_tags"),
        UndoEntry::Linked { .. } | UndoEntry::Unlinked { .. } => t("ops.kind_hard_links"),
        UndoEntry::SavedSearch { .. } => t("ops.kind_saved_search"),
    }
}

/// The same for the redo message. A redo step is the inverse of the undone one: redoing `Trashed` brings back
/// what an undone copy had created, redoing `Created` deletes again.
fn redo_what(entry: &UndoEntry) -> &'static str {
    match entry {
        UndoEntry::Created { .. } => t("ops.kind_delete"),
        UndoEntry::Trashed { .. } => t("ops.kind_copy"),
        UndoEntry::Batch(entries) => entries.first().map_or(t("ops.kind_rename"), redo_what),
        other => undo_what(other),
    }
}
