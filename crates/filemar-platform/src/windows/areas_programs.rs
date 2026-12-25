//! Windows implementation of the areas about programs and the process: launcher, system, shells.

use super::{
    WindowsPlatform, autostart, default_fm, explorer_args, folder_programs, fonts, links, pty, shell, terminal_output,
    tray, update,
};
use crate::areas::{Launcher, Shells, System};
use crate::types::{AppInfo, LaunchRequest, ParentWindow, RunAs, Started, TrayCallback, TrayHandle, TraySpec};
use filemar_core::machine::FontFace;
use filemar_core::update::HttpsUrl;
use filemar_fs::path::LocalPath;
use std::io;
use std::path::{Path, PathBuf};

impl Launcher for WindowsPlatform {
    fn open(&self, path: &LocalPath, parent: Option<ParentWindow>) -> io::Result<()> {
        shell::open(path, parent)
    }

    fn open_url(&self, url: &HttpsUrl) -> io::Result<()> {
        shell::open_url(url)
    }

    fn apps_for(&self, _file: crate::types::AppsFor<'_>) -> Vec<AppInfo> {
        Vec::new()
    }

    fn folder_programs(&self) -> Vec<filemar_core::folder_apps::FolderApp> {
        folder_programs::find()
    }

    fn open_with(&self, path: &LocalPath, _app: Option<&AppInfo>, parent: Option<ParentWindow>) -> io::Result<()> {
        shell::open_with_dialog(path, parent)
    }

    fn elevation(&self) -> Option<&dyn crate::areas::Elevation> {
        Some(self)
    }

    fn capture(&self, request: &LaunchRequest) -> io::Result<Vec<u8>> {
        use std::os::windows::process::CommandExt;
        if request.run_as != RunAs::Normal {
            return Err(crate::common::unsupported());
        }
        // CREATE_NO_WINDOW: a console tool started from the GUI must not flash a console window.
        let mut command = std::process::Command::new(&request.program);
        command.creation_flags(0x0800_0000);
        crate::common::capture(command, &request.args, request.dir.as_deref())
    }

    fn find_program(&self, name: &str) -> Option<PathBuf> {
        // cwRsync, MSYS2 and Git for Windows put rsync (and their ssh) here.
        let mut extra: Vec<PathBuf> = Vec::new();
        for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Some(base) = std::env::var_os(var).map(PathBuf::from) {
                extra.push(base.join(r"cwRsync\bin"));
                extra.push(base.join(r"Git\usr\bin"));
            }
        }
        extra.extend([r"C:\cwRsync\bin", r"C:\msys64\usr\bin", r"C:\tools\msys64\usr\bin"].map(PathBuf::from));
        crate::common::programs::find(name, ".exe", &extra)
    }

    fn hide_console(&self, command: &mut std::process::Command) {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW.
        command.creation_flags(0x0800_0000);
    }

    fn rsync_path_flavor(&self, program: &Path) -> filemar_core::cloud::RsyncPathFlavor {
        use filemar_core::cloud::RsyncPathFlavor;
        // MSYS2 (and Git for Windows, an MSYS2 build) take `/c/…`; cwRsync and other Cygwin builds `/cygdrive/c/…`.
        let text = program.to_string_lossy().to_lowercase();
        let msys = text.contains("msys") || text.contains(r"\git\") || program.with_file_name("msys-2.0.dll").exists();
        if msys { RsyncPathFlavor::Msys } else { RsyncPathFlavor::Cygwin }
    }

    fn launch(&self, request: &LaunchRequest) -> io::Result<Started> {
        // The callers' arguments are strings (custom commands, switches): the lossy conversion changes none.
        let args: Vec<String> = request.args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
        let dir = request.dir.as_deref();
        match request.run_as {
            RunAs::Normal => shell::launch(&request.program, &args, dir, false),
            RunAs::Admin => shell::launch(&request.program, &args, dir, true),
            RunAs::Unelevated => shell::run_as_user(Path::new(&request.program), &args, dir),
        }
    }

    fn open_terminal(&self, dir: &LocalPath) -> io::Result<()> {
        links::open_terminal(dir)
    }

    fn is_elevated(&self) -> bool {
        shell::is_elevated()
    }
}

impl crate::areas::Elevation for WindowsPlatform {
    fn run_as_admin(&self, path: &LocalPath, parent: Option<ParentWindow>) -> io::Result<()> {
        shell::run_as_admin(path, parent)
    }

    fn elevates_windows(&self) -> bool {
        true
    }
}

impl System for WindowsPlatform {
    fn register_restart(&self) {
        use windows::Win32::System::Recovery::{RESTART_NO_CRASH, RESTART_NO_HANG, RegisterApplicationRestart};
        let args = windows::core::HSTRING::from(filemar_core::launch::Switch::Restart.to_string());
        // SAFETY: a valid NUL-terminated string; only restarts after a system restart or update, not after a
        // crash or hang.
        if let Err(e) = unsafe { RegisterApplicationRestart(&args, RESTART_NO_CRASH | RESTART_NO_HANG) } {
            crate::common::diagnostic(format_args!("cannot register for restart after a Windows restart: {e}"));
        }
    }

    fn default_file_manager(&self, exe: &Path) -> bool {
        default_fm::is_default(exe)
    }

    fn set_default_file_manager(&self, exe: Option<&Path>) -> io::Result<()> {
        default_fm::set(exe)
    }

    fn autostart_enabled(&self) -> bool {
        autostart::is_enabled()
    }

    fn set_autostart(&self, exe: Option<&Path>) -> io::Result<()> {
        autostart::set(exe)
    }

    fn ui_font(&self) -> Option<FontFace> {
        fonts::ui_font()
    }

    fn installation(&self) -> Result<filemar_core::update::Installation, filemar_core::update::NoSelfUpdate> {
        use filemar_core::update::{Installation, NoSelfUpdate, PackageKind};
        let exe = std::env::current_exe().map_err(|_| NoSelfUpdate::UnknownPlace)?;
        Ok(Installation::new(exe, PackageKind::Zip))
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
        update::download(url, out, control)
    }

    fn limit_memory(&self) {
        // Large pages need a privilege and are never used implicitly on Windows.
    }

    fn print_line(&self, line: &str) -> io::Result<()> {
        terminal_output::print_line(line)
    }

    fn raw_command_line(&self) -> Option<String> {
        explorer_args::raw_command_line()
    }

    fn hand_off_command_line(&self, raw: &str) -> io::Result<()> {
        explorer_args::hand_off(raw)
    }

    fn ui_language(&self) -> Option<crate::types::Locale> {
        crate::types::Locale::new(fonts::ui_language())
    }

    fn accent_colors(&self) -> Option<crate::types::AccentColors> {
        fonts::accent_colors()
    }

    fn create_tray(&self, spec: TraySpec, on_event: TrayCallback) -> io::Result<Box<dyn TrayHandle>> {
        tray::create(spec, on_event)
    }

    fn host_names(&self) -> Vec<String> {
        pty::host_names()
    }
}

impl Shells for WindowsPlatform {
    fn shells(&self) -> Vec<filemar_core::launch::ShellInfo> {
        pty::shells()
    }

    fn spawn_shell(
        &self,
        shell: &filemar_core::launch::ShellInfo,
        dir: &LocalPath,
        size: crate::pty::PtySize,
    ) -> io::Result<crate::pty::SpawnedPty> {
        pty::spawn(shell, dir, size)
    }
}
