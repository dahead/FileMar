//! Platform layer. All operating-system-specific code lives in `windows/` and `linux/` behind the
//! [`Platform`] trait; the rest of the code base has no `#[cfg(target_os)]`.
//!
//! Everything that may block (icons, thumbnails, locations, clipboard, disk space) is meant to run on worker
//! threads, never on the UI thread.

/// Marks a UI text this crate hands to filemar, which translates it where it shows it (`t(text)`). The macro is the
/// text itself; it only tells filemar's text extractor (`filemar-i18n`) to take it into the catalogs.
macro_rules! tr_mark {
    ($text:literal) => {
        $text
    };
}

mod areas;
mod cloud_clients;
pub mod dnd;
pub mod failure;
pub mod image_util;
pub mod instance;
pub mod peers;
pub mod preview_host;
mod programs;
pub mod pty;
mod socket_serve;
pub mod temp;
pub mod thumbnail;
pub mod trash;
mod trash_folder;
mod types;
mod virtual_folders;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

/// Local sockets between filemar's processes: `Listener` and `Stream`, the same on both platforms.
#[cfg(target_os = "linux")]
pub(crate) use linux::local_socket;
#[cfg(windows)]
pub(crate) use windows::local_socket;

#[cfg(target_os = "linux")]
use linux::temp_folder;
#[cfg(windows)]
use windows::temp_folder;

pub use areas::*;
pub use types::*;

use filemar_core::dir_reader::DirReader;
use filemar_core::file_ops::attrs::Attributes;
use filemar_core::naming::NameRules;
use filemar_core::paths::PathCase;
use filemar_core::place::LocalPath;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Native handles of a window, as `raw-window-handle` provides them.
#[derive(Clone, Copy, Debug)]
pub struct NativeWindow {
    pub window: raw_window_handle::RawWindowHandle,
    pub display: raw_window_handle::RawDisplayHandle,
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

/// A stream to read from and write to (a local socket or pipe).
pub trait Duplex: io::Read + io::Write + Send {}

impl<T: io::Read + io::Write + Send> Duplex for T {}

/// Operating-system services used by the app.
pub trait Platform: Send + Sync {
    /// Short name of the platform, e.g. for logs and the about dialog.
    fn name(&self) -> &'static str;
    /// Which optional functions this platform offers (the UI hides the others).
    fn capabilities(&self) -> Capabilities;
    fn path_case(&self) -> PathCase;
    fn name_rules(&self) -> NameRules;
    /// Fast native folder enumeration with full attributes.
    fn dir_reader(&self) -> Arc<dyn DirReader>;
    /// What copying, moving and deleting need from the file system: file identity, a copy that keeps what the
    /// file system stores with a file, links as links (`filemar_core::file_ops::Files`).
    fn files(&self) -> Arc<dyn filemar_core::file_ops::Files>;
    /// Reads and changes the read-only / hidden flags and the times of items (set attributes and its undo).
    /// Blocking: call it from a worker.
    fn attributes(&self) -> Arc<dyn Attributes>;
    /// Reads and writes the tags stored in items (`filemar_core::tags`: Linux extended attribute, Windows alternate
    /// data stream). Blocking: call it from a worker.
    fn tags(&self) -> Arc<dyn filemar_core::tags::TagStore>;
    /// The system trash: moving items there, its room on a volume, its items, restoring and purging.
    fn trash_bin(&self) -> &dyn TrashBin;
    /// Icons, type names and thumbnails (worker threads).
    fn icons(&self) -> &dyn Icons;
    /// Opening files and web addresses, starting programs, the terminal.
    fn launcher(&self) -> &dyn Launcher;
    /// The file list on the system clipboard.
    fn clipboard(&self) -> &dyn Clipboard;
    /// Sidebar locations, drives and volumes, shell folders, disk space.
    fn places(&self) -> &dyn Places;
    /// Network drives, server connections and the SSH agent.
    fn network(&self) -> &dyn Network;
    /// Details, permissions and links of single items.
    fn items(&self) -> &dyn Items;
    /// filemar in the system: command line, restart, autostart, default file manager, tray, appearance, updates.
    fn system(&self) -> &dyn System;
    /// Installed shells and their pseudo terminals for the embedded terminal.
    fn shells(&self) -> &dyn Shells;

    // ---- UI thread ------------------------------------------------------------------------------------------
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
    /// pixels) and runs the chosen entry ([`Capabilities::native_menu`]). Returns at once; the menu runs on its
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
    /// The system has a preview handler for `path` (Windows: a registered `IPreviewHandler`). Reads the registry:
    /// call it from a worker.
    fn has_preview_handler(&self, path: &LocalPath) -> bool;
    /// A native preview host for `window` (on the UI thread, after the window was created); `repaint` is called
    /// when its state changes. `None` where the system has no preview handlers.
    fn attach_preview_host(&self, window: NativeWindow, repaint: Repaint)
    -> Option<Box<dyn preview_host::PreviewHost>>;
}

/// Command line switch added to the autostart entry, so the app knows it was started at login.
pub const AUTOSTART_SWITCH: &str = "--autostart";

/// Command line switch of a restart (e.g. with administrator rights): wait for the running instance to quit and take
/// its place instead of handing the arguments to it.
pub const RESTART_SWITCH: &str = "--wait-instance";

/// The implementation for the platform filemar was built for.
pub fn current() -> &'static dyn Platform {
    #[cfg(windows)]
    return &windows::WindowsPlatform;
    #[cfg(target_os = "linux")]
    return &linux::LinuxPlatform;
}

/// How this system writes places, for reading a path's kind (core `place`), without the folders the app learned.
pub fn place_rules() -> filemar_core::place::Rules {
    filemar_core::place::Rules { slash_share_lists: current().capabilities().slash_share_lists }
}

/// Runs `command` with `args` in `dir` and returns its standard output (shared by the platforms' `run_capture`).
fn capture(mut command: std::process::Command, args: &[&str], dir: &Path) -> io::Result<Vec<u8>> {
    use std::process::Stdio;
    let output = command.args(args).current_dir(dir).stdin(Stdio::null()).stderr(Stdio::piped()).output()?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        let message = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(io::Error::other(if message.is_empty() { output.status.to_string() } else { message }))
    }
}

/// `Unsupported` with the text the user reads.
pub(crate) fn unsupported() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, filemar_core::i18n::t("common.not_supported_system"))
}
