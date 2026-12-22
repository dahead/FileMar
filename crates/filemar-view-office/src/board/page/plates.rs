//! The name plates of the projects below the calendar: a click leads to the project's board, a card dropped on one
//! joins the project, and one plate dropped on another makes the two projects one.

use super::{CalendarPage, Contents, PAGE_SIZE, Zone};
use crate::board::paper::{SOFT_INK, name_plate};
use crate::model::Project;
use crate::print::{Ink, Side};
use filemar_ui_base::geom::{Rect, V2, v2};

const LEFT: f32 = 0.085;
const RIGHT: f32 = PAGE_SIZE.x - 0.075;
const HEIGHT: f32 = 0.056;
const GAP: f32 = 0.018;
const WIDEST: f32 = 0.345;
/// The empty plate for a new project.
const EMPTY: f32 = 0.09;
/// The most plates that hang here; more could not be read.
const MOST: usize = 12;

/// Hangs the plates with their upper edges at `top`.
pub(super) fn plates(laid: &mut CalendarPage, top: f32, contents: &Contents<'_>) {
    let mut projects = contents.office.projects_by_rank();
    // Those looked for come first, so that a search also finds one without a plate.
    projects.sort_by_key(|project| !contents.search.finds_project(project));
    projects.truncate(MOST);
    let step = ((RIGHT - LEFT - EMPTY) / projects.len().max(1) as f32).min(WIDEST);
    let area = |index: usize| Rect::from_min_size(v2(LEFT + index as f32 * step, top), v2(step - GAP, HEIGHT));
    for (index, project) in projects.iter().enumerate() {
        plate(laid, area(index), project, contents);
    }
    empty_plate(laid, Rect::from_min_size(v2(LEFT + projects.len() as f32 * step, top), v2(EMPTY, HEIGHT)));
}

fn plate(laid: &mut CalendarPage, area: Rect, project: &Project, contents: &Contents<'_>) {
    let found = contents.search.finds_project(project);
    name_plate(&mut laid.print, area, project, contents.tags, found);
    laid.plates.push((area, project.id()));
    laid.zones.push((area, Zone::ShowProject(project.id())));
}

/// A dashed frame with a plus in it.
fn empty_plate(laid: &mut CalendarPage, area: Rect) {
    const DASH: f32 = 0.008;
    const RULE: f32 = 0.0015;
    let mut dashes = |from: V2, along: V2, length: f32| {
        for index in 0..=(length / (2.0 * DASH)) as usize {
            let start = 2.0 * DASH * index as f32;
            let end = (start + DASH).min(length);
            laid.print.line(from + along * start, from + along * end, RULE, SOFT_INK);
        }
    };
    let (across, down) = (v2(1.0, 0.0), v2(0.0, 1.0));
    dashes(area.min, across, area.width());
    dashes(v2(area.left(), area.bottom()), across, area.width());
    dashes(area.min, down, area.height());
    dashes(v2(area.right(), area.top()), down, area.height());
    let at = area.center() + v2(0.0, 0.013);
    laid.print.words("+", at, Side::Middle, Ink::strong(0.04, SOFT_INK), EMPTY);
    laid.zones.push((area, Zone::NewProject));
}
