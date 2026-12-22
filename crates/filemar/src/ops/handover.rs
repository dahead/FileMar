//! What finished and refused operations leave for the windows: undo entries for the window that started them,
//! messages of operations refused before they began, moved items (folder colors follow them), and the folders they
//! changed with a running count of finished operations, so each window takes what is new since it last looked.

use super::Task;
use filemar_core::session::WindowId;
use filemar_core::undo::UndoEntry;
use filemar_fs::transfer::{JobId, Move};
use filemar_i18n::{t, tf};
use std::fmt;
use std::path::PathBuf;

/// Changed folders kept for windows that look later.
const MAX_CHANGED: usize = 64;

/// How many operations have finished in this process: a window keeps the count it has seen and takes what finished
/// after it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct FinishSeq(u64);

/// The undo step of a finished operation, for the window that started it.
struct PendingUndo {
    window: WindowId,
    entry: UndoEntry,
    job: JobId,
}

/// An operation refused before it started, for the window whose status bar says so.
struct Refused {
    window: WindowId,
    refusal: Refusal,
}

/// A folder an operation changed, and the count of finished operations it ended as.
struct Changed {
    after: FinishSeq,
    folder: PathBuf,
}

#[derive(Default)]
pub(crate) struct Handover {
    undo: Vec<PendingUndo>,
    refused: Vec<Refused>,
    /// Moved items, for folder colors and tags to follow.
    moved: Vec<Move<PathBuf>>,
    /// Items deleted for good, for the office's projects to let go of.
    deleted: Vec<PathBuf>,
    /// Counted up whenever an operation finishes (search results check their hits then).
    finished: FinishSeq,
    /// Folders changed by finished operations (the newest few).
    changed: Vec<Changed>,
}

impl Handover {
    /// `task` has just finished with `undo`: its folders, moved items and undo entry are handed over.
    pub(super) fn record(&mut self, task: &Task, undo: Option<UndoEntry>) {
        self.finished.0 += 1;
        let after = self.finished;
        self.changed.extend(task.text().folders.iter().map(|folder| Changed { after, folder: folder.clone() }));
        if self.changed.len() > MAX_CHANGED {
            self.changed.drain(..self.changed.len() - MAX_CHANGED);
        }
        if let Some(ended) = task.ended() {
            self.moved.extend(ended.outcome.moved.iter().cloned());
            self.deleted.extend(ended.outcome.deleted.iter().cloned());
        }
        // An operation whose window closed (no origin) keeps no undo entry: no window would take it.
        if let Some(entry) = undo
            && let Some(origin) = task.origin()
        {
            self.undo.push(PendingUndo { window: *origin, entry, job: task.id() });
        }
    }

    /// Tells window `origin` in its status bar that an operation did not start.
    pub(super) fn refuse(&mut self, origin: &WindowId, refusal: Refusal) {
        self.refused.push(Refused { window: *origin, refusal });
    }

    /// Why operations `window` started were refused before they began.
    pub(crate) fn take_refused(&mut self, window: &WindowId) -> Vec<Refusal> {
        let (taken, kept) = std::mem::take(&mut self.refused).into_iter().partition(|r| r.window == *window);
        self.refused = kept;
        taken.into_iter().map(|r: Refused| r.refusal).collect()
    }

    pub(crate) fn has_refused_for(&self, window: &WindowId) -> bool {
        self.refused.iter().any(|r| r.window == *window)
    }

    /// Whether `window` has undo entries waiting ([`Handover::take_undo`]).
    pub(crate) fn has_undo_for(&self, window: &WindowId) -> bool {
        self.undo.iter().any(|u| u.window == *window)
    }

    /// Undo entries of operations started by `window`, with the operation's id.
    pub(crate) fn take_undo(&mut self, window: &WindowId) -> Vec<(UndoEntry, JobId)> {
        let (taken, kept) = std::mem::take(&mut self.undo).into_iter().partition(|u| u.window == *window);
        self.undo = kept;
        taken.into_iter().map(|u: PendingUndo| (u.entry, u.job)).collect()
    }

    /// How many operations have finished so far.
    pub(crate) fn finished(&self) -> FinishSeq {
        self.finished
    }

    /// The folders changed by operations that finished after `seen`.
    pub(crate) fn changed_since(&self, seen: FinishSeq) -> Vec<PathBuf> {
        self.changed.iter().filter(|c| c.after > seen).map(|c| c.folder.clone()).collect()
    }

    pub(crate) fn has_moved(&self) -> bool {
        !self.moved.is_empty()
    }

    /// The items deleted for good since the last call.
    pub(crate) fn take_deleted(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.deleted)
    }

    /// The moved items since the last call.
    pub(crate) fn take_moved(&mut self) -> Vec<Move<PathBuf>> {
        std::mem::take(&mut self.moved)
    }

    /// `window` closed: its undo entries and refused messages go with its undo stack.
    pub(super) fn window_closed(&mut self, window: &WindowId) {
        self.undo.retain(|u| u.window != *window);
        self.refused.retain(|r| r.window != *window);
    }
}

/// Why an operation did not start.
#[derive(Debug)]
pub(crate) enum Refusal {
    /// A path is neither on this computer nor on a server.
    NotHere,
    /// A folder (its name) was to be copied or moved into itself.
    IntoItself(String),
    /// The operation's thread could not start.
    NotStarted(std::io::Error),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::NotHere => f.write_str(t("common.not_on_this_computer")),
            Refusal::IntoItself(name) => f.write_str(&tf!("common.cannot_copied_moved_into", name)),
            Refusal::NotStarted(e) => f.write_str(&tf!("ops.cannot_start_operation", e)),
        }
    }
}

impl std::error::Error for Refusal {}
