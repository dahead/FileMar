//! What finished and refused operations leave for the windows: undo entries for the window that started them,
//! messages of operations refused before they began, moved items (folder colors follow them), and the folders they
//! changed with a running count of finished operations, so each window takes what is new since it last looked.

use super::Task;
use filemar_core::session::WindowId;
use filemar_core::undo::UndoEntry;
use filemar_fs::transfer::JobId;
use std::path::PathBuf;

/// Changed folders kept for windows that look later.
const MAX_CHANGED: usize = 64;

#[derive(Default)]
pub(crate) struct Handover {
    /// Undo entries of finished operations with the window that started them and the operation's id.
    undo: Vec<(WindowId, UndoEntry, JobId)>,
    /// Operations refused before they started, as (window, message) for the window's status bar.
    refused: Vec<(WindowId, String)>,
    /// (from, to) of moved items.
    moved: Vec<(PathBuf, PathBuf)>,
    /// Bumped whenever an operation finishes (search results check their hits then).
    finished: u64,
    /// Folders changed by finished operations, with the `finished` count after each (the newest few).
    changed: Vec<(u64, PathBuf)>,
}

impl Handover {
    /// `task` has just finished with `undo`: its folders, moved items and undo entry are handed over.
    pub(super) fn record(&mut self, task: &Task, undo: Option<UndoEntry>) {
        self.finished += 1;
        let seq = self.finished;
        self.changed.extend(task.text().folders.iter().map(|f| (seq, f.clone())));
        if self.changed.len() > MAX_CHANGED {
            self.changed.drain(..self.changed.len() - MAX_CHANGED);
        }
        if let Some(ended) = task.ended() {
            self.moved.extend(ended.outcome.moved.iter().cloned());
        }
        // An operation whose window closed (no origin) keeps no undo entry: no window would take it.
        if let Some(entry) = undo
            && let Some(origin) = task.origin()
        {
            self.undo.push((*origin, entry, task.id()));
        }
    }

    /// Tells window `origin` in its status bar that an operation did not start.
    pub(super) fn refuse(&mut self, origin: &WindowId, text: String) {
        self.refused.push((origin.to_owned(), text));
    }

    /// Messages of operations `window` started that were refused before they began.
    pub(crate) fn take_refused(&mut self, window: &WindowId) -> Vec<String> {
        let mut taken = Vec::new();
        self.refused.retain(|(origin, text)| {
            if origin == window {
                taken.push(text.clone());
                false
            } else {
                true
            }
        });
        taken
    }

    pub(crate) fn has_refused_for(&self, window: &WindowId) -> bool {
        self.refused.iter().any(|(origin, _)| origin == window)
    }

    /// Whether `window` has undo entries waiting ([`Handover::take_undo`]).
    pub(crate) fn has_undo_for(&self, window: &WindowId) -> bool {
        self.undo.iter().any(|(origin, ..)| origin == window)
    }

    /// Undo entries of operations started by `window`, with the operation's id.
    pub(crate) fn take_undo(&mut self, window: &WindowId) -> Vec<(UndoEntry, JobId)> {
        let mut taken = Vec::new();
        self.undo.retain(|(origin, entry, id)| {
            if origin == window {
                taken.push((entry.clone(), *id));
                false
            } else {
                true
            }
        });
        taken
    }

    /// How many operations have finished so far.
    pub(crate) fn finished(&self) -> u64 {
        self.finished
    }

    /// The folders changed by operations that finished after the `seen`th.
    pub(crate) fn changed_since(&self, seen: u64) -> Vec<PathBuf> {
        self.changed.iter().filter(|(seq, _)| *seq > seen).map(|(_, f)| f.clone()).collect()
    }

    pub(crate) fn has_moved(&self) -> bool {
        !self.moved.is_empty()
    }

    /// The moved items, (from, to), since the last call.
    pub(crate) fn take_moved(&mut self) -> Vec<(PathBuf, PathBuf)> {
        std::mem::take(&mut self.moved)
    }

    /// `window` closed: its undo entries and refused messages go with its undo stack.
    pub(super) fn window_closed(&mut self, window: &WindowId) {
        self.undo.retain(|(origin, ..)| origin != window);
        self.refused.retain(|(origin, _)| origin != window);
    }
}
