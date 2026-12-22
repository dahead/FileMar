//! `StickyNote`: a quick note without a date, stuck on a pinboard.

use super::note::Note;
use super::project::ProjectId;
use super::spot::Spot;

filemar_fs::uid_type!(
    /// A sticky note's id.
    pub StickyNoteId
);

/// The color of a sticky note's paper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StickyColor {
    #[default]
    Yellow,
    Pink,
    Green,
    Blue,
    Orange,
}

/// The pinboard a sticky note hangs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Board {
    /// The one with the calendar.
    Calendar,
    /// A project's own.
    Project(ProjectId),
}

#[derive(Clone, Debug, PartialEq)]
pub struct StickyNote {
    id: StickyNoteId,
    pub text: Note,
    pub color: StickyColor,
    board: Board,
    spot: Spot,
}

impl StickyNote {
    pub(super) fn new(text: Note, color: StickyColor, board: Board, spot: Spot) -> StickyNote {
        StickyNote { id: StickyNoteId::new(), text, color, board, spot }
    }

    pub fn id(&self) -> StickyNoteId {
        self.id
    }

    pub fn board(&self) -> Board {
        self.board
    }

    pub fn spot(&self) -> Spot {
        self.spot
    }

    /// Only the office changes the board, as it knows which there are.
    pub(super) fn set_board(&mut self, board: Board) {
        self.board = board;
    }

    /// Only the office moves a note, as it also keeps which one lies on top.
    pub(super) fn set_spot(&mut self, spot: Spot) {
        self.spot = spot;
    }
}
