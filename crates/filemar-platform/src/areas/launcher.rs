use crate::types::{AppInfo, AppsFor, LaunchRequest, ParentWindow, Started};
use filemar_core::update::HttpsUrl;
use filemar_fs::path::LocalPath;
use std::io;
use std::path::{Path, PathBuf};

/// Opening files and starting programs ([`crate::Platform::launcher`]).
pub trait Launcher: Send + Sync {
    /// Opens a file with its default application (or a folder in the system file manager); `parent` owns the
    /// dialogs the system shows on the way.
    fn open(&self, path: &LocalPath, parent: Option<ParentWindow>) -> io::Result<()>;
    /// Opens the web address `url` in the default browser.
    fn open_url(&self, url: &HttpsUrl) -> io::Result<()>;
    /// Applications that can open `file`, also a file on a server (it opens as a local copy). Empty where the
    /// system offers its own chooser ([`crate::Capabilities::open_with_dialog`]).
    fn apps_for(&self, file: AppsFor<'_>) -> Vec<AppInfo>;
    /// File managers, terminals and editors found on this computer that can open a folder (blocking: call from a
    /// worker).
    fn folder_programs(&self) -> Vec<filemar_core::folder_apps::FolderApp>;
    /// Opens `path` with `app`, or shows the system's "Open with" dialog (owned by `parent`) when `app` is `None`.
    fn open_with(&self, path: &LocalPath, app: Option<&AppInfo>, parent: Option<ParentWindow>) -> io::Result<()>;
    /// Starting programs with administrator rights (Windows: the UAC prompt, files too; Linux: polkit; macOS: the
    /// system's password window); `None` where the system cannot, and [`LaunchRequest`]s with another
    /// [`crate::RunAs`] than `Normal` fail there.
    fn elevation(&self) -> Option<&dyn Elevation>;
    /// Runs the command-line tool of `request` without a window and returns its standard output (blocking: workers
    /// only). Fails when the program cannot start or exits with an error; only [`crate::RunAs::Normal`].
    fn capture(&self, request: &LaunchRequest) -> io::Result<Vec<u8>>;
    /// A command-line program (`rsync`) in the `PATH` or, on Windows, where its usual builds install it.
    fn find_program(&self, name: &str) -> Option<PathBuf>;
    /// Makes `command` start without a console window (Windows); nothing elsewhere.
    fn hide_console(&self, _command: &mut std::process::Command) {}
    /// How the rsync build at `program` writes local paths (Cygwin's `/cygdrive/c/…`, MSYS2's `/c/…` on Windows).
    fn rsync_path_flavor(&self, _program: &Path) -> filemar_core::cloud::RsyncPathFlavor {
        filemar_core::cloud::RsyncPathFlavor::Native
    }
    /// Starts the program of `request` without waiting for it; [`Started::Declined`] when the user declined the
    /// system's prompt.
    fn launch(&self, request: &LaunchRequest) -> io::Result<Started>;
    /// Opens the system's terminal in `dir` (Windows Terminal or PowerShell; the desktop's terminal emulator).
    /// Blocking only briefly (spawns): call it from a worker.
    fn open_terminal(&self, dir: &LocalPath) -> io::Result<()>;
    /// The process runs with administrator rights.
    fn is_elevated(&self) -> bool;
}

/// Opening a file with administrator rights ([`Launcher::elevation`]).
pub trait Elevation: Send + Sync {
    /// Starts `path` with administrator rights (Windows: the system's "runas" verb on the file; elsewhere it must be
    /// a program). Where the system asks only after this returned, a refusal is a [`crate::PlatformFailure`].
    fn run_as_admin(&self, path: &LocalPath, parent: Option<ParentWindow>) -> io::Result<()>;
    /// Programs with windows of their own run with other rights too: filemar itself, or a shell as another user.
    fn elevates_windows(&self) -> bool;
}
