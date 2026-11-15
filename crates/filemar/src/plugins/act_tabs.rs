//! The plugins' blocking tab and window calls: the actions on a tab or a list (`tab_action`: column names resolved
//! here, the change applied by the window, `app/plugin_tabs.rs`), `window_action`, `run_command`, `terminal_send`
//! and `set_favorite`. The host has checked kinds and value ranges already; what exists is checked here.

use super::registry::COMMAND_PREFIX;
use super::targets::{window_named, window_of};
use crate::app::plugin_tabs::TabChange;
use crate::commands::{COMMANDS, keymap};
use crate::prefs::place_ops::{self, Kind};
use crate::shared::Shared;
use filemar_core::listing::group::GroupBy;
use filemar_core::listing::sort::{SortKey, SortOrder};
use filemar_core::settings::ViewMode;
use filemar_plugin_api::abi::{
    COLUMN_PLUGIN_PREFIX, FAVORITE_FILE, FAVORITE_FOLDER, FAVORITE_PINNED, SORT_DESCENDING, VIEW_DETAILS,
    VIEW_LARGE_ICONS, VIEW_LIST, VIEW_MEDIUM_ICONS, VIEW_TILES, WINDOW_FOCUS,
};
use filemar_plugin_host::client::{ListRef, Reply, TabAction};
use filemar_plugin_host::protocol::kinds::{
    TAB_ACTIVATE, TAB_CLOSE, TAB_NEW_GROUP, TAB_PIN, TAB_RENAME_GROUP, TAB_SET_FILTER, TAB_SET_GROUP_BY, TAB_SET_SORT,
    TAB_SET_VIEW, TAB_TO_GROUP, TAB_UNGROUP, TAB_UNPIN,
};
use gpui::App;

/// Carries out `action` of `plugin` in the window holding its tab.
pub fn tab_action(plugin: &str, action: TabAction, cx: &mut App) -> Reply {
    let change = match change(plugin, action.kind, action.group, action.text, action.value, cx) {
        Ok(change) => change,
        Err(reply) => return reply,
    };
    let ListRef { tab, pane, .. } = action.list;
    window_of(&action.list, cx)
        .and_then(|h| h.update(cx, |root, window, cx| root.plugin_tab_change(tab, pane, change, window, cx)).ok())
        .unwrap_or(Reply::NOT_FOUND)
}

/// The change a `TAB_*` kind asks for.
fn change(plugin: &str, kind: u32, group: u64, text: String, value: u32, cx: &App) -> Result<TabChange, Reply> {
    Ok(match kind {
        TAB_ACTIVATE => TabChange::Activate,
        TAB_CLOSE => TabChange::Close,
        TAB_PIN | TAB_UNPIN => TabChange::Pin(kind == TAB_PIN),
        TAB_TO_GROUP => TabChange::ToGroup(group),
        TAB_NEW_GROUP => TabChange::NewGroup(text),
        TAB_UNGROUP => TabChange::Ungroup,
        TAB_RENAME_GROUP => TabChange::RenameGroup(group, text),
        TAB_SET_VIEW => TabChange::View(view_mode(value).ok_or(Reply::UNSUPPORTED)?),
        TAB_SET_SORT => {
            let (sort, column) = sort_change(plugin, &text, value == SORT_DESCENDING, cx)?;
            TabChange::Sort(sort, column)
        }
        TAB_SET_GROUP_BY => match column(plugin, &text, cx, |c| c.group)? {
            Column::BuiltIn(name) => TabChange::Group(group_by(name).ok_or(Reply::NOT_FOUND)?, String::new()),
            Column::Plugin(key) => TabChange::Group(GroupBy::None, key),
        },
        TAB_SET_FILTER => TabChange::Filter(text),
        _ => return Err(Reply::UNSUPPORTED),
    })
}

/// The order sort column `text` names for `plugin` (`TAB_SET_SORT`, a virtual folder's sort): a built-in key, or
/// one of the plugin's sortable columns (its settings key; the order then names only the direction).
pub fn sort_change(plugin: &str, text: &str, descending: bool, cx: &App) -> Result<(SortOrder, Option<String>), Reply> {
    Ok(match column(plugin, text, cx, |c| c.sort)? {
        Column::BuiltIn(name) => (SortOrder { key: sort_key(name).ok_or(Reply::NOT_FOUND)?, descending }, None),
        Column::Plugin(key) => (SortOrder { key: SortKey::Name, descending }, Some(key)),
    })
}

/// A sort or group column as a plugin names it.
#[derive(Debug, PartialEq)]
enum Column<'a> {
    BuiltIn(&'a str),
    /// The settings key of one of the calling plugin's columns.
    Plugin(String),
}

/// `text` as a built-in column, or one of `plugin`'s columns that `fits` (`NOT_FOUND` when it has none such).
fn column<'a>(
    plugin: &str,
    text: &'a str,
    cx: &App,
    fits: fn(&super::view::PluginColumn) -> bool,
) -> Result<Column<'a>, Reply> {
    let Some(id) = text.strip_prefix(COLUMN_PLUGIN_PREFIX) else { return Ok(Column::BuiltIn(text)) };
    let key = format!("{COMMAND_PREFIX}{plugin}.{id}");
    match Shared::get(cx).plugins.view.column(&key) {
        Some(c) if fits(c) => Ok(Column::Plugin(key)),
        _ => Err(Reply::NOT_FOUND),
    }
}

