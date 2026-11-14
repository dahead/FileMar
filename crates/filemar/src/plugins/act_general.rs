//! Smaller plugin actions: the clipboard, dialogs, expiring notifications and searching a list.

use super::targets::{recent_window, window_of};
use crate::dialogs::plugin_dialog::PluginDialog;
use crate::list::search::Scope;
use crate::shared::Shared;
use filemar_core::i18n::t;
use filemar_plugin_api::abi::{DIALOG_CLOSE, SEARCH_CONTENTS, SEARCH_SUBFOLDERS};
use filemar_plugin_host::client::{Clipboard, Dialog, Event, Search};
use gpui::{App, AppContext as _, BorrowAppContext as _, ClipboardItem};
use std::path::PathBuf;

pub(super) fn set_clipboard(clipboard: Clipboard, cx: &mut App) {
    if clipboard.files.is_empty() {
        cx.write_to_clipboard(ClipboardItem::new_string(clipboard.text));
        return;
    }
    let platform = Shared::get(cx).platform;
    let paths: Vec<PathBuf> = clipboard.files.iter().map(PathBuf::from).collect();
    crate::dialogs::spawn_worker("plugin clipboard", move || {
        if let Err(e) = platform.set_clipboard_files(&paths, clipboard.cut) {
            crate::notice::error(filemar_core::tf!("The files cannot be put on the clipboard: {}", e));
        }
    });
}

pub(super) fn show_dialog(plugin: String, id: u64, dialog: Dialog, cx: &mut App) {
    let cancelled = Event::Dialog { id, button: -1, text: String::new(), choice: -1, values: Vec::new() };
    let Some(handle) = recent_window(cx) else {
        Shared::get(cx).plugins.send_event(&plugin, cancelled);
        return;
    };
    let name = Shared::get(cx).plugins.name(&plugin);
    let owner = plugin.clone();
    let shown = handle.update(cx, move |root, window, cx| {
        // Another dialog has the window: the plugin's is answered as cancelled rather than replacing it.
        if root.has_dialog() {
            return false;
        }
        let view = cx.new(|cx| {
            let mut view = PluginDialog::new(dialog, id, &owner, name, window, cx);
            let plugin = owner.clone();
            view.set_on_change(move |field, value, cx| {
                let event = Event::DialogChanged { id, field: field.to_owned(), value: value.to_owned() };
                Shared::get(cx).plugins.send_event(&plugin, event);
            });
            view
        });
        root.open_plugin_dialog(
            view,
            move |_, answer, _, cx| {
                let to_i64 = |v: Option<usize>| v.and_then(|v| i64::try_from(v).ok()).unwrap_or(-1);
                let (button, choice) = (to_i64(answer.button), to_i64(answer.choice));
                let (text, values) = (answer.text.clone(), answer.values.clone());
                let event = Event::Dialog { id, button, text, choice, values };
                Shared::get(cx).plugins.send_event(&owner, event);
            },
            window,
            cx,
        );
        true
    });
    if !shown.unwrap_or(false) {
        let text = t("A plugin's dialog was not shown because another dialog is open.").to_owned();
        let _ = handle.update(cx, |root, _, cx| root.show_message(text, true, cx));
        Shared::get(cx).plugins.send_event(&plugin, cancelled);
    }
}

/// The plugin's word on its open form `id` kept open (`DIALOG_BUSY` / `DIALOG_ERROR` / `DIALOG_CLOSE`).
pub(super) fn dialog_state(plugin: &str, id: u64, state: u32, text: &str, cx: &mut App) {
    let handles: Vec<_> = crate::windows::Windows::get(cx).list.iter().map(|w| w.handle).collect();
    for handle in handles {
        let found = handle.update(cx, |root, window, cx| {
            let Some(dialog) = root.plugin_dialog().filter(|d| d.read(cx).is(id, plugin)) else { return false };
            if state == DIALOG_CLOSE {
                root.close_dialog(window, cx);
            } else {
                dialog.update(cx, |d, cx| d.set_state(state, text, cx));
            }
            true
        });
        if found.unwrap_or(false) {
            return;
        }
    }
}

/// Shows the plugin's error for a field of its open form `id` (in whichever window has it).
pub(super) fn field_error(plugin: &str, id: u64, field: &str, text: &str, cx: &mut App) {
    let handles: Vec<_> = crate::windows::Windows::get(cx).list.iter().map(|w| w.handle).collect();
    for handle in handles {
        let dialog = handle.read_with(cx, |root, cx| root.plugin_dialog().filter(|d| d.read(cx).is(id, plugin)));
        if let Ok(Some(dialog)) = dialog {
            dialog.update(cx, |d, cx| d.set_field_error(field, text, cx));
            return;
        }
    }
}

/// Repaints the windows when the oldest notification expires.
pub(super) fn expire_notes_later(cx: &mut App) {
    cx.spawn(async move |cx| {
        cx.background_executor().timer(super::notes::NOTE_LIFETIME + std::time::Duration::from_millis(50)).await;
        cx.update(|cx| {
            cx.update_global::<Shared, _>(|s, _| s.plugins.notes.expire(std::time::Instant::now()));
            cx.refresh_windows();
        });
    })
    .detach();
}

/// Searches the list `search` names: it shows `folder` first (if given and another), then filters or searches it
/// like the search box. A tab without a list (never shown, a terminal) is left alone.
pub(super) fn start_search(search: Search, cx: &mut App) {
    let (tab, pane) = (search.list.tab, search.list.pane);
    let list = window_of(&search.list, cx)
        .and_then(|handle| handle.read_with(cx, |root, _| root.plugin_list_entity(tab, pane)).ok().flatten());
    let Some(list) = list else { return };
    let scope = match search.scope {
        SEARCH_SUBFOLDERS => Scope::Subfolders,
        SEARCH_CONTENTS => Scope::Contents,
        _ => Scope::Folder,
    };
    let case = Shared::get(cx).platform.path_case();
    list.update(cx, |l, cx| {
        if !search.folder.is_empty() && !case.eq(&search.folder, &l.folder().to_string_lossy()) {
            l.navigate(PathBuf::from(&search.folder), cx);
        }
        l.find_for_plugin(scope, &search.query, cx);
    });
}
