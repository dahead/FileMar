use crate::{AppInfo, FolderProgram, ParentWindow};
use filemar_core::place::LocalPath;
use std::io;
use std::path::{Path, PathBuf};

/// Opening files and starting programs ([`crate::Platform::launcher`]).
pub trait Launcher: Send + Sync {
    /// Opens a file with its default application (or a folder in the system file manager).
    fn open(&self, path: &LocalPath, parent: ParentWindow) -> io::Result<()>;
    /// Opens the web address `url` (`https://…`) in the default browser.
    fn open_url(&self, url: &str) -> io::Result<()>;
    /// Applications that can open `path`, also of a file on a server (known by its name; it opens as a local copy).
    /// Empty where the system offers its own chooser ([`crate::Capabilities::open_with_dialog`]).
    fn apps_for(&self, path: &Path) -> Vec<AppInfo>;
    /// File managers, terminals and editors found on this computer that can open a folder (blocking: call from a
    /// worker).
    fn folder_programs(&self) -> Vec<FolderProgram>;
    /// Opens `path` with `app`, or shows the system's "Open with" dialog when `app` is `None`.
    fn open_with(&self, path: &LocalPath, app: Option<&AppInfo>, parent: ParentWindow) -> io::Result<()>;
    /// Starting programs with other rights (Windows: administrator, another user); `None` where the system cannot.
    fn elevation(&self) -> Option<&dyn Elevation>;
    /// Runs a command-line tool in `dir` without a window and returns its standard output (blocking: workers only).
    /// Fails when the program cannot start or exits with an error.
    fn run_capture(&self, program: &str, args: &[&str], dir: &LocalPath) -> io::Result<Vec<u8>>;
    /// A command-line program (`rsync`) in the `PATH` or, on Windows, where its usual builds install it.
    fn find_program(&self, name: &str) -> Option<PathBuf>;
    /// Makes `command` start without a console window (Windows); nothing elsewhere.
    fn hide_console(&self, _command: &mut std::process::Command) {}
    /// How the rsync build at `program` writes local paths (Cygwin's `/cygdrive/c/…`, MSYS2's `/c/…` on Windows).
    fn rsync_path_style(&self, _program: &Path) -> filemar_core::cloud::rsync::PathStyle {
        filemar_core::cloud::rsync::PathStyle::Native
    }
    /// Starts `program` – a path, a program on the `PATH`, or a document / URL to open – with `args` in `dir`,
    /// without waiting for it; `elevated` asks for administrator rights (only where [`Launcher::elevation`] is
    /// `Some`).
    fn launch(&self, program: &str, args: &[String], dir: &LocalPath, elevated: bool) -> io::Result<()>;
    /// Opens the system's terminal in `dir` (Windows Terminal or PowerShell; the desktop's terminal emulator).
    /// Blocking only briefly (spawns): call it from a worker.
    fn open_terminal(&self, dir: &LocalPath) -> io::Result<()>;
    /// The process runs with administrator rights.
    fn is_elevated(&self) -> bool;
}

/// Starting programs with other rights ([`Launcher::elevation`]).
pub trait Elevation: Send + Sync {
    /// Starts `path` with administrator rights.
    fn run_as_admin(&self, path: &LocalPath, parent: ParentWindow) -> io::Result<()>;
    /// Starts program `exe` with `args` and administrator rights; `Ok(false)` when the user declined.
    fn run_elevated(&self, exe: &Path, args: &str) -> io::Result<bool>;
    /// Starts program `exe` as another user – the system asks for the account.
    fn run_as_user(&self, exe: &LocalPath) -> io::Result<()>;
}
