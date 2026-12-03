//! "List all tabs" (Firefox/Chrome): a button at the right end of the tab bar whose menu lists every tab of the
//! window once, in the order of the bar: each group as a header in its color with its tabs indented below, the
//! active tab marked by an accent bar and bold text. Tabs scrolled out of the bar stay one click away. Click shows
//! the tab, middle click closes it.

use super::Tabs;
use super::menu::{Send, TabCmd};
use crate::widgets::menu::MenuEntry;
use filemar_core::session::GroupId;
use filemar_ui_base::color::RgbExt as _;

/// The menu's entries: a header per group, one entry per tab.
pub(crate) fn entries(tabs: &Tabs, send: &Send, cx: &gpui::App) -> Vec<MenuEntry> {
    let mut entries = Vec::with_capacity(tabs.strip().tabs().len() + tabs.strip().groups().all().len());
    let mut open_group: Option<&GroupId> = None;
    for (i, tab) in tabs.strip().tabs().iter().enumerate() {
        let group = tabs.strip().group_of(i);
        let id_of_group = group.map(|g| &g.id);
        if id_of_group != open_group {
            // An ungrouped tab after a group is set apart, so it does not read as the group's last member.
            if open_group.is_some() && group.is_none() {
                entries.push(MenuEntry::Separator);
            }
            if let Some(group) = group {
                let name =
                    if group.name.is_empty() { filemar_i18n::t("common.group").to_owned() } else { group.name.clone() };
                entries.push(MenuEntry::Header { label: name.into(), color: Some(group.color.to_rgba()) });
            }
            open_group = id_of_group;
        }
        let (activate, close, id) = (send.clone(), send.clone(), tab.id());
        let entry =
            MenuEntry::item(tab.title(cx).into_owned(), move |window, cx| activate(TabCmd::Activate(id), window, cx))
                .current(i == tabs.strip().active())
                .tooltip(tab.path().to_string_lossy().into_owned())
                .on_middle(move |window, cx| close(TabCmd::Close(id), window, cx));
        entries.push(if group.is_some() { entry.indented() } else { entry });
    }
    entries
}

/// Tooltip of the button: "List all tabs  Ctrl+Shift+A".
pub(crate) fn tooltip(cx: &gpui::App) -> String {
    let label = filemar_i18n::t("common.list_all_tabs");
    match crate::commands::keymap::shortcut_label(crate::commands::Cmd::ListAllTabs, cx) {
        Some(s) => format!("{label}  {s}"),
        None => label.to_owned(),
    }
}
