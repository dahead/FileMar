use crate::types::TrayCallback;
use crate::types::{AccentColors, Installation, TrayHandle, TraySpec};
use filemar_core::machine::FontFace;
use std::io;
use std::path::Path;

/// Command line switch added to the autostart entry, so the app knows it was started at login.
pub const AUTOSTART_SWITCH: &str = "--autostart";

/// Command line switch of a restart (e.g. with administrator rights): wait for the running instance to quit and take
/// its place instead of handing the arguments to it.
pub const RESTART_SWITCH: &str = "--wait-instance";

/// filemar's place in the system ([`crate::Platform::system`]).
pub trait System: Send + Sync {
    /// Asks the system to start filemar again with its windows after a system restart ("Restart apps after
    /// signing in", Windows; the new process gets [`crate::RESTART_SWITCH`]). Nothing where the system has no such
    /// thing.
    fn register_restart(&self) {}
    /// The command line after the program name, unsplit, where the system keeps it (Windows: Explorer's arguments
    /// are split at commas, not like the C runtime does); `None` where the split arguments are all there is.
    fn raw_command_line(&self) -> Option<String>;
    /// Hands a command line filemar cannot show (Control Panel, Recycle Bin, …) unchanged to the system's file
    /// manager (Windows: explorer.exe); unsupported elsewhere.
    fn hand_off_command_line(&self, raw: &str) -> io::Result<()>;
    /// Is filemar started at login?
    fn autostart_enabled(&self) -> bool;
    /// Starts `exe` (with [`crate::AUTOSTART_SWITCH`]) at login, or removes the entry when `exe` is `None`.
    fn set_autostart(&self, exe: Option<&Path>) -> io::Result<()>;
    /// Folders open with `exe` by default (Windows: folders, drives and This PC; Linux: the `inode/directory` default).
    /// Reads the registry or `mimeapps.list`: call it from a worker.
    fn default_file_manager(&self, exe: &Path) -> bool;
    /// Makes `exe` the default for folders, or gives them back to the system's file manager with `None`.
    fn set_default_file_manager(&self, exe: Option<&Path>) -> io::Result<()>;
    /// Shows a tray icon. `on_event` is called on a background thread. The icon disappears when the returned
    /// handle is dropped.
    fn create_tray(&self, spec: TraySpec, on_event: TrayCallback) -> io::Result<Box<dyn TrayHandle>>;
    /// The UI font: Iosevka (falling back to the desktop's sans-serif font) on Linux, Segoe UI Variable on
    /// Windows. May take ~10 ms (font lookup): cache the result.
    fn ui_font(&self) -> Option<FontFace>;
    /// The user's UI language as a locale name ("de-DE", "en_US.UTF-8"; "" if unknown). Cheap.
    fn ui_language(&self) -> String;
    /// The user's accent color, if the system has one. May block (D-Bus on Linux): call it from a worker.
    fn accent_colors(&self) -> Option<AccentColors>;
    /// How filemar is installed; `None` when a package manager owns the program (it updates it, not filemar).
    fn installation(&self) -> Option<Installation>;
    /// Downloads `url` (https only, also after redirects) into `out`, checking `control` between chunks (a cancel
    /// ends it with `DownloadError::Cancelled`). Blocks: call it from a worker.
    fn download(
        &self,
        url: &filemar_core::update::HttpsUrl,
        out: &mut dyn io::Write,
        control: &filemar_fs::control::Control,
    ) -> Result<(), filemar_core::update::DownloadError>;
    /// Keeps the process' memory small (called first thing in `main`): on Linux, no transparent huge pages – with
    /// THP "always", every touched 4 KiB of the allocator's arenas can pull in a 2 MiB page. Nothing on Windows.
    fn limit_memory(&self);
    /// This computer's names as shells write them in a `file://host/path` folder report (Linux: the kernel's host
    /// name; Windows: the DNS host name and the NetBIOS name). Cheap.
    fn host_names(&self) -> Vec<String>;
}
