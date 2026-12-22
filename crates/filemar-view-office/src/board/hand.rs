//! What the user holds in their hand while the mouse button is down ([`Hand`]).

use super::page::WorkLine;
use crate::model::{ProjectId, StickyNoteId, TaskId};
use filemar_audio::sound::Sound;
use filemar_fs::tags::TagId;
use filemar_ui_base::geom::V2;

/// Where the user holds a thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HandPlace {
    Board,
    /// Under the desk, before the waste basket.
    Basket,
}

impl HandPlace {
    /// How far (meters) in front of the wall that is.
    pub(super) fn height(self) -> f32 {
        match self {
            HandPlace::Board => 0.09,
            HandPlace::Basket => 0.75,
        }
    }
}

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

impl Held {
    /// What is heard when it is taken.
    pub(super) fn taken_sound(&self) -> Option<Sound> {
        match self {
            Held::Task { .. } | Held::StickyNote(_) | Held::NewStickyNote | Held::Plate { .. } => Some(Sound::Paper),
            Held::Pin(_) => Some(Sound::Pin),
            Held::DateFrame | Held::WorkLine(_) => None,
        }
    }

    /// What is heard when it is let go on the board.
    pub(super) fn let_go_sound(&self) -> Option<Sound> {
        match self {
            Held::Task { .. } | Held::Pin(_) => Some(Sound::Pin),
            Held::StickyNote(_) | Held::NewStickyNote | Held::Plate { .. } | Held::DateFrame => Some(Sound::Paper),
            Held::WorkLine(_) => None,
        }
    }
}

/// A held thing and where it is.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Hand {
    pub(super) held: Held,
    /// Where the thing is held, from its upper left corner.
    pub(super) grip: V2,
    /// Where the pointer is on the board.
    pub(super) at: V2,
    pub(super) place: HandPlace,
    /// The same in front of it, where the held thing is seen under the pointer.
    pub(super) before: V2,
    /// How far (radians) a held paper leans behind its movement.
    pub(super) tilt: f32,
}

impl Hand {
    /// Moves on to `at` on the board, seen at `before` in `place`.
    pub(super) fn moved(&mut self, at: V2, before: V2, place: HandPlace) {
        /// The lean per meter of movement, the most of it, and how much of the last one stays.
        const LEAN: f32 = 2.4;
        const MOST: f32 = 0.22;
        const STAYS: f32 = 0.8;
        // On the way to another place the paper does not swing.
        let lean = if place == self.place { (before.x - self.before.x) * LEAN } else { 0.0 };
        self.place = place;
        self.tilt = (self.tilt * STAYS - lean).clamp(-MOST, MOST);
        self.at = at;
        self.before = before;
    }

    /// Where the upper left corner of the held thing comes when it is let go.
    pub(super) fn corner(&self) -> V2 {
        self.at - self.grip
    }
}
