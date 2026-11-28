//! The open windows of the process: a registry global with
//! every window's session id, title, groups and screen bounds (menus of the other windows list them, tab drags
//! find the window under the pointer), opening and closing windows ([`open`]) and saving the session with every
//! window's tabs and geometry ([`session`]).
#![allow(clippy::partial_pub_fields, reason = "migrated in M8")]

pub mod open;
pub mod session;

use crate::app::Root;
use crate::tabs::menu::OtherWindows;
use filemar_core::session::{TabGroup, TabState};
use gpui::{App, BorrowAppContext as _, Bounds, Global, Pixels, Point, WindowHandle};

pub use open::{open_bundle, open_window, reopen_closed};

/// Tabs on their way to another window (or a new one), with their groups.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct TabBundle {
    pub tabs: Vec<TabState>,
    pub groups: Vec<TabGroup>,
    pub active: usize,
    /// The results of its compare views, held on the way (never sent to another process: they stay there).
    #[serde(skip)]
    pub results: Vec<crate::compared::SharedResult>,
}

impl TabBundle {
    /// One tab showing `path`.
    pub fn single(path: &std::path::Path) -> TabBundle {
        let tab = TabState { path: path.to_string_lossy().into_owned(), ..Default::default() };
        TabBundle { tabs: vec![tab], groups: Vec::new(), active: 0, results: Vec::new() }
    }
}

/// A group as other windows and processes see it (group menus, the settings page).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GroupInfo {
    pub id: String,
    pub name: String,
    pub color: filemar_core::folder_colors::Rgb,
    pub tabs: usize,
}

/// An open window as the other windows see it.
#[derive(Clone, Debug)]
pub struct WindowInfo {
    pub id: String,
    pub title: String,
    /// Number of tabs.
    pub tabs: usize,
    pub groups: Vec<GroupInfo>,
    pub handle: WindowHandle<Root>,
    /// Screen bounds (logical pixels); the origin is unknown (zero) on Wayland ([`Windows::positions_known`]).
    pub bounds: Bounds<Pixels>,
}

impl WindowInfo {
    fn same_content(&self, other: &WindowInfo) -> bool {
        self.title == other.title && self.tabs == other.tabs && self.groups == other.groups
    }
}

#[derive(Default)]
pub struct Windows {
    /// Open windows in the order they were opened ("Window 2").
    pub list: Vec<WindowInfo>,
    /// Session ids, most recently focused last (the session keeps this order; the last one gets new folders).
    pub focus_order: Vec<String>,
    /// UI font family of new windows.
    pub font: Option<String>,
    /// A session save is scheduled.
    save_pending: bool,
    /// Window positions are known: not on Wayland, which tells no client where its windows are. A window at the
    /// screen's origin (0, 0) is a real position elsewhere.
    pub positions_known: bool,
}

impl Global for Windows {}

impl Windows {
    pub fn get(cx: &App) -> &Windows {
        cx.global::<Windows>()
    }

    /// The windows other than `own` for "Move … to window" menus: "Window n" with the active tab's title.
    pub fn others(&self, own: &str) -> OtherWindows {
        let list = self.list.iter().enumerate().filter(|(_, w)| w.id != own);
        list.map(|(n, w)| (filemar_i18n::tf!("common.window", n + 1), w.id.clone(), w.title.clone())).collect()
    }

    /// [`Self::others`] followed by the windows of other filemar processes, numbered after this process' ones.
    pub fn others_with_peers(own: &str, cx: &App) -> OtherWindows {
        let windows = Self::get(cx);
        let mut others = windows.others(own);
        let base = windows.list.len();
        others.extend(
            crate::runner::peer_windows(cx)
                .iter()
                .enumerate()
                .map(|(n, w)| (filemar_i18n::tf!("common.window", base + n + 1), w.id.clone(), w.title.clone())),
        );
        others
    }

    /// The window focused last, or the one opened last.
    pub fn last_used(&self) -> Option<WindowHandle<Root>> {
        let focused = self.focus_order.last().and_then(|id| self.handle_of(id));
        focused.or(self.list.last().map(|w| w.handle))
    }

