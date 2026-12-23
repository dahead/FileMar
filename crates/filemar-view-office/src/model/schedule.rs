//! `Schedule`: whether a task is planned for a day; `Appointment`: that day with all that needs one.

use super::clock::{ClockTime, TimeSlot};
use super::recurrence::Recurrence;
use super::reminder::Reminder;
use super::working_hours::WorkingHours;
use filemar_fs::day::Day;
use filemar_fs::time::Timestamp;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Schedule {
    /// Without a day.
    Undated,
    /// On a day of the calendar.
    Planned(Appointment),
}

impl Schedule {
    pub fn appointment(self) -> Option<Appointment> {
        match self {
            Schedule::Undated => None,
            Schedule::Planned(appointment) => Some(appointment),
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
            Schedule::Undated => Appointment::new(day),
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

    /// The time it starts at; one without a time on the day starts with the user's day.
    fn start(self, hours: &WorkingHours) -> ClockTime {
        self.slot.map_or_else(|| hours.start_of(self.day), TimeSlot::start)
    }

    /// `None` where the time zone cannot place it.
    pub fn starts_at(self, hours: &WorkingHours) -> Option<Timestamp> {
        self.start(hours).on(self.day)
    }

    /// When the user is reminded, if they want to be.
    pub fn reminds_at(self, hours: &WorkingHours) -> Option<Timestamp> {
        self.reminder?.time(self.day, self.start(hours))
    }

    /// The appointment that comes after this one, if it recurs.
    pub(super) fn next(self, hours: &WorkingHours) -> Option<Appointment> {
        Some(Appointment { day: self.recurrence?.next(self.day, hours), ..self })
    }
}
