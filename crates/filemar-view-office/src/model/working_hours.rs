//! `WorkingHours`: on which days and at what times the user works.

use super::clock::{ClockTime, TimeSlot};
use super::holiday::{Holiday, HolidayRegion};
use chrono::Weekday;
use filemar_fs::day::{Day, DayRange, WEEKDAYS};
use filemar_i18n::{Choice, tr_mark};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// What a weekday is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkDay {
    Free,
    /// The time the user works.
    Working(TimeSlot),
}

impl WorkDay {
    /// A day of work as most have it.
    pub fn usual() -> WorkDay {
        WorkDay::Working(TimeSlot::between_hours(8, 17))
    }
}

/// An end of the working time of a day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkEnd {
    Start,
    Stop,
}

impl WorkEnd {
    /// When it is on a day worked in `slot`, in minutes since midnight.
    pub fn minutes(self, slot: TimeSlot) -> u16 {
        match self {
            WorkEnd::Start => slot.start().minutes(),
            WorkEnd::Stop => slot.end_minutes(),
        }
    }
}

/// The user's working week, the day it starts on, the public holidays they keep and single days off.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "StoredHours", into = "StoredHours")]
pub struct WorkingHours {
    /// Monday first.
    week: [WorkDay; WEEKDAYS as usize],
    first_day: Weekday,
    /// `None` until the user chose one: the one of the program's language then.
    region: Option<HolidayRegion>,
    days_off: BTreeSet<Day>,
}

/// The days a week starts on somewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeekStart {
    Monday,
    Saturday,
    Sunday,
}

impl Choice for WeekStart {
    const ALL: &'static [WeekStart] = &[WeekStart::Monday, WeekStart::Saturday, WeekStart::Sunday];

    fn label(self) -> &'static str {
        match self {
            WeekStart::Monday => tr_mark!("office.monday"),
            WeekStart::Saturday => tr_mark!("office.saturday"),
            WeekStart::Sunday => tr_mark!("office.sunday"),
        }
    }
}

impl WeekStart {
    fn weekday(self) -> Weekday {
        match self {
            WeekStart::Monday => Weekday::Mon,
            WeekStart::Saturday => Weekday::Sat,
            WeekStart::Sunday => Weekday::Sun,
        }
    }
}

/// Working hours as a file holds them.
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct StoredHours {
    /// The weekdays the user works on by their English short name, with the time.
    week: BTreeMap<String, TimeSlot>,
    first_day: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    region: Option<HolidayRegion>,
    days_off: BTreeSet<Day>,
}

impl Default for StoredHours {
    fn default() -> StoredHours {
        WorkingHours::default().into()
    }
}

impl From<WorkingHours> for StoredHours {
    fn from(hours: WorkingHours) -> StoredHours {
        let week = WorkingHours::WEEK.into_iter().filter_map(|day| match hours.weekday(day) {
            WorkDay::Free => None,
            WorkDay::Working(slot) => Some((day.to_string(), slot)),
        });
        StoredHours {
            week: week.collect(),
            first_day: hours.first_day.to_string(),
            region: hours.region,
            days_off: hours.days_off,
        }
    }
}

impl From<StoredHours> for WorkingHours {
    fn from(stored: StoredHours) -> WorkingHours {
        let day =
            |day: Weekday| stored.week.get(&day.to_string()).map_or(WorkDay::Free, |&slot| WorkDay::Working(slot));
        WorkingHours {
            week: WorkingHours::WEEK.map(day),
            first_day: stored.first_day.parse().unwrap_or(Weekday::Mon),
            region: stored.region,
            days_off: stored.days_off,
        }
    }
}

impl Default for WorkingHours {
    /// Monday to Friday, shorter on Friday; the week starts on Monday.
    fn default() -> Self {
        const LONG: WorkDay = WorkDay::Working(TimeSlot::between_hours(8, 17));
        const SHORT: WorkDay = WorkDay::Working(TimeSlot::between_hours(8, 14));
        WorkingHours {
            week: [LONG, LONG, LONG, LONG, SHORT, WorkDay::Free, WorkDay::Free],
            first_day: Weekday::Mon,
            region: None,
            days_off: BTreeSet::new(),
        }
    }
}

impl WorkingHours {
    /// The weekdays, Monday first.
    pub const WEEK: [Weekday; WEEKDAYS as usize] =
        [Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu, Weekday::Fri, Weekday::Sat, Weekday::Sun];

    /// When a day without working time starts, for what needs a time on it.
    const FREE_DAY_START: ClockTime = ClockTime::full_hour(9);

    /// The shortest working time of a day, in minutes.
    const SHORTEST: u16 = 30;

    pub fn weekday(&self, weekday: Weekday) -> WorkDay {
        self.week[weekday.num_days_from_monday() as usize]
    }

    pub fn set_weekday(&mut self, weekday: Weekday, day: WorkDay) {
        self.week[weekday.num_days_from_monday() as usize] = day;
    }

    /// Makes a weekday one of work or a free one. A day of work that stays one keeps its times.
    pub fn set_works(&mut self, weekday: Weekday, works: bool) {
        match (works, self.weekday(weekday)) {
            (true, WorkDay::Free) => self.set_weekday(weekday, WorkDay::usual()),
            (true, WorkDay::Working(_)) => {}
            (false, _) => self.set_weekday(weekday, WorkDay::Free),
        }
    }

