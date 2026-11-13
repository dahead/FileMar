//! Undo (Ctrl+Z) and redo (Ctrl+Y, Ctrl+Shift+Z) with the window's undo stack. Both revert a step on a worker
//! (`filemar_core::undo::undo`): undoing hands back the step that redoes what was reverted, redoing hands back the
//! step that undoes it again. Folder colors follow renamed and moved folders; lists showing the changed folders
//! reload.

use super::Root;
use crate::shared::Shared;
use filemar_core::i18n::t;
use filemar_core::tf;
use filemar_core::undo::{self, UndoEntry};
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

    /// A plugin's undo or redo: as Ctrl+Z or Ctrl+Y, except while a dialog of the file operations is open.
    pub fn plugin_undo(&mut self, redo: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.fops.dialog.is_some() {
            return false;
        }
        if redo { self.redo(window, cx) } else { self.undo(window, cx) }
    }

    fn revert(&mut self, entry: UndoEntry, redo: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.fops.undo_running = true;
        let platform = Shared::get(cx).platform;
        let (tx, rx) = futures::channel::oneshot::channel();
        let name = if redo { "redo" } else { "undo" };
        let _ = std::thread::Builder::new().name(name.into()).spawn(move || {
            let attrs = platform.attributes();
            let reverted =
                undo::undo(&entry, platform.path_case(), &platform.trash(), &platform.files(), &*attrs, None);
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
        // Folder colors go back with the renamed or moved folders that were reverted.
        cx.update_global::<Shared, _>(|shared, _| {
            if !shared.settings.folder_colors.is_empty()
                && colors_back(&mut shared.settings.folder_colors, &entry, &errors)
            {
                shared.save_settings();
            }
        });
        self.refresh_folders(&entry.folders(), cx);
        let text = match (redo, &errors[..]) {
            (false, []) => tf!("Undone: {}", undo_what(&entry)),
            (false, [(path, e)]) => tf!("Could not undo {} for “{}”: {}", undo_what(&entry), path.display(), e),
            (false, [(_, e), ..]) => tf!("Could not undo {} for {} items: {}", undo_what(&entry), errors.len(), e),
            (true, []) => tf!("Redone: {}", redo_what(&entry)),
            (true, [(path, e)]) => tf!("Could not redo {} for “{}”: {}", redo_what(&entry), path.display(), e),
            (true, [(_, e), ..]) => tf!("Could not redo {} for {} items: {}", redo_what(&entry), errors.len(), e),
        };
        self.show_message(text, !errors.is_empty(), cx);
    }
}

/// Moves the colors of the folders `entry` renamed or moved back (not those in `errors`); true if any moved.
fn colors_back(
    colors: &mut filemar_core::folder_colors::FolderColors,
    entry: &UndoEntry,
    errors: &[(PathBuf, String)],
) -> bool {
    let failed = |p: &Path| errors.iter().any(|(e, _)| e == p);
    let mut moved = false;
    match entry {
        UndoEntry::Rename { folder, pairs } => {
            for (old, new) in pairs.iter().filter(|(_, new)| !failed(&folder.join(new))) {
                colors.move_path(&folder.join(new), &folder.join(old));
                moved = true;
            }
        }
        UndoEntry::Move { pairs } => {
            for (from, to) in pairs.iter().filter(|(_, to)| !failed(to)) {
                colors.move_path(to, from);
                moved = true;
            }
        }
        UndoEntry::Batch(entries) => {
            for e in entries.iter().rev() {
                moved |= colors_back(colors, e, errors);
            }
        }
        UndoEntry::Created { .. } | UndoEntry::Trashed { .. } | UndoEntry::Attributes { .. } => {}
    }
    moved
}

/// "rename", "move", … for the undo message: what the step `entry` reverts did.
fn undo_what(entry: &UndoEntry) -> &'static str {
    match entry {
        UndoEntry::Rename { .. } => t("rename"),
        UndoEntry::Move { .. } => t("move"),
        UndoEntry::Created { .. } => t("copy"),
        UndoEntry::Trashed { .. } => t("delete"),
        UndoEntry::Batch(entries) => entries.first().map_or(t("rename"), undo_what),
        UndoEntry::Attributes { .. } => t("attribute change"),
    }
}

/// The same for the redo message. A redo step is the inverse of the undone one: redoing `Trashed` brings back
/// what an undone copy had created, redoing `Created` deletes again.
fn redo_what(entry: &UndoEntry) -> &'static str {
    match entry {
        UndoEntry::Created { .. } => t("delete"),
        UndoEntry::Trashed { .. } => t("copy"),
        UndoEntry::Batch(entries) => entries.first().map_or(t("rename"), redo_what),
        other => undo_what(other),
    }
}
