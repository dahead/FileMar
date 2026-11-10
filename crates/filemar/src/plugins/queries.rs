//! Answering the plugins' queries on the UI thread: the information queries (`info.rs`), the clipboard (its files
//! read on a worker, the platform's clipboard may block) and selecting (`select.rs`, answered once the list is
//! loaded), and the file operations' cancel, undo and redo.
//!
//! Until work package 8 of `docs/plugin-api-0.5-plan.md`, its queries answer `UNSUPPORTED`.

use super::info;
use super::targets::recent_window;
use crate::ops::Operations;
use crate::shared::Shared;
use crate::windows::Windows;
use filemar_plugin_host::client::{Clipboard, Query, QueryId, Reply};
use gpui::{App, BorrowAppContext as _};

pub fn answer(plugin: &str, query: QueryId, request: Query, cx: &mut App) {
    let Some(replier) = Shared::get(cx).plugins.host().map(|h| h.replier()) else { return };
    let reply = match request {
        Query::List(list) => info::list(&list, cx),
        Query::Selection(list) => info::selection(&list, cx),
        Query::Selections => info::selections(cx),
        Query::Windows => info::windows(cx),
        Query::Commands => info::commands(cx),
        Query::Trash => return info::trash(query, replier, cx),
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
        Query::Select(select) => return super::select::select(query, select, replier, cx),
        Query::CancelOperation(id) => {
            let cancelled = cx.has_global::<Operations>()
                && cx.update_global::<Operations, _>(|ops, _| ops.cancel_plugin(plugin, id));
            if cancelled { Reply::ok(0) } else { Reply::NOT_FOUND }
        }
        Query::Undo(window) => undo(&window, false, cx),
        Query::Redo(window) => undo(&window, true, cx),
        _ => Reply::UNSUPPORTED,
    };
    replier.reply(query, reply);
}

/// Starts undo (or redo) in `window` (empty: the window the user works in); `NOT_FOUND` when there is no such
/// window or nothing to undo.
fn undo(window: &str, redo: bool, cx: &mut App) -> Reply {
    let handle = if window.is_empty() { recent_window(cx) } else { Windows::get(cx).handle_of(window) };
    let started = handle.and_then(|h| h.update(cx, |root, window, cx| root.plugin_undo(redo, window, cx)).ok());
    if started == Some(true) { Reply::ok(0) } else { Reply::NOT_FOUND }
}
