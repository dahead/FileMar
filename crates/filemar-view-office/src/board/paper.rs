//! What the papers in the office look like: their colors, and the prints of the project's card, a task's sheet, a sticky
//! note, the tag with the number of files and the strip that says what is looked for. A project's card lies on its side
//! and has a broad head in its color, a task's sheet stands upright, so that they are told apart at first sight.

use crate::badge::{Badge, project_color};
use crate::dates::weekday_and_day;
use crate::model::{Office, Project, Search, Status, StickyColor, StickyNote, Task, TaskTally};
use crate::print::{Ink, Passage, Print, Side, arc};
use crate::wording::{length_text, status_name, tally_text};
use filemar_core::tags::{ItemTags, TagList};
use filemar_fs::day::Day;
use filemar_fs::tags::TagId;
use filemar_i18n::{t, tf, tn};
use filemar_ui_base::color::{RgbExt as _, RgbaExt as _, hex, hex_alpha};
use filemar_ui_base::geom::{Rect, V2, v2};
use gpui::Rgba;
use std::f32::consts::{FRAC_PI_2, TAU};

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

pub(super) const STICKY_SIZE: V2 = v2(0.22, 0.22);
pub(super) const TASK_SIZE: V2 = v2(0.22, 0.27);
pub(super) const PROJECT_CARD_SIZE: V2 = v2(0.51, 0.27);
pub(super) const FILE_TAG_SIZE: V2 = v2(0.24, 0.058);
/// Of the strip over the board.
pub(super) const STRIP_SIZE: V2 = v2(0.95, 0.05);

/// The colors of `tags`, those the list has.
pub(crate) fn tag_colors<'a>(tags: &'a ItemTags, list: &'a TagList) -> impl Iterator<Item = Rgba> + 'a {
    list.iter().filter(|def| tags.contains(&def.id())).map(|def| def.color.to_rgba())
}

/// The color of a single tag.
pub(crate) fn tag_color(tag: &TagId, list: &TagList) -> Rgba {
    list.color_of(tag).to_rgba()
}

/// The color of the edge of `task`'s sheet: that of its project, or without one that of its own tag.
pub(crate) fn task_color(task: &Task, office: &Office, list: &TagList) -> Rgba {
    let project = task.project().and_then(|id| office.project(id));
    project.map_or_else(|| frame_color(&task.tags, list), |project| project_color(project, list))
}

