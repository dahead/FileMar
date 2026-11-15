//! A plugin selects items of a list (API 0.5 `select`): the list is resolved from its `ListRef`, and the answer
//! comes from the list, once it is loaded (`list/select_paths.rs`).

use super::targets::window_of;
use crate::list::select_paths::{SelectAnswer, SelectRequest, SelectWhat};
use crate::list::selection::SelectMode;
use filemar_plugin_api::abi::{SELECT_ADD, SELECT_REMOVE, SELECT_REPLACE, SELECT_TOGGLE};
use filemar_plugin_host::client::{ListRef, QueryId, Replier, Reply, Select};
use filemar_plugin_host::protocol::kinds::{SELECT_ALL, SELECT_INVERT, SELECT_NONE, SELECT_PATHS, SELECT_PATTERN};
use gpui::App;

/// Answers a `Query::Select`, now or when the list's load is done.
pub fn select(query: QueryId, select: Select, replier: Replier, cx: &mut App) {
    let Some(request) = request(&select) else { return replier.reply(query, Reply::UNSUPPORTED) };
    let (tab, pane) = (select.list.tab, select.list.pane);
    let list = window_of(&select.list, cx)
        .and_then(|handle| handle.read_with(cx, |root, _| root.plugin_list_entity(tab, pane)).ok().flatten());
    let Some(list) = list else { return replier.reply(query, Reply::NOT_FOUND) };
    let answer = SelectAnswer::new(move |matched| replier.reply(query, matched.map_or(Reply::NOT_FOUND, Reply::ok)));
    list.update(cx, |l, cx| l.plugin_select(select.folder, request, answer, cx));
}

/// `OPF_SELECT`: the list reads its folder again and then selects `paths` (those in its folder), the first one
/// focused. Nobody waits for the answer.
pub fn select_results(list: &ListRef, paths: Vec<std::path::PathBuf>, cx: &mut App) {
    let (tab, pane) = (list.tab, list.pane);
    let list = window_of(list, cx)
        .and_then(|handle| handle.read_with(cx, |root, _| root.plugin_list_entity(tab, pane)).ok().flatten());
    let Some(list) = list else { return };
    let paths: Vec<String> = paths.into_iter().map(|p| p.to_string_lossy().into_owned()).collect();
    let focus = paths.first().cloned().unwrap_or_default();
    let request = SelectRequest { mode: SelectMode::Replace, what: SelectWhat::Paths(paths), focus };
    list.update(cx, |l, cx| {
        l.refresh(cx);
        l.plugin_select(String::new(), request, SelectAnswer::new(|_| {}), cx);
    });
}

/// The request in the list's terms; `None` for an unknown mode or kind (the host refuses those already).
fn request(select: &Select) -> Option<SelectRequest> {
    let mode = match select.mode {
        SELECT_REPLACE => SelectMode::Replace,
        SELECT_ADD => SelectMode::Add,
        SELECT_REMOVE => SelectMode::Remove,
        SELECT_TOGGLE => SelectMode::Toggle,
        _ => return None,
    };
    let what = match select.what {
        SELECT_PATHS => SelectWhat::Paths(select.paths.clone()),
        SELECT_ALL => SelectWhat::All,
        SELECT_NONE => SelectWhat::None,
        SELECT_INVERT => SelectWhat::Invert,
        SELECT_PATTERN => SelectWhat::Pattern(select.pattern.clone()),
        _ => return None,
    };
    Some(SelectRequest { mode, what, focus: select.focus.clone() })
}
