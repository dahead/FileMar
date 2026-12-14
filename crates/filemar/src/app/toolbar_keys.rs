//! The command bar's keyboard: the bar takes the keyboard by Tab or F6 like the other panes, and one of its buttons
//! is the one the keys act on (a ring marks it). Left and Right go from button to button (over the ones that cannot
//! be pressed now, wrapping around), Home and End to the first and last; Enter and Space press it (a menu button
//! opens its menu with the first entry highlighted, and closing that menu gives the keyboard back to the bar), Down
//! opens a menu button's menu, Esc gives the keyboard back to the list. The filter field is a pane of its own in the
//! focus cycle, not a button here.

use super::Root;
use super::command_state::CommandStates;
use super::item_actions;
use super::menu_request::OpenedBy;
use super::menus;
use super::part::{MenuRequest, WindowRequest};
use super::toolbar::{self, ToolButton};
use super::toolbar_groups::{self, ToolStop, ToolbarItem};
use super::workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::Cmd;
use filemar_core::custom_commands::CustomCommandId;
use filemar_core::keys::Key;
use filemar_core::zoom::ZoomChange;
use filemar_ui_base::keys::Pressed;
use gpui::{App, Context, KeyDownEvent, Keystroke, Window};

/// What a key does in the command bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BarKey {
    Previous,
    Next,
    First,
    Last,
    /// Presses the button.
    Press,
    /// Opens a menu button's menu.
    Open,
    /// Gives the keyboard back to the list.
    Leave,
}

impl BarKey {
    /// What `keystroke` does here; only plain keys, with a modifier they stay shortcuts.
    fn of(keystroke: &Keystroke) -> Option<BarKey> {
        let m = keystroke.modifiers;
        if m.control || m.alt || m.shift || m.platform {
            return None;
        }
        Some(match Key::of(keystroke)? {
            Key::ArrowLeft => BarKey::Previous,
            Key::ArrowRight => BarKey::Next,
            Key::Home => BarKey::First,
            Key::End => BarKey::Last,
            Key::Enter | Key::Space => BarKey::Press,
            Key::ArrowDown => BarKey::Open,
            Key::Escape => BarKey::Leave,
            _ => return None,
        })
    }
}

/// What pressing a button does: the same as its click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Press {
    Run(Cmd),
    Menu(ToolButton),
    /// Shows or hides the shell, as the shell button does.
    Shell,
    Custom(CustomCommandId),
}

/// What pressing `stop` does now; `None` while it cannot be pressed (disabled).
pub(super) fn press(stop: ToolStop, states: &CommandStates<'_>, cx: &App) -> Option<Press> {
    let run = |cmd: Cmd| states.enabled(cmd, cx).then_some(Press::Run(cmd));
    match stop {
        ToolStop::Item(ToolbarItem::Run(button)) => run(button.cmd),
        ToolStop::Item(ToolbarItem::Menu(button)) => Some(Press::Menu(button)),
        ToolStop::Item(ToolbarItem::ZoomReset) => run(Cmd::Zoom(ZoomChange::Reset)),
        ToolStop::Item(ToolbarItem::FolderView) => {
            let state = toolbar::folder_view_state(states.read(), cx);
            let (_, cmd, _) = toolbar::folder_view_face(state);
            (state != crate::list::FolderViewState::Unavailable).then_some(Press::Run(cmd))
        }
        ToolStop::Item(ToolbarItem::Shell) => Some(Press::Shell),
        ToolStop::Item(ToolbarItem::Shelf) => Some(Press::Run(Cmd::ShowShelf)),
        ToolStop::Custom(id) => {
            let commands = &SettingsStore::read(cx).tools.custom_commands;
            let command = filemar_core::custom_commands::ready(commands).find(|c| c.id == id)?;
            item_actions::custom_applies(states.read(), command, cx).then_some(Press::Custom(id))
        }
    }
}

impl Root {
    /// A key while the command bar has the keyboard; keys it does not use go on to the window (Tab, shortcuts).
    pub(super) fn command_bar_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = BarKey::of(&e.keystroke) else { return };
        if key == BarKey::Leave {
            cx.stop_propagation();
            self.focus_list(window, cx);
            cx.notify();
            return;
        }
        let stops = toolbar_groups::stops(&self.bars.menus().tools().fit().collapsed(), cx);
        let presses: Vec<Option<Press>> = {
            let states = CommandStates::of(self, window, cx);
            stops.iter().map(|&stop| press(stop, &states, cx)).collect()
        };
        let usable = |i: usize| presses[i].is_some();
        let Some(at) = self.bars.menus().tools().cursor_in(&stops, usable) else { return };
        let n = stops.len();
        let to = match key {
            BarKey::Next => (1..n).map(|k| (at + k) % n).find(|&i| usable(i)),
            BarKey::Previous => (1..n).map(|k| (at + n - k) % n).find(|&i| usable(i)),
            BarKey::First => (0..n).find(|&i| usable(i)),
            BarKey::Last => (0..n).rev().find(|&i| usable(i)),
            BarKey::Press | BarKey::Open | BarKey::Leave => None,
        };
        if let Some(to) = to {
            self.with_part(menus::at, window, cx, |m, _| m.tools_mut().set_cursor(stops[to]));
        }
        match (key, presses[at]) {
            (BarKey::Press, Some(press)) | (BarKey::Open, Some(press @ Press::Menu(_))) => {
                self.press_tool(press, window, cx);
            }
            (BarKey::Press | BarKey::Open, _) => return,
            _ => {}
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// Does what a click on the button of `press` does; a menu opens as by the keyboard.
    fn press_tool(&mut self, press: Press, window: &mut Window, cx: &mut Context<Self>) {
        match press {
            Press::Run(cmd) => self.run_command(cmd, window, cx),
            Press::Menu(button) => {
                self.with_part(menus::at, window, cx, |m, wcx| {
                    m.tools_mut().close();
                    wcx.request(WindowRequest::Menu(MenuRequest::Tool(button, OpenedBy::Keyboard)));
                });
            }
            Press::Shell => self.with_part(workspace::at, window, cx, |w, wcx| w.shells().shell_button(wcx)),
            Press::Custom(id) => {
                self.with_part(item_actions::at, window, cx, |_, wcx| item_actions::run_custom_command(id, wcx));
            }
        }
    }
}
