//! What on the board the keyboard goes to ([`BoardStop`]), in the order it hangs there, and what the keys do with it.

use super::page::Zone;
use super::wall::{Wall, zone_use};
use super::{BoardUse, CALENDAR, Pinboard, Pinned, STICKY_SIZE, change, shapes, spot, spot_area};
use crate::clockwork;
use crate::keeper::keeper;
use crate::model::{Board, Page, Paging, Sheet, StickyNoteId, TaskId};
use crate::viewer::Turn;
use filemar_audio::sound::Sound;
use filemar_fs::day::WEEKDAYS;
use filemar_ui_base::geom::{Rect, V2, v2};
use gpui::App;
use gpui::space::glam::Vec3;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum BoardStop {
    Pinned(Pinned),
    /// A place of the calendar that does something.
    Zone(Zone),
}

impl BoardStop {
    /// The sheet that is thrown away with it.
    pub(crate) fn sheet(&self, board: &Pinboard) -> Option<Sheet> {
        let BoardStop::Pinned(pinned) = self else { return None };
        match pinned {
            Pinned::Task(task) => Some(Sheet::Task(*task)),
            Pinned::StickyNote(note) => Some(Sheet::StickyNote(*note)),
            Pinned::Plate(project) => Some(Sheet::Project(*project)),
            Pinned::Project(super::ProjectSheet::About) => board.shown_project().map(Sheet::Project),
            Pinned::Project(_) | Pinned::Calendar | Pinned::Mini(_) | Pinned::Path | Pinned::Pin(_) => None,
            Pinned::DateFrame | Pinned::StickyPad | Pinned::Editor => None,
        }
    }
}

impl Pinboard {
    /// All the keyboard goes to; while something is looked for, of the sheets only those found.
    pub(crate) fn stops(&self, cx: &App) -> Vec<BoardStop> {
        let Some(hung) = self.hung() else { return Vec::new() };
        let office = keeper(cx).office(cx);
        let mut pinned = Vec::new();
        match &hung.wall {
            Wall::Calendar(page) => {
                pinned.extend(page.cards.iter().map(|card| Pinned::Task(card.task)));
                pinned.extend(hung.papers.iter().map(|(_, paper)| paper.clone()));
                pinned.extend(page.plates().map(|(_, project)| Pinned::Plate(project)));
            }
            Wall::Project(_) => pinned.extend(hung.papers.iter().map(|(_, paper)| paper.clone())),
        }
        pinned.extend(self.tags.iter().map(|def| Pinned::Pin(def.id())));
        pinned.push(Pinned::StickyPad);
        let search = &self.search;
        let is_found = |pinned: &Pinned| match pinned {
            Pinned::Task(id) => office.task(*id).is_some_and(|task| search.finds_task(office, task)),
            Pinned::StickyNote(id) => {
                office.sticky_notes().find(|note| note.id() == *id).is_some_and(|note| search.finds_note(note))
            }
            Pinned::Plate(id) => office.project(*id).is_some_and(|project| search.finds_project(project)),
            // The heads of the columns do nothing.
            Pinned::Project(sheet) => !matches!(sheet, super::ProjectSheet::Head(_)),
            Pinned::Calendar | Pinned::Mini(_) | Pinned::Path | Pinned::Pin(_) => true,
            Pinned::DateFrame | Pinned::StickyPad | Pinned::Editor => true,
        };
        let mut stops: Vec<BoardStop> = Vec::new();
        for pinned in pinned.into_iter().filter(is_found) {
            let stop = BoardStop::Pinned(pinned);
            // A card on a day hangs there and is printed on the page too.
            if !stops.contains(&stop) {
                stops.push(stop);
            }
        }
        if let Wall::Calendar(page) = &hung.wall {
            // The others have keys of their own, or are the same for each day.
            let zones = page.zones().filter(|zone| match zone {
                Zone::NewProject | Zone::SwitchFreeDays => true,
                Zone::SwitchDayOff(day) => *day == self.page.at,
                Zone::Show(_) | Zone::Turn(_) | Zone::ShowProject(_) => false,
            });
            stops.extend(zones.map(BoardStop::Zone));
        }
        stops
    }

