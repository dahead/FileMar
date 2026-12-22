//! `TimeSheet`: the time worked on a project, one [`TimeEntry`] per stretch of work.

use super::join::{self, Record};
use super::pomodoro::Worked;
use filemar_fs::day::Day;
use filemar_fs::path::PathCase;
use std::num::NonZeroU32;
use std::time::Duration;

filemar_fs::uid_type!(
    /// A time entry's id.
    pub TimeEntryId
);

/// Time worked on one day in whole seconds: more than none, at most 24 hours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WorkTime(NonZeroU32);

impl WorkTime {
    const MAX: Duration = Duration::from_secs(24 * 60 * 60);

    /// The time `worked`, cut to whole seconds and to 24 hours; `None` below one second.
    pub fn new(worked: Duration) -> Option<WorkTime> {
        NonZeroU32::new(worked.min(Self::MAX).as_secs() as u32).map(WorkTime)
    }

    pub fn duration(self) -> Duration {
        Duration::from_secs(self.0.get().into())
    }
}

/// A step the user corrects an entry by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Correction {
    More,
    Less,
}

impl Correction {
    const STEP: Duration = Duration::from_secs(15 * 60);

    /// `worked` corrected by one step; `None` when nothing is left.
    fn apply(self, worked: WorkTime) -> Option<WorkTime> {
        WorkTime::new(match self {
            Correction::More => worked.duration() + Self::STEP,
            Correction::Less => worked.duration().saturating_sub(Self::STEP),
        })
    }
}

/// Time worked on a day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeEntry {
    pub(super) id: TimeEntryId,
    pub(super) day: Day,
    pub(super) worked: WorkTime,
}

impl Record for TimeEntry {
    type Key = TimeEntryId;

    fn key(&self, _: PathCase) -> TimeEntryId {
        self.id
    }

    fn joined(base: &Self, mine: &Self, theirs: &Self, _: PathCase) -> Self {
        TimeEntry {
            id: mine.id,
            day: join::value(&base.day, &mine.day, &theirs.day),
            worked: join::value(&base.worked, &mine.worked, &theirs.worked),
        }
    }
}

impl TimeEntry {
    pub fn new(day: Day, worked: WorkTime) -> TimeEntry {
        TimeEntry { id: TimeEntryId::new(), day, worked }
    }

    pub fn id(&self) -> TimeEntryId {
        self.id
    }

    pub fn day(&self) -> Day {
        self.day
    }

    pub fn worked(&self) -> WorkTime {
        self.worked
    }
}

/// The entries of a project, in the order they were made.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TimeSheet(Vec<TimeEntry>);

impl TimeSheet {
    /// The three versions of a sheet joined, entry by entry.
    pub(super) fn joined(base: &TimeSheet, mine: &TimeSheet, theirs: &TimeSheet, case: PathCase) -> TimeSheet {
        TimeSheet(join::records(&base.0, &mine.0, &theirs.0, case))
    }

    pub fn iter(&self) -> std::slice::Iter<'_, TimeEntry> {
        self.0.iter()
    }

    pub fn add(&mut self, entry: TimeEntry) {
        self.0.push(entry);
    }

    /// Adds what the timer measured to the entry of its stretch of work, or makes that entry.
    pub(super) fn write_down(&mut self, worked: Worked) {
        match self.0.iter_mut().find(|e| e.id == worked.entry) {
            Some(entry) => {
                entry.worked = WorkTime::new(entry.worked.duration() + worked.time).unwrap_or(entry.worked);
            }
            None => {
                let entry = WorkTime::new(worked.time);
                self.0.extend(entry.map(|time| TimeEntry { id: worked.entry, day: worked.day, worked: time }));
            }
        }
    }

    /// Adds the entries of `others` at the end.
    pub(super) fn append(&mut self, others: TimeSheet) {
        self.0.extend(others.0);
    }

    /// Corrects an entry by one step; one with no time left goes. Returns whether the sheet holds the entry.
    pub fn correct(&mut self, id: TimeEntryId, correction: Correction) -> bool {
        let Some(position) = self.0.iter().position(|e| e.id == id) else { return false };
        match correction.apply(self.0[position].worked) {
            Some(worked) => self.0[position].worked = worked,
            None => {
                self.0.remove(position);
            }
        }
        true
    }

    /// The time worked altogether.
    pub fn total(&self) -> Duration {
        self.0.iter().map(|e| e.worked.duration()).sum()
    }

    /// The time worked on `day`.
    pub fn total_on(&self, day: Day) -> Duration {
        self.0.iter().filter(|e| e.day == day).map(|e| e.worked.duration()).sum()
    }
}
