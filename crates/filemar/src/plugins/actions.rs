//! Carrying out what plugins ask (API 0.3), on the UI thread, in the window the user works in: navigation,
//! selection, refresh, open, the clipboard, file operations through filemar's engine (with its panel, conflict
//! questions and undo), notifications, progress cards, dialogs, status bar items and their settings. This file only
//! dispatches; the work is in `act_ops` (file operations) and `act_general` (clipboard, dialogs, notifications).

use super::act_general::{expire_notes_later, set_clipboard, show_dialog};
use super::act_ops::file_operation;
use super::notes::NoteLevel;
use super::targets::recent_window;
use crate::shared::Shared;
use filemar_plugin_api::abi::{LOG_ERROR, LOG_WARN, PROGRESS_CANCELLABLE};
use filemar_plugin_host::client::Action;
use gpui::{App, BorrowAppContext as _};
use std::path::PathBuf;

pub fn run(plugin: String, action: Action, cx: &mut App) {
    match action {
        Action::Navigate { path, target, select } => on_window(cx, move |root, window, cx| {
            root.plugin_navigate(PathBuf::from(path), target, select, window, cx);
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
        Action::FileOperation(operation) => file_operation(plugin, operation, cx),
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
        Action::ProgressStart { id, title, flags } => {
            // `PROGRESS_STATUS_BAR` is shown in the status bar from work package 9 on.
            let cancellable = flags & PROGRESS_CANCELLABLE != 0;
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
        // Work package 8 of `docs/plugin-api-0.5-plan.md` carries these out.
        Action::StartSearch(_)
        | Action::ShowProperties(_)
        | Action::OpenWith(_)
        | Action::OpenTerminal { .. }
        | Action::ShowPreview { .. } => {}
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