    /// The corners in the room of what is only printed on the calendar; `None` for what hangs there itself.
    pub(crate) fn printed_corners(&self, stop: &BoardStop) -> Option<[Vec3; 4]> {
        let hung = self.hung()?;
        let page = hung.wall.calendar()?;
        let area = match stop {
            BoardStop::Pinned(pinned) if hung.papers.iter().any(|(_, paper)| paper == pinned) => return None,
            BoardStop::Pinned(Pinned::Task(task)) => page.cards.iter().find(|card| card.task == *task)?.area,
            BoardStop::Pinned(Pinned::Plate(project)) => page.plates().find(|(_, other)| other == project)?.0,
            BoardStop::Pinned(_) => return None,
            BoardStop::Zone(zone) => page.zone_area(*zone)?,
        };
        let Rect { min, max } = area.translate(CALENDAR);
        Some([min, v2(max.x, min.y), max, v2(min.x, max.y)].map(|at| shapes::in_room(at, super::CALENDAR_HEIGHT)))
    }

    /// What Enter does there.
    pub(crate) fn use_of(&self, stop: &BoardStop) -> Option<BoardUse> {
        match stop {
            BoardStop::Pinned(pinned) => self.whole_use(pinned),
            BoardStop::Zone(zone) => Some(zone_use(*zone)),
        }
    }

    /// Moves a sheet one step to a side: a task to another day, or on its project's board to another status, a sticky
    /// note over the cork. Returns whether it can be moved.
    pub(crate) fn nudge(&mut self, stop: &BoardStop, turn: Turn, cx: &mut App) -> bool {
        match (stop, self.shown) {
            (BoardStop::Pinned(Pinned::Task(task)), Board::Calendar) => self.move_to_day(*task, turn, cx),
            (BoardStop::Pinned(Pinned::Task(task)), Board::Project(_)) => {
                let paging = match turn {
                    Turn::Left => Paging::Back,
                    Turn::Right => Paging::On,
                    Turn::Up | Turn::Down => return false,
                };
                let status = keeper(cx).office(cx).task(*task).and_then(|task| task.status().neighbor(paging));
                if let Some(status) = status {
                    change(cx, |office| _ = office.set_task_status(*task, status, &self.prefs.hours));
                }
            }
            (BoardStop::Pinned(Pinned::StickyNote(note)), _) => push_note(*note, turn, cx),
            (BoardStop::Pinned(_) | BoardStop::Zone(_), _) => return false,
        }
        clockwork::play(Sound::Paper, cx);
        true
    }

    /// Left and right lead to the day before and after, up and down to the week. A task without a day comes to the
    /// shown one. The calendar follows where it does not show the day.
    fn move_to_day(&mut self, id: TaskId, turn: Turn, cx: &mut App) {
        const WEEK: i32 = WEEKDAYS as i32;
        let Some(schedule) = keeper(cx).office(cx).task(id).map(|task| task.schedule) else { return };
        let beside = |at, paging| {
            let day = Page { sheet: crate::model::CalendarSheet::Day, at };
            day.turned(paging, &self.prefs.hours, self.prefs.free_days).at
        };
        let day = match (schedule.day(), turn) {
            (None, _) => self.page.at,
            (Some(day), Turn::Left) => beside(day, Paging::Back),
            (Some(day), Turn::Right) => beside(day, Paging::On),
            (Some(day), Turn::Up) => day.plus(-WEEK),
            (Some(day), Turn::Down) => day.plus(WEEK),
        };
        change(cx, |office| {
            if let Some(task) = office.task_mut(id) {
                task.schedule = task.schedule.moved_to(day);
            }
        });
        if !self.hung().and_then(|hung| hung.wall.calendar()).is_some_and(|page| page.shows(day)) {
            self.page.at = day;
        }
    }
}

fn push_note(id: StickyNoteId, turn: Turn, cx: &mut App) {
    const STEP: f32 = 0.03;
    let by = match turn {
        Turn::Left => v2(-STEP, 0.0),
        Turn::Right => v2(STEP, 0.0),
        Turn::Up => v2(0.0, -STEP),
        Turn::Down => v2(0.0, STEP),
    };
    let note = keeper(cx).office(cx).sticky_notes().find(|note| note.id() == id).map(|note| note.spot());
    let Some(corner): Option<V2> = note.map(|at| spot_area(at, STICKY_SIZE).min + by) else { return };
    change(cx, |office| _ = office.move_sticky_note(id, spot(corner, STICKY_SIZE)));
}
