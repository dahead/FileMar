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

/// Tabs dragged from elsewhere hover over window `window`'s tab bar: it shows the gap where they would land.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GapAt {
    pub(crate) window: WindowHandle<Root>,
    pub(crate) incoming: crate::tabs::bar::Incoming,
}

/// The gap for dragged tabs moves from window `old` to `new` (`None`: no window shows it now).
pub(crate) fn move_gap(old: Option<WindowHandle<Root>>, new: Option<GapAt>, cx: &mut App) {
    if let Some(old) = old.filter(|old| new.is_none_or(|n| n.window != *old)) {
        cx.defer(move |cx| {
            let _ = old.update(cx, |root, window, cx| root.tab_hover(None, window, cx));
        });
    }
    if let Some(GapAt { window: handle, incoming }) = new {
        cx.defer(move |cx| {
            let _ = handle.update(cx, |root, window, cx| root.tab_hover(Some(incoming), window, cx));
        });
    }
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

/// Every window hears that `folder` changed, for what it keeps of folders besides its lists ([`crate::watch`]).
pub(crate) fn folder_changed(folder: &std::path::Path, changed: &crate::watch::Changed, cx: &mut App) {
    let windows: Vec<_> = Windows::get(cx).list.iter().filter_map(|w| root(w.handle)).collect();
    for window in windows {
        let _ = window.update(cx, |root, window, cx| root.folder_contents_changed(folder, changed, window, cx));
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
