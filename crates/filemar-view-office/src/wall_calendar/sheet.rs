//! The calendar's sheet, laid out ([`CalendarSheet`]): what is printed on it and what a click on each place does. Places
//! are in meters from its upper left corner.

use super::{CalendarUse, Look};
use crate::badge::Badge;
use crate::board::paper::{INK, RED, SOFT_INK, WHITE, star};
use crate::dates::{day_of_month, long_day, month_and_year, month_name, short_day, week_number, weekday_short};
use crate::model::{AgendaEntry, Board, Office, Period, Project};
use crate::print::{Ink, Print, Side, arc};
use chrono::Weekday;
use filemar_core::tags::TagList;
use filemar_fs::day::{Day, DayRange, WEEKDAYS};
use filemar_i18n::{t, tf, tn};
use filemar_ui_base::color::{RgbaExt as _, hex};
use filemar_ui_base::geom::{Rect, V2, v2};
use gpui::Rgba;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// The size of the calendar.
pub(super) const SIZE: V2 = v2(0.6, 1.2);

/// The left and right edge of what is printed.
const LEFT: f32 = 0.018;
const RIGHT: f32 = SIZE.x - LEFT;
/// Where the rows of the projects begin, and the months below them.
const ROWS_TOP: f32 = 0.066;
const MONTHS_TOP: f32 = 0.296;

const RULE: Rgba = hex(0xC4C4CA);
const OTHER_MONTH: Rgba = hex(0xECECEF);
const PALE: Rgba = hex(0x77777F);
const BLUE: Rgba = hex(0x1565D8);
const PALE_BLUE: Rgba = hex(0xDBE9FF);

pub(super) struct Contents<'a> {
    pub(super) look: &'a Look,
    pub(super) office: &'a Office,
}

#[derive(Clone, Debug, Default)]
pub(super) struct CalendarSheet {
    pub(super) print: Print,
    uses: Vec<(Rect, CalendarUse)>,
    /// How many projects are listed, and how many of them are to be seen.
    pub(super) rows: usize,
    pub(super) rows_shown: usize,
}

/// A line of the list.
struct Row {
    board: Board,
    badge: Badge,
    says: String,
}

impl Row {
    fn of_project(project: &Project, says: String, tags: &TagList) -> Row {
        Row { board: Board::Project(project.id()), badge: Badge::of(Some(project), tags), says }
    }

    fn general(says: String, tags: &TagList) -> Row {
        Row { board: Board::General, badge: Badge::of(None, tags), says }
    }

    fn of_entry(entry: &AgendaEntry<'_>, tags: &TagList) -> Row {
        let changed = (entry.changed > 0).then(|| tn!("office.files_changed", entry.changed));
        let tasks = entry.tasks.iter().map(|task| {
            task.title.as_ref().map_or_else(|| t("office.new_task").to_owned(), |title| title.as_str().to_owned())
        });
        let due = entry.is_due.then(|| t("office.is_due").to_owned());
        let says = changed.into_iter().chain(tasks).chain(due).collect::<Vec<_>>().join(", ");
        match entry.project {
            Some(project) => Row::of_project(project, says, tags),
            None => Row::general(says, tags),
        }
    }
}

impl Contents<'_> {
    /// What is listed: what the search finds, or what has something on the chosen days, what has no date, and in any case
    /// what the user works on.
    fn rows(&self) -> Vec<Row> {
        let Look { search, tags, .. } = self.look;
        if search.is_on() {
            let found = self.office.projects_by_rank().into_iter().filter(|project| search.finds_project(project));
            return found.map(|project| Row::of_project(project, String::new(), tags)).collect();
        }
        let agenda = self.office.agenda(self.look.chosen.days(&self.look.hours), &self.look.changed);
        let mut rows: Vec<Row> = agenda.iter().map(|entry| Row::of_entry(entry, tags)).collect();
        for project in self.office.undated_projects() {
            if !rows.iter().any(|row| row.board == Board::Project(project.id())) {
                rows.push(Row::of_project(project, t("office.undated").to_owned(), tags));
            }
        }
        if self.office.is_board_used(Board::General) && !rows.iter().any(|row| row.board == Board::General) {
            rows.push(Row::general(String::new(), tags));
        }
        let board = self.look.board;
        if !rows.iter().any(|row| row.board == board) {
            let project = board.project().and_then(|id| self.office.project(id));
            rows.insert(
                0,
                Row { board, badge: Badge::of(project, tags), says: t("office.current_project").to_owned() },
            );
        }
        rows
    }

    /// Whether anything belongs to the chosen days.
    fn has_agenda(&self) -> bool {
        !self.office.agenda(self.look.chosen.days(&self.look.hours), &self.look.changed).is_empty()
    }
}

