//! What the office tells the user by itself ([`Call`]): a reminder, something put aside that comes back on its day, a
//! timer that rang.

use super::office::Office;
use super::pomodoro::Stretch;
use super::project::ProjectId;
use super::task::TaskId;
use super::working_hours::WorkingHours;
use super::{Status, Task};
use filemar_fs::day::Day;
use filemar_fs::time::Timestamp;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    /// The user wanted to be reminded of the task.
    Reminder(TaskId),
    /// The day has come until which the task was put aside.
    TaskIsBack(TaskId),
    ProjectIsBack(ProjectId),
    /// The timer rang at the end of this stretch.
    Rang(Stretch),
    /// The timer has waited for long: does the user still work?
    StillWorking,
}

impl Call {
    /// Whether it is about the timer, so that using that answers it.
    pub fn is_from_timer(self) -> bool {
        match self {
            Call::Rang(_) | Call::StillWorking => true,
            Call::Reminder(_) | Call::TaskIsBack(_) | Call::ProjectIsBack(_) => false,
        }
    }

    /// Whether it still says something: what it is about is there and not done.
    pub fn is_open(self, office: &Office) -> bool {
        match self {
            Call::Reminder(task) => office.task(task).is_some_and(|task| !task.status().is_done()),
            Call::TaskIsBack(task) => office.task(task).is_some_and(|task| task.status().is_paused()),
            Call::ProjectIsBack(project) => office.project(project).is_some_and(|p| p.status.is_paused()),
            Call::Rang(_) | Call::StillWorking => true,
        }
    }
}

/// When something with `status` comes back to the user: at the start of the day it was put aside until.
fn back_at(status: Status, hours: &WorkingHours) -> Option<Timestamp> {
    let day: Day = status.paused_until()?;
    hours.start_of(day).on(day)
}

impl Office {
    /// What calls the user after `after` up to `until`.
    pub fn calls_between(&self, after: Timestamp, until: Timestamp, hours: &WorkingHours) -> Vec<Call> {
        let is_now = |at: Option<Timestamp>| at.is_some_and(|at| after < at && at <= until);
        let reminds = |task: &&Task| is_now(task.reminds_at(hours));
        let reminders = self.tasks().filter(reminds).map(|task| Call::Reminder(task.id()));
        let tasks = self.tasks().filter(|task| is_now(back_at(task.status(), hours)));
        let projects = self.projects().filter(|project| is_now(back_at(project.status, hours)));
        reminders
            .chain(tasks.map(|task| Call::TaskIsBack(task.id())))
            .chain(projects.map(|project| Call::ProjectIsBack(project.id())))
            .collect()
    }

    /// What called while filemar did not run and still matters `now`: reminders of tasks that did not start yet.
    pub fn missed_calls(&self, now: Timestamp, hours: &WorkingHours) -> Vec<Call> {
        let missed = |task: &&Task| {
            let starts = task.schedule.appointment().and_then(|appointment| appointment.starts_at(hours));
            task.reminds_at(hours).is_some_and(|at| at <= now) && starts.is_some_and(|at| at > now)
        };
        self.tasks().filter(missed).map(|task| Call::Reminder(task.id())).collect()
    }
}
