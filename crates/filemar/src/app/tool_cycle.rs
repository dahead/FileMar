//! Stepping through the choices of the command bar's Sort, Group by and View buttons without opening their menus: the mouse
//! wheel over a button (down: the next choice, up: the previous one) or a Ctrl+click (with Shift: the previous one).
//! The choices and their order are the ones of the button's menu, so both stay alike.

use super::Root;
use crate::commands::{Cmd, Command};
use crate::theme::metrics as m;
use gpui::{Context, ScrollDelta, ScrollWheelEvent, Window, px};

/// What a button steps through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cycle {
    Sort,
    Group,
    View,
}

impl Root {
    /// One step to the next (`forward`) or previous choice of `what`, wrapping around at the ends.
    pub(super) fn cycle(&mut self, what: Cycle, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let current = match what {
            Cycle::Sort => Cmd::SortBy(self.active_sort(cx).key),
            Cycle::Group => Cmd::GroupBy(self.active_group_by(cx)),
            Cycle::View => match self.active_list() {
                Some(list) => Cmd::View(list.read(cx).mode()),
                None => return,
            },
        };
        let menu = match what {
            Cycle::Sort => super::toolbar::SORT_MENU,
            Cycle::Group => super::toolbar::GROUP_MENU,
            Cycle::View => super::toolbar::VIEW_MENU,
        };
        // Disabled choices ("Compare" while not comparing) are stepped over: the cycle would stop at them.
        let enabled: Vec<Cmd> = menu
            .iter()
            .flatten()
            .copied()
            .filter(|&c| same_kind(c, current) && Command::get(c).shown() && self.command_enabled(c, cx))
            .collect();
        let Some(next) = step(enabled.into_iter(), current, forward) else { return };
        self.run_command(next, window, cx);
    }

    /// The mouse wheel over the button of `what`: one step per notch (touchpads: per row height scrolled).
    pub(super) fn cycle_wheel(
        &mut self,
        what: Cycle,
        e: &ScrollWheelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let steps = match e.delta {
            ScrollDelta::Lines(lines) => {
                self.tool_wheel = 0.0;
                -lines.y.signum() as i32
            }
            ScrollDelta::Pixels(_) => {
                self.tool_wheel -= f32::from(e.delta.pixel_delta(px(m::LIST_ROW_HEIGHT)).y);
                let steps = (self.tool_wheel / m::LIST_ROW_HEIGHT).trunc();
                self.tool_wheel -= steps * m::LIST_ROW_HEIGHT;
                steps as i32
            }
        };
        for _ in 0..steps.unsigned_abs() {
            self.cycle(what, steps > 0, window, cx);
        }
    }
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

#[cfg(test)]
mod tests {
    use super::{Cmd, step};
    use filemar_core::listing::sort::SortKey;

    const KEYS: [Cmd; 3] = [Cmd::SortBy(SortKey::Name), Cmd::SortBy(SortKey::Modified), Cmd::SortBy(SortKey::Size)];

    #[test]
    fn steps_wrap_around_at_both_ends() {
        let last = Cmd::SortBy(SortKey::Size);
        let first = Cmd::SortBy(SortKey::Name);
        assert_eq!(
            (step(KEYS.into_iter(), last, true), step(KEYS.into_iter(), first, false)),
            (Some(first), Some(last))
        );
    }

    #[test]
    fn an_unknown_current_choice_starts_at_the_first() {
        assert_eq!(step(KEYS.into_iter(), Cmd::SortBy(SortKey::Created), true), Some(KEYS[0]));
    }
}
