//! The sheet of one day: the tasks without a time above, the others along the hours, and beside them the projects of the
//! day and what is due.

use super::{
    CalendarPage, CardForm, CardPlace, Contents, DayField, PAGE_SIZE, TimeAxis, Timing, WorkLine, Zone, due_names,
};
use crate::board::paper::{INK, LINE, RED, SOFT_INK, frame_color};
use crate::dates::long_day;
use crate::model::{ClockTime, ProjectId, Task, TimeSlot, WorkDay, WorkEnd};
use crate::print::{Ink, Passage, Side};
use filemar_fs::day::Day;
use filemar_i18n::{t, tf, tn};
use filemar_ui_base::color::hex;
use filemar_ui_base::geom::{Rect, V2, v2};
use gpui::Rgba;

/// The columns: the hours' names, the tasks, and the side with projects and due dates.
const LEFT: f32 = 0.1;
const SIDE: f32 = 1.4;
/// The rows: the head with the date, the tasks without a time, the hours.
const HEAD: f32 = 0.098;
const HOURS: f32 = 0.206;
const HOURS_TOP: f32 = 0.215;
const HOURS_BOTTOM: f32 = PAGE_SIZE.y - 0.02;
/// The hours shown at least, in minutes since midnight.
const SHOWN: (u16, u16) = (6 * HOUR, 20 * HOUR);
const HOUR: u16 = 60;
const MIDNIGHT: u16 = 24 * HOUR;
const MARGIN: f32 = 0.008;

pub(super) fn page(day: Day, contents: &Contents<'_>) -> CalendarPage {
    let mut laid = CalendarPage::blank(hex(0xFCF7EA));
    let tasks = contents.tasks_on(day);
    let slot = |task: &Task| task.schedule.appointment().and_then(|a| a.slot);
    let timed: Vec<(&Task, TimeSlot)> = tasks.iter().filter_map(|task| Some((*task, slot(task)?))).collect();
    let untimed: Vec<&Task> = tasks.iter().copied().filter(|task| slot(task).is_none()).collect();
    let work = contents.hours.on(day);
    let axis = axis(work, &timed);

    head(&mut laid, day, work, contents);
    hours(&mut laid, day, work, axis, contents);
    side(&mut laid, day, &tasks, contents);

    let width = ((SIDE - LEFT) / untimed.len().max(1) as f32).min(0.31);
    laid.cards.extend(untimed.iter().enumerate().map(|(index, task)| CardPlace {
        task: task.id(),
        area: Rect::from_min_size(v2(LEFT + MARGIN + index as f32 * width, 0.114), v2(width - 0.014, 0.084)),
        form: CardForm::Paper,
    }));
    hang_timed(&mut laid, timed, axis);
    let area = |top: f32, bottom: f32| Rect::from_min_max(v2(0.0, top), v2(SIDE, bottom));
    laid.fields.push(DayField { area: area(HEAD, HOURS), day, timing: Timing::Without });
    laid.fields.push(DayField { area: area(HOURS, PAGE_SIZE.y), day, timing: Timing::From(axis) });
    laid
}

/// The hours the page shows: those of work and all with a task, with an hour to spare.
fn axis(work: WorkDay, timed: &[(&Task, TimeSlot)]) -> TimeAxis {
    let (mut first, mut last) = SHOWN;
    if let WorkDay::Working(slot) = work {
        first = first.min(slot.start().minutes().saturating_sub(HOUR));
        last = last.max(slot.end_minutes() + HOUR);
    }
    for (_, slot) in timed {
        first = first.min(slot.start().minutes());
        last = last.max(slot.end_minutes());
    }
    let first = first / HOUR * HOUR;
    let last = last.next_multiple_of(HOUR).min(MIDNIGHT);
    TimeAxis { top: HOURS_TOP, first, last, scale: (HOURS_BOTTOM - HOURS_TOP) / f32::from(last - first) }
}

