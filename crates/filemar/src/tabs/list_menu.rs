//! "List all tabs" (Firefox/Chrome): a button at the right end of the tab bar whose menu lists every tab of the
//! window once, in the order of the bar: each group as a header in its color with its tabs indented below, the
//! active tab marked by an accent bar and bold text. Tabs scrolled out of the bar stay one click away. Click shows
//! the tab, middle click closes it.

use super::Tabs;
use super::menu::{Send, TabCmd};
use filemar_core::session::GroupId;
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::color::RgbaExt as _;
use gpui_popup_menu::{Chip, MenuEntry, MenuItem};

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
                let label = group.label().into_owned().into();
                let fill = group.color.to_rgba();
                let chip = Chip { fill: fill.into(), text: fill.text_on().into() };
                entries.push(MenuEntry::Header { label, chip: Some(chip) });
            }
            open_group = id_of_group;
        }
        let (activate, close, id) = (send.clone(), send.clone(), tab.id());
        let entry =
            MenuItem::new(tab.title(cx).into_owned(), move |window, cx| activate(TabCmd::Activate(id), window, cx))
                .current(i == tabs.strip().active())
                .tooltip(tab.place().to_string())
                .on_middle(move |window, cx| close(TabCmd::Close(id), window, cx));
        entries.push(if group.is_some() { entry.indented() } else { entry }.into());
    }
    entries
}
