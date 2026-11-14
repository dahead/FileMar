//! The plugins' entries in the sort and group menus (API 0.4): "Sort by <column>" for their sortable columns in the
//! command bar's Sort ▾ and View → Sort by (columns with data in the shown folder, and the one the list is sorted
//! by), "Group by <column>" for their groupable columns in View → Group by.

use super::Root;
use crate::shared::Shared;
use crate::widgets::menu::MenuEntry;
use filemar_core::tr_mark;
use gpui::{App, Context};

/// "Sort by" entries of the plugins' sortable columns for the active list.
pub(super) fn sort_entries(root: &Root, cx: &mut Context<Root>) -> Vec<MenuEntry> {
    let Some(list) = root.active_list() else { return Vec::new() };
    let columns = Shared::get(cx).plugins.view.columns().clone();
    let l = list.read(cx);
    let active = l.plugin_sort().map(str::to_owned);
    columns
        .iter()
        .filter(|c| c.sort && (l.has_plugin_column(c) || active.as_deref() == Some(c.key.as_str())))
        .map(|c| {
            let (list, key) = (list.clone(), c.key.clone());
            let checked = active.as_deref() == Some(key.as_str());
            MenuEntry::item(c.title.clone(), move |_, cx| {
                list.update(cx, |l, cx| {
                    let descending = l.plugin_sort() == Some(key.as_str()) && l.sort().descending;
                    l.set_plugin_sort(Some(key.clone()), descending, cx);
                });
            })
            .checked(checked)
        })
        .collect()
}

/// "Group by" entries of the plugins' groupable columns (checked: the active list's grouping).
pub(super) fn group_entries(root: &Root, cx: &App) -> Vec<MenuEntry> {
    let shared = Shared::get(cx);
    let list = root.active_list();
    let chosen = match &list {
        Some(l) => l.read(cx).grouping().1,
        None => shared.settings.group_by_plugin.as_str(),
    };
    shared
        .plugins
        .view
        .columns()
        .iter()
        // A field groups only the containers that show it.
        .filter(|c| c.group && (!c.field || list.as_ref().is_some_and(|l| l.read(cx).has_plugin_column(c))))
        .map(|c| {
            let key = c.key.clone();
            let checked = *chosen == key;
            let list = list.clone();
            MenuEntry::item(c.title.clone(), move |_, cx| {
                if let Some(list) = &list {
                    list.update(cx, |l, cx| l.end_own_grouping(cx));
                }
                crate::prefs::rows::update_settings(cx, |s| s.group_by_plugin.clone_from(&key));
            })
            .checked(checked)
        })
        .collect()
}

/// The plugins' entries for the submenu `submenu` of a menu bar menu ("Sort by", "Group by").
pub(super) fn submenu_entries(root: &Root, submenu: &str, cx: &mut Context<Root>) -> Vec<MenuEntry> {
    match submenu {
        tr_mark!("Sort by") => sort_entries(root, cx),
        tr_mark!("Group by") => group_entries(root, cx),
        _ => Vec::new(),
    }
}