/// The chosen days in words.
fn title(chosen: Period, days: DayRange) -> String {
    match chosen {
        Period::Day(day) => long_day(day),
        Period::Week(day) => {
            let days = format!("{} – {}", short_day(days.first()), short_day(days.last()));
            format!("{}: {days}", tf!("office.week_number", week_number(day)))
        }
        Period::Month(day) => month_and_year(day),
    }
}

impl CalendarSheet {
    pub(super) fn of(contents: &Contents<'_>) -> CalendarSheet {
        let mut sheet = CalendarSheet::default();
        sheet.print.fill(Rect::from_min_size(V2::ZERO, SIZE), WHITE);
        // The hole it hangs from.
        sheet.print.shape(arc(v2(SIZE.x / 2.0, 0.014), 0.005, 0.0, TAU), hex(0x3A3029));
        sheet.head(contents);
        sheet.list(contents);
        let height = (SIZE.y - MONTHS_TOP) / contents.look.spread.months().len() as f32;
        for (index, month) in contents.look.spread.months().into_iter().enumerate() {
            let area = Rect::from_min_size(v2(0.0, MONTHS_TOP + index as f32 * height), v2(SIZE.x, height));
            sheet.month(month, area, contents);
        }
        sheet
    }

    pub(super) fn use_at(&self, at: V2) -> Option<CalendarUse> {
        self.uses.iter().find(|(area, _)| area.contains(at)).map(|&(_, calendar_use)| calendar_use)
    }

