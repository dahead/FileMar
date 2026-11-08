//! Answering the plugins' queries (API 0.3) on the UI thread: the lists and windows from the window the user
//! works in, the clipboard (its files read on a worker, the platform's clipboard may block).

use crate::shared::Shared;
use crate::windows::Windows;
use filemar_plugin_host::client::{Clipboard, Query, QueryId, Reply};
use gpui::App;

/// The window the user works in: the most recently focused one.
pub fn recent_window(cx: &App) -> Option<gpui::WindowHandle<crate::app::Root>> {
    let windows = Windows::get(cx);
    windows.focus_order.last().and_then(|id| windows.handle_of(id)).or_else(|| windows.list.first().map(|w| w.handle))
}

pub fn answer(query: QueryId, request: Query, cx: &mut App) {
    let Some(replier) = Shared::get(cx).plugins.host().map(|h| h.replier()) else { return };
    let reply = match request {
        Query::List(which) => recent_window(cx)
            .and_then(|handle| handle.read_with(cx, |root, cx| root.plugin_list(which, cx)).ok().flatten())
            .map_or(Reply::Failed, Reply::List),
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
    };
    replier.reply(query, reply);
}
