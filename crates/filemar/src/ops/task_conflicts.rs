//! An operation's conflicts the user decides: the requests its worker sends, the one waiting for a decision, and the
//! optional comparison of both files' contents on a worker.

use super::poll::Wake;
use filemar_fs::compare::{ByteVerdict, compare_bytes};
use filemar_fs::control::Control;
use filemar_fs::transfer::{Conflict, ConflictRequest, Decision, Resolution};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

pub(crate) struct TaskConflicts {
    /// Conflicts the user decides (`None`: the operation's policy answers them).
    requests: Option<Receiver<ConflictRequest>>,
    pending: Option<PendingConflict>,
}

/// A conflict waiting for the user's decision.
pub(crate) struct PendingConflict {
    conflict: Conflict,
    reply: Sender<Decision>,
    /// "Apply to all remaining conflicts" check box.
    for_all: bool,
    compare: Compare,
}

/// Content comparison of two files with the same size.
pub(crate) enum Compare {
    None,
    Running(Control, Receiver<ByteVerdict>),
    Done(ByteVerdict),
    /// The comparison's worker ended without an answer.
    Lost,
}

impl TaskConflicts {
    pub(super) fn new(requests: Option<Receiver<ConflictRequest>>) -> Self {
        TaskConflicts { requests, pending: None }
    }

    /// The conflict waiting for a decision.
    pub(crate) fn pending(&self) -> Option<&PendingConflict> {
        self.pending.as_ref()
    }

    pub(super) fn pending_mut(&mut self) -> Option<&mut PendingConflict> {
        self.pending.as_mut()
    }

    /// Takes a pending comparison's result, or else a new conflict; true when a new conflict arrived.
    pub(super) fn poll(&mut self) -> bool {
        if let Some(c) = &mut self.pending {
            c.poll_compare();
            return false;
        }
        let Some(requests) = &self.requests else { return false };
        match requests.try_recv() {
            Ok(request) => {
                self.pending = Some(PendingConflict {
                    conflict: request.conflict,
                    reply: request.reply,
                    for_all: false,
                    compare: Compare::None,
                });
                true
            }
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => false,
        }
    }

    /// Answers the pending conflict.
    pub(super) fn decide(&mut self, resolution: Resolution) {
        if let Some(c) = self.pending.take() {
            c.cancel_compare();
            let _ = c.reply.send(Decision { resolution, for_all: c.for_all });
        }
    }

    /// The operation is cancelled: drops the pending conflict unanswered, and with the requests every conflict
    /// sent but not taken yet; their dropped reply channels cancel the operation, and none is shown any more.
    pub(super) fn close(&mut self) {
        if let Some(c) = self.pending.take() {
            c.cancel_compare();
        }
        self.requests = None;
    }

    /// The operation ended: nothing waits any more.
    pub(super) fn clear(&mut self) {
        self.pending = None;
    }

    pub(super) fn is_comparing(&self) -> bool {
        self.pending.as_ref().is_some_and(|c| matches!(c.compare, Compare::Running(..)))
    }
}

impl PendingConflict {
    pub(crate) fn conflict(&self) -> &Conflict {
        &self.conflict
    }

    pub(crate) fn for_all(&self) -> bool {
        self.for_all
    }

    pub(super) fn toggle_for_all(&mut self) {
        self.for_all = !self.for_all;
    }

    pub(crate) fn compare(&self) -> &Compare {
        &self.compare
    }

    /// Starts comparing the contents of both files on a worker (on this computer only).
    pub(super) fn start_compare(&mut self, wake: &Wake) {
        if !self.conflict.contents_comparable() || !matches!(self.compare, Compare::None) {
            return;
        }
        let control = Control::new();
        let (tx, rx) = channel();
        let (a, b, c, wake) =
            (self.conflict.source.clone(), self.conflict.target.clone(), control.clone(), wake.clone());
        let spawned = filemar_ui_base::worker::start("compare", move || {
            let _ = tx.send(compare_bytes(&a, &b, &c));
            let _ = wake.unbounded_send(());
        });
        self.compare = match spawned {
            Ok(_) => Compare::Running(control, rx),
            Err(e) => Compare::Done(ByteVerdict::Unreadable(e.into())),
        };
    }

    fn poll_compare(&mut self) {
        if let Compare::Running(_, rx) = &self.compare {
            match rx.try_recv() {
                Ok(result) => self.compare = Compare::Done(result),
                Err(TryRecvError::Disconnected) => self.compare = Compare::Lost,
                Err(TryRecvError::Empty) => {}
            }
        }
    }

    fn cancel_compare(&self) {
        if let Compare::Running(control, _) = &self.compare {
            control.cancel();
        }
    }
}
