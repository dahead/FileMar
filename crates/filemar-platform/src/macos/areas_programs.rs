//! macOS implementation of the areas about programs and the process: launcher, system, shells.

use super::{
    MacPlatform, accent, admin_script::AdminScript, applications, autostart, default_fm, installation, language,
    opener, privacy, programs, pty, session_restart, tray,
};
use crate::areas::{Elevation, Launcher, Shells, System};
use crate::common::unsupported;
use crate::pty::{PtySize, SpawnedPty};
use crate::types::{
    AccentColors, AccessGrant, AppInfo, AppStart, AppsFor, LaunchRequest, Locale, ParentWindow, ProcessEnd, RunAs,
    Started, TrayCallback, TrayHandle, TraySpec,
};
use crate::unix;
use filemar_core::launch::ShellInfo;
use filemar_core::machine::FontFace;
use filemar_core::update::{DownloadError, HttpsUrl, Installation, NoSelfUpdate};
use filemar_fs::control::Control;
use filemar_fs::path::LocalPath;
use std::io;
use std::path::{Path, PathBuf};

impl Launcher for MacPlatform {
    fn open(&self, path: &LocalPath, _parent: Option<ParentWindow>) -> io::Result<()> {
        opener::open(path)
    }

    fn open_url(&self, url: &HttpsUrl) -> io::Result<()> {
        opener::open_url(url)
    }

    fn apps_for(&self, file: AppsFor<'_>) -> Vec<AppInfo> {
        applications::apps_for(file)
    }

    fn folder_programs(&self) -> Vec<filemar_core::folder_apps::FolderApp> {
        applications::for_folders()
    }

    fn open_with(&self, path: &LocalPath, app: Option<&AppInfo>, _parent: Option<ParentWindow>) -> io::Result<()> {
        match app.map(|app| &app.start) {
            Some(AppStart::Bundle(bundle)) => opener::open_with(path, bundle),
            Some(AppStart::Entry(_)) => Err(unsupported()),
            None => Err(crate::PlatformError::NoOpenWithDialog.into()),
        }
    }

    fn elevation(&self) -> Option<&dyn Elevation> {
        Some(&&AdminScript)
    }

    fn capture(&self, request: &LaunchRequest) -> io::Result<Vec<u8>> {
        if request.run_as != RunAs::Normal {
            return Err(unsupported());
        }
        let command = std::process::Command::new(&request.program);
        crate::common::capture(command, &request.args, request.dir.as_deref())
    }

    fn find_program(&self, name: &str) -> Option<PathBuf> {
        programs::find(name)
    }

    fn launch(&self, request: &LaunchRequest) -> io::Result<Started> {
        if request.run_as != RunAs::Normal {
            return unix::elevation::launch(&AdminScript, request, |name| self.find_program(name));
        }
        opener::launch(&request.program, &request.args, request.dir.as_deref()).map(|()| Started::Running)
    }

    fn open_terminal(&self, dir: &LocalPath) -> io::Result<()> {
        opener::open_terminal(dir)
    }

    fn is_elevated(&self) -> bool {
        rustix::process::geteuid().is_root()
    }
}

impl System for MacPlatform {
    fn register_restart(&self) {
        session_restart::register();
    }

    fn settle_restart(&self, end: ProcessEnd) {
        session_restart::settle(end);
    }

    fn ended_with_session(&self) -> bool {
        session_restart::is_left()
    }

    fn raw_command_line(&self) -> Option<String> {
        None
    }

    fn hand_off_command_line(&self, _raw: &str) -> io::Result<()> {
        Err(crate::PlatformError::NoFileManagerHandOff.into())
    }

    fn autostart_enabled(&self) -> bool {
        autostart::is_enabled()
    }

    fn set_autostart(&self, exe: Option<&Path>) -> io::Result<()> {
        autostart::set(exe)
    }

    fn default_file_manager(&self, _exe: &Path) -> bool {
        default_fm::is_default()
    }

    fn set_default_file_manager(&self, exe: Option<&Path>) -> io::Result<()> {
        default_fm::set(exe.is_some())
    }

    fn create_tray(&self, spec: TraySpec, on_event: TrayCallback) -> io::Result<Box<dyn TrayHandle>> {
        tray::create(&spec, on_event)
    }

    /// GPUI's default is the system's own font.
    fn ui_font(&self) -> Option<FontFace> {
        None
    }

    fn ui_language(&self) -> Option<Locale> {
        language::ui_language()
    }

    fn accent_colors(&self) -> Option<AccentColors> {
        accent::accent_colors()
    }

    fn missing_grant(&self, error: &io::Error) -> Option<AccessGrant> {
        privacy::missing_grant(error)
    }

    fn installation(&self) -> Result<Installation, NoSelfUpdate> {
        installation::installation()
    }

    fn process_runs(&self, pid: filemar_fs::ids::Pid) -> bool {
        use crate::common::temp_dir::TempRules as _;
        crate::NativeTemp.process_runs(pid.get())
    }

    fn download(&self, url: &HttpsUrl, out: &mut dyn io::Write, control: &Control) -> Result<(), DownloadError> {
        unix::download::download(url, out, control)
    }

    /// Nothing to do: macOS has no transparent huge pages.
    fn limit_memory(&self) {}

    fn host_names(&self) -> Vec<String> {
        unix::pty::host_names()
    }
}

impl Shells for MacPlatform {
    fn shells(&self) -> Vec<ShellInfo> {
        pty::shells()
    }

    fn spawn_shell(&self, shell: &ShellInfo, dir: &LocalPath, size: PtySize) -> io::Result<SpawnedPty> {
        unix::pty::spawn(pty::open()?, shell, dir, size, pty::missing_locale().as_ref())
    }
}
