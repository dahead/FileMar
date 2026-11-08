//! Carrying out what plugins ask (API 0.3), on the UI thread, in the window the user works in: navigation,
//! selection, refresh, open, the clipboard, file operations through filemar's engine (with its panel, conflict
//! questions and undo), notifications, progress cards, dialogs, status bar items and their settings.

use super::notes::NoteLevel;
use super::queries::recent_window;
use crate::dialogs::confirm::Confirm;
use crate::dialogs::plugin_dialog::PluginDialog;
use crate::shared::Shared;
use filemar_core::file_ops::OpKind;
use filemar_core::i18n::t;
use filemar_core::tf;
use filemar_plugin_api::abi::{
    LOG_ERROR, LOG_WARN, OP_COPY, OP_DELETE, OP_MOVE, OP_RENAME, OP_TRASH, RESULT_CANCELLED, RESULT_FAILED, RESULT_OK,
};
use filemar_plugin_host::client::{Action, Clipboard, Dialog, Event};
use gpui::{App, AppContext as _, BorrowAppContext as _, ClipboardItem};
use std::path::PathBuf;

pub fn run(plugin: String, action: Action, cx: &mut App) {
    match action {
        Action::Navigate { path, target, select } => on_window(cx, move |root, window, cx| {
            root.plugin_navigate(PathBuf::from(path), target, select, window, cx);
        }),
        Action::Select { folder, names, focus } => on_window(cx, move |root, _, cx| {
            root.plugin_select(&folder, names, focus, cx);
        }),
        Action::Refresh(folder) => match filemar_core::virtual_folder::plugin_folder(std::path::Path::new(&folder)) {
            // A plugin's virtual folder is refreshed in every window; without an argument with every argument.
            Some(parts) => {
                let all = parts.argument.is_empty();
                let wanted = move |p: &std::path::Path| {
                    p == std::path::Path::new(&folder)
                        || (all
                            && p.to_str()
                                .is_some_and(|s| s.strip_prefix(folder.as_str()).is_some_and(|r| r.starts_with('/'))))
                };
                super::pump::refresh_everywhere(&wanted, cx);
            }
            None => on_window(cx, move |root, _, cx| root.plugin_refresh(&folder, cx)),
        },
        Action::Open(path) => on_window(cx, move |root, _, cx| root.plugin_open(PathBuf::from(path), cx)),
        Action::SetClipboard(clipboard) => set_clipboard(clipboard, cx),
        Action::FileOperation { id, kind, sources, target } => file_operation(plugin, id, kind, sources, target, cx),
        Action::Notify { level, title, text } => {
            let level = match level {
                LOG_ERROR => NoteLevel::Error,
                LOG_WARN => NoteLevel::Warning,
                _ => NoteLevel::Info,
            };
            cx.update_global::<Shared, _>(|s, _| {
                let name = s.plugins.name(&plugin);
                s.plugins.notes.notify(name, level, title, text);
            });
            expire_notes_later(cx);
        }
        Action::ProgressStart { id, title, cancellable } => {
            cx.update_global::<Shared, _>(|s, _| s.plugins.notes.start(&plugin, id, title, cancellable));
        }
        Action::ProgressUpdate { id, fraction, text } => {
            cx.update_global::<Shared, _>(|s, _| s.plugins.notes.update(&plugin, id, fraction, text));
        }
        Action::ProgressEnd(id) => cx.update_global::<Shared, _>(|s, _| s.plugins.notes.end(&plugin, id)),
        Action::Dialog { id, dialog } => show_dialog(plugin, id, dialog, cx),
        Action::StatusItem { id, text, tooltip } => {
            cx.update_global::<Shared, _>(|s, _| s.plugins.ui.set_status(&plugin, &id, text, tooltip));
        }
        Action::SetSetting { id, value } => cx.update_global::<Shared, _>(|s, _| {
            if super::settings::store(&mut s.settings, &plugin, &id, &value) {
                s.save_settings();
            }
        }),
    }
    cx.refresh_windows();
}

/// Runs `f` on the window the user works in.
fn on_window(
    cx: &mut App,
    f: impl FnOnce(&mut crate::app::Root, &mut gpui::Window, &mut gpui::Context<crate::app::Root>),
) {
    if let Some(handle) = recent_window(cx) {
        let _ = handle.update(cx, f);
    }
}

fn set_clipboard(clipboard: Clipboard, cx: &mut App) {
    if clipboard.files.is_empty() {
        cx.write_to_clipboard(ClipboardItem::new_string(clipboard.text));
        return;
    }
    let platform = Shared::get(cx).platform;
    let paths: Vec<PathBuf> = clipboard.files.iter().map(PathBuf::from).collect();
    crate::dialogs::spawn_worker("plugin clipboard", move || {
        if let Err(e) = platform.set_clipboard_files(&paths, clipboard.cut) {
            eprintln!("filemar: a plugin's files could not be put on the clipboard: {e}");
        }
    });
}

