//! Stepping through the choices of the command bar's Sort, Group by and View buttons without opening their menus: the mouse
//! wheel over a button (down: the next choice, up: the previous one) or a Ctrl+click (with Shift: the previous one).
//! The choices and their order are the ones of the button's menu, so both stay alike.

use super::command_state::CommandStates;
use super::toolbar::Cycle;
use crate::commands::{Cmd, Command};
use gpui::App;

/// The choice one step after (`forward`) or before the current choice of `what`, wrapping around at the ends; `None`
/// without a list or a choice.
pub(super) fn next(what: Cycle, forward: bool, states: &CommandStates<'_>, cx: &App) -> Option<Cmd> {
    let list = states.read().active_list();
    let current = match what {
        Cycle::Sort => Cmd::SortBy(super::active_list::sort_of(list.as_ref(), cx).key),
        Cycle::Group => Cmd::GroupBy(super::active_list::group_by_of(list.as_ref(), cx)),
        Cycle::View => Cmd::View(list?.read(cx).mode()),
    };
    let menu = match what {
        Cycle::Sort => super::toolbar::SORT_MENU,
        Cycle::Group => super::toolbar::GROUP_MENU,
        Cycle::View => &super::toolbar::VIEW_MENU,
    };
    // Disabled choices ("Compare" while not comparing) are stepped over: the cycle would stop at them.
    let enabled: Vec<Cmd> = menu
        .iter()
        .flatten()
        .copied()
        .filter(|&c| same_kind(c, current) && Command::get(c).shown() && states.enabled(c, cx))
        .collect();
    step(enabled.into_iter(), current, forward)
}

/// Both choose a sort key, both a grouping, or both a view.
fn same_kind(a: Cmd, b: Cmd) -> bool {
    matches!(
        (a, b),
        (Cmd::SortBy(_), Cmd::SortBy(_)) | (Cmd::GroupBy(_), Cmd::GroupBy(_)) | (Cmd::View(_), Cmd::View(_))
    )
}

/// The choice after (`forward`) or before `current`, wrapping around; the first one when `current` is none of them.
fn step(choices: impl Iterator<Item = Cmd>, current: Cmd, forward: bool) -> Option<Cmd> {
    let all: Vec<Cmd> = choices.collect();
    let i = all.iter().position(|&c| c == current);
    let n = all.len();
    match i {
        _ if n == 0 => None,
        None => all.first().copied(),
        Some(i) if forward => Some(all[(i + 1) % n]),
        Some(i) => Some(all[(i + n - 1) % n]),
    }
}
