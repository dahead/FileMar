//! Which window a plugin means (API 0.5, `FmListRef`): by id, as the window holding a tab, or the window the user
//! works in. The tab and pane inside it are the window's to resolve (`app/plugin_targets.rs`).

use crate::app::Root;
use crate::windows::Windows;
use filemar_core::settings::ViewMode;
use filemar_plugin_api::abi::{VIEW_DETAILS, VIEW_LARGE_ICONS, VIEW_LIST, VIEW_MEDIUM_ICONS, VIEW_TILES};
use filemar_plugin_host::client::ListRef;
use gpui::{App, WindowHandle};

/// The window the user works in: the most recently focused one.
pub fn recent_window(cx: &App) -> Option<WindowHandle<Root>> {
    let windows = Windows::get(cx);
    windows.focus_order.last().and_then(|id| windows.handle_of(id)).or_else(|| windows.list.first().map(|w| w.handle))
}

/// The window with session id `id`; empty: the window the user works in.
pub fn window_named(id: &str, cx: &App) -> Option<WindowHandle<Root>> {
    if id.is_empty() { recent_window(cx) } else { Windows::get(cx).handle_of(id) }
}

/// The window `list` names: its `window` id; without one the window holding its `tab`; without both the window
/// the user works in. `None` when there is no such window or tab.
pub fn window_of(list: &ListRef, cx: &App) -> Option<WindowHandle<Root>> {
    let windows = Windows::get(cx);
    if !list.window.is_empty() {
        return windows.handle_of(&list.window);
    }
    if list.tab == 0 {
        return recent_window(cx);
    }
    windows.list.iter().map(|w| w.handle).find(|h| h.read_with(cx, |root, _| root.has_tab(list.tab)).unwrap_or(false))
}

/// The `VIEW_*` value of a view.
pub fn view_code(mode: ViewMode) -> u32 {
    match mode {
        ViewMode::Details => VIEW_DETAILS,
        ViewMode::List => VIEW_LIST,
        ViewMode::Tiles => VIEW_TILES,
        ViewMode::MediumIcons => VIEW_MEDIUM_ICONS,
        ViewMode::LargeIcons => VIEW_LARGE_ICONS,
    }
}

#[cfg(test)]
mod tests {
    use super::view_code;
    use crate::commands::{COMMANDS, keymap};
    use filemar_core::settings::ViewMode;

    #[test]
    fn every_view_has_its_own_code() {
        let modes = [ViewMode::Details, ViewMode::List, ViewMode::Tiles, ViewMode::MediumIcons, ViewMode::LargeIcons];
        let mut codes: Vec<u32> = modes.iter().map(|&m| view_code(m)).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), modes.len());
        assert!(!codes.contains(&filemar_plugin_api::abi::VIEW_DEFAULT));
    }

    /// `get_commands` hands out these ids and `run_command` looks them up again.
    #[test]
    fn command_ids_are_unique() {
        let mut ids: Vec<String> = COMMANDS.iter().map(|c| keymap::id(c.id)).collect();
        ids.sort_unstable();
        let n = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), n);
    }

    #[cfg(unix)]
    #[test]
    fn path_text_keeps_utf8_and_replaces_the_rest() {
        use std::os::unix::ffi::OsStringExt as _;
        assert_eq!(crate::list::path_text("/a/ä b".into()), "/a/ä b");
        let bad = std::ffi::OsString::from_vec(b"/a/\xff".to_vec());
        assert_eq!(crate::list::path_text(bad.into()), "/a/\u{fffd}");
    }
}
