//! Undo (Ctrl+Z) and redo (Ctrl+Y, Ctrl+Shift+Z) with the window's undo stack ([`UndoSteps`], in the transfers
//! part). Both revert a step on a worker (`filemar_core::undo::undo`): undoing hands back the step that redoes what was reverted, redoing hands back the
//! step that undoes it again. Folder colors and favorites follow renamed and moved folders; lists showing the
//! changed folders reload.

use super::file_ops;
use super::file_ops::Transfers;
use super::part::{WinCx, WindowRequest};
use super::workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::tag_index::TagIndexService;
use filemar_core::undo::{self, UndoEntry, UndoStack};
use filemar_fs::transfer::OpError;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use std::path::{Path, PathBuf};

/// The window's undo stack: the steps to undo and to redo, whether one is being reverted, and which operation made
/// the newest step (its done card offers Undo).
#[derive(Default)]
pub(super) struct UndoSteps {
    stack: UndoStack,
    running: bool,
    /// The operation whose undo step is the newest on the stack.
    top: Option<u64>,
}

impl UndoSteps {
    pub(super) fn can_undo(&self) -> bool {
        !self.running && !self.stack.is_empty()
    }

    pub(super) fn can_redo(&self) -> bool {
        !self.running && self.stack.can_redo()
    }

    /// Takes the newest step to undo (`redo`: the newest undone step to do again); `None` when there is none or one
    /// is being reverted.
    fn take(&mut self, redo: bool) -> Option<UndoEntry> {
        let entry = if redo {
            if !self.can_redo() {
                return None;
            }
            self.stack.pop_redo()?
        } else {
            if !self.can_undo() {
                return None;
            }
            self.stack.pop()?
        };
        self.top = None;
        Some(entry)
    }

    /// The step that redoes a reverted one (`redone`: undoes it again after a redo).
    fn push_inverse(&mut self, inverse: UndoEntry, redone: bool) {
        if redone {
            self.stack.push_redone(inverse);
        } else {
            self.stack.push_redo(inverse);
        }
    }

    /// The operation that made the newest step (its done card offers Undo).
    pub(super) fn top(&self) -> Option<u64> {
        self.top
    }

    /// A new undo step; the caller names its operation when the step is one.
    pub(super) fn push(&mut self, entry: UndoEntry) {
        self.stack.push(entry);
        self.top = None;
    }

    /// Operation `op` made the newest undo step.
    pub(super) fn name_top(&mut self, op: u64) {
        self.top = Some(op);
    }
}

impl Transfers {
    /// Reverts the newest step on a worker (`redo`: does the newest undone step again); nothing when there is none
    /// or one is being reverted.
    pub(super) fn undo_or_redo(&mut self, redo: bool, wcx: &mut WinCx<'_, '_>) {
        if let Some(entry) = self.undo.take(redo) {
            self.revert(entry, redo, wcx);
        }
    }

    fn revert(&mut self, entry: UndoEntry, redo: bool, wcx: &mut WinCx<'_, '_>) {
        self.undo.running = true;
        let platform = filemar_platform::current();
        let name = if redo { "redo" } else { "undo" };
        let work = move || {
            let tags = platform.tags();
            let reverted = undo::undo(
                &entry,
                platform.path_case(),
                &platform.trash_bin().trash(),
                &platform.files(),
                &*tags,
                None,
            );
            (entry, reverted)
        };
        filemar_ui_base::worker::run_in(wcx.window, wcx.cx, name, work, move |root, result, window, cx| {
            root.with_part(file_ops::at, window, cx, |t, wcx| {
                t.undo.running = false;
                if let Some((entry, reverted)) = result {
                    t.reverted(entry, reverted, redo, wcx);
                }
                wcx.request(WindowRequest::Notify);
            });
        });
    }

    fn reverted(&mut self, entry: UndoEntry, reverted: undo::Reverted, redo: bool, wcx: &mut WinCx<'_, '_>) {
        let errors = reverted.errors;
        if let Some(inverse) = reverted.redo {
            self.undo.push_inverse(inverse, redo);
        }
        // Folder colors and favorites go back with the renamed or moved folders that were reverted.
        let mut back = Vec::new();
        moved_back(&entry, &errors, &mut back);
        if !back.is_empty() {
            SettingsStore::change_if(wcx.cx, |settings| {
                let colored = !settings.list.folder_colors.is_empty();
                for (from, to) in back.iter().filter(|_| colored) {
                    settings.list.folder_colors.move_path(from, to);
                }
                super::file_ops::favorites_follow(settings, &back) || colored
            });
            wcx.later(workspace::at, move |w, wcx| w.lists_follow(&back, wcx));
        }
        if let UndoEntry::SavedSearch { before, after, index } = &entry {
            super::saved_searches::put_back(before.as_deref(), after.as_deref(), *index, wcx.cx);
        }
        if let UndoEntry::Tags { previous } = &entry {
            let index = &TagIndexService::get(wcx.cx);
            for (path, value) in previous.iter().filter(|(p, _)| !errors.iter().any(|e| e.path == *p)) {
                index.send(crate::tag_index::Msg::Set(path.clone(), value.clone()));
            }
        }
        let folders = entry.folders();
        wcx.later(file_ops::at, move |t, wcx| t.refresh_folders(&folders, wcx));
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
        self.show_message(text, !errors.is_empty(), wcx.cx);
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
