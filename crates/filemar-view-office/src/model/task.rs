//! `Task`: something to do, written on a sheet of paper.

use super::join::{self, Record};
use super::note::Notes;
use super::project::ProjectId;
use super::schedule::Schedule;
use super::status::Status;
use super::title::Title;
use super::working_hours::WorkingHours;
use filemar_core::tags::ItemTags;
use filemar_fs::day::Day;
use filemar_fs::path::PathCase;
use filemar_fs::time::Timestamp;

filemar_fs::uid_type!(
    /// A task's id.
    pub TaskId
);

#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub(super) id: TaskId,
    /// `None` until the user wrote one.
    pub title: Option<Title>,
    pub notes: Notes,
    /// The colors of its pins, the first one also its frame's.
    pub tags: ItemTags,
    pub schedule: Schedule,
    /// The day it has to be done by, whatever day it is planned for.
    pub due: Option<Day>,
    pub(super) status: Status,
    pub(super) project: Option<ProjectId>,
}

impl Record for Task {
    type Key = TaskId;

    fn key(&self, _: PathCase) -> TaskId {
        self.id
    }

    fn joined(base: &Self, mine: &Self, theirs: &Self, _: PathCase) -> Self {
        Task {
            id: mine.id,
            title: join::value(&base.title, &mine.title, &theirs.title),
            notes: join::value(&base.notes, &mine.notes, &theirs.notes),
            tags: join::value(&base.tags, &mine.tags, &theirs.tags),
            schedule: join::value(&base.schedule, &mine.schedule, &theirs.schedule),
            due: join::value(&base.due, &mine.due, &theirs.due),
            status: join::value(&base.status, &mine.status, &theirs.status),
            project: join::value(&base.project, &mine.project, &theirs.project),
        }
    }
}

impl Task {
    /// A blank sheet hung up at `schedule`.
    pub(super) fn new(schedule: Schedule) -> Task {
        Task {
            id: TaskId::new(),
            title: None,
            notes: Notes::default(),
            tags: ItemTags::default(),
            schedule,
            due: None,
            status: Status::None,
            project: None,
        }
    }

    pub fn id(&self) -> TaskId {
        self.id
    }

    pub fn status(&self) -> Status {
        self.status
    }

    pub fn project(&self) -> Option<ProjectId> {
        self.project
    }

    /// Whether nothing is written on the sheet.
    pub fn is_blank(&self) -> bool {
        self.title.is_none() && self.notes.is_empty()
    }

    /// Whether it still has to be done by `day`.
    pub fn is_due_on(&self, day: Day) -> bool {
        self.due == Some(day) && !self.status.is_done()
    }

    /// When the user is reminded of it, if they want to be and it still has to be done.
    pub fn reminds_at(&self, hours: &WorkingHours) -> Option<Timestamp> {
        self.schedule.appointment().filter(|_| !self.status.is_done())?.reminds_at(hours)
    }

    /// Only the office moves a task to a project, as it knows which there are. One without a project hangs somewhere
    /// on the calendar's board.
    pub(super) fn set_project(&mut self, project: Option<ProjectId>) {
        self.project = project;
        if project.is_none() {
            self.schedule = self.schedule.without_project();
        }
    }

    /// Gives the task a status. A recurring one that gets done stops recurring and hands that on to the task
    /// returned: the same again, planned for the next time and due as many days later.
    pub(super) fn set_status(&mut self, status: Status, hours: &WorkingHours) -> Option<Task> {
        self.status = status;
        let Schedule::Planned(done) = &mut self.schedule else { return None };
        let next = done.next(hours).filter(|_| status.is_done())?;
        done.recurrence = None;
        let later = next.day().days_since(done.day());
        Some(Task {
            id: TaskId::new(),
            schedule: Schedule::Planned(next),
            due: self.due.map(|due| due.plus(later)),
            status: Status::Planned,
            ..self.clone()
        })
    }
}
