//! What the user holds in their hand while the mouse button is down ([`Hand`]).

use super::page::WorkLine;
use crate::model::{ProjectId, StickyNoteId, TaskId};
use filemar_fs::tags::TagId;
use filemar_ui_base::geom::V2;

/// How far in front of the wall a held thing is.
pub(super) const HAND: f32 = 0.09;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Held {
    /// The card of a task, in the size it hung in.
    Task {
        task: TaskId,
        size: V2,
    },
    StickyNote(StickyNoteId),
    /// One just taken from the stack on the desk.
    NewStickyNote,
    /// The name plate of a project, in its size.
    Plate {
        project: ProjectId,
        size: V2,
    },
    /// A pin just taken from the supply.
    Pin(TagId),
    /// The red frame around the shown day.
    DateFrame,
    /// An end of the working time.
    WorkLine(WorkLine),
}

/// A held thing and where it is.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Hand {
    pub(super) held: Held,
    /// Where the thing is held, from its upper left corner.
    pub(super) grip: V2,
    /// Where the pointer is on the board.
    pub(super) at: V2,
    /// The same in front of it, where the held thing is seen under the pointer.
    pub(super) before: V2,
    /// How far (radians) a held paper leans behind its movement.
    pub(super) tilt: f32,
}

impl Hand {
    /// Moves on to `at` on the board, seen at `before` in front of it.
    pub(super) fn moved(&mut self, at: V2, before: V2) {
        /// The lean per meter of movement, the most of it, and how much of the last one stays.
        const LEAN: f32 = 2.4;
        const MOST: f32 = 0.22;
        const STAYS: f32 = 0.8;
        let lean = (before.x - self.before.x) * LEAN;
        self.tilt = (self.tilt * STAYS - lean).clamp(-MOST, MOST);
        self.at = at;
        self.before = before;
    }

    /// Where the upper left corner of the held thing comes when it is let go.
    pub(super) fn corner(&self) -> V2 {
        self.at - self.grip
    }
}
