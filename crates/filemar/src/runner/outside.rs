//! Command lines from outside: the start's own and those later instances hand over (single instance). A folder
//! opens as a tab in the most recently used window (or activates the tab showing it); no folder opens a new window.

use crate::window_list::{TabBundle, Windows};
use crate::windows;
use filemar_core::launch::{self, Target};
use filemar_core::session::WindowId;
use gpui::{App, WindowHandle};
use std::path::PathBuf;

/// Command line of a later instance (already resolved there, see [`filemar_core::launch`]).
pub(super) fn on_args(args: Vec<String>, cx: &mut App) {
    let new_window = args.iter().any(|a| a == launch::NEW_WINDOW_SWITCH);
    on_launch(Target::from_forward(&args), new_window, cx);
}

/// What a command line asks for: a folder opens as a tab in the most recently used window (or activates the tab
/// showing it) with its item selected; a file opens with its application; nothing opens a new window. Windows
/// waiting in the tray come back first.
pub(super) fn on_launch(target: Target, new_window: bool, cx: &mut App) {
    let (folder, select) = match target {
        Target::Folder { folder, select } => (folder, select),
        Target::File(path) => {
            let platform = filemar_platform::current();
            let _ = filemar_ui_base::worker::start("open-file", move || {
                let opened = crate::archive::require_local(&path)
                    .and_then(|local| platform.launcher().open(&local, filemar_platform::ParentWindow(0)));
                if let Err(e) = opened {
                    filemar_ui_base::notice::error(filemar_i18n::tf!("common.cannot_open", path.display(), e));
                }
            });
            return;
        }
        Target::None | Target::HandOff => {
            super::tray::show_hidden(cx);
            windows::open_bundle(home_bundle(), recent(cx).as_ref(), None, cx);
            return;
        }
    };
    super::tray::show_hidden(cx);
    let recent_id = recent(cx);
    let existing = recent_id.as_ref().filter(|_| !new_window).and_then(|id| Windows::get(cx).handle_of(id));
    let existing = existing.and_then(windows::root);
    let handle: Option<WindowHandle<crate::app::Root>> = existing.or_else(|| {
        let bundle = TabBundle::single(&folder);
        let windows = Windows::get(cx);
        let near = recent_id.as_ref().and_then(|id| windows.list.iter().find(|w| &w.id == id));
        let session = windows::open::near_session(bundle, near.map(|w| w.bounds), None, windows.positions_known);
        windows::open_window(session, Vec::new(), cx)
    });
    let Some(handle) = handle else { return };
    cx.defer(move |cx| {
        let _ = handle.update(cx, |root, window, cx| root.show_from_outside(folder, select, window, cx));
        // A new window comes to the front by itself.
        if existing.is_some() {
            windows::open::activate(handle, cx);
        }
    });
}

/// The most recently focused window's session id.
fn recent(cx: &App) -> Option<WindowId> {
    Windows::get(cx).focus_order.last().cloned()
}

pub(super) fn home_bundle() -> TabBundle {
    TabBundle::single(&std::env::home_dir().unwrap_or_else(|| PathBuf::from("/")))
}
