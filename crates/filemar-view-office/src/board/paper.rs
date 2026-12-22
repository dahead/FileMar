//! What the papers on the pinboard look like: their colors, and the prints of a task's card, a sticky note, the small
//! sheets on the hooks and the strip with the path.

use super::path::{PathStep, StepLength};
use crate::dates::short_day;
use crate::model::{CalendarSheet, Note, Project, Search, Status, StickyColor, StickyNote, Task};
use crate::print::{Ink, Passage, Print, Side, arc};
use filemar_core::tags::{ItemTags, TagList};
use filemar_fs::listing::ItemKind;
use filemar_i18n::{t, tf};
use filemar_ui_base::color::{RgbExt, hex, hex_alpha};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::theme::mix;
use gpui::Rgba;
use std::f32::consts::{FRAC_PI_2, TAU};

pub(crate) const INK: Rgba = hex(0x2F2A25);
/// For what matters less.
pub(crate) const SOFT_INK: Rgba = hex(0x50463A);
pub(crate) const RED: Rgba = hex(0xC93430);
pub(crate) const PAPER: Rgba = hex(0xF3EAD6);
/// Of what comes with a sheet: strips, heads, lists.
pub(super) const WARM_PAPER: Rgba = hex(0xFFFAF0);
/// For what is not there any more.
pub(super) const PALE_INK: Rgba = hex_alpha(0x2F2A25, 0.4);
pub(super) const LINE: Rgba = hex(0xA79A85);
pub(super) const FINE_LINE: Rgba = hex(0xB9AC97);
/// The frame of a sheet without a tag.
const NO_TAG: Rgba = hex(0x9A8F80);
const WHITE: Rgba = hex(0xFFFFFF);
/// What is not among the sheets looked for fades to this.
const FADED: Rgba = hex_alpha(0xE9DDC4, 0.82);

/// The size of a sticky note and of a task's card that hangs loose on the cork.
pub(super) const STICKY_SIZE: V2 = v2(0.155, 0.155);
pub(super) const LOOSE_CARD: V2 = v2(0.205, 0.09);
/// The size of a small sheet on its hook, and of the strip with the path.
pub(super) const MINI_SIZE: V2 = v2(0.098, 0.118);
pub(super) const PATH_SIZE: V2 = v2(0.95, 0.05);

/// The colors of `tags`, those the list has.
pub(crate) fn tag_colors<'a>(tags: &'a ItemTags, list: &'a TagList) -> impl Iterator<Item = Rgba> + 'a {
    list.iter().filter(|def| tags.contains(&def.id())).map(|def| def.color.to_rgba())
}

/// The color of a card's frame.
pub(crate) fn frame_color(tags: &ItemTags, list: &TagList) -> Rgba {
    tag_colors(tags, list).next().unwrap_or(NO_TAG)
}

/// The paper of a sheet framed in `frame`.
pub(crate) fn card_paper(frame: Rgba) -> Rgba {
    mix(frame, WHITE, 0.86)
}

pub(crate) fn sticky_paper(color: StickyColor) -> Rgba {
    match color {
        StickyColor::Yellow => hex(0xFFF19A),
        StickyColor::Pink => hex(0xFFC4D3),
        StickyColor::Green => hex(0xC6EFB0),
        StickyColor::Blue => hex(0xBFE3FF),
        StickyColor::Orange => hex(0xFFD9A8),
    }
}

/// Whether a sheet is among those looked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Match {
    /// Nothing is looked for.
    Unasked,
    Found,
    Missed,
}

impl Match {
    pub(super) fn of(search: &Search, found: bool) -> Match {
        match (search.is_on(), found) {
            (false, _) => Match::Unasked,
            (true, true) => Match::Found,
            (true, false) => Match::Missed,
        }
    }

    fn fade(self, print: &mut Print, size: V2) {
        if self == Match::Missed {
            print.fill(Rect::from_min_size(V2::default(), size), FADED);
        }
    }
}

