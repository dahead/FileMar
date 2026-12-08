//! The window as the platform sees it: its native handles, a drag on its frame, the repaint callback.

use std::sync::Arc;

/// Native handles of a window, as `raw-window-handle` provides them.
#[derive(Clone, Copy, Debug)]
pub struct NativeWindow {
    pub window: raw_window_handle::RawWindowHandle,
    pub display: raw_window_handle::RawDisplayHandle,
}

/// The window system the toolkit draws on, read once from the name the toolkit gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowSystem {
    Wayland,
    /// X11, Windows' desktop, or a toolkit without a display.
    Other,
}

impl WindowSystem {
    /// The window system the toolkit names `compositor` (GPUI's compositor name; empty on Windows).
    pub fn named(compositor: &str) -> WindowSystem {
        if compositor == "Wayland" { WindowSystem::Wayland } else { WindowSystem::Other }
    }

    /// A window learns where on the screen it is and may be placed at a position; Wayland keeps both to itself.
    pub fn tells_positions(self) -> bool {
        match self {
            WindowSystem::Wayland => false,
            WindowSystem::Other => true,
        }
    }
}

/// What a pointer drag on filemar's own window frame does: move the window or resize it at an edge or corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowDrag {
    Move,
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Called (on any thread) when the app should draw the window again.
pub type Repaint = Arc<dyn Fn() + Send + Sync>;
