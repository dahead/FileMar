//! What hangs on the board ([`Wall`]): the calendar with the projects' name plates, or the board of one project.

use super::hook::Hook;
use super::page::{CalendarPage, PAGE_SIZE, Zone};
use super::paper::LOOSE_CARD;
use super::project::ProjectBoard;
use super::{BoardUse, CALENDAR, CORK_AREA, spot};
use crate::model::{Appointment, ProjectId, Schedule};
use filemar_fs::path::ItemPath;
use filemar_ui_base::geom::{Rect, V2};

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Wall {
    Calendar(CalendarPage),
    Project(ProjectBoard),
}

/// What a click on a place of the calendar does.
pub(super) fn zone_use(zone: Zone) -> BoardUse {
    match zone {
        Zone::Show(page) => BoardUse::Show(page),
        Zone::Turn(paging) => BoardUse::Turn(paging),
        Zone::SwitchFreeDays => BoardUse::SwitchFreeDays,
        Zone::SwitchDayOff(day) => BoardUse::SwitchDayOff(day),
        Zone::ShowProject(project) => BoardUse::ShowProject(project),
        Zone::NewProject => BoardUse::NewProject,
    }
}

impl Wall {
    pub(super) fn calendar(&self) -> Option<&CalendarPage> {
        match self {
            Wall::Calendar(page) => Some(page),
            Wall::Project(_) => None,
        }
    }

    /// What a click on the calendar at `at` does.
    pub(super) fn use_at(&self, at: V2) -> Option<BoardUse> {
        self.calendar()?.zone_at(at - CALENDAR).map(zone_use)
    }

    /// The project's file named at `at`.
    pub(super) fn file_at(&self, at: V2) -> Option<&ItemPath> {
        match self {
            Wall::Calendar(_) => None,
            Wall::Project(board) => board.file_at(at),
        }
    }

    /// The name plate at `at`, and where on the board it hangs.
    pub(super) fn plate_at(&self, at: V2) -> Option<(Rect, ProjectId)> {
        let (area, project) = self.calendar()?.plate_at(at - CALENDAR)?;
        Some((area.translate(CALENDAR), project))
    }

    /// The project whose name is at `at`: on its name plate, or on the sheet about it.
    pub(super) fn project_at(&self, at: V2) -> Option<ProjectId> {
        match self {
            Wall::Calendar(_) => self.plate_at(at).map(|(_, project)| project),
            Wall::Project(board) => board.is_about(at).then_some(board.project),
        }
    }

    /// Where a task hangs that is let go with the pointer at `at` and its upper left corner at `corner`; `before` is
    /// the appointment it had. `None` where nothing can hang.
    pub(super) fn hook_at(&self, at: V2, before: Option<Appointment>, corner: V2) -> Option<Hook> {
        let page = match self {
            Wall::Calendar(page) => page,
            Wall::Project(board) => return board.hook_at(at),
        };
        if let Some((_, project)) = self.plate_at(at) {
            return Some(Hook::Plate(project));
        }
        if let Some(field) = page.field_at(at - CALENDAR) {
            return Some(Hook::Schedule(Schedule::Planned(field.appointment(before, corner.y - CALENDAR.y))));
        }
        let on_calendar = Rect::from_min_size(CALENDAR, PAGE_SIZE).contains(at);
        let loose = CORK_AREA.contains(at) && !on_calendar;
        loose.then(|| Hook::Schedule(Schedule::Loose(spot(corner, LOOSE_CARD))))
    }
}
