//! Answering the plugins' queries on the UI thread: the information queries (`info.rs`), the clipboard (its files
//! read on a worker, the platform's clipboard may block) and selecting.
//!
//! Until work package 6 of `docs/plugin-api-0.5-plan.md`, selecting takes the paths' names in the active list of
//! the window the user works in; the queries of packages 7 and 8 answer `UNSUPPORTED`.

use super::info;
use super::targets::recent_window;
use crate::shared::Shared;
use filemar_plugin_api::abi::{PANE_ACTIVE, SELECT_PATHS, SELECT_REPLACE};
use filemar_plugin_host::client::{Clipboard, Query, QueryId, Reply, Select};
use gpui::App;
use std::path::Path;

pub fn answer(query: QueryId, request: Query, cx: &mut App) {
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
        Query::Select(select) => select_names(&select, cx),
        _ => Reply::UNSUPPORTED,
    };
    replier.reply(query, reply);
}

/// Selecting as API 0.4 did: the names of `paths` replace the selection of the active list.
fn select_names(select: &Select, cx: &mut App) -> Reply {
    let simple = select.mode == SELECT_REPLACE && select.what == SELECT_PATHS;
    let list = &select.list;
    if !simple || !list.window.is_empty() || list.tab != 0 || list.pane != PANE_ACTIVE {
        return Reply::UNSUPPORTED;
    }
    let name = |p: &str| Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let names: Vec<String> = select.paths.iter().map(|p| name(p)).collect();
    let focus = if select.focus.is_empty() { String::new() } else { name(&select.focus) };
    let Some(handle) = recent_window(cx) else { return Reply::NOT_FOUND };
    let matched = handle.update(cx, |root, _, cx| root.plugin_select(&select.folder, &names, &focus, cx));
    matched.ok().flatten().map_or(Reply::NOT_FOUND, Reply::ok)
}
