//! "List all tabs" (Firefox/Chrome): a button at the right end of the tab bar whose menu lists every tab of the
//! window – with its group color – so tabs scrolled out of the bar stay one click away. Click shows the tab, middle
//! click closes it.

use super::Tabs;
use super::menu::{Send, TabCmd, rgb};
use crate::widgets::menu::MenuEntry;

/// The menu's entries: one per tab, the active one checked.
pub fn entries(tabs: &Tabs, send: &Send, cx: &gpui::App) -> Vec<MenuEntry> {
    tabs.tabs
        .iter()
        .enumerate()
        .map(|(i, tab)| {
            let (activate, close, id) = (send.clone(), send.clone(), tab.id);
            let mut entry = MenuEntry::item(tab.title(cx).into_owned(), move |window, cx| {
                activate(TabCmd::Activate(id), window, cx)
            })
            .checked(i == tabs.active)
            .tooltip(tab.path.to_string_lossy().into_owned())
            .on_middle(move |window, cx| close(TabCmd::Close(id), window, cx));
            if let Some(group) = tabs.group_of(i) {
                entry = entry.dot(rgb(group.color));
            }
            entry
        })
        .collect()
}

/// Tooltip of the button: "List all tabs  Ctrl+Shift+A".
pub fn tooltip() -> String {
    let label = filemar_core::i18n::t("List all tabs");
    match crate::commands::Command::get(crate::commands::Cmd::ListAllTabs).shortcut_label() {
        Some(s) => format!("{label}  {s}"),
        None => label.to_owned(),
    }
}