/// Tells `plugin` how its operation `id` ended.
fn operation_ended(plugin: &str, id: u64, result: u32, text: String, cx: &App) {
    Shared::get(cx).plugins.send_event(plugin, Event::Operation { id, result, text });
}

fn file_operation(plugin: String, id: u64, kind: u32, sources: Vec<String>, target: String, cx: &mut App) {
    let Some(handle) = recent_window(cx) else {
        operation_ended(&plugin, id, RESULT_CANCELLED, String::new(), cx);
        return;
    };
    let sources: Vec<PathBuf> = sources.into_iter().map(PathBuf::from).collect();
    let origin = handle.read_with(cx, |root, _| root.id.clone()).unwrap_or_default();
    let target_folder = Some(PathBuf::from(&target));
    match kind {
        OP_COPY => crate::ops::start_for_plugin(OpKind::Copy, sources, target_folder, &origin, (plugin, id), cx),
        OP_MOVE => crate::ops::start_for_plugin(OpKind::Move, sources, target_folder, &origin, (plugin, id), cx),
        OP_TRASH => crate::ops::start_for_plugin(OpKind::Trash, sources, None, &origin, (plugin, id), cx),
        OP_DELETE => {
            // Not undoable: the user decides.
            let name = Shared::get(cx).plugins.name(&plugin);
            let _ = handle.update(cx, move |root, window, cx| {
                let text = tf!(
                    "The plugin “{}” wants to delete {} items permanently. This cannot be undone.",
                    name,
                    sources.len()
                );
                let buttons = vec![t("Delete permanently").into(), t("Cancel").into()];
                let confirm = cx.new(|cx| Confirm::new(t("Delete permanently?"), text, buttons, cx));
                root.open_confirm(
                    confirm,
                    move |root, answer, _, cx| {
                        if answer == 0 {
                            let owner = (plugin.clone(), id);
                            crate::ops::start_for_plugin(OpKind::Delete, sources.clone(), None, &root.id, owner, cx);
                        } else {
                            operation_ended(&plugin, id, RESULT_CANCELLED, String::new(), cx);
                        }
                    },
                    window,
                    cx,
                );
            });
        }
        OP_RENAME => rename(plugin, id, sources.into_iter().next().unwrap_or_default(), target, handle, cx),
        _ => operation_ended(&plugin, id, RESULT_FAILED, String::new(), cx),
    }
}

/// Renames on a worker, then records the undo entry in the window and reads the folder again.
fn rename(
    plugin: String,
    id: u64,
    source: PathBuf,
    name: String,
    handle: gpui::WindowHandle<crate::app::Root>,
    cx: &mut App,
) {
    let (tx, rx) = futures::channel::oneshot::channel();
    crate::dialogs::spawn_worker("plugin rename", move || {
        let to = source.with_file_name(&name);
        let result = if to.symlink_metadata().is_ok() {
            Err(tf!("{} already exists", to.display()))
        } else {
            std::fs::rename(&source, &to).map_err(|e| format!("{}: {e}", source.display()))
        };
        let _ = tx.send((source, name, result));
    });
    cx.spawn(async move |cx| {
        let Ok((source, name, result)) = rx.await else { return };
        cx.update(|cx| {
            let folder = source.parent().map(PathBuf::from).unwrap_or_default();
            let (code, text) = match &result {
                Ok(()) => (RESULT_OK, String::new()),
                Err(e) => (RESULT_FAILED, e.clone()),
            };
            if result.is_ok() {
                let old = source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let entry = filemar_core::undo::UndoEntry::Rename { folder: folder.clone(), pairs: vec![(old, name)] };
                let _ = handle.update(cx, |root, _, cx| {
                    root.record_undo(entry, cx);
                    root.plugin_refresh(&folder.to_string_lossy(), cx);
                });
            }
            operation_ended(&plugin, id, code, text, cx);
        });
    })
    .detach();
}

fn show_dialog(plugin: String, id: u64, dialog: Dialog, cx: &mut App) {
    let cancelled = Event::Dialog { id, button: -1, text: String::new(), choice: -1 };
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
        let view = cx.new(|cx| PluginDialog::new(dialog, name, window, cx));
        root.open_plugin_dialog(
            view,
            move |_, answer, _, cx| {
                let to_i64 = |v: Option<usize>| v.and_then(|v| i64::try_from(v).ok()).unwrap_or(-1);
                let (button, choice) = (to_i64(answer.button), to_i64(answer.choice));
                let event = Event::Dialog { id, button, text: answer.text.clone(), choice };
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

/// Repaints the windows when the oldest notification expires.
fn expire_notes_later(cx: &mut App) {
    cx.spawn(async move |cx| {
        cx.background_executor().timer(super::notes::NOTE_LIFETIME + std::time::Duration::from_millis(50)).await;
        cx.update(|cx| {
            cx.update_global::<Shared, _>(|s, _| s.plugins.notes.expire(std::time::Instant::now()));
            cx.refresh_windows();
        });
    })
    .detach();
}
