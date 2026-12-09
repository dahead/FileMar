//! Stepping through the choices of the command bar's Sort, Group by and View buttons without opening their menus: the mouse
//! wheel over a button (down: the next choice, up: the previous one) or a Ctrl+click (with Shift: the previous one).
//! The choices and their order are the ones of the button's menu, so both stay alike.

use super::command_state::CommandStates;
use super::toolbar::Cycle;
use crate::command_menu::MenuSlot;
use crate::commands::{Cmd, Command};
use filemar_core::step::Step;
use gpui::App;

/// The choice one step after or before the current choice of `what`, wrapping around at the ends; `None` without a
/// list or a choice.
pub(super) fn next(what: Cycle, step: Step, states: &CommandStates<'_>, cx: &App) -> Option<Cmd> {
    let list = states.read().active_list();
    let current = match what {
        Cycle::Sort => Cmd::SortBy(super::active_list::sort_of(list.as_ref(), cx).key),
        Cycle::Group => Cmd::GroupBy(super::active_list::group_by_of(list.as_ref(), cx)),
        Cycle::View => Cmd::View(list?.read(cx).mode()),
    };
    let sort_slots;
    let menu = match what {
        Cycle::Sort => {
            sort_slots = super::sort_menu::button_slots(&super::sort_menu::columns(states.read(), cx));
            &sort_slots
        }
        Cycle::Group => super::toolbar::GROUP_MENU,
        Cycle::View => &super::toolbar::VIEW_MENU[..],
    };
    // Disabled choices are stepped over: the cycle would stop at them.
    let enabled: Vec<Cmd> = menu
        .iter()
        .filter_map(MenuSlot::command)
        .copied()
        .filter(|&c| same_kind(c, current) && Command::get(c).shown() && states.enabled(c, cx))
        .collect();
    step_from(enabled.into_iter(), current, step)
}

/// Both choose a sort key, both a grouping, or both a view.
fn same_kind(a: Cmd, b: Cmd) -> bool {
    matches!(
        (a, b),
        (Cmd::SortBy(_), Cmd::SortBy(_)) | (Cmd::GroupBy(_), Cmd::GroupBy(_)) | (Cmd::View(_), Cmd::View(_))
    )
}

/// The choice one `step` from `current`, wrapping around; the first one when `current` is none of them.
fn step_from(choices: impl Iterator<Item = Cmd>, current: Cmd, step: Step) -> Option<Cmd> {
    let all: Vec<Cmd> = choices.collect();
    match all.iter().position(|&c| c == current) {
        _ if all.is_empty() => None,
        None => all.first().copied(),
        Some(i) => Some(all[step.wrapping(i, all.len())]),
    }
}
