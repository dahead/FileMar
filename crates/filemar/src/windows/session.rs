//! The saved session's windows: every window's tabs, groups, geometry and sidebar width, in focus order (most recent
//! last).

use crate::app_state::session_store::SessionStore;
use crate::window_list::Windows;
use filemar_core::session::WindowSession;
use gpui::App;

/// Puts every window's state into the session's `windows` (`SessionStore`): the windows waiting in the tray
/// (`hidden`) first, then the open ones in focus order (the most recent one last gets the folders of later command
/// lines).
pub(crate) fn collect(hidden: Vec<WindowSession>, cx: &mut App) {
    let windows = Windows::get(cx);
    let handles: Vec<_> = windows
        .focus_order
        .iter()
        .filter_map(|id| {
            windows.list.iter().find(|w| &w.id == id).and_then(|w| Some((w.id.clone(), super::root(w.handle)?)))
        })
        .collect();
    let mut sessions = hidden;
    let saved = &SessionStore::read(cx).windows;
    for (id, handle) in handles {
        match handle.read(cx) {
            Ok(root) => sessions.push(root.window_session(cx)),
            // A window being updated right now cannot be read: its last saved state stays.
            Err(_) => sessions.extend(saved.iter().find(|w| w.id == id).cloned()),
        }
    }
    if !sessions.is_empty() {
        SessionStore::change(cx, |s| s.windows = sessions);
    }
}
