//! The one project the user works on, or all that belongs to none ([`current`]). It holds for the whole office and all
//! its windows: its things lie on the desk and hang on the pinboard, the computer shows its files, and the timer
//! measures for it. Wherever another one is chosen, that goes through [`take_up`].

use crate::badge::Badge;
use crate::clockwork;
use crate::keeper::keeper;
use crate::model::{Board, ChangeId, OnDesk, ProjectId, Title};
use crate::prefs::PREFS;
use gpui::App;

pub(crate) fn current(cx: &App) -> Board {
    clockwork::prefs(cx).on_desk.board(keeper(cx).office(cx))
}

/// What the current project is known by.
pub(crate) fn badge(cx: &App) -> Badge {
    Badge::of_board(current(cx), keeper(cx).office(cx), &clockwork::host(cx).prefs(cx).tags)
}

/// Makes `board` the current one. A running timer goes on for it; the time so far belongs to the one before.
pub(crate) fn take_up(board: Board, cx: &mut App) {
    clockwork::host(cx).change_views(cx, &mut |views| PREFS.change(views, |prefs| prefs.on_desk = OnDesk::from(board)));
    clockwork::follow_current(cx);
    cx.refresh_windows();
}

/// Makes a project and takes it up; returns it with the change that made it.
pub(crate) fn start_project(name: Title, cx: &mut App) -> (ProjectId, ChangeId) {
    let id = ChangeId::new();
    let mut made = None;
    keeper(cx).change(id, &mut |office| made = Some(office.add_project(name.clone())), cx);
    let project = made.expect("the keeper runs the change");
    take_up(Board::Project(project), cx);
    (project, id)
}
