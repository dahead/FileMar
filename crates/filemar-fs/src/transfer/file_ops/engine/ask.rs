//! Asking about a conflict: the handler decides (the user, or a preset), a decision "for all" answers the rest of
//! the operation, no decision cancels it.

use crate::control::Control;
use crate::transfer::file_ops::conflict::{Conflict, ConflictHandler, Resolution};
use crate::transfer::file_ops::progress::{Phase, Progress};

pub(super) struct ConflictAsk<'a> {
    handler: &'a dyn ConflictHandler,
    /// Decision chosen with "for all".
    for_all: Option<Resolution>,
}

impl<'a> ConflictAsk<'a> {
    pub(super) fn new(handler: &'a dyn ConflictHandler) -> Self {
        ConflictAsk { handler, for_all: None }
    }

    /// The resolution of `conflict`; `None` cancels the operation (`control`).
    pub(super) fn decide(&mut self, conflict: &Conflict, control: &Control, progress: &Progress) -> Option<Resolution> {
        if let Some(r) = self.for_all {
            return Some(r);
        }
        progress.set_phase(Phase::Conflict);
        let decision = self.handler.resolve(conflict);
        progress.set_phase(Phase::Running);
        // Cancelled while the conflict waited: an answer that came anyway is not carried out.
        if control.is_cancelled() {
            return None;
        }
        match decision {
            Some(d) => {
                if d.for_all {
                    self.for_all = Some(d.resolution);
                }
                Some(d.resolution)
            }
            None => {
                control.cancel();
                None
            }
        }
    }
}
