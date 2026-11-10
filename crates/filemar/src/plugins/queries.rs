//! Answering the plugins' queries on the UI thread: the information queries (`info.rs`), the clipboard (its files
//! read on a worker, the platform's clipboard may block) and selecting (`select.rs`, answered once the list is
//! loaded).
//!
//! Until work packages 7 and 8 of `docs/plugin-api-0.5-plan.md`, their queries answer `UNSUPPORTED`.

use super::info;
use crate::shared::Shared;
use filemar_plugin_host::client::{Clipboard, Query, QueryId, Reply};
use gpui::App;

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
        Query::Select(select) => return super::select::select(query, select, replier, cx),
        _ => Reply::UNSUPPORTED,
    };
    replier.reply(query, reply);
}
