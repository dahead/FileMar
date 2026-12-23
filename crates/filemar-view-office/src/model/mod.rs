//! The office's domain, UI-free. The [`Office`] holds the [`Project`]s, the [`Task`]s (sheets of paper, in a project
//! or not) and the [`StickyNote`]s. A task is planned for a day or not ([`Schedule`]), on a day with a time, a
//! [`Reminder`] and a [`Recurrence`] if wanted. What the user works on is [`OnDesk`], and its notes and tasks hang on the
//! [`Board`]. A project has [`ProjectFile`]s and a [`TimeSheet`], and lies on the desk as [`DeskPaper`]s.
//! [`WorkingHours`] say which days and times are for work, with the public [`Holiday`]s. The calendar shows a
//! [`Spread`] of three months, on which the user chooses a [`Period`], and lists what the projects have then
//! ([`AgendaEntry`]). A [`Search`] finds projects, tasks and notes. [`Daylight`] is what the time of day looks like outside, in a
//! [`Season`].
//! The [`Pomodoro`] timer measures the time worked, and a [`Call`] is what
//! the clock radio calls the user for. A [`WaterGlass`] reminds of drinking, a [`CoffeeCup`] steams, and
//! what was thrown away lies in the [`WasteBasket`]. [`ChangedFiles`] are counted by project and day.
//! The [`Furnishing`]s are the things in the room, whose places are their [`Arrangement`]; the [`PictureFrames`] among
//! them are as many as the user wants.
//! A [`Survey`] of the user's folders leads to [`Suggestion`]s of projects and files.
//!
//! The office is kept in `projects.json`, which several filemar processes may write ([`Office::joined`]). [`History`]
//! takes changes back, and [`Office::follow`] keeps the projects' files where filemar moves them.

mod agenda;
mod basket;
mod calendar;
mod call;
mod changes;
mod clock;
mod coffee;
mod daylight;
mod desk_paper;
mod draught;
mod furnishing;
mod history;
mod holiday;
mod join;
mod note;
mod office;
mod on_desk;
mod picture_frame;
mod pomodoro;
mod project;
mod project_file;
mod recurrence;
mod reminder;
mod schedule;
mod search;
mod season;
mod spot;
mod status;
mod sticky_note;
mod stored;
mod suggestion;
mod survey;
mod task;
mod task_tally;
mod time_sheet;
mod title;
mod water;
mod words;
mod working_hours;

pub use agenda::AgendaEntry;
pub use basket::WasteBasket;
pub use calendar::{Paging, Period, Spread};
pub use call::Call;
pub use changes::{ChangedFiles, Places};
pub use clock::{ClockTime, NoClockTime, SlotError, TimeSlot};
pub use coffee::CoffeeCup;
pub use daylight::Daylight;
pub use desk_paper::{DeskPaper, DeskSpot, DeskSpots, DocumentKind, LaidBy, LyingPaper, PaperContents, PaperSize};
pub use draught::Draught;
pub use furnishing::{Arrangement, Base, Furnishing, Place};
pub use history::{ChangeId, Course, History, Renaming, Stepped};
pub use holiday::{Holiday, HolidayRegion};
pub use note::{Note, Notes};
pub use office::{Discarded, Due, MergeError, NoSuchProject, Office, Sheet};
pub use on_desk::OnDesk;
pub use picture_frame::{Frame, FrameCount, PictureFrames};
pub use pomodoro::{Pomodoro, Rhythm, Rounds, Stretch, TimerLength, Worked};
pub use project::{Project, ProjectId};
pub use project_file::{Presence, ProjectFile, ProjectFiles};
pub use recurrence::{MonthDay, NoMonthDay, Recurrence};
pub use reminder::Reminder;
pub use schedule::{Appointment, Schedule};
pub use search::Search;
pub use season::{Season, SeasonChoice};
pub use spot::Spot;
pub use status::Status;
pub use sticky_note::{Board, StickyColor, StickyNote, StickyNoteId};
pub use suggestion::{Aim, Find, Ground, Kinship, Reply, Subject, SuggestedItem, Suggestion};
pub use survey::{FolderSign, FoundFolder, Lookback, LooseFile, RootMark, SearchInterval, SearchPlaces, Survey};
pub use task::{Task, TaskId};
pub use task_tally::TaskTally;
pub use time_sheet::{Correction, TimeEntry, TimeEntryId, TimeSheet, WorkTime};
pub use title::Title;
pub use water::{DrinkReminder, WaterGlass};
pub use words::{Word, Words};
pub use working_hours::{WeekStart, WorkDay, WorkEnd, WorkingHours};
