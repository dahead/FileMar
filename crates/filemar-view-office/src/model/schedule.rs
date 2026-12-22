//! `Schedule`: where a task hangs, loose on the cork, on a day or only on its project's board; `Appointment`: that day with all that needs one.

use super::clock::TimeSlot;
use super::recurrence::Recurrence;
use super::reminder::Reminder;
use super::spot::Spot;
use super::working_hours::WorkingHours;
use filemar_fs::day::Day;
use filemar_fs::time::Timestamp;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Schedule {
    /// Without a day, loose on the cork beside the calendar.
    Loose(Spot),
    /// Without a day, only on the board of its project. A task without a project never has this.
    OnProject,
    /// On a day of the calendar.
    Planned(Appointment),
}

impl Schedule {
    pub fn appointment(self) -> Option<Appointment> {
        match self {
            Schedule::Loose(_) | Schedule::OnProject => None,
            Schedule::Planned(appointment) => Some(appointment),
        }
    }

    /// Where the task hangs loose on the cork.
    pub fn spot(self) -> Option<Spot> {
        match self {
            Schedule::Loose(spot) => Some(spot),
            Schedule::OnProject | Schedule::Planned(_) => None,
        }
    }

    /// The schedule of a task that left its project: one that hung only there comes loose on the cork.
    #[must_use]
    pub(super) fn without_project(self) -> Schedule {
        match self {
            Schedule::OnProject => Schedule::Loose(Spot::BESIDE_CALENDAR),
            Schedule::Loose(_) | Schedule::Planned(_) => self,
        }
    }

    /// The day the task is planned for.
    pub fn day(self) -> Option<Day> {
        self.appointment().map(Appointment::day)
    }

    /// The schedule after the sheet was hung on `day`: a planned task keeps its time, reminder and recurrence.
    #[must_use]
    pub fn moved_to(self, day: Day) -> Schedule {
        Schedule::Planned(match self {
            Schedule::Loose(_) | Schedule::OnProject => Appointment::new(day),
            Schedule::Planned(appointment) => appointment.moved_to(day),
        })
    }
}

/// The day a task is planned for, with a time, a reminder and a recurrence if wanted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Appointment {
    day: Day,
    /// When on the day; `None`: at any time of it.
    pub slot: Option<TimeSlot>,
    pub reminder: Option<Reminder>,
    pub recurrence: Option<Recurrence>,
}

impl Appointment {
    /// `day` without a time, reminder or recurrence.
    pub fn new(day: Day) -> Appointment {
        Appointment { day, slot: None, reminder: None, recurrence: None }
    }

    pub fn day(self) -> Day {
        self.day
    }

    #[must_use]
    pub fn moved_to(self, day: Day) -> Appointment {
        Appointment { day, recurrence: self.recurrence.map(|r| r.moved_to(day)), ..self }
    }

    /// When the user is reminded, if they want to be; without a time on the day the reminder counts from the start of
    /// their day.
    pub fn reminds_at(self, hours: &WorkingHours) -> Option<Timestamp> {
        let start = self.slot.map_or_else(|| hours.start_of(self.day), TimeSlot::start);
        self.reminder?.time(self.day, start)
    }

    /// The appointment that comes after this one, if it recurs.
    pub(super) fn next(self, hours: &WorkingHours) -> Option<Appointment> {
        Some(Appointment { day: self.recurrence?.next(self.day, hours), ..self })
    }
}
