//! `Project`: a piece of work with files, notes and the time spent on it. Its tasks name it, not the other way round.

use super::desk_paper::DeskSpots;
use super::join::{self, Record};
use super::note::Notes;
use super::project_file::ProjectFiles;
use super::status::Status;
use super::time_sheet::TimeSheet;
use super::title::Title;
use filemar_core::tags::{ItemTags, TagChange};
use filemar_fs::day::Day;
use filemar_fs::path::{ItemPath, PathCase};
use filemar_fs::tags::TagId;
use filemar_fs::transfer::Move;

filemar_fs::uid_type!(
    /// A project's id.
    pub ProjectId
);

#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub(super) id: ProjectId,
    pub name: Title,
    pub tags: ItemTags,
    pub status: Status,
    pub notes: Notes,
    /// The day it has to be done by.
    pub due: Option<Day>,
    pub favorite: bool,
    pub files: ProjectFiles,
    pub times: TimeSheet,
    /// Where its papers lie on the desk.
    pub desk: DeskSpots,
}

impl Record for Project {
    type Key = ProjectId;

    fn key(&self, _: PathCase) -> ProjectId {
        self.id
    }

    fn joined(base: &Self, mine: &Self, theirs: &Self, case: PathCase) -> Self {
        Project {
            id: mine.id,
            name: join::value(&base.name, &mine.name, &theirs.name),
            tags: join::value(&base.tags, &mine.tags, &theirs.tags),
            status: join::value(&base.status, &mine.status, &theirs.status),
            notes: join::value(&base.notes, &mine.notes, &theirs.notes),
            due: join::value(&base.due, &mine.due, &theirs.due),
            favorite: join::value(&base.favorite, &mine.favorite, &theirs.favorite),
            files: ProjectFiles::joined(&base.files, &mine.files, &theirs.files, case),
            times: TimeSheet::joined(&base.times, &mine.times, &theirs.times, case),
            desk: DeskSpots::joined(&base.desk, &mine.desk, &theirs.desk, case),
        }
    }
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
            desk: DeskSpots::default(),
        }
    }

    pub fn id(&self) -> ProjectId {
        self.id
    }

    /// Points its files and their papers to where `moves` moved them.
    pub(super) fn follow(&mut self, moves: &[Move<ItemPath>], case: PathCase) {
        self.files.follow(moves, case);
        self.desk.follow(moves, case);
    }

    /// Takes over all that belongs to `other`: its tags, notes, files and times, and its due date where this one has
    /// none. Name and status stay.
    pub(super) fn absorb(&mut self, other: Project, case: PathCase) {
        for tag in other.tags.names() {
            self.tags = self.tags.changed(&TagChange::Add(TagId::from(tag.clone())));
        }
        self.notes.append(other.notes);
        self.due = self.due.or(other.due);
        self.favorite |= other.favorite;
        self.files.append(other.files, case);
        self.times.append(other.times);
    }

    /// Whether it still has to be done and there are only a few days left, or none.
    pub fn is_due_soon(&self, today: Day) -> bool {
        const DAYS: i32 = 7;
        self.due.is_some_and(|due| due <= today.plus(DAYS)) && !self.status.is_done()
    }

    /// Whether it still has to be done by `day`.
    pub fn is_due_on(&self, day: Day) -> bool {
        self.due == Some(day) && !self.status.is_done()
    }
}
