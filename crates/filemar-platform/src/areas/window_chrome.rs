use crate::{NativeWindow, ParentWindow, Repaint, WindowDrag, dnd, preview_host, unsupported};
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
    /// Shows the system's own context menu for `paths` (all in one folder) at screen position `at` (physical
    /// pixels) and runs the chosen entry ([`crate::Capabilities::native_menu`]). Returns at once; the menu runs on its
    /// own thread.
    fn show_native_menu(&self, paths: &[PathBuf], parent: ParentWindow, at: (i32, i32)) -> io::Result<()>;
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
    /// A native preview host for `window` (on the UI thread, after the window was created); `repaint` is called
    /// when its state changes. `None` where the system has no preview handlers.
    fn attach_preview_host(&self, window: NativeWindow, repaint: Repaint)
    -> Option<Box<dyn preview_host::PreviewHost>>;
}