/// The view of a `VIEW_*` value (not `VIEW_DEFAULT`).
pub fn view_mode(value: u32) -> Option<ViewMode> {
    Some(match value {
        VIEW_DETAILS => ViewMode::Details,
        VIEW_LIST => ViewMode::List,
        VIEW_TILES => ViewMode::Tiles,
        VIEW_MEDIUM_ICONS => ViewMode::MediumIcons,
        VIEW_LARGE_ICONS => ViewMode::LargeIcons,
        _ => return None,
    })
}

/// A built-in sort column by its API name.
pub fn sort_key(name: &str) -> Option<SortKey> {
    Some(match name {
        "name" => SortKey::Name,
        "modified" => SortKey::Modified,
        "type" => SortKey::Type,
        "size" => SortKey::Size,
        "created" => SortKey::Created,
        "accessed" => SortKey::Accessed,
        "changed" => SortKey::Changed,
        _ => return None,
    })
}

/// A built-in grouping by its API name; empty: none. Grouping by name does not exist.
pub fn group_by(name: &str) -> Option<GroupBy> {
    Some(match name {
        "" => GroupBy::None,
        "name" => return None,
        name => match sort_key(name)? {
            SortKey::Modified => GroupBy::Modified,
            SortKey::Type => GroupBy::Type,
            SortKey::Size => GroupBy::Size,
            SortKey::Created => GroupBy::Created,
            SortKey::Accessed => GroupBy::Accessed,
            SortKey::Changed => GroupBy::Changed,
            SortKey::Name => return None,
        },
    })
}

/// Focuses or closes a window (closing it like its close button: the last one may ask or go into the tray).
pub fn window_action(window: &str, kind: u32, cx: &mut App) -> Reply {
    let Some(handle) = window_named(window, cx) else { return Reply::NOT_FOUND };
    let done = handle.update(cx, |root, window, cx| {
        if kind == WINDOW_FOCUS {
            window.activate_window();
        } else {
            root.close_window(window, cx);
        }
    });
    done.map_or(Reply::NOT_FOUND, |()| Reply::ok(0))
}

/// Runs one of filemar's commands by its id in `window`.
pub fn run_command(window: &str, id: &str, cx: &mut App) -> Reply {
    let Some(cmd) = COMMANDS.iter().find(|c| keymap::id(c.id) == id).map(|c| c.id) else { return Reply::NOT_FOUND };
    window_named(window, cx)
        .and_then(|h| h.update(cx, |root, window, cx| root.plugin_run_command(cmd, window, cx)).ok())
        .unwrap_or(Reply::NOT_FOUND)
}

/// Types `text` into the active terminal of the tab `list` names.
pub fn terminal_send(list: &ListRef, text: String, cx: &mut App) -> Reply {
    let tab = list.tab;
    window_of(list, cx)
        .and_then(|h| h.update(cx, |root, _, cx| root.plugin_terminal_send(tab, text, cx)).ok())
        .unwrap_or(Reply::NOT_FOUND)
}

/// Adds or removes a favorite folder, file or node, or a pinned folder (the system's where it has them).
pub fn favorite(path: String, kind: u32, on: bool, cx: &mut App) -> Reply {
    // A node is a favorite of its own kind (API 0.9).
    if filemar_core::virtual_folder::vfs_level(std::path::Path::new(&path)).is_some() {
        return crate::app::node_favorites::set_by_plugin(path, on, cx);
    }
    let kind = match kind {
        FAVORITE_FOLDER => Kind::FavoriteFolders,
        FAVORITE_FILE => Kind::FavoriteFiles,
        FAVORITE_PINNED => Kind::Pinned,
        _ => return Reply::UNSUPPORTED,
    };
    if on {
        place_ops::add(kind, &[path], cx);
    } else {
        place_ops::remove(kind, &path, cx);
    }
    cx.refresh_windows();
    Reply::ok(0)
}

#[cfg(test)]
mod tests {
    use super::{group_by, sort_key, view_mode};
    use filemar_core::listing::group::GroupBy;
    use filemar_core::listing::sort::SortKey;

    /// Every name the API documents (`COLUMN_PLUGIN_PREFIX`) is known; grouping takes all but "name".
    #[test]
    fn built_in_column_names() {
        let names = ["name", "modified", "type", "size", "created", "accessed", "changed"];
        assert!(names.iter().all(|n| sort_key(n).is_some()));
        assert_eq!(sort_key("size"), Some(SortKey::Size));
        assert_eq!(sort_key("Size"), None);
        assert!(names[1..].iter().all(|n| group_by(n).is_some_and(|g| g != GroupBy::None)));
        assert_eq!(group_by("name"), None);
        assert_eq!(group_by(""), Some(GroupBy::None));
        assert_eq!(group_by("plugin:x"), None);
    }

    #[test]
    fn view_values_round_trip() {
        use crate::plugins::targets::view_code;
        for value in 1..=5 {
            assert_eq!(view_mode(value).map(view_code), Some(value));
        }
        assert_eq!(view_mode(0), None);
        assert_eq!(view_mode(6), None);
    }
}