    /// Moves an end of a weekday's working time to `minutes` since midnight, unless too little time would be left.
    pub fn move_end(&mut self, weekday: Weekday, end: WorkEnd, minutes: u16) {
        let WorkDay::Working(slot) = self.weekday(weekday) else { return };
        let moved = match end {
            WorkEnd::Start => ClockTime::from_minutes(minutes).and_then(|start| slot.beginning_at(start)),
            WorkEnd::Stop => slot.ending_at(minutes),
        };
        if let Some(slot) = moved.filter(|slot| slot.minutes() >= Self::SHORTEST) {
            self.set_weekday(weekday, WorkDay::Working(slot));
        }
    }

    /// The times (minutes since midnight) an end of a weekday's working time can be moved to in the settings, the one it
    /// has among them; none for a free day.
    pub fn ends_to_choose(&self, weekday: Weekday, end: WorkEnd) -> Vec<u16> {
        const STEP: usize = 30;
        let WorkDay::Working(slot) = self.weekday(weekday) else { return Vec::new() };
        let range = match end {
            WorkEnd::Start => 0..=slot.end_minutes() - Self::SHORTEST.min(slot.minutes()),
            WorkEnd::Stop => slot.start().minutes() + Self::SHORTEST.min(slot.minutes())..=ClockTime::DAY_END,
        };
        let full = (0..=ClockTime::DAY_END).step_by(STEP).filter(|minutes| range.contains(minutes));
        let times: BTreeSet<u16> = full.chain([end.minutes(slot)]).collect();
        times.into_iter().collect()
    }

    /// Whether the user works on any weekday at all.
    pub fn has_work_weekday(&self) -> bool {
        Self::WEEK.into_iter().any(|weekday| self.is_work_weekday(weekday))
    }

    /// Whether the user works on this weekday.
    pub fn is_work_weekday(&self, weekday: Weekday) -> bool {
        matches!(self.weekday(weekday), WorkDay::Working(_))
    }

    /// Whose public holidays are kept.
    pub fn region(&self) -> HolidayRegion {
        const GERMAN: &str = "de";
        self.region.unwrap_or(match filemar_i18n::language().code() {
            GERMAN => HolidayRegion::Germany,
            _ => HolidayRegion::Nowhere,
        })
    }

    pub fn set_region(&mut self, region: HolidayRegion) {
        self.region = Some(region);
    }

    /// The public holiday `day` is.
    pub fn holiday(&self, day: Day) -> Option<Holiday> {
        self.region().holiday(day)
    }

    /// The day the week starts on.
    pub fn first_day(&self) -> Weekday {
        self.first_day
    }

    /// The weekdays in the order the user's week has them.
    pub fn week_of_weekdays(&self) -> impl Iterator<Item = Weekday> + use<> {
        std::iter::successors(Some(self.first_day), |day| Some(day.succ())).take(WEEKDAYS as usize)
    }

    /// The same as a choice of the settings; a file may name another day, which counts as Monday there.
    pub fn week_start(&self) -> WeekStart {
        WeekStart::ALL.iter().copied().find(|start| start.weekday() == self.first_day).unwrap_or(WeekStart::Monday)
    }

    pub fn set_week_start(&mut self, start: WeekStart) {
        self.first_day = start.weekday();
    }

    /// The week holding `day`.
    pub fn week_of(&self, day: Day) -> DayRange {
        day.week(self.first_day)
    }

    /// The single days off, the earliest first.
    pub fn days_off(&self) -> impl Iterator<Item = Day> {
        self.days_off.iter().copied()
    }

    /// Takes `day` off; returns whether it was not off already.
    pub fn take_off(&mut self, day: Day) -> bool {
        self.days_off.insert(day)
    }

    /// Makes `day` what its weekday is again; returns whether it was off.
    pub fn work_again(&mut self, day: Day) -> bool {
        self.days_off.remove(&day)
    }

    /// Takes `day` off, or makes it what its weekday is again if it was off.
    pub fn switch_day_off(&mut self, day: Day) {
        if !self.work_again(day) {
            self.take_off(day);
        }
    }

    /// Whether the user took `day` off.
    pub fn is_day_off(&self, day: Day) -> bool {
        self.days_off.contains(&day)
    }

    /// What `day` is: free when it is a day off or a public holiday, else what its weekday is.
    pub fn on(&self, day: Day) -> WorkDay {
        if self.is_day_off(day) || self.holiday(day).is_some() { WorkDay::Free } else { self.weekday(day.weekday()) }
    }

    /// Whether the user works on `day`.
    pub fn works_on(&self, day: Day) -> bool {
        matches!(self.on(day), WorkDay::Working(_))
    }

    /// When `day` starts for the user: with their work, on a free day at 9:00.
    pub fn start_of(&self, day: Day) -> ClockTime {
        match self.on(day) {
            WorkDay::Free => Self::FREE_DAY_START,
            WorkDay::Working(slot) => slot.start(),
        }
    }

    /// The next day after `day` the user works on; the very next day where a whole year has none.
    pub fn next_work_day(&self, day: Day) -> Day {
        const YEAR: i32 = 366;
        (1..=YEAR).map(|days| day.plus(days)).find(|&next| self.works_on(next)).unwrap_or(day.plus(1))
    }
}
