//! What the papers in the office look like: their colors, and the prints of a task's card, a sticky note, a project's
//! name plate and the strip that says what is looked for.

use crate::dates::weekday_and_day;
use crate::model::{Project, Search, Status, StickyColor, StickyNote, Task};
use crate::print::{Ink, Passage, Print, Side, arc};
use filemar_core::tags::{ItemTags, TagList};
use filemar_fs::day::Day;
use filemar_fs::tags::TagId;
use filemar_i18n::{t, tf};
use filemar_ui_base::color::{RgbExt as _, RgbaExt as _, hex, hex_alpha};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::theme::mix;
use gpui::Rgba;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};

pub(crate) const INK: Rgba = hex(0x1B1B1D);
/// For what matters less.
pub(crate) const SOFT_INK: Rgba = hex(0x55555B);
pub(crate) const RED: Rgba = hex(0xD3201F);
pub(crate) const PAPER: Rgba = hex(0xFFFFFF);
/// The frame of a sheet without a tag.
const NO_TAG: Rgba = hex(0x9A8F80);
pub(crate) const WHITE: Rgba = hex(0xFFFFFF);
/// What is not among the sheets looked for fades to this, and a file that is missing.
pub(crate) const FADED: Rgba = hex_alpha(0xE4E4E6, 0.85);

/// The size of a sticky note, of a task's card, of a project's name plate and of the strip over the board.
pub(super) const STICKY_SIZE: V2 = v2(0.22, 0.22);
pub(super) const CARD_SIZE: V2 = v2(0.42, 0.19);
pub(crate) const PLATE_SIZE: V2 = v2(0.62, 0.1);
pub(super) const STRIP_SIZE: V2 = v2(0.95, 0.05);

/// The colors of `tags`, those the list has.
pub(crate) fn tag_colors<'a>(tags: &'a ItemTags, list: &'a TagList) -> impl Iterator<Item = Rgba> + 'a {
    list.iter().filter(|def| tags.contains(&def.id())).map(|def| def.color.to_rgba())
}

