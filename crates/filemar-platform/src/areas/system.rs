use crate::types::TrayCallback;
use crate::types::{AccentColors, AccessGrant, Locale, ProcessEnd, TrayHandle, TraySpec};
use filemar_core::machine::FontFace;
use filemar_core::update::{Installation, NoSelfUpdate};
use std::io::{self, Write as _};
use std::path::Path;

/// filemar's place in the system ([`crate::Platform::system`]).
pub trait System: Send + Sync {
    /// filemar runs and owns the session: from now on it comes back with its windows after a system restart, until
    /// [`Self::settle_restart`] says otherwise. Windows ("Restart apps after signing in") and Linux start it with
    /// `Switch::Restart`; macOS opens the programs that ran at logout by itself.
    fn register_restart(&self);
    /// The process that called [`Self::register_restart`] ends: after `end` by the user it does not come back.
    /// Nothing on Windows, which only starts programs again that ran until the system went down.
    fn settle_restart(&self, _end: ProcessEnd) {}
    /// Whether the last process ended with its login session instead of being quit (on Linux also in a crash), so
    /// this one brings its windows back; asked before [`Self::register_restart`]. `false` on Windows, where
    /// `Switch::Restart` says it.
    fn ended_with_session(&self) -> bool {
        false
    }
    /// The command line after the program name, unsplit, where the system keeps it (Windows: Explorer's arguments
    /// are split at commas, not like the C runtime does); `None` where the split arguments are all there is.
    fn raw_command_line(&self) -> Option<String>;
    /// Hands a command line filemar cannot show (Control Panel, Recycle Bin, …) unchanged to the system's file
    /// manager (Windows: explorer.exe); unsupported elsewhere.
    fn hand_off_command_line(&self, raw: &str) -> io::Result<()>;
    /// Writes `line` for the user of the terminal filemar was started from: to the standard output, on Windows to the
    /// terminal's console when the output is not redirected. Fails when there is no terminal.
    fn print_line(&self, line: &str) -> io::Result<()> {
        writeln!(io::stdout(), "{line}")
    }
    /// Is filemar started at login?
    fn autostart_enabled(&self) -> bool;
    /// Starts `exe` (with `Switch::Autostart`) at login, or removes the entry when `exe` is `None`.
    fn set_autostart(&self, exe: Option<&Path>) -> io::Result<()>;
    /// Folders open with `exe` by default (Windows: folders, drives and This PC; Linux: the `inode/directory`
    /// default; macOS: volumes and what other programs show in the Finder, for the running app whatever `exe` is).
    /// Reads the registry, `mimeapps.list` or the preferences: call it from a worker.
    fn default_file_manager(&self, exe: &Path) -> bool;
    /// Makes `exe` the default for folders, or gives them back to the system's file manager with `None`.
    /// Blocking, on macOS until the user has answered the system's question: call it from a worker.
    fn set_default_file_manager(&self, exe: Option<&Path>) -> io::Result<()>;
    /// Shows a tray icon. `on_event` is called on a background thread. The icon disappears when the returned
    /// handle is dropped.
    fn create_tray(&self, spec: TraySpec, on_event: TrayCallback) -> io::Result<Box<dyn TrayHandle>>;
    /// The UI font: Iosevka (falling back to the desktop's sans-serif font) on Linux, Segoe UI Variable on
    /// Windows. May take ~10 ms (font lookup): cache the result.
    fn ui_font(&self) -> Option<FontFace>;
    /// The user's UI language; `None` if unknown. Cheap.
    fn ui_language(&self) -> Option<Locale>;
    /// The user's accent color, if the system has one. May block (D-Bus on Linux): call it from a worker.
    fn accent_colors(&self) -> Option<AccentColors>;
    /// What the user can allow in the system's settings so that reading does not fail with `error` again (macOS'
    /// privacy protection); `None` where nothing can be allowed. Cheap.
    fn missing_grant(&self, _error: &io::Error) -> Option<AccessGrant> {
        None
    }
    /// The copy of filemar that runs, which an update replaces, or why it cannot be replaced.
    fn installation(&self) -> Result<Installation, NoSelfUpdate>;
    /// Process `pid` still runs (when that cannot be told: `true`). Cheap.
    fn process_runs(&self, pid: filemar_fs::ids::Pid) -> bool;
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
