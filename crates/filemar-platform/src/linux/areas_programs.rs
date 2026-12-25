//! Linux implementation of the areas about programs and the process: launcher, system, shells.

use super::{
    LinuxPlatform, accent, autostart, default_fm, desktop_entry, folder_programs, fonts, installation, polkit::Polkit,
    pty, session_restart, shell, terminal, tray, xdg,
};
use crate::areas::{Launcher, Shells, System};
use crate::types::{
    AppInfo, AppsFor, LaunchRequest, ParentWindow, ProcessEnd, RunAs, Started, TrayCallback, TrayHandle, TraySpec,
};
use crate::unix;
use filemar_core::machine::FontFace;
use filemar_core::update::HttpsUrl;
use filemar_fs::path::LocalPath;
use std::io;
use std::path::{Path, PathBuf};

impl Launcher for LinuxPlatform {
    fn open(&self, path: &LocalPath, _parent: Option<ParentWindow>) -> io::Result<()> {
        shell::open(path)
    }

    fn open_url(&self, url: &HttpsUrl) -> io::Result<()> {
        shell::open_url(url)
    }

    fn apps_for(&self, file: AppsFor<'_>) -> Vec<AppInfo> {
        match file {
            AppsFor::Local(path) => desktop_entry::apps_for(path),
            AppsFor::Named(name) => desktop_entry::apps_for_name(name),
        }
    }

    fn folder_programs(&self) -> Vec<filemar_core::folder_apps::FolderApp> {
        folder_programs::find()
    }

    fn open_with(&self, path: &LocalPath, app: Option<&AppInfo>, _parent: Option<ParentWindow>) -> io::Result<()> {
        match app {
            Some(app) => shell::open_with(path, app),
            None => Err(crate::PlatformError::NoOpenWithDialog.into()),
        }
    }

    fn elevation(&self) -> Option<&dyn crate::areas::Elevation> {
        Polkit::installed().then_some(&&Polkit as &dyn crate::areas::Elevation)
    }

    fn capture(&self, request: &LaunchRequest) -> io::Result<Vec<u8>> {
        if request.run_as != RunAs::Normal {
            return Err(crate::common::unsupported());
        }
        let command = std::process::Command::new(&request.program);
        crate::common::capture(command, &request.args, request.dir.as_deref())
    }

    fn find_program(&self, name: &str) -> Option<PathBuf> {
        crate::common::programs::find(name, "", &[])
    }

    fn launch(&self, request: &LaunchRequest) -> io::Result<Started> {
        if request.run_as != RunAs::Normal {
            return unix::elevation::launch(&Polkit, request, |name| self.find_program(name));
        }
        shell::launch(&request.program, &request.args, request.dir.as_deref()).map(|()| Started::Running)
    }

    fn open_terminal(&self, dir: &LocalPath) -> io::Result<()> {
        terminal::open(dir)
    }

    fn is_elevated(&self) -> bool {
        rustix::process::geteuid().is_root()
    }
}

impl System for LinuxPlatform {
    fn register_restart(&self) {
        if let Err(e) = session_restart::register() {
            crate::common::diagnostic(format_args!("cannot register for the next login: {e}"));
        }
    }

    fn settle_restart(&self, end: ProcessEnd) {
        if let Err(e) = session_restart::settle(end) {
            crate::common::diagnostic(format_args!("cannot remove the entry for the next login: {e}"));
        }
    }

    fn ended_with_session(&self) -> bool {
        session_restart::is_left()
    }

    fn default_file_manager(&self, _exe: &Path) -> bool {
        default_fm::is_default()
    }

    fn set_default_file_manager(&self, exe: Option<&Path>) -> io::Result<()> {
        default_fm::set(exe)
    }

    fn autostart_enabled(&self) -> bool {
        autostart::is_enabled()
    }

    fn set_autostart(&self, exe: Option<&Path>) -> io::Result<()> {
        autostart::set(exe)?;
        session_restart::follow_autostart()
    }

    fn ui_font(&self) -> Option<FontFace> {
        fonts::ui_font()
    }

    fn installation(&self) -> Result<filemar_core::update::Installation, filemar_core::update::NoSelfUpdate> {
        installation::installation()
    }

    fn process_runs(&self, pid: filemar_fs::ids::Pid) -> bool {
        use crate::common::temp_dir::TempRules as _;
        crate::NativeTemp.process_runs(pid.get())
    }

    fn download(
        &self,
        url: &filemar_core::update::HttpsUrl,
        out: &mut dyn io::Write,
        control: &filemar_fs::control::Control,
    ) -> Result<(), filemar_core::update::DownloadError> {
        unix::download::download(url, out, control)
    }

    fn limit_memory(&self) {
        // Applies to the whole process (every thread, every mapping) from the next page fault on.
        let _ = rustix::thread::disable_transparent_huge_pages(true);
    }

    fn raw_command_line(&self) -> Option<String> {
        None
    }

    fn hand_off_command_line(&self, _raw: &str) -> io::Result<()> {
        Err(crate::PlatformError::NoFileManagerHandOff.into())
    }

    fn ui_language(&self) -> Option<crate::types::Locale> {
        crate::types::Locale::new(xdg::message_locale())
    }

    fn accent_colors(&self) -> Option<crate::types::AccentColors> {
        accent::accent_colors()
    }

    fn create_tray(&self, spec: TraySpec, on_event: TrayCallback) -> io::Result<Box<dyn TrayHandle>> {
        tray::create(spec, on_event)
    }

    fn host_names(&self) -> Vec<String> {
        unix::pty::host_names()
    }
}

impl Shells for LinuxPlatform {
    fn shells(&self) -> Vec<filemar_core::launch::ShellInfo> {
        unix::pty::shells()
    }

    fn spawn_shell(
        &self,
        shell: &filemar_core::launch::ShellInfo,
        dir: &LocalPath,
        size: crate::pty::PtySize,
    ) -> io::Result<crate::pty::SpawnedPty> {
        unix::pty::spawn(pty::open()?, shell, dir, size, None)
    }
}
