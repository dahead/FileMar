//! Where on the board a task's card is let go or a new one is made ([`Hook`]), and what that says about the task.

use crate::model::{Office, ProjectId, Schedule, Status, TaskId, WorkingHours};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Hook {
    /// On a day of the calendar or loose beside it.
    Schedule(Schedule),
    /// In a column of a project's board.
    Column(ProjectId, Status),
    /// On the name plate of a project.
    Plate(ProjectId),
}

impl Hook {
    /// Hangs a blank sheet here.
    pub(super) fn new_task(self, office: &mut Office) -> Option<TaskId> {
        match self {
            Hook::Schedule(schedule) => Some(office.add_task(schedule)),
            Hook::Column(project, status) => office.add_project_task(project, status).ok(),
            Hook::Plate(project) => office.add_project_task(project, Status::None).ok(),
        }
    }

    /// Hangs `task` here.
    pub(super) fn hang(self, office: &mut Office, task: TaskId, hours: &WorkingHours) {
        match self {
            Hook::Schedule(schedule) => {
                if let Some(task) = office.task_mut(task) {
                    task.schedule = schedule;
                }
            }
            Hook::Column(_, status) => {
                // Back in its own column nothing changes, not even the day a pause ends on.
                if office.task(task).is_some_and(|task| !task.status().is_like(status)) {
                    office.set_task_status(task, status, hours);
                }
            }
            // A project that is gone meanwhile takes no task.
            Hook::Plate(project) => _ = office.assign(task, Some(project)),
        }
    }
}