    pub fn handle_of(&self, id: &str) -> Option<WindowHandle<Root>> {
        self.list.iter().find(|w| w.id == id).map(|w| w.handle)
    }

    /// The window (other than `except`) under screen point `p`, with `p`'s x in its coordinates. Most recently
    /// focused first: it is most likely on top. Nothing on Wayland, where window positions are unknown.
    pub fn window_at(&self, p: Point<Pixels>, except: &str) -> Option<(WindowHandle<Root>, f32)> {
        self.focus_order.iter().rev().filter(|id| id.as_str() != except).find_map(|id| {
            let w = self.list.iter().find(|w| &w.id == id)?;
            (self.positions_known && w.bounds.contains(&p)).then(|| (w.handle, f32::from(p.x - w.bounds.origin.x)))
        })
    }
}

/// Shows a message of [`crate::notice`] in the window used last; false while there is no window to show it.
pub fn show_notice(text: String, error: bool, cx: &mut App) -> bool {
    let Some(handle) = Windows::get(cx).last_used() else { return false };
    handle.update(cx, |root, _, cx| root.show_message(text, error, cx)).is_ok()
}

/// Asks in the window used last whether to upload the saved changes of `local` (a copy of `remote`) that no list
/// took ([`crate::remote_files`]).
pub fn ask_upload(local: std::path::PathBuf, remote: std::path::PathBuf, cx: &mut App) {
    if let Some(handle) = Windows::get(cx).last_used() {
        let _ = handle.update(cx, |root, window, cx| root.ask_upload(local, remote, window, cx));
    }
}

/// Every window hears that `folder` changed (`entries`: the changed names, `None`: anything may have changed), for
/// what it keeps of folders besides its lists ([`crate::watch`]).
pub fn folder_changed(folder: &std::path::Path, entries: Option<&[std::ffi::OsString]>, cx: &mut App) {
    let windows: Vec<_> = Windows::get(cx).list.iter().map(|w| w.handle).collect();
    for window in windows {
        let _ = window.update(cx, |root, _, cx| root.folder_contents_changed(folder, entries, cx));
    }
}

/// Creates the registry (once, before the first window).
pub fn init(font: Option<String>, cx: &mut App) {
    let positions_known = cx.compositor_name() != "Wayland";
    cx.set_global(Windows { font, positions_known, ..Default::default() });
    // Quitting writes the session with every window and says goodbye to the other processes.
    cx.on_app_quit(|cx| {
        crate::runner::exiting(cx);
        async {}
    })
    .detach();
}

/// Adds or refreshes window `info` (its tabs, groups or title changed). Returns whether anything changed. The
/// other processes learn of a new window and of changed tabs or groups (their settings list every window's groups).
pub fn publish(info: WindowInfo, cx: &mut App) -> bool {
    let mut announce = false;
    let changed = cx.update_global::<Windows, _>(|w, _| match w.list.iter_mut().find(|x| x.id == info.id) {
        Some(old) if old.same_content(&info) && old.bounds == info.bounds => false,
        Some(old) => {
            announce = old.tabs != info.tabs || old.groups != info.groups;
            *old = info;
            true
        }
        None => {
            w.focus_order.push(info.id.clone());
            w.list.push(info);
            announce = true;
            true
        }
    });
    if announce {
        crate::runner::windows_changed(cx);
    }
    changed
}

/// Window `id` got the focus: it moves to the end of the focus order.
pub fn activated(id: &str, cx: &mut App) {
    cx.update_global::<Windows, _>(|w, _| {
        if w.focus_order.last().map(String::as_str) != Some(id) {
            w.focus_order.retain(|x| x != id);
            w.focus_order.push(id.to_owned());
        }
    });
    crate::runner::refresh_peers(cx);
}

/// Window `id` closed.
pub fn forget(id: &str, cx: &mut App) {
    cx.update_global::<Windows, _>(|w, _| {
        w.list.retain(|x| x.id != id);
        w.focus_order.retain(|x| x != id);
    });
    crate::runner::windows_changed(cx);
}
