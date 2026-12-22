//! The office's domain, UI-free. The [`Office`] holds the [`Project`]s, the [`Task`]s (sheets of paper, in a project
//! or not) and the [`StickyNote`]s. A task hangs loose on the cork, on a day of the calendar or only on its project's
//! board ([`Schedule`]), on a day with a time, a [`Reminder`] and a [`Recurrence`] if wanted. A project has [`ProjectFile`]s and a [`TimeSheet`].
//! [`WorkingHours`] say which days and times are for work, with the public [`Holiday`]s. The calendar shows the tasks on
//! a [`Page`] of one of its [`CalendarSheet`]s, and a [`Search`] finds them. [`Daylight`] is what the time of day looks like outside.
//! The [`Pomodoro`] timer measures the time worked, and a [`Call`] is what
//! the clock radio calls the user for. A [`WaterGlass`] reminds of drinking, a [`CoffeeCup`] steams, and
//! what was thrown away lies in the [`WasteBasket`]. [`ChangedFiles`] are counted by day.
//! The [`Furnishing`]s are the things in the room, whose places are their [`Arrangement`].
//! A [`Survey`] of the user's folders leads to [`Suggestion`]s of projects and files.
//!
//! The office is kept in `projects.json`, which several filemar processes may write ([`Office::joined`]). [`History`]
//! takes changes back, and [`Office::follow`] keeps the projects' files where filemar moves them.

mod basket;
mod calendar;
mod call;
mod changes;
mod clock;
mod coffee;
mod daylight;
mod furnishing;
mod history;
mod holiday;
mod join;
mod note;
mod office;
mod pomodoro;
mod project;
mod project_file;
mod recurrence;
mod reminder;
mod schedule;
mod search;
mod spot;
mod status;
mod sticky_note;
mod stored;
mod suggestion;
mod survey;
mod task;
mod time_sheet;
mod title;
mod water;
mod words;
mod working_hours;

pub use basket::WasteBasket;
pub use calendar::{CalendarSheet, FreeDays, Page, Paging, Step};
pub use call::Call;
pub use changes::{ChangedFiles, Places};
pub use clock::{ClockTime, NoClockTime, SlotError, TimeSlot};
pub use coffee::CoffeeCup;
pub use daylight::Daylight;
pub use furnishing::{Arrangement, Base, Furnishing, Place};
pub use history::{ChangeId, Course, History, Renaming, Stepped};
pub use holiday::{Holiday, HolidayRegion};
pub use note::{Note, Notes};
pub use office::{Discarded, Due, MergeError, NoSuchProject, Office, Sheet};
pub use pomodoro::{Pomodoro, Purpose, Rhythm, Rounds, Stretch, TimerLength, Worked};
pub use project::{Project, ProjectId};
pub use project_file::{Presence, ProjectFile, ProjectFiles};
pub use recurrence::{MonthDay, NoMonthDay, Recurrence};
pub use reminder::Reminder;
pub use schedule::{Appointment, Schedule};
pub use search::Search;
pub use spot::Spot;
pub use status::Status;
pub use sticky_note::{Board, StickyColor, StickyNote, StickyNoteId};
pub use suggestion::{Aim, Find, Ground, Kinship, Reply, Subject, SuggestedItem, Suggestion};
pub use survey::{FolderSign, FoundFolder, LooseFile, RootMark, SearchInterval, SearchPlaces, Survey};
pub use task::{Task, TaskId};
pub use time_sheet::{Correction, TimeEntry, TimeEntryId, TimeSheet, WorkTime};
pub use title::Title;
pub use water::{DrinkReminder, WaterGlass};
pub use words::{Word, Words};
pub use working_hours::{WeekStart, WorkDay, WorkEnd, WorkingHours};
