//! Undo (Ctrl+Z) and redo (Ctrl+Y, Ctrl+Shift+Z) with the window's undo stack ([`UndoSteps`], in the transfers
//! part). Both revert a step on a worker (`filemar_core::undo::undo`): undoing hands back the step that redoes what
//! was reverted, redoing hands back the step that undoes it again. Folder colors and favorites follow renamed and moved folders; lists showing the
//! changed folders reload.

use super::file_ops;
use super::file_ops::Transfers;
use super::part::{WinCx, WindowRequest};
use super::workspace;
use crate::app_state::office_store::OfficeStore;
use crate::tag_index::TagIndexService;
use filemar_core::undo::{self, HistoryStep, UndoEntry, UndoKind, UndoStack};
use filemar_fs::path::Place;
use filemar_fs::transfer::JobId;
use filemar_fs::transfer::OpError;
use filemar_i18n::{t, tr_mark};
use filemar_i18n::{tf, tn};
use filemar_ui_base::notice::{Notice, Severity};
use std::path::PathBuf;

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
        // Folder colors, favorites, projects' files and tabs go back with the renamed or moved folders that were
        // reverted.
        let back = entry.moved_back(&errors);
        if !back.is_empty() {
            file_ops::settings_follow(&back, wcx.cx);
            OfficeStore::follow_local(&back, wcx.cx);
            wcx.later(workspace::at, move |w, wcx| w.lists_follow(&back, wcx));
        }
        if let UndoEntry::SavedSearch { change, index } = &entry {
            super::saved_searches::put_back(change, *index, wcx.cx);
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
        // A redo step is the inverse of the undone one: redoing it does again what that one did.
        let what = match step {
            HistoryStep::Undo => kind_word(entry.kind()),
            HistoryStep::Redo => kind_word(entry.kind().inverse()),
        };
        let text = match (step, &errors[..]) {
            (HistoryStep::Undo, []) => tf!("ops.undone", what),
            (HistoryStep::Undo, [OpError { path: Some(path), cause }]) => {
                tf!("ops.could_not_undo", what, path.display(), cause)
            }
            (HistoryStep::Undo, [e, ..]) => tn!("ops.could_not_undo_items", errors.len(), what, errors.len(), e.cause),
            (HistoryStep::Redo, []) => tf!("ops.redone", what),
            (HistoryStep::Redo, [OpError { path: Some(path), cause }]) => {
                tf!("ops.could_not_redo", what, path.display(), cause)
            }
            (HistoryStep::Redo, [e, ..]) => tn!("ops.could_not_redo_items", errors.len(), what, errors.len(), e.cause),
        };
        self.show_message(Notice::new(severity, text), wcx.cx);
    }
}

/// "rename", "move", … for the undo and redo messages.
fn kind_word(kind: UndoKind) -> &'static str {
    t(match kind {
        UndoKind::Rename => tr_mark!("ops.kind_rename"),
        UndoKind::Move => tr_mark!("ops.kind_move"),
        UndoKind::Copy => tr_mark!("ops.kind_copy"),
        UndoKind::Delete => tr_mark!("ops.kind_delete"),
        UndoKind::Tags => tr_mark!("ops.kind_tags"),
        UndoKind::HardLinks => tr_mark!("ops.kind_hard_links"),
        UndoKind::SavedSearch => tr_mark!("ops.kind_saved_search"),
    })
}
