//! Answers to the plugins' information queries (API 0.5): a list, its selection, every selection, the windows,
//! filemar's commands and the trash (read on a worker: listing it may block).

use super::targets::{recent_window, window_of};
use crate::commands::{COMMANDS, keymap};
use crate::list::{Budget, MAX_REPLY_TEXT, TooLarge};
use crate::shared::Shared;
use crate::windows::Windows;
use filemar_plugin_host::client::{CommandInfo, ListRef, LogLevel, QueryId, Replier, Reply, TrashItem};
use gpui::App;

/// `FAILED` for a reply larger than [`MAX_REPLY_TEXT`]; the plugin's log says why.
fn too_large(plugin: &str, call: &str, cx: &App) -> Reply {
    let text = format!("{call}: too large to hand over (more than {} MB of names and paths)", MAX_REPLY_TEXT >> 20);
    Shared::get(cx).plugins.push_log(plugin.to_owned(), LogLevel::Warn, text);
    Reply::FAILED
}

/// The state of the list of nodes `list` names; `UNSUPPORTED` for a list of files.
pub fn nodes(plugin: &str, list: &ListRef, cx: &App) -> Reply {
    let info = window_of(list, cx)
        .and_then(|h| h.read_with(cx, |r, cx| r.plugin_node_list(list.tab, list.pane, cx)).ok().flatten());
    match info {
        None => Reply::NOT_FOUND,
        Some(None) => Reply::UNSUPPORTED,
        Some(Some(Ok(info))) => Reply::Nodes(Box::new(info)),
        Some(Some(Err(TooLarge))) => too_large(plugin, "get_node_list", cx),
    }
}

/// The state of the list of files `list` names; `UNSUPPORTED` for a list that shows nodes (their state is read
/// as nodes).
pub fn list(plugin: &str, list: &ListRef, cx: &App) -> Reply {
    let window = window_of(list, cx);
    let nodes = window.and_then(|h| h.read_with(cx, |r, cx| r.plugin_list_shows_nodes(list.tab, list.pane, cx)).ok());
    if nodes.flatten() == Some(true) {
        return Reply::UNSUPPORTED;
    }
    let info = window.and_then(|h| h.read_with(cx, |r, cx| r.plugin_list(list.tab, list.pane, cx)).ok().flatten());
    match info {
        None => Reply::NOT_FOUND,
        Some(Ok(info)) => Reply::List(info),
        Some(Err(TooLarge)) => too_large(plugin, "get_list", cx),
    }
}

/// The selection of the list `list` names.
pub fn selection(plugin: &str, list: &ListRef, cx: &App) -> Reply {
    let Some(handle) = window_of(list, cx) else { return Reply::NOT_FOUND };
    let recent = recent_window(cx) == Some(handle);
    let info = handle.read_with(cx, |root, cx| root.plugin_selection(list.tab, list.pane, recent, cx)).ok().flatten();
    match info {
        None => Reply::NOT_FOUND,
        Some(Ok(info)) => Reply::Selections(vec![info]),
        Some(Err(TooLarge)) => too_large(plugin, "get_selection", cx),
    }
}

/// The selections of every list of every window, windows in the order they were opened.
pub fn selections(plugin: &str, cx: &App) -> Reply {
    let recent = recent_window(cx);
    let (mut out, mut budget) = (Vec::new(), Budget::default());
    for handle in handles(cx) {
        let read =
            handle.read_with(cx, |root, cx| root.plugin_selections(recent == Some(handle), &mut out, &mut budget, cx));
        if let Ok(Err(TooLarge)) = read {
            return too_large(plugin, "get_selections", cx);
        }
    }
    Reply::Selections(out)
}

/// Every window with its tabs.
pub fn windows(cx: &App) -> Reply {
    let recent = recent_window(cx);
    let infos = handles(cx)
        .into_iter()
        .filter_map(|h| h.read_with(cx, |root, cx| root.plugin_window(recent == Some(h), cx)).ok());
    Reply::Windows(infos.collect())
}

fn handles(cx: &App) -> Vec<gpui::WindowHandle<crate::app::Root>> {
    Windows::get(cx).list.iter().map(|w| w.handle).collect()
}

/// filemar's commands as the command palette offers them, enabled as in the window the user works in.
pub fn commands(cx: &App) -> Reply {
    let window = recent_window(cx);
    let commands = COMMANDS
        .iter()
        .filter(|c| c.shown())
        .map(|c| CommandInfo {
            id: keymap::id(c.id),
            title: c.text().to_owned(),
            shortcut: keymap::shortcut(c.id).map(keymap::format).unwrap_or_default(),
            enabled: window
                .and_then(|h| h.read_with(cx, |root, cx| root.command_enabled(c.id, cx)).ok())
                .unwrap_or(false),
        })
        .collect();
    Reply::Commands(commands)
}

/// Lists the trash on a worker and replies from there: `FAILED` when it cannot be read.
pub fn trash(query: QueryId, replier: Replier, cx: &App) {
    let platform = Shared::get(cx).platform;
    crate::dialogs::spawn_worker("plugin trash", move || {
        let reply = match platform.trash_items() {
            Ok(entries) => Reply::Trash(
                entries
                    .into_iter()
                    .map(|e| TrashItem {
                        id: platform.trash_id_text(&e.id),
                        original_path: crate::list::path_text(e.original),
                        deleted: e.deleted,
                        size: e.size,
                        directory: e.is_dir,
                    })
                    .collect(),
            ),
            Err(_) => Reply::FAILED,
        };
        replier.reply(query, reply);
    });
}
