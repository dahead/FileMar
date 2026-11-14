//! Plugins' nodes as favorites (API 0.9): where a level's profile offers the favorite commands, "Add to favorites"
//! keeps the selected nodes and the star keeps the shown container – with their labels and node types, so the
//! navigation pane shows them before their plugin is asked; a click opens them like the plugin's `open`. A plugin's
//! `set_favorite` names a node by its path: filemar asks its plugin what it is first.

use super::Root;
use crate::commands::{Cmd, Command};
use crate::shared::Shared;
use crate::sidebar::Row;
use crate::widgets::menu::MenuEntry;
use filemar_core::places::{self, FavoriteNode};
use filemar_plugin_host::client::Reply;
use gpui::{App, BorrowAppContext as _, Context};

impl Root {
    /// Add to / Remove from favorites while the active list shows nodes: the selected ones; false when it does not.
    pub(super) fn favorite_selected_nodes(&mut self, add: bool, cx: &mut Context<Self>) -> bool {
        let Some(list) = self.active_list().filter(|l| l.read(cx).in_vfs_level()) else { return false };
        let nodes = list.read(cx).selected_node_favorites();
        cx.update_global::<Shared, _>(|s, _| {
            for node in nodes {
                if add {
                    places::add_node(&mut s.settings.favorite_nodes, node);
                } else {
                    places::remove_node(&mut s.settings.favorite_nodes, &node.path);
                }
            }
            s.save_settings();
        });
        true
    }

    /// The star while the active list shows a plugin's container: the container becomes a favorite or stops
    /// being one; false outside a plugin's level.
    pub(super) fn toggle_container_favorite(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(node) = self.active_list().and_then(|l| l.read(cx).container_favorite()) else { return false };
        cx.update_global::<Shared, _>(|s, _| {
            if !places::remove_node(&mut s.settings.favorite_nodes, &node.path) {
                places::add_node(&mut s.settings.favorite_nodes, node);
            }
            s.save_settings();
        });
        true
    }

    /// Whether the plugin's container the active list shows is a favorite; `None` outside a plugin's level.
    pub(super) fn container_is_favorite(&self, cx: &App) -> Option<bool> {
        let list = self.active_list()?;
        let l = list.read(cx);
        l.in_vfs_level().then(|| is_favorite(&l.folder().to_string_lossy(), cx))
    }

    /// The context menu of a favorite node in the navigation pane: Open, its plugin's entries for its type, and
    /// Remove from favorites.
    pub(super) fn node_favorite_menu(&self, row: &Row, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let root = cx.weak_entity();
        let (open, gone) = (row.path.clone(), row.path.to_string_lossy().into_owned());
        let opener = root.clone();
        let mut out = vec![
            MenuEntry::item(Command::get(Cmd::Open).text(), move |window, cx| {
                let _ = opener.update(cx, |root, cx| root.open_node(open.clone(), window, cx));
            })
            .bold(),
        ];
        if let Some(entry) = &row.plugin {
            let types = [entry.node_type.as_deref().unwrap_or("")];
            let target = crate::plugins::registry::MenuTarget::Nodes { plugin: &entry.plugin, types: &types };
            let on = super::plugin_glue::Target {
                folder: row.path.parent().map_or_else(|| row.path.clone(), std::path::Path::to_path_buf),
                selection: vec![row.path.clone()],
            };
            let plugin = super::plugin_glue::menu_entries(&root, target, Some(on), cx);
            if !plugin.is_empty() {
                out.push(MenuEntry::Separator);
                out.extend(plugin);
            }
        }
        out.push(MenuEntry::Separator);
        out.push(MenuEntry::item(filemar_core::i18n::t("Remove from favorites"), move |_, cx| {
            cx.update_global::<Shared, _>(|s, _| {
                if places::remove_node(&mut s.settings.favorite_nodes, &gone) {
                    s.save_settings();
                }
            });
            cx.refresh_windows();
        }));
        out
    }

    /// How many of the selected nodes are favorites: (selected, favorites); `None` when the list shows no nodes.
    pub(super) fn selected_node_favorites(&self, cx: &App) -> Option<(usize, usize)> {
        let list = self.active_list()?;
        let l = list.read(cx);
        if !l.in_vfs_level() {
            return None;
        }
        let nodes = l.selected_node_favorites();
        Some((nodes.len(), nodes.iter().filter(|n| is_favorite(&n.path, cx)).count()))
    }
}

/// Whether the node `path` is a favorite.
pub fn is_favorite(path: &str, cx: &App) -> bool {
    Shared::get(cx).settings.favorite_nodes.iter().any(|f| f.path == path)
}

/// A plugin's `set_favorite` for the node `path`: removed at once; added once its plugin said what it is (on a
/// worker – the plugin may be the one asking).
pub fn set_by_plugin(path: String, on: bool, cx: &mut App) -> Reply {
    if !on {
        cx.update_global::<Shared, _>(|s, _| {
            if places::remove_node(&mut s.settings.favorite_nodes, &path) {
                s.save_settings();
            }
        });
        cx.refresh_windows();
        return Reply::ok(0);
    }
    let (tx, rx) = futures::channel::oneshot::channel();
    let probe = std::path::PathBuf::from(&path);
    crate::dialogs::spawn_worker("favorite node", move || {
        let found = crate::plugins::vfs::stream::node(&probe, &|| false);
        let _ = tx.send(found.ok().map(|(stat, _)| (stat.label().to_owned(), stat.node_type().to_owned())));
    });
    cx.spawn(async move |cx| {
        let Ok(Some((label, node_type))) = rx.await else { return };
        cx.update(|cx| {
            cx.update_global::<Shared, _>(|s, _| {
                if places::add_node(&mut s.settings.favorite_nodes, FavoriteNode { path, label, node_type }) {
                    s.save_settings();
                }
            });
            cx.refresh_windows();
        });
    })
    .detach();
    Reply::ok(0)
}