/// The color of a single tag.
pub(crate) fn tag_color(tag: &TagId, list: &TagList) -> Rgba {
    list.color_of(tag).to_rgba()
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
        StickyColor::Yellow => hex(0xFFD52E),
        StickyColor::Pink => hex(0xFF8FB8),
        StickyColor::Green => hex(0x8FE388),
        StickyColor::Blue => hex(0x7FD6FF),
        StickyColor::Orange => hex(0xFFA94D),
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
pub(crate) fn status_mark(print: &mut Print, status: Status, at: V2, radius: f32, color: Rgba) {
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
pub(crate) fn star(print: &mut Print, at: V2, radius: f32, color: Rgba) {
    const TIPS: usize = 5;
    const NOTCH: f32 = 0.45;
    let corner = |index: usize| {
        let angle = index as f32 * TAU / (2 * TIPS) as f32 - FRAC_PI_2;
        let far = if index.is_multiple_of(2) { radius } else { radius * NOTCH };
        at + v2(angle.cos(), angle.sin()) * far
    };
    print.shape((0..2 * TIPS).map(corner).collect(), color);
}

/// The color a project is known by: that of its first tag, or without one a color of its own.
pub(crate) fn project_color(project: &Project, list: &TagList) -> Rgba {
    const OWN: [Rgba; 6] = [hex(0x2F8F4E), hex(0xD9480F), hex(0x1C63C9), hex(0x8A3FC4), hex(0xB3266B), hex(0x0B7A83)];
    tag_colors(&project.tags, list).next().unwrap_or_else(|| {
        let mut hasher = DefaultHasher::new();
        project.id().hash(&mut hasher);
        OWN[(hasher.finish() % OWN.len() as u64) as usize]
    })
}

/// The name plate of `project`, or of the board for what belongs to none.
pub(super) fn name_plate(project: Option<&Project>, list: &TagList, found: Match) -> Print {
    const STAR: f32 = 0.02;
    const MARGIN: f32 = 0.03;
    let mut print = Print::default();
    let color = project.map_or(NO_TAG, |project| project_color(project, list));
    print.fill(Rect::from_min_size(V2::ZERO, PLATE_SIZE), color);
    let ink = color.text_on();
    if project.is_some_and(|project| project.favorite) {
        star(&mut print, v2(MARGIN + STAR / 2.0, PLATE_SIZE.y / 2.0), STAR, ink);
    }
    let name = project.map_or_else(|| t("office.without_project").to_owned(), |project| project.name.to_string());
    let at = v2(PLATE_SIZE.x / 2.0, PLATE_SIZE.y * 0.68);
    print.words(name, at, Side::Middle, Ink::strong(PLATE_SIZE.y * 0.52, ink), PLATE_SIZE.x - 4.0 * MARGIN);
    found.fade(&mut print, PLATE_SIZE);
    print
}

/// When `task` is planned or due, and in which ink.
fn dates_of(task: &Task, today: Day) -> (String, Rgba) {
    let named = |day: Day| if day == today { t("office.today").to_owned() } else { weekday_and_day(day) };
    let appointment = task.schedule.appointment();
    let planned = appointment.map(|a| match a.slot {
        Some(slot) => format!("{} {}", named(a.day()), slot.start()),
        None => named(a.day()),
    });
    let due = task.due.map(|due| tf!("office.due_on", named(due)));
    let is_near =
        !task.status().is_done() && (task.schedule.day() == Some(today) || task.due.is_some_and(|due| due <= today));
    let dates: Vec<String> = planned.into_iter().chain(due).collect();
    let text = if dates.is_empty() { t("office.undated").to_owned() } else { dates.join(" · ") };
    (text, if is_near { RED } else { SOFT_INK })
}

/// The card of `task` in `size`, with a strip of `color`.
pub(super) fn task_card(task: &Task, color: Rgba, size: V2, today: Day, found: Match) -> Print {
    const PALE: Rgba = hex(0xE9E9EB);
    let scale = size.x / CARD_SIZE.x;
    let mut print = Print::default();
    let pale = task.status().is_done() || task.status().is_paused();
    print.fill(Rect::from_min_size(V2::ZERO, size), if pale { PALE } else { WHITE });
    print.fill(Rect::from_min_size(V2::ZERO, v2(0.009 * scale, size.y)), color);
    let left = 0.02 * scale;
    let title = Passage {
        text: task.title.as_ref().map_or_else(|| t("office.new_task").to_owned(), |title| title.as_str().to_owned()),
        ink: Ink::strong(0.027 * scale, if pale || task.title.is_none() { SOFT_INK } else { INK }),
        lines: 3,
        struck: task.status().is_done(),
        gap: 0.0,
    };
    let text = Rect::from_min_max(v2(left, 0.032 * scale), v2(size.x - 0.012 * scale, size.y - 0.05 * scale));
    print.flow(text, vec![title]);
    let base = size.y - 0.02 * scale;
    let mut right = size.x - 0.022 * scale;
    if task.status() != Status::None {
        status_mark(&mut print, task.status(), v2(right, base - 0.008 * scale), 0.0095 * scale, INK);
        right -= 0.03 * scale;
    }
    if !task.notes.is_empty() {
        for line in 0..3 {
            let y = base - line as f32 * 0.0075 * scale;
            print.line(v2(right - 0.012 * scale, y), v2(right + 0.01 * scale, y), 0.0022 * scale, SOFT_INK);
        }
        right -= 0.03 * scale;
    }
    let (dates, ink) = dates_of(task, today);
    print.words(dates, v2(left, base), Side::Start, Ink::strong(0.022 * scale, ink), right - left);
    found.fade(&mut print, size);
    print
}

pub(super) fn sticky_note(note: &StickyNote, found: Match) -> Print {
    let mut print = blank_note(note.color);
    let text = Passage {
        text: note.text.as_str().to_owned(),
        ink: Ink::strong(0.0235, INK),
        lines: usize::MAX,
        struck: false,
        gap: 0.0,
    };
    print.flow(Rect::from_min_max(v2(0.014, 0.032), STICKY_SIZE - v2(0.01, 0.006)), vec![text]);
    found.fade(&mut print, STICKY_SIZE);
    print
}

pub(super) fn blank_note(color: StickyColor) -> Print {
    let mut print = Print::default();
    print.fill(Rect::from_min_size(V2::ZERO, STICKY_SIZE), sticky_paper(color));
    print
}

/// The strip above the board that says what is looked for.
pub(super) fn search_strip(search: &Search) -> Print {
    const BASE: f32 = 0.034;
    let mut print = Print::default();
    print.fill(Rect::from_min_size(V2::ZERO, STRIP_SIZE), WHITE);
    let text = tf!("office.searching", search.text());
    print.words(text, v2(0.02, BASE), Side::Start, Ink::strong(0.026, RED), STRIP_SIZE.x - 0.04);
    print
}
