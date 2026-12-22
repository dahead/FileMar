//! The sheets of the calendar as they hang on the board ([`CalendarPage`]): what is printed on them, where the tasks'
//! cards hang, which day a place belongs to and what a click there does. [`weeks`], [`day`] and [`months`] each lay out
//! theirs. Places are in meters from the page's upper left corner.

mod day;
mod months;
mod plates;
mod weeks;

use super::paper::{INK, PAPER, RED};
use crate::model::{
    Appointment, CalendarSheet, ClockTime, FreeDays, Office, Page, Paging, ProjectId, Search, Task, TaskId, TimeSlot,
    WorkDay, WorkingHours,
};
use crate::print::Print;
use chrono::Weekday;
use filemar_core::tags::TagList;
use filemar_fs::day::Day;
use filemar_ui_base::color::{hex, hex_alpha};
use filemar_ui_base::geom::{Rect, V2, v2};

/// The size of a page.
pub(super) const PAGE_SIZE: V2 = v2(1.9, 1.1);

/// What a page is laid out from.
pub(super) struct Contents<'a> {
    pub(super) office: &'a Office,
    pub(super) hours: &'a WorkingHours,
    pub(super) free_days: FreeDays,
    pub(super) tags: &'a TagList,
    pub(super) search: &'a Search,
    pub(super) today: Day,
    pub(super) now: ClockTime,
    /// The task the user holds in their hand: its card hangs nowhere.
    pub(super) held: Option<TaskId>,
}

impl Contents<'_> {
    /// The tasks whose cards hang on `day`.
    fn tasks_on(&self, day: Day) -> Vec<&Task> {
        self.office.tasks_on(day).into_iter().filter(|task| Some(task.id()) != self.held).collect()
    }

    /// The ink of a day's number: red for today and public holidays.
    fn day_color(&self, day: Day) -> gpui::Rgba {
        if day == self.today || self.hours.holiday(day).is_some() { RED } else { INK }
    }
}

/// A place for a task's card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CardPlace {
    pub(super) task: TaskId,
    pub(super) area: Rect,
    pub(super) form: CardForm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CardForm {
    /// A sheet of paper of its own, held by pins.
    Paper,
    /// So small that it is printed on the page.
    Printed,
}

/// The hours of a day from top to bottom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TimeAxis {
    /// Where the time `first` (minutes since midnight) stands.
    top: f32,
    first: u16,
    last: u16,
    /// Meters per minute.
    scale: f32,
}

impl TimeAxis {
    /// Times are picked in steps of this many minutes.
    const STEP: u16 = 15;

    fn y(self, minutes: u16) -> f32 {
        self.top + (f32::from(minutes) - f32::from(self.first)) * self.scale
    }

    /// The minutes since midnight at the height `y`.
    pub(super) fn minutes_at(self, y: f32) -> u16 {
        let step = f32::from(Self::STEP);
        let minutes = f32::from(self.first) + (y - self.top) / self.scale;
        ((minutes / step).round() * step).clamp(f32::from(self.first), f32::from(self.last)) as u16
    }

    fn time_at(self, y: f32) -> Option<ClockTime> {
        ClockTime::from_minutes(self.minutes_at(y).min(self.last - Self::STEP))
    }
}

/// What the place a task is hung at says about its time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Timing {
    /// Nothing: it keeps its time.
    Kept,
    /// It has none.
    Without,
    /// It starts at the time its upper edge hangs at.
    From(TimeAxis),
}

/// A part of the page that belongs to a day.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct DayField {
    pub(super) area: Rect,
    pub(super) day: Day,
    pub(super) timing: Timing,
}

impl DayField {
    /// The length of a task that gets a time and had none, in minutes.
    const USUAL_LENGTH: u16 = 60;

    /// The appointment a task gets that is hung here with its upper edge at `top`.
    pub(super) fn appointment(self, before: Option<Appointment>, top: f32) -> Appointment {
        let mut appointment = before.map_or(Appointment::new(self.day), |a| a.moved_to(self.day));
        match self.timing {
            Timing::Kept => {}
            Timing::Without => appointment.slot = None,
            Timing::From(axis) => {
                appointment.slot = axis.time_at(top).and_then(|start| match appointment.slot {
                    Some(slot) => Some(slot.starting_at(start)),
                    None => TimeSlot::new(start, Self::USUAL_LENGTH).ok(),
                });
            }
        }
        appointment
    }
}

/// An end of the working time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WorkEnd {
    Start,
    Stop,
}

/// The line on a day's page that marks an end of the working time, which the user can move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct WorkLine {
    pub(super) end: WorkEnd,
    pub(super) weekday: Weekday,
    pub(super) axis: TimeAxis,
}

/// A work line moved to another time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WorkLineMove {
    pub(super) line: WorkLine,
    /// The time since midnight.
    pub(super) minutes: u16,
}

impl WorkLineMove {
    /// The shortest time of work, in minutes.
    const SHORTEST: u16 = 30;

