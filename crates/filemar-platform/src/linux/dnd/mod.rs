//! Native file drag & drop on Linux.
//!
//! **Wayland** ([`wayland`]): winit 0.30 creates no `wl_data_device`, so filemar talks to the data device itself on
//! winit's connection (shared through the `wl_display` pointer, own event queue, own dispatcher thread). Both
//! directions work: files dropped from other applications or filemar windows, and dragging files out.
//!
//! **X11**: winit already is an XDND *target* – it reports `HoveredFile`/`DroppedFile`/`HoveredFileCancelled`
//! window events, which the app handles itself. A second XDND target on the same window would fight winit over
//! the `XdndAware` property and the client messages, so the platform does not register one. An XDND *source* is
//! not implemented: the source must own the pointer during the drag (an active `XGrabPointer`, then follow motion
//! and send `XdndPosition` to the window under the pointer). At the time the app asks for a drag, winit's own X
//! connection holds the implicit grab of the button press; a second connection cannot take over that grab
//! (`GrabPointer` fails with `AlreadyGrabbed`) and winit offers no way to run the grab on its connection. A robust
//! source therefore needs support inside winit; until then `start_drag` reports `Unsupported` on X11 and files are
//! dragged out through the clipboard instead.

mod reader;
mod wayland;

use crate::dnd::{DndCallback, DndWindow, DropEffect, DropEffects, NativeWindow};
use raw_window_handle::{RawDisplayHandle, RawWindowHandle};
use std::io;
use std::path::PathBuf;

/// Connects a window to the native drag & drop of its display server; `None` if that is not possible.
pub fn attach(window: NativeWindow, events: DndCallback) -> Option<Box<dyn DndWindow>> {
    match (window.display, window.window) {
        (RawDisplayHandle::Wayland(display), RawWindowHandle::Wayland(surface)) => {
            wayland::attach(display.display.as_ptr(), surface.surface.as_ptr(), events)
        }
        (RawDisplayHandle::Xlib(_) | RawDisplayHandle::Xcb(_), _) => Some(Box::new(X11Dnd)),
        _ => None,
    }
}

/// X11: winit is the drop target (see the module comment), dragging out is not supported.
struct X11Dnd;

impl DndWindow for X11Dnd {
    fn set_drop_effect(&self, _effect: DropEffect) {}

    fn start_drag(&self, _paths: &[PathBuf], _allowed: DropEffects) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}
