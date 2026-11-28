//! Platform layer. All operating-system-specific code lives in `windows/` and `linux/` behind the
//! [`Platform`] trait; the rest of the code base has no `#[cfg(target_os)]`.
//!
//! Everything that may block (icons, thumbnails, locations, clipboard, disk space) is meant to run on worker
//! threads, never on the UI thread.
#![allow(
    clippy::multiple_inherent_impl,
    clippy::partial_pub_fields,
    clippy::print_stderr,
    unreachable_pub,
    reason = "migrated in M4"
)]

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

#[cfg(target_os = "linux")]
use linux::LinuxPlatform as Native;
#[cfg(windows)]
use windows::WindowsPlatform as Native;

pub use areas::*;
pub use types::*;

use filemar_core::dir_reader::DirReader;
use filemar_core::file_ops::attrs::Attributes;
use filemar_core::naming::NameRules;
use filemar_core::paths::PathCase;
use std::io;
use std::path::Path;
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
    /// Facts about this system the UI follows (names, dialogs, window frame, path forms).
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
    /// Mounting and unmounting volumes (Linux UDisks2); `None` where the user cannot.
    fn volumes(&self) -> Option<&dyn Volumes>;
    /// The system's preview handlers (Windows); `None` where it has none.
    fn previews(&self) -> Option<&dyn Previews>;
}

/// Command line switch added to the autostart entry, so the app knows it was started at login.
pub const AUTOSTART_SWITCH: &str = "--autostart";

/// Command line switch of a restart (e.g. with administrator rights): wait for the running instance to quit and take
/// its place instead of handing the arguments to it.
pub const RESTART_SWITCH: &str = "--wait-instance";

/// The implementation for the platform filemar was built for.
pub fn current() -> &'static dyn Platform {
    &Native
}

/// The functions that must run on GPUI's UI thread. Call it only there: debug builds check that every call comes
/// from the thread of the first one.
pub fn ui_thread() -> &'static dyn WindowChrome {
    #[cfg(debug_assertions)]
    {
        static UI_THREAD: std::sync::OnceLock<std::thread::ThreadId> = std::sync::OnceLock::new();
        let id = *UI_THREAD.get_or_init(|| std::thread::current().id());
        debug_assert_eq!(id, std::thread::current().id());
    }
    &Native
}

/// How this system writes places, for reading a path's kind (core `place`), without the folders the app learned.
pub fn place_rules() -> filemar_core::place::Rules {
    filemar_core::place::Rules { slash_share_lists: current().capabilities().slash_share_lists }
}

/// Runs `command` with `args` in `dir` and returns its standard output (shared by the platforms' `capture`).
fn capture(mut command: std::process::Command, args: &[std::ffi::OsString], dir: Option<&Path>) -> io::Result<Vec<u8>> {
    use std::process::Stdio;
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    let output = command.args(args).stdin(Stdio::null()).stderr(Stdio::piped()).output()?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        let message = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(io::Error::other(if message.is_empty() { output.status.to_string() } else { message }))
    }
}

/// `Unsupported` with the text the user reads.
pub fn unsupported() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, filemar_core::i18n::t("common.not_supported_system"))
}