    /// Changes the working time of the weekday, unless none would be left.
    pub(crate) fn apply(self, hours: &mut WorkingHours) {
        let WorkLine { end, weekday, .. } = self.line;
        let WorkDay::Working(slot) = hours.weekday(weekday) else { return };
        let moved = match end {
            WorkEnd::Start => ClockTime::from_minutes(self.minutes).and_then(|start| slot.beginning_at(start)),
            WorkEnd::Stop => slot.ending_at(self.minutes),
        };
        if let Some(slot) = moved.filter(|slot| slot.minutes() >= Self::SHORTEST) {
            hours.set_weekday(weekday, WorkDay::Working(slot));
        }
    }
}

/// What a click on a place of the page does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Zone {
    Show(Page),
    Turn(Paging),
    SwitchFreeDays,
    /// Takes the day off, or makes it a day of work again.
    SwitchDayOff(Day),
    ShowProject(ProjectId),
    NewProject,
}

/// A sheet of the calendar, laid out.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct CalendarPage {
    pub(super) print: Print,
    pub(super) cards: Vec<CardPlace>,
    fields: Vec<DayField>,
    zones: Vec<(Rect, Zone)>,
    work_lines: Vec<(Rect, WorkLine)>,
    /// The projects' name plates.
    plates: Vec<(Rect, ProjectId)>,
    /// Where the red frame marks the shown day.
    pub(super) date_frame: Option<Rect>,
}

impl CalendarPage {
    pub(super) fn of(page: Page, contents: &Contents<'_>) -> CalendarPage {
        let mut laid = match page.sheet {
            CalendarSheet::Day => day::page(page.at, contents),
            CalendarSheet::Weeks => weeks::page(page, contents),
            CalendarSheet::Months => months::page(page, months::Form::Large, contents),
            CalendarSheet::Year => months::page(page, months::Form::Small, contents),
        };
        laid.fold_corners();
        laid
    }

    fn blank(paper: gpui::Rgba) -> CalendarPage {
        let mut page = CalendarPage::default();
        page.print.fill(Rect::from_min_size(V2::default(), PAGE_SIZE), paper);
        page
    }

    /// The lower corners are folded up: a click on them turns the page.
    fn fold_corners(&mut self) {
        const FOLD: f32 = 0.055;
        let bottom = PAGE_SIZE.y;
        for (x, inward, paging) in [(0.0, FOLD, Paging::Back), (PAGE_SIZE.x, -FOLD, Paging::On)] {
            let (up, side) = (v2(x, bottom - FOLD), v2(x + inward, bottom));
            self.print.shape(vec![up, side, v2(x, bottom)], hex(0xB98D5A));
            self.print.shape(vec![up, side, v2(x + inward * 0.92, bottom - FOLD * 0.92)], hex(0xFFFDF5));
            self.print.line(up, side, 0.0025, hex_alpha(0x000000, 0.19));
            let zone = Rect::from_two_pos(v2(x, bottom - FOLD), v2(x + inward, bottom));
            // Before what else lies there.
            self.zones.insert(0, (zone, Zone::Turn(paging)));
        }
    }

    pub(super) fn field_at(&self, at: V2) -> Option<DayField> {
        self.fields.iter().copied().find(|field| field.area.contains(at))
    }

    pub(super) fn zone_at(&self, at: V2) -> Option<Zone> {
        self.zones.iter().find(|(area, _)| area.contains(at)).map(|&(_, zone)| zone)
    }

    pub(super) fn plate_at(&self, at: V2) -> Option<(Rect, ProjectId)> {
        self.plates.iter().copied().find(|(area, _)| area.contains(at))
    }

    pub(super) fn work_line_at(&self, at: V2) -> Option<WorkLine> {
        self.work_lines.iter().find(|(area, _)| area.contains(at)).map(|&(_, line)| line)
    }
}

/// A red ring drawn by hand around `area`: today.
fn ring(print: &mut Print, area: Rect) {
    const WIDTH: f32 = 0.0035;
    /// How far the hand strays.
    const STRAY: f32 = 0.004;
    let (l, t, r, b) = (area.left(), area.top(), area.right(), area.bottom());
    let middle = area.center();
    let points = vec![
        v2(l + STRAY, middle.y),
        v2(l, t + STRAY),
        v2(middle.x, t - STRAY / 2.0),
        v2(r - STRAY, t + STRAY / 2.0),
        v2(r + STRAY / 2.0, middle.y),
        v2(r - STRAY / 2.0, b - STRAY / 2.0),
        v2(middle.x, b + STRAY / 2.0),
        v2(l + STRAY / 2.0, b - STRAY),
        v2(l + STRAY, middle.y - STRAY),
    ];
    print.stroke(points, WIDTH, RED);
}

/// A small red flag with its foot at `foot`: something is due.
fn flag(print: &mut Print, foot: V2, height: f32) {
    print.line(foot, foot + v2(0.0, -height), height * 0.13, RED);
    let cloth = vec![foot + v2(0.0, -height), foot + v2(height * 0.75, -height * 0.72), foot + v2(0.0, -height * 0.42)];
    print.shape(cloth, RED);
}

/// What is due on `day`, by name.
fn due_names(contents: &Contents<'_>, day: Day) -> Vec<String> {
    let names = contents.office.due_on(day).map(|due| match due {
        crate::model::Due::Project(project) => project.name.to_string(),
        crate::model::Due::Task(task) => task.title.as_ref().map(ToString::to_string).unwrap_or_default(),
    });
    names.collect()
}

/// The page's own paper, for the sheets that have no other.
const PLAIN: gpui::Rgba = PAPER;