fn head(laid: &mut CalendarPage, day: Day, work: WorkDay, contents: &Contents<'_>) {
    let print = &mut laid.print;
    print.words(long_day(day), v2(0.03, 0.064), Side::Start, Ink::written(0.056, contents.day_color(day)), 0.85);
    let holiday = contents.hours.holiday(day);
    let about = match (work, holiday) {
        (WorkDay::Working(slot), _) => tf!("office.working_time", slot.start(), end_text(slot)),
        (WorkDay::Free, Some(holiday)) => t(holiday.label()).to_owned(),
        (WorkDay::Free, None) => t("office.free_day").to_owned(),
    };
    print.words(about, v2(SIDE - 0.01, 0.056), Side::End, Ink::strong(0.021, SOFT_INK), 0.5);
    for y in [HEAD, HOURS - 0.001] {
        print.line(v2(0.0, y), v2(SIDE, y), 0.002, LINE);
    }
    let changed = contents.changed.on(day);
    if changed > 0 {
        let text = tn!("office.files_changed", changed);
        print.words(text, v2(SIDE - 0.01, 0.086), Side::End, Ink::strong(0.018, SOFT_INK), 0.5);
    }
    let without_time = Passage {
        text: t("office.without_time").to_owned(),
        ink: Ink::strong(0.018, SOFT_INK),
        lines: 2,
        struck: false,
        gap: 0.0,
    };
    print.flow(Rect::from_min_max(v2(0.012, 0.13), v2(LEFT, HOURS)), vec![without_time]);
    if holiday.is_none() && contents.hours.is_work_weekday(day.weekday()) {
        let area = Rect::from_min_max(V2::default(), v2(SIDE, HEAD));
        laid.zones.push((area, Zone::SwitchDayOff(day)));
    }
}

/// The time a slot ends at, 24:00 for midnight.
fn end_text(slot: TimeSlot) -> String {
    ClockTime::from_minutes(slot.end_minutes()).map_or_else(|| "24:00".to_owned(), |end| end.to_string())
}

fn hours(laid: &mut CalendarPage, day: Day, work: WorkDay, axis: TimeAxis, contents: &Contents<'_>) {
    const HANDLE: Rgba = hex(0x8A6A3A);
    /// How close to a line it is taken.
    const REACH: f32 = 0.012;
    let print = &mut laid.print;
    let between = |top: f32, bottom: f32| Rect::from_min_max(v2(LEFT, top), v2(SIDE, bottom));
    match work {
        WorkDay::Free => print.hatch(between(HOURS, PAGE_SIZE.y)),
        WorkDay::Working(slot) => {
            print.hatch(between(HOURS, axis.y(slot.start().minutes())));
            print.hatch(between(axis.y(slot.end_minutes()), PAGE_SIZE.y));
        }
    }
    for minutes in (axis.first..=axis.last).step_by(HOUR.into()) {
        let y = axis.y(minutes);
        print.line(v2(LEFT - 0.01, y), v2(SIDE, y), 0.0012, hex(0xCBBFA9));
        if let Some(time) = ClockTime::from_minutes(minutes).filter(|_| minutes < axis.last) {
            print.words(time.to_string(), v2(0.026, y + 0.008), Side::Start, Ink::strong(0.021, SOFT_INK), LEFT);
        }
    }
    if let WorkDay::Working(slot) = work {
        for (end, minutes) in [WorkEnd::Start, WorkEnd::Stop].map(|end| (end, end.minutes(slot))) {
            let y = axis.y(minutes);
            print.line(v2(LEFT, y), v2(SIDE, y), 0.003, HANDLE);
            print.fill(Rect::from_min_size(v2(SIDE - 0.075, y - 0.008), v2(0.05, 0.016)), HANDLE);
            for groove in [-0.003, 0.003] {
                print.line(v2(SIDE - 0.063, y + groove), v2(SIDE - 0.037, y + groove), 0.0015, hex(0xFFFFFF));
            }
            let line = WorkLine { end, weekday: day.weekday(), axis };
            laid.work_lines.push((between(y - REACH, y + REACH), line));
        }
    }
    let now = contents.now.minutes();
    if day == contents.today && (axis.first..=axis.last).contains(&now) {
        let y = axis.y(now);
        print.line(v2(LEFT - 0.012, y), v2(SIDE, y), 0.003, RED);
        let ink = Ink::strong(0.018, RED);
        print.words(contents.now.to_string(), v2(SIDE - 0.09, y - 0.006), Side::End, ink, LEFT);
    }
}

