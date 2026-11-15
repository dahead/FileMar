//! Carrying out what plugins ask, on the UI thread, in the window the user works in (or the list they name):
//! navigation, refresh, open, the clipboard, file operations through filemar's engine (with its panel, conflict
//! questions and undo), notifications, progress cards, dialogs, status bar items and their settings, searching,
//! Properties, Open with, terminals and the preview. This file only dispatches; the work is in `act_ops` (file
//! operations), `act_general` (clipboard, dialogs, notifications, searching) and the window (`app/plugin_*.rs`).

use super::act_general::{dialog_state, expire_notes_later, field_error, set_clipboard, show_dialog, start_search};
use super::act_ops::file_operation;
use super::notes::NoteLevel;
use super::targets::recent_window;
use crate::shared::Shared;
use filemar_plugin_api::abi::{LOG_ERROR, LOG_WARN};
use filemar_plugin_host::client::Action;
use filemar_plugin_host::protocol::kinds::{PROGRESS_CANCELLABLE, PROGRESS_STATUS_BAR};
use gpui::{App, BorrowAppContext as _};
use std::path::PathBuf;

/// Carries out `action`; the caller ([`super::pump`]) refreshes the windows afterwards.
pub fn run(plugin: String, action: Action, cx: &mut App) {
    match action {
        Action::Navigate { path, target, select } => on_window(cx, move |root, window, cx| {
            root.plugin_navigate(PathBuf::from(path), target, select, window, cx);
        }),
        Action::Refresh(folder) => match filemar_core::virtual_folder::vfs_level(std::path::Path::new(&folder)) {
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
        Action::Open(path) => on_window(cx, move |root, window, cx| root.plugin_open(PathBuf::from(path), window, cx)),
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
            let (cancellable, status_bar) = (flags & PROGRESS_CANCELLABLE != 0, flags & PROGRESS_STATUS_BAR != 0);
            cx.update_global::<Shared, _>(|s, _| s.plugins.notes.start(&plugin, id, title, cancellable, status_bar));
        }
        Action::ProgressUpdate { id, fraction, text } => {
            cx.update_global::<Shared, _>(|s, _| s.plugins.notes.update(&plugin, id, fraction, text));
        }
        Action::ProgressEnd(id) => cx.update_global::<Shared, _>(|s, _| s.plugins.notes.end(&plugin, id)),
        Action::Dialog { id, dialog } => show_dialog(plugin, id, dialog, cx),
        Action::DialogFieldError { id, field, text } => field_error(&plugin, id, &field, &text, cx),
        Action::DialogState { id, state, text } => dialog_state(&plugin, id, state, &text, cx),
        Action::StatusItem { id, text, tooltip } => {
            cx.update_global::<Shared, _>(|s, _| s.plugins.ui.set_status(&plugin, &id, text, tooltip));
        }
        Action::DriveIcon { icon, drive_kinds } => {
            cx.update_global::<Shared, _>(|s, _| s.plugins.view.set_drive_icon(&plugin, &icon, drive_kinds));
            cx.refresh_windows();
        }
        Action::SetSetting { id, value } => cx.update_global::<Shared, _>(|s, _| {
            if super::settings::store(&mut s.settings, &plugin, &id, &value) {
                s.save_settings();
            }
        }),
        Action::StartSearch(search) => start_search(search, cx),
        Action::ShowProperties(paths) => on_window(cx, move |root, window, cx| {
            root.plugin_properties(paths.into_iter().map(PathBuf::from).collect(), window, cx);
        }),
        Action::OpenWith(path) => {
            on_window(cx, move |root, window, cx| root.plugin_open_with(PathBuf::from(path), window, cx));
        }
        Action::OpenTerminal { folder, place } => {
            on_window(cx, move |root, window, cx| root.plugin_open_terminal(folder, place, window, cx));
        }
        Action::ShowPreview { path, place } => {
            on_window(cx, move |root, _, cx| root.plugin_show_preview(PathBuf::from(path), place, cx));
        }
        Action::SurfaceValue { surface, control, value } => {
            super::surfaces::widgets::set_value(&surface_key(plugin, surface), &control, value);
        }
        Action::SurfaceEnabled { surface, control, enabled } => {
            super::surfaces::widgets::set_enabled(&surface_key(plugin, surface), &control, enabled);
        }
        Action::SurfaceError { surface, control, text } => {
            super::surfaces::widgets::set_error(&surface_key(plugin, surface), &control, text);
        }
        Action::CanvasPresent { surface, window, list } => {
            super::surfaces::canvas::present(&surface_key(plugin, surface), &window, *list);
        }
        Action::CanvasTransform { surface, window, transform, dx, dy, scale } => {
            super::surfaces::canvas::transform(&surface_key(plugin, surface), &window, &transform, [dx, dy, scale]);
        }
        Action::CanvasImage { surface, image, pixels } => {
            super::surfaces::canvas::image(&surface_key(plugin, surface), &image, pixels);
        }
    }
}

fn surface_key(plugin: String, id: String) -> super::surfaces::Key {
    super::surfaces::Key { plugin, id }
}

/// Runs `f` on the window the user works in.
pub(crate) fn on_window(
    cx: &mut App,
    f: impl FnOnce(&mut crate::app::Root, &mut gpui::Window, &mut gpui::Context<crate::app::Root>),
) {
    if let Some(handle) = recent_window(cx) {
        let _ = handle.update(cx, f);
    }
}
