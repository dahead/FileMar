//! Menu entries from the command table, above both the registry and the menu widget: a run of commands of one registry submenu becomes that submenu, with a
//! separator between its parts.

use crate::commands::{Cmd, Command};
use crate::widgets::menu::MenuEntry;

/// Submenu `label` holding `cmds` (the commands of one registry submenu, in table order), each made by `entry`, with
/// a separator where their part changes. A submenu of views is checked while it holds the view shown, so the menu
/// tells where that view is.
pub(crate) fn submenu(
    label: &'static str,
    cmds: &[&Command],
    mut entry: impl FnMut(&Command) -> MenuEntry,
) -> MenuEntry {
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
    MenuEntry::submenu(filemar_i18n::t(label), entries).checked(current_view)
}

/// The entries of `cmds` (`None`: a separator), each made by `entry`; a run of commands of one registry submenu
/// becomes that submenu.
pub(crate) fn fold(cmds: &[Option<&Command>], mut entry: impl FnMut(&Command) -> MenuEntry) -> Vec<MenuEntry> {
    let mut out = Vec::with_capacity(cmds.len());
    let mut i = 0;
    while i < cmds.len() {
        let Some(c) = cmds[i] else {
            out.push(MenuEntry::Separator);
            i += 1;
            continue;
        };
        let Some(name) = c.submenu else {
            out.push(entry(c));
            i += 1;
            continue;
        };
        let run: Vec<&Command> = cmds[i..].iter().map_while(|c| c.filter(|c| c.submenu == Some(name))).collect();
        i += run.len();
        out.push(submenu(name, &run, &mut entry));
    }
    out
}
