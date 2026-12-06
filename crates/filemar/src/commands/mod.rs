//! Central command registry. Every function of the app is a [`Command`]; the menu bar, the command
//! palette, shortcuts, tooltips and (later) context menus and the shortcut settings all read this table.
//!
//! What a command *does* lives in the app (`app::commands`); this module only describes it.

mod cmd;
mod command_id;
mod fixed_key;
pub(crate) mod keymap;
mod owner;
mod table;
mod view_cmds;

pub(crate) use cmd::{Cmd, Menu};
pub(crate) use fixed_key::FixedKey;
pub(crate) use owner::{Owner, owner};
pub(crate) use table::{ALIASES, COMMANDS, Command, Kind, set_platform};

use filemar_core::keys::KeyboardShortcut;

/// `text` and the shortcut that runs `cmd` now, from the keymap (a tooltip: "Open  Enter"); `text` alone when the
/// command has no shortcut.
pub(crate) fn with_shortcut(text: &str, cmd: Cmd, cx: &gpui::App) -> String {
    match keymap::shortcut_label(cmd, cx) {
        Some(keys) => format!("{text}  {keys}"),
        None => text.to_owned(),
    }
}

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
