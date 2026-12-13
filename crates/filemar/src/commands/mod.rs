//! Central command registry. Every function of the app is a [`Command`]; the menu bar, the command
//! palette, shortcuts, tooltips and (later) context menus and the shortcut settings all read this table.
//!
//! What a command *does* lives in the app (`app::commands`); this module only describes it.

mod cmd;
mod command;
mod command_id;
mod fixed_key;
pub(crate) mod keymap;
mod owner;
mod scope;
mod slots;
mod submenu;
mod table;
mod view_cmds;

pub(crate) use cmd::{Cmd, Menu};
pub(crate) use command::{Command, Kind, set_platform};
pub(crate) use fixed_key::FixedKey;
pub(crate) use owner::{Owner, owner};
pub(crate) use slots::{TabSlot, TagSlot};
pub(crate) use submenu::Submenu;
pub(crate) use table::{ALIASES, COMMANDS};

use filemar_core::keys::KeyboardShortcut;

/// The command a second shortcut ([`ALIASES`]: Ctrl+F4, F3, Ctrl+R …) stands for: only while that command keeps its
/// default shortcut and no command took the keys; of several, the first that is `enabled` now (F3 goes to the FSN
/// view's next match while it has one, else to the filter).
pub(crate) fn alias_command(
    shortcut: KeyboardShortcut,
    enabled: impl Fn(Cmd) -> bool,
    cx: &gpui::App,
) -> Option<&'static Command> {
    if keymap::command_for(shortcut, cx).is_some() {
        return None;
    }
    ALIASES
        .iter()
        .filter(|(_, alias)| *alias == shortcut)
        .map(|(cmd, _)| Command::get(*cmd))
        .find(|c| c.shown() && keymap::shortcut(c.id, cx) == c.default_shortcut && enabled(c.id))
}

/// Whether `shortcut` switches tabs (Next tab / Previous tab, by the user's shortcut or a second one such as
/// Ctrl+PageDown): what has the keyboard (a list and its view, a terminal) leaves such a key to the window, even
/// where it uses the key without Ctrl.
pub(crate) fn switches_tab(shortcut: KeyboardShortcut, cx: &gpui::App) -> bool {
    let command = keymap::command_for(shortcut, cx).or_else(|| alias_command(shortcut, |_| true, cx));
    command.is_some_and(|c| matches!(c.id, Cmd::NextTab | Cmd::PreviousTab))
}
