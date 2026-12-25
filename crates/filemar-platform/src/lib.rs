//! Platform layer: the app's OS ports and their adapters. All operating-system-specific code lives in
//! `windows/`, `linux/`, `macos/` and `unix/` behind the [`Platform`] trait; the rest of the code base has no `#[cfg(target_os)]`.
//!
//! Layout, bottom up: `types`, `window`, `dnd`, `pty`, `preview_host` and `video` hold the ports' values; `common` what the
//! adapters share (cfg-free); `unix` what the adapters for Unix systems share; `listed_trash` what those for systems share
//! whose trash can be listed; `areas` the ports (`Platform`, the area traits, `WindowChrome`); `linux`,
//! `macos` and `windows` the adapters; `temp`, `instance` and `peers` cfg-free services over an adapter's temporary folder and
//! local socket. This root is the facade ([`current`], [`ui_thread`], [`place_rules`]), which no adapter uses.
//!
//! Everything that may block (icons, thumbnails, locations, clipboard, disk space) is meant to run on worker
//! threads, never on the UI thread.

mod areas;
mod common;
pub mod dnd;
pub mod instance;
mod location_name;
pub mod peers;
pub mod preview_host;
pub mod pty;
mod socket_serve;
pub mod temp;
mod types;
pub mod video;
mod window;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(target_os = "linux", windows))]
mod listed_trash;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

/// Local sockets between filemar's processes: `Listener` and `Stream`, the same on every platform.
#[cfg(unix)]
pub(crate) use unix::local_socket;
#[cfg(windows)]
pub(crate) use windows::local_socket;

/// The temporary folder's system part (common `temp_dir::TempRules`).
#[cfg(unix)]
pub(crate) use unix::temp_folder::NativeTemp;
#[cfg(windows)]
pub(crate) use windows::temp_folder::NativeTemp;

/// The system's part of the Unix sockets (`unix::local_socket::SocketRules`).
#[cfg(target_os = "linux")]
pub(crate) use linux::sockets::LinuxSockets as NativeSockets;
#[cfg(target_os = "macos")]
pub(crate) use macos::sockets::MacSockets as NativeSockets;

#[cfg(target_os = "linux")]
use linux::LinuxPlatform as Native;
#[cfg(target_os = "macos")]
use macos::MacPlatform as Native;
#[cfg(windows)]
use windows::WindowsPlatform as Native;

pub use areas::*;
pub use common::cloud_sources::CloudSources;
pub use common::{DiagnosticSink, decode_image, decodes_image, image_thumbnail, log_to, on_failure, unsupported};
pub use common::{ElevationFailure, Offered, OpenFailure, PlatformError, PlatformFailure, Unwritten};
pub use common::{ExecArg, ExecCode, ExecLine, ExecPiece, FieldCode};
pub use location_name::LocationName;
pub use types::*;
pub use window::{NativeWindow, Repaint, WindowDrag, WindowSystem};

/// The implementation for the platform filemar was built for.
pub fn current() -> &'static dyn Platform {
    &Native
}

/// The functions that must run on GPUI's UI thread. Call it only there: debug builds check that every call comes
/// from the thread of the first one.
pub fn ui_thread() -> &'static dyn WindowChrome {
    #[cfg(debug_assertions)]
    {
        // Set by the first call (the UI thread); process-wide to catch calls from other threads in debug builds.
        static UI_THREAD: std::sync::OnceLock<std::thread::ThreadId> = std::sync::OnceLock::new();
        let id = *UI_THREAD.get_or_init(|| std::thread::current().id());
        debug_assert_eq!(id, std::thread::current().id());
    }
    &Native
}

/// How this system writes places, for reading the place a path names (fs's `path::Place::from_path`), without the
/// folders the app learned.
pub fn place_rules() -> filemar_fs::path::Rules {
    filemar_fs::path::Rules { slash_share_lists: current().capabilities().slash_share_lists }
}
