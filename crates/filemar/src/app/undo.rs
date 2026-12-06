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
use filemar_core::undo::{self, HistoryStep, UndoEntry, UndoStack};
use filemar_fs::path::Place;
use filemar_fs::transfer::JobId;
use filemar_fs::transfer::OpError;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use filemar_ui_base::notice::{Notice, Severity};
use std::path::{Path, PathBuf};

/// The window's undo stack: the steps to undo and to redo, whether one is being reverted, and which operation made
/// the newest step (its done card offers Undo).
#[derive(Default)]
pub(super) struct UndoSteps {
    stack: UndoStack,
    running: bool,
    /// The operation whose undo step is the newest on the stack.
    top: Option<JobId>,
}

impl UndoSteps {
    pub(super) fn can_undo(&self) -> bool {
        !self.running && !self.stack.is_empty()
    }

    pub(super) fn can_redo(&self) -> bool {
        !self.running && self.stack.can_redo()
    }

    /// Takes the newest step to undo (redo: the newest undone step to do again); `None` when there is none or one
    /// is being reverted.
    fn take(&mut self, step: HistoryStep) -> Option<UndoEntry> {
        let entry = match step {
            HistoryStep::Undo if self.can_undo() => self.stack.pop()?,
            HistoryStep::Redo if self.can_redo() => self.stack.pop_redo()?,
            _ => return None,
        };
        self.top = None;
        Some(entry)
    }

    /// The step that redoes what `step` reverted (after a redo: that undoes it again).
    fn push_inverse(&mut self, inverse: UndoEntry, step: HistoryStep) {
        match step {
            HistoryStep::Undo => self.stack.push_redo(inverse),
            HistoryStep::Redo => self.stack.push_redone(inverse),
        }
    }

    /// The operation that made the newest step (its done card offers Undo).
    pub(super) fn top(&self) -> Option<JobId> {
        self.top
    }

    /// A new undo step; the caller names its operation when the step is one.
    pub(super) fn push(&mut self, entry: UndoEntry) {
        self.stack.push(entry);
        self.top = None;
    }

    /// Operation `op` made the newest undo step.
    pub(super) fn name_top(&mut self, op: JobId) {
        self.top = Some(op);
    }
}

impl Transfers {
    /// Reverts the newest step on a worker (redo: does the newest undone step again); nothing when there is none or
    /// one is being reverted.
    pub(super) fn undo_or_redo(&mut self, step: HistoryStep, wcx: &mut WinCx<'_, '_>) {
        if let Some(entry) = self.undo.take(step) {
            self.revert(entry, step, wcx);
        }
    }

    fn revert(&mut self, entry: UndoEntry, step: HistoryStep, wcx: &mut WinCx<'_, '_>) {
        self.undo.running = true;
        let platform = filemar_platform::current();
        let name = match step {
            HistoryStep::Undo => "undo",
            HistoryStep::Redo => "redo",
        };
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
                    t.reverted(entry, reverted, step, wcx);
                }
                wcx.request(WindowRequest::Notify);
            });
        });
    }

    fn reverted(&mut self, entry: UndoEntry, reverted: undo::Reverted, step: HistoryStep, wcx: &mut WinCx<'_, '_>) {
        let errors = reverted.errors;
        if let Some(inverse) = reverted.redo {
            self.undo.push_inverse(inverse, step);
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
            for (path, tags) in
                previous.iter().filter(|(p, _)| !errors.iter().any(|e| e.path.as_deref() == Some(p.as_path())))
            {
                index.send(crate::tag_index::Msg::Set(path.clone(), tags.clone()));
            }
        }
        let folders: Vec<PathBuf> = entry.folders().iter().map(Place::to_path).collect();
        wcx.later(file_ops::at, move |t, wcx| t.refresh_folders(&folders, wcx));
        let severity = if errors.is_empty() { Severity::Info } else { Severity::Error };
        let text = match (step, &errors[..]) {
            (HistoryStep::Undo, []) => tf!("ops.undone", undo_what(&entry)),
            (HistoryStep::Undo, [OpError { path: Some(path), cause }]) => {
                tf!("ops.could_not_undo", undo_what(&entry), path.display(), cause)
            }
            (HistoryStep::Undo, [e, ..]) => {
                tn!("ops.could_not_undo_items", errors.len(), undo_what(&entry), errors.len(), e.cause)
            }
            (HistoryStep::Redo, []) => tf!("ops.redone", redo_what(&entry)),
            (HistoryStep::Redo, [OpError { path: Some(path), cause }]) => {
                tf!("ops.could_not_redo", redo_what(&entry), path.display(), cause)
            }
            (HistoryStep::Redo, [e, ..]) => {
                tn!("ops.could_not_redo_items", errors.len(), redo_what(&entry), errors.len(), e.cause)
            }
        };
        self.show_message(Notice::new(severity, text), wcx.cx);
    }
}

/// The (from, to) moves of the items `entry` renamed or moved that were put back (not those in `errors`).
fn moved_back(entry: &UndoEntry, errors: &[OpError], out: &mut Vec<(PathBuf, PathBuf)>) {
    let failed = |p: &Path| errors.iter().any(|e| e.path.as_deref() == Some(p));
    match entry {
        UndoEntry::Rename { folder, pairs } => {
            let back =
                pairs.iter().map(|(old, new)| (folder.join(new).into_path_buf(), folder.join(old).into_path_buf()));
            out.extend(back.filter(|(now, _)| !failed(now)));
        }
        UndoEntry::Move { pairs } => {
            out.extend(
                pairs.iter().filter(|(_, to)| !failed(to)).map(|(from, to)| (to.to_path_buf(), from.to_path_buf())),
            );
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