/// The mark of a status, `radius` meters in half; none has no mark.
pub(super) fn status_mark(print: &mut Print, status: Status, at: V2, radius: f32, color: Rgba) {
    let width = radius * 0.32;
    let bar = |print: &mut Print, x: f32| {
        print.line(at + v2(x * radius, -radius), at + v2(x * radius, radius), width, color);
    };
    match status {
        Status::None => {}
        Status::Planned => print.circle(at, radius, width, color),
        Status::InProgress => {
            print.circle(at, radius, width, color);
            print.shape(arc(at, radius, -FRAC_PI_2, FRAC_PI_2), color);
        }
        // Someone else has to act: the hands of a clock.
        Status::Waiting => {
            print.circle(at, radius, width, color);
            print.stroke(vec![at + v2(0.0, -radius * 0.6), at, at + v2(radius * 0.5, radius * 0.3)], width, color);
        }
        Status::Paused { .. } => {
            bar(print, -0.5);
            bar(print, 0.5);
        }
        Status::Done => {
            let points =
                vec![at + v2(-radius, 0.0), at + v2(-radius * 0.2, radius * 0.8), at + v2(radius, -radius * 0.8)];
            print.stroke(points, width, color);
        }
    }
}

/// A star around `at`, `radius` from its middle to its tips.
pub(super) fn star(print: &mut Print, at: V2, radius: f32, color: Rgba) {
    const TIPS: usize = 5;
    const NOTCH: f32 = 0.45;
    let corner = |index: usize| {
        let angle = index as f32 * TAU / (2 * TIPS) as f32 - FRAC_PI_2;
        let far = if index.is_multiple_of(2) { radius } else { radius * NOTCH };
        at + v2(angle.cos(), angle.sin()) * far
    };
    print.shape((0..2 * TIPS).map(corner).collect(), color);
}

/// The small drawing of a file or folder around `at`.
pub(super) fn file_mark(print: &mut Print, kind: ItemKind, at: V2, ink: Rgba) {
    const RULE: f32 = 0.0016;
    let outline = |points: &[(f32, f32)]| points.iter().map(|&(x, y)| at + v2(x, y)).collect::<Vec<V2>>();
    if kind.is_folder() {
        let points =
            [(-0.012, 0.009), (-0.012, -0.008), (-0.004, -0.008), (-0.001, -0.005), (0.012, -0.005), (0.012, 0.009)];
        print.shape(outline(&points), Rgba { a: ink.a, ..hex(0xE3B65A) });
    } else {
        let points =
            [(-0.008, 0.011), (-0.008, -0.011), (0.003, -0.011), (0.008, -0.006), (0.008, 0.011), (-0.008, 0.011)];
        print.stroke(outline(&points), RULE, ink);
    }
}

/// The name plate of `project` in `area`.
pub(super) fn name_plate(print: &mut Print, area: Rect, project: &Project, list: &TagList, found: bool) {
    const STRIP: f32 = 0.008;
    const MARGIN: f32 = 0.012;
    const STAR: f32 = 0.0095;
    let frame = frame_color(&project.tags, list);
    print.fill(area, mix(frame, WHITE, 0.72));
    let mut left = area.left();
    for color in tag_colors(&project.tags, list) {
        print.fill(Rect::from_min_size(v2(left, area.top()), v2(STRIP, area.height())), color);
        left += STRIP;
    }
    left += MARGIN;
    if project.favorite {
        star(print, v2(left + STAR, area.center().y), STAR, RED);
        left += 2.0 * STAR + MARGIN / 2.0;
    }
    let ink = Ink::strong(0.0235, if project.status.is_done() { hex(0x75695C) } else { INK });
    let at = v2(left, area.center().y + 0.008);
    print.words(project.name.to_string(), at, Side::Start, ink, area.right() - left - MARGIN / 2.0);
    if !found {
        print.fill(area, FADED);
    }
}

/// Whether a card tells the day of its task, where the place it hangs at does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DayLine {
    Told,
    Left,
}