    pub(super) fn uses(&self) -> impl Iterator<Item = CalendarUse> + '_ {
        self.uses.iter().map(|&(_, calendar_use)| calendar_use)
    }

    pub(super) fn area_of(&self, calendar_use: CalendarUse) -> Option<Rect> {
        self.uses.iter().find(|(_, other)| *other == calendar_use).map(|&(area, _)| area)
    }

    /// The chosen days, a mark for a day off, and the plus sign that makes a project.
    fn head(&mut self, contents: &Contents<'_>) {
        const BASE: f32 = 0.052;
        const TITLE_WIDTH: f32 = 0.405;
        const PLUS: Rect = Rect { min: v2(0.546, 0.025), max: v2(0.582, 0.061) };
        const ARM: f32 = 0.009;
        const MARK: Rect = Rect { min: v2(0.436, 0.03), max: v2(0.538, 0.058) };
        const BOX: f32 = 0.013;
        let look = contents.look;
        let (text, ink) = if look.search.text().is_empty() {
            (title(look.chosen, look.chosen.days(&look.hours)), INK)
        } else {
            (tf!("office.searching", look.search.text()), RED)
        };
        self.print.words(text, v2(0.024, BASE), Side::Start, Ink::strong(0.027, ink), TITLE_WIDTH);
        self.print.fill(PLUS, hex(0xE6E6EA));
        let middle = PLUS.center();
        self.print.line(middle - v2(ARM, 0.0), middle + v2(ARM, 0.0), 0.0028, INK);
        self.print.line(middle - v2(0.0, ARM), middle + v2(0.0, ARM), 0.0028, INK);
        self.uses.push((PLUS, CalendarUse::NewProject));
        let Period::Day(day) = look.chosen else { return };
        let small = |color| Ink::printed(0.0125, color);
        if let Some(holiday) = look.hours.holiday(day) {
            let at = v2(MARK.right() - 0.004, BASE - 0.003);
            self.print.words(t(holiday.label()), at, Side::End, small(RED), MARK.width());
            return;
        }
        let corner = v2(MARK.left() + 0.004, MARK.center().y - BOX / 2.0);
        self.print.frame(Rect::from_min_size(corner, v2(BOX, BOX)), 0.0013, SOFT_INK);
        if look.hours.is_day_off(day) {
            let tick = [v2(0.0025, 0.0065), v2(0.0055, 0.0098), v2(0.0108, 0.0028)].map(|point| corner + point);
            self.print.stroke(tick.to_vec(), 0.0022, INK);
        }
        let at = v2(corner.x + BOX + 0.006, BASE - 0.003);
        self.print.words(t("office.free_day"), at, Side::Start, small(SOFT_INK), MARK.right() - at.x);
        self.uses.push((MARK, CalendarUse::SwitchDayOff(day)));
    }

    /// The projects, in low rows where there are many; the last row leads to those there is no room for.
    fn list(&mut self, contents: &Contents<'_>) {
        const HIGH: f32 = 0.042;
        const LOW: f32 = 0.027;
        const GAP: f32 = 0.005;
        const LOW_GAP: f32 = 0.0045;
        let room = MONTHS_TOP - ROWS_TOP;
        let mut rows = contents.rows();
        let mut top = ROWS_TOP;
        let mut left_over = room;
        if contents.look.search.is_on() && rows.is_empty() || !contents.look.search.is_on() && !contents.has_agenda() {
            let text = match contents.look.search.is_on() {
                true => t("office.nothing_found"),
                false => t("office.no_project_then"),
            };
            self.print.words(text, v2(0.024, top + 0.02), Side::Start, Ink::printed(0.017, SOFT_INK), RIGHT - LEFT);
            top += LOW + LOW_GAP;
            left_over -= LOW + LOW_GAP;
        }
        let fitting = |height: f32, gap: f32| ((left_over + 0.002) / (height + gap)) as usize;
        let (height, gap) = if rows.len() <= fitting(HIGH, GAP) { (HIGH, GAP) } else { (LOW, LOW_GAP) };
        let places = fitting(height, gap);
        self.rows = rows.len();
        self.rows_shown = if rows.len() > places { places - 1 } else { rows.len() };
        // What the user works on is not among those there is no room for.
        if let Some(at) = rows.iter().position(|row| row.board == contents.look.board)
            && at >= self.rows_shown
        {
            rows[..=at].rotate_right(1);
        }
        let skipped = if contents.look.skipped < rows.len() { contents.look.skipped } else { 0 };
        for row in rows.iter().skip(skipped).take(self.rows_shown) {
            let area = Rect::from_min_size(v2(LEFT, top), v2(RIGHT - LEFT, height));
            self.row(row, area, contents.look.board == row.board);
            self.uses.push((area, CalendarUse::PutOnDesk(row.board)));
            top += height + gap;
        }
        if self.rows_shown < rows.len() {
            let area = Rect::from_min_size(v2(LEFT, top), v2(RIGHT - LEFT, height));
            let more = tn!("office.more_projects", rows.len() - self.rows_shown);
            let at = v2(area.center().x, area.center().y + 0.006);
            self.print.words(more, at, Side::Middle, Ink::strong(0.016, BLUE), area.width());
            self.uses.push((area, CalendarUse::ShowMore));
        }
    }

    fn row(&mut self, row: &Row, area: Rect, is_on_desk: bool) {
        const STRIP: f32 = 0.009;
        const TEXT: f32 = 0.02;
        const STAR: f32 = 0.008;
        /// Rows lower than this have one line.
        const LOW: f32 = 0.035;
        let (ink, soft) = if is_on_desk {
            self.print.fill(area, row.badge.color);
            (row.badge.color.text_on(), row.badge.color.text_on())
        } else {
            self.print.frame(area, 0.001, RULE);
            self.print.fill(Rect::from_min_size(area.min, v2(STRIP, area.height())), row.badge.color);
            (INK, SOFT_INK)
        };
        let mut right = area.right() - 0.01;
        if row.badge.favorite {
            star(&mut self.print, v2(right - STAR, area.top() + 0.0135), STAR, ink);
            right -= 0.024;
        }
        let left = area.left() + TEXT;
        if area.height() < LOW {
            let share = if row.says.is_empty() { 1.0 } else { 0.5 };
            let base = area.top() + 0.0195;
            let width = (right - left) * share;
            self.print.words(
                row.badge.name.clone(),
                v2(left, base),
                Side::Start,
                Ink::strong(0.0175, ink),
                width - 0.01,
            );
            let says = Ink::printed(0.0135, soft);
            self.print.words(row.says.clone(), v2(right, base), Side::End, says, right - left - width);
        } else {
            let base = if row.says.is_empty() { area.center().y + 0.0075 } else { area.top() + 0.021 };
            self.print.words(
                row.badge.name.clone(),
                v2(left, base),
                Side::Start,
                Ink::strong(0.021, ink),
                right - left,
            );
            let at = v2(left, area.top() + 0.037);
            self.print.words(row.says.clone(), at, Side::Start, Ink::printed(0.014, soft), area.right() - left - 0.01);
        }
    }

    fn month(&mut self, month: DayRange, area: Rect, contents: &Contents<'_>) {
        const NAME: Rect = Rect { min: v2(0.12, 0.004), max: v2(0.56, 0.038) };
        const HEADS: f32 = 0.051;
        let look = contents.look;
        let top = area.top();
        let is_middle = look.spread.months()[1] == month;
        self.print.fill(area, if is_middle { WHITE } else { OTHER_MONTH });
        self.print.fill(Rect::from_min_size(area.min, v2(area.width(), 0.0014)), hex(0x9A9AA2));
        let name = NAME.translate(area.min);
        if look.chosen == Period::Month(month.first()) {
            self.mark(Rect::from_center_size(name.center(), v2(0.24, 0.033)), PALE_BLUE);
        }
        let year = month.first().year().number().to_string();
        self.print.words(year, v2(0.02, top + 0.03), Side::Start, Ink::strong(0.017, SOFT_INK), 0.08);
        let at = v2(SIZE.x / 2.0 + 0.02, top + 0.031);
        self.print.words(month_name(month.first()), at, Side::Middle, Ink::strong(0.025, INK), NAME.width());
        self.uses.push((name, CalendarUse::Choose(Period::Month(month.first()))));
        for (column, weekday) in look.hours.week_of_weekdays().enumerate() {
            let color = if weekday == Weekday::Sun { RED } else { SOFT_INK };
            let at = v2(column_middle(column), top + HEADS);
            self.print.words(weekday_short(weekday), at, Side::Middle, Ink::strong(0.013, color), 0.06);
        }
        self.weeks(month, top, contents);
    }

    fn weeks(&mut self, month: DayRange, top: f32, contents: &Contents<'_>) {
        const FIRST: f32 = 0.057;
        const WEEK: f32 = 0.04;
        const NUMBER: Rgba = hex(0x8D8D95);
        let look = contents.look;
        let mut week = look.hours.week_of(month.first());
        let mut y = top + FIRST;
        while week.first() <= month.last() {
            self.print.fill(Rect::from_min_size(v2(LEFT, y), v2(RIGHT - LEFT, 0.0007)), RULE);
            // The week has the number of its Thursday, however the user's week starts.
            let middle = week.first().plus(WEEKDAYS as i32 / 2);
            let number = Rect::from_min_size(v2(0.012, y + 0.002), v2(0.042, 0.036));
            if matches!(look.chosen, Period::Week(day) if week.contains(day)) {
                self.mark(number, PALE_BLUE);
            }
            let at = v2(0.032, y + 0.024);
            self.print.words(week_number(middle).to_string(), at, Side::Middle, Ink::printed(0.013, NUMBER), 0.04);
            self.uses.push((number, CalendarUse::Choose(Period::Week(middle))));
            for column in 0..WEEKDAYS as usize {
                let day = week.first().plus(column as i32);
                if month.contains(day) {
                    self.day(day, v2(column_middle(column), y), contents);
                }
            }
            week = look.hours.week_of(week.last().plus(1));
            y += WEEK;
        }
    }

    /// The number of a day with a bar for each project that has something then. The days of what the user works on are
    /// filled with its color.
    fn day(&mut self, day: Day, at: V2, contents: &Contents<'_>) {
        const FIELD: V2 = v2(0.066, 0.037);
        const BARS: usize = 4;
        const BAR: V2 = v2(0.014, 0.0045);
        let look = contents.look;
        let field = Rect::from_min_size(at + v2(-FIELD.x / 2.0, 0.0015), FIELD);
        let agenda = contents.office.agenda(DayRange::single(day), &look.changed);
        let own = agenda.iter().find(|entry| entry.board() == look.board);
        let own = own.map(|entry| Badge::of(entry.project, &look.tags).color);
        let inner = Rect::from_min_max(field.min + v2(0.003, 0.002), field.max - v2(0.003, 0.002));
        if let Some(color) = own {
            self.print.fill(inner, color);
        }
        if look.chosen == Period::Day(day) {
            self.mark(inner, own.unwrap_or(PALE_BLUE));
        }
        if day == look.today {
            self.print.frame(field, 0.0032, RED);
        }
        let usual = match day.weekday() {
            _ if look.hours.holiday(day).is_some() => RED,
            Weekday::Sun => RED,
            _ if look.hours.is_day_off(day) => PALE,
            Weekday::Sat => PALE,
            Weekday::Mon | Weekday::Tue | Weekday::Wed | Weekday::Thu | Weekday::Fri => INK,
        };
        let color = own.map_or(usual, |own| own.text_on());
        let number = day_of_month(day).to_string();
        self.print.words(number, at + v2(0.0, 0.025), Side::Middle, Ink::strong(0.023, color), FIELD.x);
        let others: Vec<&AgendaEntry<'_>> =
            agenda.iter().filter(|entry| entry.board() != look.board).take(BARS).collect();
        if own.is_some() && !others.is_empty() {
            // So that the bars stand out from the color of the day.
            let ground = v2(others.len() as f32 * (BAR.x + 0.002) + 0.002, BAR.y + 0.003);
            self.print.fill(Rect::from_min_size(at + v2(-ground.x / 2.0, 0.029), ground), WHITE);
        }
        let count = others.len();
        for (index, entry) in others.into_iter().enumerate() {
            let color = Badge::of(entry.project, &look.tags).color;
            let step = BAR.x + 0.002;
            let corner = at + v2(-(count as f32) * step / 2.0 + index as f32 * step + 0.001, 0.0305);
            self.print.fill(Rect::from_min_size(corner, BAR), color);
        }
        self.uses.push((field, CalendarUse::Choose(Period::Day(day))));
    }

    /// Marks what is chosen: a rounded blue outline on `ground`.
    fn mark(&mut self, area: Rect, ground: Rgba) {
        const RADIUS: f32 = 0.007;
        let (l, t, r, b) = (area.left(), area.top(), area.right(), area.bottom());
        let corners = [
            (v2(l + RADIUS, t + RADIUS), PI),
            (v2(r - RADIUS, t + RADIUS), PI + FRAC_PI_2),
            (v2(r - RADIUS, b - RADIUS), 0.0),
            (v2(l + RADIUS, b - RADIUS), FRAC_PI_2),
        ];
        let mut outline: Vec<V2> =
            corners.into_iter().flat_map(|(middle, from)| arc(middle, RADIUS, from, from + FRAC_PI_2)).collect();
        self.print.shape(outline.clone(), ground);
        outline.push(outline[0]);
        self.print.stroke(outline, 0.002, BLUE);
    }
}

/// Where the middle of a weekday's column is.
fn column_middle(column: usize) -> f32 {
    const FIRST: f32 = 0.092;
    const STEP: f32 = 0.07;
    FIRST + column as f32 * STEP
}
