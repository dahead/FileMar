//! The windows as the process level sees them: opening windows ([`open`]), collecting every window's state for the
//! saved session ([`session`]), and the window's side of the services below the window layer – a message of
//! `filemar_ui_base::notice`, an upload question of `crate::remote_files`, a changed folder of `crate::watch`, the lists on
//! screen for the lists' memory budget. The registry of the open windows is `crate::window_list`.

pub(crate) mod open;
pub(crate) mod session;

use crate::app::Root;
use crate::window_list::Windows;
use filemar_ui_base::notice::Notice;
use gpui::{AnyWindowHandle, App, WindowHandle};

pub(crate) use open::{open_bundle, open_window, reopen_closed};

/// The window layer's handle of a registered window.
pub(crate) fn root(handle: AnyWindowHandle) -> Option<WindowHandle<Root>> {
    handle.downcast::<Root>()
}

/// Shows a message of [`filemar_ui_base::notice`] in the window used last; hands it back while there is no window to
/// show it.
pub(crate) fn show_notice(notice: Notice, cx: &mut App) -> Option<Notice> {
    let Some(handle) = Windows::get(cx).last_used().and_then(root) else { return Some(notice) };
    let shown = notice.shown();
    let taken = handle.update(cx, |root, _, cx| root.show_shown(shown.clone(), cx)).is_ok();
    (!taken).then(|| Notice::new(shown.severity, shown.text))
}

/// Asks in the window used last whether to upload the saved changes of a server file's local copy that no list
/// took ([`crate::remote_files`]).
pub(crate) fn ask_upload(copy: crate::remote_files::RemoteCopy, cx: &mut App) {
    if let Some(handle) = Windows::get(cx).last_used().and_then(root) {
        let _ = handle.update(cx, |root, window, cx| crate::app::ask_upload(root, copy, window, cx));
    }
}

/// Every window hears that `folder` changed (`entries`: the changed names, `None`: anything may have changed), for
/// what it keeps of folders besides its lists ([`crate::watch`]).
pub(crate) fn folder_changed(folder: &std::path::Path, entries: Option<&[std::ffi::OsString]>, cx: &mut App) {
    let windows: Vec<_> = Windows::get(cx).list.iter().filter_map(|w| root(w.handle)).collect();
    for window in windows {
        let _ = window.update(cx, |root, window, cx| root.folder_contents_changed(folder, entries, window, cx));
    }
}

/// The lists every window shows now (the memory budget of the lists never touches them).
pub(crate) fn shown_lists(cx: &App) -> Vec<gpui::EntityId> {
    Windows::get(cx)
        .list
        .iter()
        .filter_map(|w| root(w.handle)?.read(cx).ok())
        .flat_map(|root| root.shown_lists().map(|l| l.entity_id()).collect::<Vec<_>>())
        .collect()
}
