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

/// Puts every window's state into `Shared::session.windows`.
pub fn collect(cx: &mut App) {
    let windows = Windows::get(cx);
    let handles: Vec<_> = windows
        .focus_order
        .iter()
        .filter_map(|id| windows.list.iter().find(|w| &w.id == id).map(|w| w.handle))
        .collect();
    let mut sessions = Vec::with_capacity(handles.len());
    for handle in handles {
        if let Ok(root) = handle.read(cx) {
            sessions.push(root.window_session(cx));
        }
    }
    // A window being updated right now cannot be read; keep the last saved state rather than losing windows.
    if !sessions.is_empty() {
        cx.update_global::<Shared, _>(|s, _| s.session.windows = sessions);
    }
}
