//! maynard: Pointer lock for relative mouse input (first-person mouse look).
//!
//! The mouse is disconnected from the cursor, so the cursor stays where it was locked (buttons
//! and the wheel keep arriving there as ordinary events) and never reaches a screen edge, a hot
//! corner or another window, and it is hidden. AppKit goes on reporting how far the mouse moved
//! in its move and drag events. The lock ends with `unlock_pointer`, or when the window stops
//! being the key window or closes.

use super::{MacWindowState, convert_mouse_position};
use crate::events::read_modifiers;
use core_graphics::display::CGDisplay;
use gpui::{Bounds, Point, PointerMotionEvent, point, px};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSCursor, NSEvent, NSEventType};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// The mouse disconnected from the hidden cursor. Dropping it connects them again and shows the
/// cursor, which is still where it was locked.
pub(super) struct PointerLock {
    /// The platform's note of whether the cursor shows. It stays false during the lock, which
    /// also keeps typing from hiding the cursor a second time.
    cursor_visible: Arc<AtomicBool>,
}

impl PointerLock {
    /// Returns `None`, changing nothing, when macOS refuses to disconnect the mouse.
    fn engage(cursor_visible: Arc<AtomicBool>) -> Option<Self> {
        if let Err(error) = CGDisplay::associate_mouse_and_mouse_cursor_position(false) {
            log::error!("disconnecting the mouse from the cursor failed: CGError {error}");
            return None;
        }
        NSCursor::hide();
        cursor_visible.store(false, Ordering::Relaxed);
        Some(Self { cursor_visible })
    }
}

impl Drop for PointerLock {
    fn drop(&mut self) {
        if let Err(error) = CGDisplay::associate_mouse_and_mouse_cursor_position(true) {
            log::error!("connecting the mouse with the cursor failed: CGError {error}");
        }
        NSCursor::unhide();
        self.cursor_visible.store(true, Ordering::Relaxed);
    }
}

impl MacWindowState {
    /// Locks the pointer to this window, which must be the key window of the active application
    /// and have the pointer over its content: a locked pointer clicks where it stands, and
    /// elsewhere that would be another window.
    pub(super) fn lock_pointer(&mut self, marker: MainThreadMarker) -> bool {
        if self.pointer_lock.is_some() {
            return true;
        }
        if !NSApplication::sharedApplication(marker).isActive()
            || !self.native_window().isKeyWindow()
        {
            return false;
        }
        let content_size = self.content_size();
        let pointer = convert_mouse_position(
            self.native_window().mouseLocationOutsideOfEventStream(),
            content_size.height,
        );
        if !Bounds::new(Point::default(), content_size).contains(&pointer) {
            return false;
        }
        self.pointer_lock = PointerLock::engage(self.cursor_visible.clone());
        if self.pointer_lock.is_none() {
            return false;
        }
        // A drag under way must not go on repeating its last mouse move.
        self.synthetic_drag_counter += 1;
        true
    }

    pub(super) fn unlock_pointer(&mut self) {
        self.pointer_lock = None;
    }

    pub(super) fn is_pointer_locked(&self) -> bool {
        self.pointer_lock.is_some()
    }
}

/// The motion in a mouse move or drag, or `None` for any other event. AppKit counts it in points,
/// with y growing downwards, unlike its positions.
pub(super) fn pointer_motion_from_native(native_event: &NSEvent) -> Option<PointerMotionEvent> {
    match native_event.r#type() {
        NSEventType::MouseMoved
        | NSEventType::LeftMouseDragged
        | NSEventType::RightMouseDragged
        | NSEventType::OtherMouseDragged => Some(PointerMotionEvent {
            delta: point(
                px(native_event.deltaX() as f32),
                px(native_event.deltaY() as f32),
            ),
            modifiers: read_modifiers(native_event),
        }),
        _ => None,
    }
}
