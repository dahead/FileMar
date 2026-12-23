//! `StickyNote`: a quick note without a date, stuck on a pinboard.

use super::join::{self, Record};
use super::note::Note;
use super::project::ProjectId;
use super::spot::Spot;
use filemar_fs::path::PathCase;
use serde::{Deserialize, Serialize};

filemar_fs::uid_type!(
    /// A sticky note's id.
    pub StickyNoteId
);

/// The color of a sticky note's paper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StickyColor {
    #[default]
    Yellow,
    Pink,
    Green,
    Blue,
    Orange,
}

/// What hangs on the pinboard: the notes and tasks of a project, or those without one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Board {
    /// The one for what belongs to no project.
    General,
    /// A project's own.
    Project(ProjectId),
}

impl Board {
    /// The project whose own board it is.
    pub fn project(self) -> Option<ProjectId> {
        match self {
            Board::General => None,
            Board::Project(id) => Some(id),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StickyNote {
    pub(super) id: StickyNoteId,
    pub text: Note,
    pub color: StickyColor,
    pub(super) board: Board,
    pub(super) spot: Spot,
}

impl Record for StickyNote {
    type Key = StickyNoteId;

    fn key(&self, _: PathCase) -> StickyNoteId {
        self.id
    }

    fn joined(base: &Self, mine: &Self, theirs: &Self, _: PathCase) -> Self {
        StickyNote {
            id: mine.id,
            text: join::value(&base.text, &mine.text, &theirs.text),
            color: join::value(&base.color, &mine.color, &theirs.color),
            board: join::value(&base.board, &mine.board, &theirs.board),
            spot: join::value(&base.spot, &mine.spot, &theirs.spot),
        }
    }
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
