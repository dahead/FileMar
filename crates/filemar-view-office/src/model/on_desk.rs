//! `OnDesk`: what the user works on, as they chose it last.

use super::office::Office;
use super::project::ProjectId;
use super::sticky_note::Board;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnDesk {
    /// The user chose nothing yet.
    #[default]
    Unchosen,
    /// What belongs to no project.
    General,
    Project(ProjectId),
}

impl OnDesk {
    /// The board that hangs for it. Without a choice, or when the project is gone, that is the project that comes first.
    pub fn board(self, office: &Office) -> Board {
        let first = || office.projects_by_rank().first().map_or(Board::General, |project| Board::Project(project.id()));
        match self {
            OnDesk::General => Board::General,
            OnDesk::Project(id) if office.project(id).is_some() => Board::Project(id),
            OnDesk::Project(_) | OnDesk::Unchosen => first(),
        }
    }
}

impl From<Board> for OnDesk {
    fn from(board: Board) -> OnDesk {
        match board {
            Board::General => OnDesk::General,
            Board::Project(id) => OnDesk::Project(id),
        }
    }
}