/// The color of a card's frame.
fn frame_color(tags: &ItemTags, list: &TagList) -> Rgba {
    tag_colors(tags, list).next().unwrap_or(NO_TAG)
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

/// A small folder with its upper left corner at `at`.
fn folder(print: &mut Print, at: V2, width: f32, color: Rgba) {
    const HEIGHT: f32 = 0.74;
    /// The tab: how wide it is, where its slope ends, and how high it is.
    const TAB: (f32, f32, f32) = (0.38, 0.5, 0.17);
    let corners = [(0.0, 0.0), (TAB.0, 0.0), (TAB.1, TAB.2), (1.0, TAB.2), (1.0, HEIGHT), (0.0, HEIGHT)];
    print.shape(corners.into_iter().map(|(x, y)| at + v2(x, y) * width).collect(), color);
}

/// How many files `project` has.
fn file_count(project: &Project) -> String {
    tn!("office.pc_file_count", project.files.iter().len())
}

/// The card of what is known by `badge`: `project`, or what belongs to none. Below the name stands how far it is.
pub(super) fn project_card(
    badge: Badge,
    project: Option<&Project>,
    tasks: TaskTally,
    today: Day,
    found: Match,
) -> Print {
    const HEAD: f32 = 0.092;
    const LEFT: f32 = 0.022;
    /// The second column.
    const MIDDLE: f32 = 0.262;
    const SIZE: V2 = PROJECT_CARD_SIZE;
    const TEXT: f32 = 0.024;
    /// The baseline of the first line, and from one line to the next.
    const FIRST: f32 = HEAD + 0.042;
    const LINE: f32 = 0.044;
    /// What stands behind a symbol begins here.
    const BESIDE: f32 = LEFT + 0.032;
    const BAR: V2 = v2(0.214, 0.018);
    const BAR_GROUND: Rgba = hex(0xDCDCE0);
    let mut print = Print::default();
    print.fill(Rect::from_min_size(V2::ZERO, SIZE), WHITE);
    print.fill(Rect::from_min_size(V2::ZERO, v2(SIZE.x, HEAD)), badge.color);
    let ink = badge.color.text_on();
    let name_end = if badge.favorite {
        star(&mut print, v2(SIZE.x - 0.036, 0.054), 0.017, ink);
        0.066
    } else {
        LEFT
    };
    print.words(badge.name, v2(LEFT, 0.068), Side::Start, Ink::strong(0.046, ink), SIZE.x - LEFT - name_end);

    let left = |print: &mut Print, text: &str, x: f32, base: f32| {
        print.words(text, v2(x, base), Side::Start, Ink::printed(TEXT, INK), MIDDLE - x - 0.01);
    };
    let right = |print: &mut Print, text: String, base: f32, color: Rgba| {
        print.words(text, v2(MIDDLE, base), Side::Start, Ink::printed(TEXT, color), SIZE.x - MIDDLE - 0.012);
    };
    let of_tasks = FIRST + LINE;
    let bar = v2(LEFT, of_tasks - 0.017);
    print.fill(Rect::from_min_size(bar, BAR), BAR_GROUND);
    print.fill(Rect::from_min_size(bar, v2(BAR.x * tasks.share_done(), BAR.y)), badge.color);
    right(&mut print, tally_text(tasks), of_tasks, INK);
    if let Some(project) = project {
        let has_mark = project.status != Status::None;
        status_mark(&mut print, project.status, v2(LEFT + 0.009, FIRST - 0.008), 0.0095, INK);
        left(&mut print, status_name(project.status), if has_mark { BESIDE } else { LEFT }, FIRST);
        let (due, color) = match project.due {
            None => (t("office.undated").to_owned(), SOFT_INK),
            Some(due) => {
                let color = if project.is_due_soon(today) { RED } else { INK };
                (tf!("office.due_on", named_day(due, today)), color)
            }
        };
        right(&mut print, due, FIRST, color);
        let last = of_tasks + LINE;
        folder(&mut print, v2(LEFT, last - 0.017), 0.023, INK);
        left(&mut print, &file_count(project), BESIDE, last);
        right(&mut print, tf!("office.time_of_work", length_text(project.times.total())), last, INK);
    }
    found.fade(&mut print, SIZE);
    print
}

/// The tag that says how many files `project` has, in its `color`.
pub(super) fn file_tag(project: &Project, color: Rgba) -> Print {
    const HEAD: f32 = 0.052;
    const LEFT: f32 = 0.066;
    const SIZE: V2 = FILE_TAG_SIZE;
    let mut print = Print::default();
    print.fill(Rect::from_min_size(V2::ZERO, SIZE), WHITE);
    print.fill(Rect::from_min_size(V2::ZERO, v2(HEAD, SIZE.y)), color);
    folder(&mut print, v2(0.013, 0.019), 0.027, color.text_on());
    // The pin is right of it.
    let width = SIZE.x - LEFT - 0.03;
    print.words(file_count(project), v2(LEFT, 0.038), Side::Start, Ink::strong(0.026, INK), width);
    print
}

/// `day` as it is written on a sheet.
fn named_day(day: Day, today: Day) -> String {
    if day == today { t("office.today").to_owned() } else { weekday_and_day(day) }
}

/// When `task` is planned and when it is due, one below the other, each in its ink: red for what is up.
fn dates_of(task: &Task, today: Day) -> Vec<(String, Rgba)> {
    let is_open = !task.status().is_done() && !task.status().is_paused();
    let ink = |day: Day| if is_open && day <= today { RED } else { SOFT_INK };
    let planned = task.schedule.appointment().map(|appointment| {
        let day = named_day(appointment.day(), today);
        let text = appointment.slot.map_or(day.clone(), |slot| format!("{day} {}", slot.start()));
        (text, ink(appointment.day()))
    });
    let due = task.due.map(|due| (tf!("office.due_on", named_day(due, today)), ink(due)));
    let dates: Vec<_> = planned.into_iter().chain(due).collect();
    if dates.is_empty() { vec![(t("office.undated").to_owned(), SOFT_INK)] } else { dates }
}

/// The sheet of `task` in `size`, with an edge of `color`.
pub(super) fn task_sheet(task: &Task, color: Rgba, size: V2, today: Day, found: Match) -> Print {
    const PALE: Rgba = hex(0xE6E6E9);
    const EDGE: f32 = 0.008;
    const LEFT: f32 = 0.02;
    const TITLE: f32 = 0.025;
    const TITLE_TOP: f32 = 0.035;
    const TITLE_LINES: usize = 4;
    const DATE: f32 = 0.021;
    const DATE_LINE: f32 = 0.027;
    /// The last baseline is this far above the lower edge; the marks, where there are some, are below the dates.
    const BOTTOM: f32 = 0.02;
    const MARKS: f32 = 0.034;
    let scale = size.x / TASK_SIZE.x;
    let mut print = Print::default();
    let pale = task.status().is_done() || task.status().is_paused();
    let ink = if pale { SOFT_INK } else { INK };
    print.fill(Rect::from_min_size(V2::ZERO, size), if pale { PALE } else { WHITE });
    print.fill(Rect::from_min_size(V2::ZERO, v2(EDGE * scale, size.y)), color);
    let title = Passage {
        text: task.title.as_ref().map_or_else(|| t("office.new_task").to_owned(), |title| title.as_str().to_owned()),
        ink: Ink::printed(TITLE * scale, if task.title.is_none() { SOFT_INK } else { ink }),
        lines: TITLE_LINES,
        struck: task.status().is_done(),
        gap: 0.0,
    };
    let dates = dates_of(task, today);
    let has_marks = task.status() != Status::None || !task.notes.is_empty();
    let last = size.y - (BOTTOM + if has_marks { MARKS } else { 0.0 }) * scale;
    let first = last - (dates.len() - 1) as f32 * DATE_LINE * scale;
    let text = Rect::from_min_max(v2(LEFT, TITLE_TOP) * scale, v2(size.x - 0.01 * scale, first - DATE * scale));
    print.flow(text, vec![title]);
    for (index, (text, ink)) in dates.into_iter().enumerate() {
        let at = v2(LEFT * scale, first + index as f32 * DATE_LINE * scale);
        print.words(text, at, Side::Start, Ink::printed(DATE * scale, ink), size.x - (LEFT + 0.008) * scale);
    }
    let mut right = size.x - 0.024 * scale;
    let middle = size.y - 0.027 * scale;
    if task.status() != Status::None {
        status_mark(&mut print, task.status(), v2(right, middle), 0.0095 * scale, ink);
        right -= 0.034 * scale;
    }
    if !task.notes.is_empty() {
        for line in -1..=1 {
            let y = middle + line as f32 * 0.008 * scale;
            print.line(v2(right - 0.011 * scale, y), v2(right + 0.011 * scale, y), 0.0026 * scale, SOFT_INK);
        }
    }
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
