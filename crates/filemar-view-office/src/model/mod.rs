//! The office's domain, UI-free. The [`Office`] holds the [`Project`]s, the [`Task`]s (sheets of paper, in a project
//! or not) and the [`StickyNote`]s. A task hangs loose on the cork or on a day of the calendar ([`Schedule`]), there
//! with a time, a [`Reminder`] and a [`Recurrence`] if wanted. A project has [`ProjectFile`]s and a [`TimeSheet`].
//! [`WorkingHours`] say which days and times are for work.

mod clock;
mod note;
mod office;
mod project;
mod project_file;
mod recurrence;
mod reminder;
mod schedule;
mod spot;
mod status;
mod sticky_note;
mod task;
mod time_sheet;
mod title;
mod working_hours;

pub use clock::{ClockTime, SlotError, TimeSlot};
pub use note::{Note, Notes};
pub use office::{Discarded, Due, NoSuchProject, Office, Sheet};
pub use project::{Project, ProjectId};
pub use project_file::{Presence, ProjectFile, ProjectFiles};
pub use recurrence::{MonthDay, Recurrence};
pub use reminder::Reminder;
pub use schedule::{Appointment, Schedule};
pub use spot::Spot;
pub use status::Status;
pub use sticky_note::{Board, StickyColor, StickyNote, StickyNoteId};
pub use task::{Task, TaskId};
pub use time_sheet::{Correction, TimeEntry, TimeEntryId, TimeSheet, WorkTime};
pub use title::Title;
pub use working_hours::{WorkDay, WorkingHours};
