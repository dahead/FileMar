//! Command lines from outside: the start's own and those later instances hand over (single instance). A folder
//! opens as a tab in the most recently used window (or activates the tab showing it); no folder opens a new window.
//! A later instance that is a newer copy of filemar takes the place of this process.

use super::state::Runner;
use crate::action_error::Action;
use crate::window_list::{TabBundle, Windows};
use crate::windows;
use filemar_core::launch::{Forwarded, Target};
use filemar_core::session::WindowId;
use filemar_core::update::Version;
use gpui::App;

/// Command line of a later instance (already resolved there, see [`filemar_core::launch`]).
/// A newer copy of filemar than the running one takes its place instead, unless file operations run.
pub(super) fn on_args(args: Vec<String>, cx: &mut App) {
    let forwarded = Forwarded::from_args(&args);
    let newer = forwarded.from_copy().filter(|copy| copy.supersedes(Version::current())).cloned();
    if let Some(newer) = newer.filter(|_| crate::ops::Operations::get(cx).tasks().active_count() == 0) {
        super::exit::make_way(newer, forwarded, cx);
        return;
    }
    let new_window = forwarded.new_window();
    on_launch(forwarded.target, new_window, cx);
}

/// What a command line asks for: a folder opens as a tab in the most recently used window (or activates the tab
/// showing it) with its item selected; a file opens with its application; nothing opens a new window. Windows
/// waiting in the tray come back first.
pub(super) fn on_launch(target: Target, new_window: bool, cx: &mut App) {
    let (folder, select) = match target {
        // The item becomes a name to select once.
        Target::Folder { folder, select } => (folder, select.map(|s| s.into_os_string())),
        Target::File(path) => {
            let platform = filemar_platform::current();
            filemar_ui_base::worker::spawn("open-file", move || {
                if let Err(e) = platform.launcher().open(&path, None) {
                    filemar_ui_base::notice::failure(Action::Open(path.into_path_buf()).failed(e));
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
    if let Some(handle) = existing {
        cx.defer(move |cx| {
            let _ = handle.update(cx, |root, window, cx| root.show_from_outside(folder, select, window, cx));
            windows::open::activate(handle, cx);
        });
        return;
    }
    let bundle = TabBundle::single(folder.clone());
    let windows = Windows::get(cx);
    let near = recent_id.as_ref().and_then(|id| windows.list.iter().find(|w| &w.id == id));
    let open = windows::open::near_window(bundle, near.map(|w| w.bounds), None, windows.positions_known);
    // A new window comes to the front by itself.
    let opening = windows::open::open_window_task(open, cx);
    cx.spawn(async move |cx| {
        let Some(handle) = opening.await else { return };
        cx.update(|cx| {
            let _ = handle.update(cx, |root, window, cx| root.show_from_outside(folder, select, window, cx));
        });
    })
    .detach();
}

/// The program was started again, or its Dock icon clicked, while none of its windows shows (macOS, which starts an
/// application only once): the windows waiting in the background come back, or a new one opens.
pub(crate) fn on_reopen(cx: &mut App) {
    if Runner::try_get(cx).is_some_and(Runner::has_hidden) {
        super::tray::activate(cx);
    } else if cx.windows().is_empty() {
        windows::open_bundle(home_bundle(), None, None, cx);
    }
}

/// The most recently focused window's session id.
fn recent(cx: &App) -> Option<WindowId> {
    Windows::get(cx).focus_order.last().cloned()
}

pub(super) fn home_bundle() -> TabBundle {
    TabBundle::single(filemar_fs::path::Place::home_or_this_pc())
}
