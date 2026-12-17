//! Menu entries from the command table, above both the table and the menu widget: an entry that runs a command with
//! its label, shortcut and, for a view's mode, the mode's icon ([`item`]), and a run of commands of one submenu folded into that submenu ([`fold`]), with a
//! separator between its parts.

use crate::commands::{Cmd, Command, keymap};
use filemar_ui_base::keys::AsKeystroke;
use gpui::{App, Window};
use gpui_popup_menu::{MenuEntry, MenuItem, Submenu};

/// A place in a list of menu entries: a command, or a separator between commands.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuSlot<C> {
    Command(C),
    Separator,
}

impl<C> MenuSlot<C> {
    /// The command; `None` for a separator.
    pub(crate) fn command(&self) -> Option<&C> {
        match self {
            MenuSlot::Command(c) => Some(c),
            MenuSlot::Separator => None,
        }
    }
}

/// An entry that does `action`, worded as `command` with the shortcut that runs it now; a view's mode shows the icon
/// the View button shows for it.
pub(crate) fn item(command: &Command, action: impl Fn(&mut Window, &mut App) + 'static, cx: &App) -> MenuItem {
    let entry =
        MenuItem::new(command.text(), action).shortcut(keymap::applying(command.id, cx).map(AsKeystroke::keystroke));
    let icon = match command.id {
        Cmd::View(mode) => crate::app::views::registry().icon_of(mode).map(crate::widgets::mode_icon),
        _ => None,
    };
    match icon {
        Some(icon) => entry.icon(icon),
        None => entry,
    }
}

/// Submenu `text` holding `cmds` (in table order), each made by `entry`, with a separator where their part changes.
/// A submenu of views is checked while it holds the view shown, so the menu tells where that view is.
pub(crate) fn submenu(text: &str, cmds: &[&Command], mut entry: impl FnMut(&Command) -> MenuEntry) -> MenuEntry {
    let mut entries = Vec::with_capacity(cmds.len() + 2);
    let mut current_view = false;
    for (i, c) in cmds.iter().enumerate() {
        if i > 0 && cmds[i - 1].part != c.part {
            entries.push(MenuEntry::Separator);
        }
        let e = entry(c);
        current_view |= matches!(c.id, Cmd::View(_)) && e.is_checked();
        entries.push(e);
    }
    Submenu::new(text.to_owned(), entries).checked(current_view).into()
}

/// The entries of `slots`, each command made by `entry`; a run of commands of one submenu becomes that submenu.
pub(crate) fn fold(slots: &[MenuSlot<&Command>], mut entry: impl FnMut(&Command) -> MenuEntry) -> Vec<MenuEntry> {
    let mut out = Vec::with_capacity(slots.len());
    let mut i = 0;
    while i < slots.len() {
        let c = match slots[i] {
            MenuSlot::Separator => {
                out.push(MenuEntry::Separator);
                i += 1;
                continue;
            }
            MenuSlot::Command(c) => c,
        };
        let Some(submenu) = c.submenu else {
            out.push(entry(c));
            i += 1;
            continue;
        };
        let run: Vec<&Command> =
            slots[i..].iter().map_while(|s| s.command().copied().filter(|c| c.submenu == Some(submenu))).collect();
        i += run.len();
        out.push(self::submenu(submenu.text(), &run, &mut entry));
    }
    out
}