/// Hangs the tasks with a time at their hours, those at the same time beside each other.
fn hang_timed(laid: &mut CalendarPage, timed: Vec<(&Task, TimeSlot)>, axis: TimeAxis) {
    /// The lowest a card gets, and the widest.
    const LOWEST: f32 = 0.043;
    const WIDEST: f32 = 0.85;
    let mut timed = timed;
    timed.sort_by_key(|(_, slot)| slot.start());
    // Each lane's end, in minutes since midnight.
    let mut lanes: Vec<u16> = Vec::new();
    let mut hung = Vec::new();
    for (task, slot) in timed {
        let shown_until = axis.y(slot.end_minutes()).max(axis.y(slot.start().minutes()) + LOWEST);
        let end = slot.end_minutes().max(axis.first + ((shown_until - axis.top) / axis.scale) as u16);
        let free = lanes.iter().position(|&end| end <= slot.start().minutes());
        let lane = free.unwrap_or(lanes.len());
        match free {
            Some(lane) => lanes[lane] = end,
            None => lanes.push(end),
        }
        hung.push((task.id(), slot, lane));
    }
    let width = (SIDE - LEFT) / lanes.len().max(1) as f32;
    laid.cards.extend(hung.into_iter().map(|(task, slot, lane)| {
        let at = v2(LEFT + MARGIN + lane as f32 * width, axis.y(slot.start().minutes()) + 0.002);
        let height = (f32::from(slot.minutes()) * axis.scale - 0.004).max(LOWEST);
        let area = Rect::from_min_size(at, v2(width.min(WIDEST) - 0.016, height));
        CardPlace { task, area, form: CardForm::Paper }
    }));
}

/// The right side: the projects of the day's tasks and what is due.
fn side(laid: &mut CalendarPage, day: Day, tasks: &[&Task], contents: &Contents<'_>) {
    const LEFT: f32 = SIDE + 0.03;
    const WIDTH: f32 = PAGE_SIZE.x - LEFT - 0.025;
    const HEADING: f32 = 0.038;
    const ROW: f32 = 0.032;
    let print = &mut laid.print;
    print.fill(Rect::from_min_max(v2(SIDE, 0.0), PAGE_SIZE), hex(0xEFE5CF));
    print.line(v2(SIDE, 0.0), v2(SIDE, PAGE_SIZE.y), 0.002, LINE);
    let mut y = 0.06;
    let mut projects: Vec<ProjectId> = Vec::new();
    for project in tasks.iter().filter_map(|task| task.project()) {
        if !projects.contains(&project) {
            projects.push(project);
        }
    }
    print.words(t("office.day_projects"), v2(LEFT, y), Side::Start, Ink::written(0.037, INK), WIDTH);
    y += HEADING;
    if projects.is_empty() {
        print.words(t("office.no_projects"), v2(LEFT, y), Side::Start, Ink::printed(0.021, SOFT_INK), WIDTH);
        y += ROW;
    }
    for project in projects.into_iter().filter_map(|id| contents.office.project(id)) {
        let color = frame_color(&project.tags, contents.tags);
        print.fill(Rect::from_min_size(v2(LEFT, y - 0.016), v2(0.015, 0.015)), color);
        let ink = Ink::strong(0.021, INK);
        print.words(project.name.to_string(), v2(LEFT + 0.025, y), Side::Start, ink, WIDTH - 0.025);
        let row = Rect::from_min_size(v2(LEFT, y - ROW * 0.75), v2(WIDTH, ROW));
        laid.zones.push((row, Zone::ShowProject(project.id())));
        y += ROW;
    }
    y += ROW;
    print.words(t("office.due"), v2(LEFT, y), Side::Start, Ink::written(0.037, INK), WIDTH);
    y += HEADING;
    let due = due_names(contents, day);
    if due.is_empty() {
        print.words(t("office.nothing_due"), v2(LEFT, y), Side::Start, Ink::printed(0.021, SOFT_INK), WIDTH);
    }
    for name in due {
        print.words(name, v2(LEFT, y), Side::Start, Ink::strong(0.021, RED), WIDTH);
        y += ROW;
    }
}