/// The card of `task` in `size`.
pub(super) fn task_card(task: &Task, frame: Rgba, pins: usize, size: V2, day: DayLine, found: Match) -> Print {
    const BORDER: f32 = 0.0042;
    const MARGIN: f32 = 0.013;
    /// Sheets lower than this have room for one line, those higher than the other also for the notes.
    const LOW: f32 = 0.05;
    const HIGH: f32 = 0.15;
    const PIN: f32 = 0.014;
    const FAINT: Rgba = hex(0x40372E);
    let mut print = Print::default();
    let area = Rect::from_min_size(V2::default(), size);
    let pale = task.status().is_done() || task.status().is_paused();
    let (paper, border) =
        if pale { (mix(frame, hex(0xEEEEEE), 0.9), mix(frame, WHITE, 0.5)) } else { (mix(frame, WHITE, 0.8), frame) };
    print.fill(area, paper);
    print.frame(area, BORDER, border);
    let letters = (size.x * 0.092).min(0.0222);
    let title = Passage {
        text: task.title.as_ref().map_or_else(|| t("office.new_task").to_owned(), |title| title.as_str().to_owned()),
        ink: Ink::strong(letters, if pale || task.title.is_none() { hex(0x75695C) } else { INK }),
        lines: if size.y > LOW + 0.03 { 2 } else { 1 },
        struck: task.status().is_done(),
        gap: 0.0,
    };
    let low = size.y < LOW;
    // Clear of the pins in the upper right corner.
    let text = Rect::from_min_max(
        v2(MARGIN, 0.008),
        v2(size.x - MARGIN - PIN * pins.max(1) as f32, size.y - if low { 0.003 } else { 0.026 }),
    );
    let mut passages = vec![title];
    if size.y > HIGH {
        passages.extend(task.notes.iter().map(|note| Passage {
            text: format!("– {note}"),
            ink: Ink::printed(0.0175, FAINT),
            lines: 2,
            struck: false,
            gap: 0.005,
        }));
    }
    print.flow(text, passages);
    if !low {
        let base = size.y - 0.0105;
        let mut x = MARGIN;
        if task.status() != Status::None {
            status_mark(&mut print, task.status(), v2(x + 0.006, base - 0.0055), 0.0052, FAINT);
            x += 0.0185;
        }
        let appointment = task.schedule.appointment();
        let told = appointment.filter(|_| day == DayLine::Told).map(|a| short_day(a.day()));
        let time = appointment.and_then(|a| a.slot).map(|slot| slot.start().to_string());
        let facts: Vec<String> = told.into_iter().chain(time).collect();
        print.words(
            facts.join(" · "),
            v2(x, base),
            Side::Start,
            Ink::strong(letters * 0.78, FAINT),
            size.x - x - 0.045,
        );
        if !task.notes.is_empty() {
            for line in 0..3 {
                let y = base - 0.001 - line as f32 * 0.0045;
                print.line(v2(size.x - 0.026, y), v2(size.x - 0.012, y), 0.0014, hex_alpha(0x40372E, 0.6));
            }
        }
        if appointment.is_some_and(|a| a.recurrence.is_some()) {
            print.stroke(arc(v2(size.x - 0.037, base - 0.005), 0.0048, 0.6, TAU - 0.7), 0.0017, FAINT);
        }
    }
    found.fade(&mut print, size);
    print
}

pub(super) fn sticky_note(note: &StickyNote, found: Match) -> Print {
    let mut print = Print::default();
    let area = Rect::from_min_size(V2::default(), STICKY_SIZE);
    print.fill(area, sticky_paper(note.color));
    // The strip it sticks with.
    print.fill(Rect::from_min_size(V2::default(), v2(STICKY_SIZE.x, 0.024)), hex_alpha(0x000000, 0.045));
    let (head, rest) = split_note(&note.text);
    let passage = |text: &str, size: f32, lines: usize| Passage {
        text: text.to_owned(),
        ink: Ink::written(size, INK),
        lines,
        struck: false,
        gap: 0.0,
    };
    let texts = [passage(head, 0.0265, 4), passage(rest, 0.021, 4)];
    print.flow(Rect::from_min_max(v2(0.012, 0.026), STICKY_SIZE - v2(0.01, 0.006)), texts.to_vec());
    found.fade(&mut print, STICKY_SIZE);
    print
}

