//! `Status`: how far a task or project is.

use super::calendar::Paging;
use filemar_fs::day::Day;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// The user gave it no status.
    #[default]
    None,
    Planned,
    InProgress,
    /// Someone else has to act.
    Waiting,
    /// Put aside by the user, until a day if they named one.
    Paused {
        until: Option<Day>,
    },
    Done,
}

impl Status {
    /// One of each, in the order a project's board shows them.
    pub const ALL: [Status; 6] = [
        Status::None,
        Status::Planned,
        Status::InProgress,
        Status::Waiting,
        Status::Paused { until: None },
        Status::Done,
    ];

    /// The status whose column is beside this one's on a project's board.
    pub fn neighbor(self, paging: Paging) -> Option<Status> {
        let at = Status::ALL.iter().position(|status| status.is_like(self))?;
        let to = match paging {
            Paging::Back => at.checked_sub(1)?,
            Paging::On => at + 1,
        };
        Status::ALL.get(to).copied()
    }

    /// Whether both say the same, whatever day a pause ends on.
    pub fn is_like(self, other: Status) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }

    pub fn is_done(self) -> bool {
        self == Status::Done
    }

    /// Whether it is put aside: its sheet is pale and no time runs for it.
    pub fn is_paused(self) -> bool {
        matches!(self, Status::Paused { .. })
    }

    /// The day it reports back on, if it was put aside until one.
    pub fn paused_until(self) -> Option<Day> {
        match self {
            Status::Paused { until } => until,
            Status::None | Status::Planned | Status::InProgress | Status::Waiting | Status::Done => None,
        }
    }
}
