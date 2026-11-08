//! Saving the session: every window's tabs, groups, geometry and sidebar width, in focus order (most recent last).
//! Changes schedule one save a moment later, so a burst of changes (dragging a window, clicking through tabs) is
//! written once; the saver thread writes it off the UI thread.

use super::Windows;
use crate::shared::Shared;
use gpui::{App, BorrowAppContext as _};
use std::time::Duration;

/// Changes within this time are saved together.
const SAVE_DELAY: Duration = Duration::from_millis(1500);

/// Saves the session soon (once for all changes until then).
pub fn schedule_save(cx: &mut App) {
    let pending = cx.update_global::<Windows, _>(|w, _| std::mem::replace(&mut w.save_pending, true));
    if pending {
        return;
    }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(SAVE_DELAY).await;
        cx.update(|cx| {
            cx.update_global::<Windows, _>(|w, _| w.save_pending = false);
            collect(cx);
            cx.update_global::<Shared, _>(|s, _| s.save_session());
        });
    })
    .detach();
}

/// Puts every window's state into `Shared::session.windows`: the windows waiting in the tray first, then the open
/// ones in focus order (the most recent one last gets the folders of later command lines).
pub fn collect(cx: &mut App) {
    let windows = Windows::get(cx);
    let handles: Vec<_> = windows
        .focus_order
        .iter()
        .filter_map(|id| windows.list.iter().find(|w| &w.id == id).map(|w| (w.id.clone(), w.handle)))
        .collect();
    let mut sessions = crate::runner::hidden_sessions(cx);
    let saved = &Shared::get(cx).session.windows;
    for (id, handle) in handles {
        match handle.read(cx) {
            Ok(root) => sessions.push(root.window_session(cx)),
            // A window being updated right now cannot be read: its last saved state stays.
            Err(_) => sessions.extend(saved.iter().find(|w| w.id == id).cloned()),
        }
    }
    if !sessions.is_empty() {
        cx.update_global::<Shared, _>(|s, _| s.session.windows = sessions);
    }
}