/// The first line of a note, which is written larger, and the others.
fn split_note(note: &Note) -> (&str, &str) {
    note.as_str().split_once('\n').unwrap_or((note.as_str(), ""))
}

fn sheet_name(sheet: CalendarSheet) -> &'static str {
    match sheet {
        CalendarSheet::Day => t("office.sheet_day"),
        CalendarSheet::Weeks => t("office.sheet_weeks"),
        CalendarSheet::Months => t("office.sheet_months"),
        CalendarSheet::Year => t("office.sheet_year"),
    }
}

/// The small sheet that stands for a sheet of the calendar; the one that hangs there is marked.
pub(super) fn mini_sheet(sheet: CalendarSheet, shown: Option<CalendarSheet>) -> Print {
    const FIELDS: V2 = v2(0.078, 0.05);
    const GAP: f32 = 0.003;
    let mut print = Print::default();
    let on = Some(sheet) == shown;
    print.fill(Rect::from_min_size(V2::default(), MINI_SIZE), hex(if on { 0xFFE9AE } else { 0xFFFAF0 }));
    print.fill(Rect::from_min_size(V2::default(), v2(MINI_SIZE.x, 0.02)), if on { RED } else { hex(0xB5A68C) });
    let (columns, rows) = match sheet {
        CalendarSheet::Day => (1, 5),
        CalendarSheet::Weeks => (5, 3),
        CalendarSheet::Months => (3, 1),
        CalendarSheet::Year => (4, 3),
    };
    let field = v2(FIELDS.x / columns as f32, FIELDS.y / rows as f32);
    for index in 0..columns * rows {
        let at = v2(0.01 + (index % columns) as f32 * field.x, 0.028 + (index / columns) as f32 * field.y);
        let color = hex(if index == columns * rows / 2 { 0xD8766E } else { 0xCFC2A8 });
        print.fill(Rect::from_min_size(at, field - v2(GAP, GAP)), color);
    }
    print.words(sheet_name(sheet), v2(MINI_SIZE.x / 2.0, 0.103), Side::Middle, Ink::strong(0.0185, INK), MINI_SIZE.x);
    print
}

/// Where the step `index` of a path stands on its strip.
pub(super) fn path_step(index: usize, steps: &[PathStep]) -> Rect {
    const SHORT: f32 = 0.19;
    let left = index as f32 * SHORT;
    let right = match steps[index].length {
        StepLength::Short => left + SHORT,
        StepLength::Rest => PATH_SIZE.x,
    };
    Rect::from_min_max(v2(left, 0.0), v2(right, PATH_SIZE.y))
}

/// The strip above the board: the way to what hangs there, or what is looked for.
pub(super) fn path_strip(steps: &[PathStep], search: &Search) -> Print {
    const BASE: f32 = 0.034;
    let mut print = Print::default();
    print.fill(Rect::from_min_size(V2::default(), PATH_SIZE), WARM_PAPER);
    if !search.text().is_empty() {
        let text = tf!("office.searching", search.text());
        print.words(text, v2(0.02, BASE), Side::Start, Ink::strong(0.026, RED), PATH_SIZE.x - 0.04);
        return print;
    }
    for (index, step) in steps.iter().enumerate() {
        let area = path_step(index, steps);
        let is_last = index + 1 == steps.len();
        let ink = Ink::strong(0.0235, if is_last { INK } else { SOFT_INK });
        print.words(step.name.clone(), v2(area.left() + 0.02, BASE), Side::Start, ink, area.width() - 0.03);
        if !is_last {
            let tip = v2(area.right(), PATH_SIZE.y / 2.0);
            print.stroke(vec![tip + v2(-0.006, -0.009), tip, tip + v2(-0.006, 0.009)], 0.002, SOFT_INK);
        }
    }
    print
}
