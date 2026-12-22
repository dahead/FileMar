//! `Project`: a piece of work with files, notes and the time spent on it. Its tasks name it, not the other way round.

use super::note::Notes;
use super::project_file::ProjectFiles;
use super::status::Status;
use super::time_sheet::TimeSheet;
use super::title::Title;
use filemar_core::tags::ItemTags;
use filemar_fs::day::Day;

filemar_fs::uid_type!(
    /// A project's id.
    pub ProjectId
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    id: ProjectId,
    pub name: Title,
    pub tags: ItemTags,
    pub status: Status,
    pub notes: Notes,
    /// The day it has to be done by.
    pub due: Option<Day>,
    pub favorite: bool,
    pub files: ProjectFiles,
    pub times: TimeSheet,
}

impl Project {
    pub(super) fn new(name: Title) -> Project {
        Project {
            id: ProjectId::new(),
            name,
            tags: ItemTags::default(),
            status: Status::None,
            notes: Notes::default(),
            due: None,
            favorite: false,
            files: ProjectFiles::default(),
            times: TimeSheet::default(),
        }
    }

    pub fn id(&self) -> ProjectId {
        self.id
    }

    /// Whether it still has to be done by `day`.
    pub fn is_due_on(&self, day: Day) -> bool {
        self.due == Some(day) && !self.status.is_done()
    }
}
