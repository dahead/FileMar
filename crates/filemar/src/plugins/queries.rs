//! Answering the plugins' queries on the UI thread: the lists and windows, the clipboard (its files read on a
//! worker, the platform's clipboard may block) and selecting.
//!
//! Until the work packages of `docs/plugin-api-0.5-plan.md` resolve every list reference (5) and answer the other
//! API 0.5 queries (5–8), only the lists of the window the user works in can be named, selecting takes the paths'
//! names in the active list, and the other queries are `UNSUPPORTED`.

use crate::shared::Shared;
use crate::windows::Windows;
use filemar_plugin_api::abi::{PANE_TAB, SELECT_PATHS, SELECT_REPLACE};
use filemar_plugin_host::client::{Clipboard, ListRef, Query, QueryId, Reply, Select};
use gpui::App;
use std::path::Path;

/// The window the user works in: the most recently focused one.
pub fn recent_window(cx: &App) -> Option<gpui::WindowHandle<crate::app::Root>> {
    let windows = Windows::get(cx);
    windows.focus_order.last().and_then(|id| windows.handle_of(id)).or_else(|| windows.list.first().map(|w| w.handle))
}

/// The pane of `list` when it names a list of the window the user works in (`PANE_ACTIVE`, `PANE_SECOND`).
fn recent_pane(list: &ListRef) -> Option<u32> {
    (list.window.is_empty() && list.tab == 0 && list.pane != PANE_TAB).then_some(list.pane)
}

pub fn answer(query: QueryId, request: Query, cx: &mut App) {
    let Some(replier) = Shared::get(cx).plugins.host().map(|h| h.replier()) else { return };
    let reply = match request {
        Query::List(list) => match recent_pane(&list) {
            Some(pane) => recent_window(cx)
                .and_then(|handle| handle.read_with(cx, |root, cx| root.plugin_list(pane, cx)).ok().flatten())
                .map_or(Reply::NOT_FOUND, Reply::List),
            None => Reply::UNSUPPORTED,
        },
        Query::Windows => {
            let windows = Windows::get(cx);
            let focused = windows.focus_order.last().cloned();
            let handles: Vec<_> = windows.list.iter().map(|w| (w.handle, Some(&w.id) == focused.as_ref())).collect();
            let infos = handles
                .into_iter()
                .filter_map(|(handle, focused)| handle.read_with(cx, |root, cx| root.plugin_window(focused, cx)).ok())
                .collect();
            Reply::Windows(infos)
        }
        Query::Clipboard => {
            let text = cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default();
            let platform = Shared::get(cx).platform;
            crate::dialogs::spawn_worker("plugin clipboard", move || {
                let files = platform.clipboard_files().ok().flatten();
                let (files, cut) = files.map_or((Vec::new(), false), |f| {
                    (f.paths.iter().map(|p| p.to_string_lossy().into_owned()).collect(), f.cut)
                });
                replier.reply(query, Reply::Clipboard(Clipboard { text, files, cut }));
            });
            return;
        }
        Query::Select(select) => select_names(&select, cx),
        _ => Reply::UNSUPPORTED,
    };
    replier.reply(query, reply);
}

/// Selecting as API 0.4 did: the names of `paths` replace the selection of the active list.
fn select_names(select: &Select, cx: &mut App) -> Reply {
    let simple = select.mode == SELECT_REPLACE && select.what == SELECT_PATHS;
    if !simple || recent_pane(&select.list) != Some(filemar_plugin_api::abi::PANE_ACTIVE) {
        return Reply::UNSUPPORTED;
    }
    let name = |p: &str| Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let names: Vec<String> = select.paths.iter().map(|p| name(p)).collect();
    let focus = if select.focus.is_empty() { String::new() } else { name(&select.focus) };
    let Some(handle) = recent_window(cx) else { return Reply::NOT_FOUND };
    let matched = handle.update(cx, |root, _, cx| root.plugin_select(&select.folder, &names, &focus, cx));
    matched.ok().flatten().map_or(Reply::NOT_FOUND, Reply::ok)
}
