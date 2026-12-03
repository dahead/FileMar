use crate::common::unsupported;
use crate::dnd;
use crate::types::ParentWindow;
use crate::window::{NativeWindow, WindowDrag};
use std::io;
use std::path::PathBuf;

/// Functions that must run on GPUI's UI thread: file drags, the native menu, the window frame, the preview host
/// ([`crate::ui_thread`]).
pub trait WindowChrome {
    /// Drags `paths` out of the app while the primary pointer button is down, without making any window a drop
    /// target (GPUI is the drop target itself). Returns at once; `ended` follows. `Unsupported` where the
    /// platform cannot do it.
    fn start_file_drag(
        &self,
        _paths: &[PathBuf],
        _allowed: dnd::DropEffects,
        _ended: dnd::DragEnded,
    ) -> io::Result<()> {
        Err(unsupported())
    }
    /// The system's own file context menu (Windows "Show more options"); `None` where it has none.
    fn native_menu(&self) -> Option<&dyn NativeMenu>;
    /// Color of the thin border the system draws around `window` (Windows 11; the active tab's folder color);
    /// `None` = the system's default. Nothing where the system draws no such border.
    fn set_window_border_color(&self, _window: NativeWindow, _rgb: Option<[u8; 3]>) {}
    /// Maximizes `window`, or restores it when it is maximized. Returns `false` where the UI toolkit's own call
    /// already toggles (X11, Wayland), so the caller uses that.
    fn toggle_maximized(&self, _window: NativeWindow) -> bool {
        false
    }
    /// Starts moving or resizing `window` with the pressed left button, from a mouse-down handler on the UI
    /// thread. Returns `false` where the UI toolkit's own call does it (X11, Wayland), so the caller uses that.
    fn begin_window_drag(&self, _window: NativeWindow, _drag: WindowDrag) -> bool {
        false
    }
    /// Lets a UI toolkit's own drop target take virtual files (Outlook attachments, remote desktop files) as if
    /// they were files: they are written to a temporary folder on the drop (Windows). Call once per window on its
    /// UI thread after the toolkit registered its drop target; returns whether it worked.
    fn accept_virtual_files(&self, _window: NativeWindow) -> bool {
        false
    }
    /// The system's preview handlers shown in a native window (Windows); `None` where it has none.
    fn preview_host(&self) -> Option<&dyn crate::areas::PreviewHost>;
}

/// The system's own file context menu ([`WindowChrome::native_menu`]).
pub trait NativeMenu {
    /// Shows the system's context menu for `paths` (all in one folder) at screen position `at` (physical pixels)
    /// and runs the chosen entry; `parent` owns what a chosen entry shows. Returns at once; the menu runs on its own
    /// thread.
    fn show_native_menu(&self, paths: &[PathBuf], parent: Option<ParentWindow>, at: (i32, i32)) -> io::Result<()>;
}
