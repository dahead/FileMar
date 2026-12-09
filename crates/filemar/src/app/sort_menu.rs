//! "Sort by" as the menus, the Sort button and its stepping show it: one entry per column the active list shows,
//! in header order (the details view's columns also while another view is shown), and the column the list is
//! sorted by when it is not among them. The command table holds a sort command for every registered column.

use super::part::WinRead;
use crate::app_state::settings_store::SettingsStore;
use crate::command_menu::MenuSlot::{self, Command as Run, Separator};
use crate::commands::{Cmd, Command};
use filemar_core::settings::ColumnId;
use filemar_fs::listing::{FolderPlacement, SortDirection};
use filemar_view::rows::ListColumns;
use gpui::App;

/// The columns to sort by: the active list's, else those the default look shows in a folder.
pub(super) fn columns(read: WinRead<'_>, cx: &App) -> Vec<ColumnId> {
    if let Some(list) = read.active_list() {
        return list.read(cx).sort_columns();
    }
    let shown = &SettingsStore::read(cx).list.columns;
    crate::app::columns::registry().shown(shown, ListColumns::default()).iter().map(|spec| spec.id).collect()
}

/// `cmds` (a submenu's commands in table order) with its sort commands replaced by those of `columns` in their
/// order, where the first of them stood.
pub(super) fn with_columns(cmds: &[&'static Command], columns: &[ColumnId]) -> Vec<&'static Command> {
    let is_sort = |c: &&Command| matches!(c.id, Cmd::SortBy(_));
    let at = cmds.iter().position(is_sort).unwrap_or(0);
    let sorts = columns.iter().map(|&c| Command::get(Cmd::SortBy(c)));
    let rest = cmds.iter().copied().filter(|c| !is_sort(c));
    let mut out: Vec<&'static Command> = rest.clone().take(at).collect();
    out.extend(sorts);
    out.extend(rest.skip(at));
    out
}

/// The Sort button's menu: the direction, where the folders go, the columns, the folder sizes.
pub(super) fn button_slots(columns: &[ColumnId]) -> Vec<MenuSlot<Cmd>> {
    let mut slots = vec![
        Run(Cmd::SortDirection(SortDirection::Ascending)),
        Run(Cmd::SortDirection(SortDirection::Descending)),
        Separator,
        Run(Cmd::FolderPlacement(FolderPlacement::First)),
        Run(Cmd::FolderPlacement(FolderPlacement::Last)),
        Separator,
    ];
    slots.extend(columns.iter().map(|&c| Run(Cmd::SortBy(c))));
    slots.extend([Separator, Run(Cmd::CalculateFolderSizes)]);
    slots
}
