//! Answering the plugins' queries on the UI thread: the information queries (`info.rs`), the clipboard (its files
//! read on a worker, the platform's clipboard may block) and selecting (`select.rs`, answered once the list is
//! loaded), the file operations' cancel, undo and redo, and the tab, window, command, terminal and favorite calls
//! (`act_tabs.rs`). A plugin's `read` of another plugin's entry waits on a worker for that plugin; the asking plugin
//! can drop it ([`dropped`]), and it ends with its plugin ([`drop_reads`]).

use super::targets::window_named;
use super::{act_tabs, info};
use crate::ops::Operations;
use crate::shared::Shared;
use filemar_plugin_host::client::{Clipboard, Query, QueryId, Reply};
use gpui::{App, BorrowAppContext as _};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// A plugin's read that waits for another plugin: its query, the asking plugin and the flag that ends the wait.
type Read = (QueryId, String, Arc<AtomicBool>);

static READS: Mutex<Vec<Read>> = Mutex::new(Vec::new());

fn reads() -> std::sync::MutexGuard<'static, Vec<Read>> {
    READS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The plugin no longer waits for the reply to `query`: a read made for it ends.
pub fn dropped(query: QueryId) {
    for (_, _, stop) in reads().iter().filter(|(q, _, _)| *q == query) {
        stop.store(true, Ordering::Relaxed);
    }
}

/// `plugin` stopped (`None`: the plugin host): the reads it waits for end.
pub fn drop_reads(plugin: Option<&str>) {
    for (_, _, stop) in reads().iter().filter(|(_, p, _)| plugin.is_none_or(|plugin| plugin == p)) {
        stop.store(true, Ordering::Relaxed);
    }
}

pub fn answer(plugin: &str, query: QueryId, request: Query, cx: &mut App) {
    let Some(replier) = Shared::get(cx).plugins.host().map(|h| h.replier()) else { return };
    let reply = match request {
        Query::List(list) => info::list(plugin, &list, cx),
        Query::Nodes(list) => info::nodes(plugin, &list, cx),
        Query::Selection(list) => info::selection(plugin, &list, cx),
        Query::Selections => info::selections(plugin, cx),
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
        Query::TabAction(action) => act_tabs::tab_action(plugin, action, cx),
        Query::WindowAction { window, kind } => act_tabs::window_action(&window, kind, cx),
        Query::RunCommand { window, id } => act_tabs::run_command(&window, &id, cx),
        Query::TerminalSend { list, text } => act_tabs::terminal_send(&list, text, cx),
        Query::Favorite { path, kind, on } => act_tabs::favorite(path, kind, on, cx),
        Query::HeldNodes => Reply::Paths(super::vfs::held(plugin)),
        Query::Read { path, offset, length } => {
            // The entry's plugin answers when it can: a worker waits for it, until the asking plugin leaves.
            let stop = Arc::new(AtomicBool::new(false));
            reads().push((query, plugin.to_owned(), stop.clone()));
            crate::dialogs::spawn_worker("plugin read", move || {
                let stopped = || stop.load(Ordering::Relaxed);
                let reply = super::vfs::stream::reply(std::path::Path::new(&path), offset, length, &stopped);
                reads().retain(|(q, _, _)| *q != query);
                replier.reply(query, reply);
            });
            return;
        }
    };
    replier.reply(query, reply);
}

/// Starts undo (or redo) in `window` (empty: the window the user works in); `NOT_FOUND` when there is no such
/// window or nothing to undo.
fn undo(window: &str, redo: bool, cx: &mut App) -> Reply {
    let started =
        window_named(window, cx).and_then(|h| h.update(cx, |root, window, cx| root.plugin_undo(redo, window, cx)).ok());
    if started == Some(true) { Reply::ok(0) } else { Reply::NOT_FOUND }
}
