//! Windows implementation of the areas about programs and the process: launcher, system, shells.

use super::{
    WindowsPlatform, autostart, default_fm, explorer_args, folder_programs, fonts, links, pty, shell, tray, update,
};
use crate::{AppInfo, Launcher, ParentWindow, Shells, System, TrayCallback, TrayHandle, TraySpec};
use filemar_core::machine::FontFace;
use filemar_core::place::LocalPath;
use std::io;
use std::path::{Path, PathBuf};

impl Launcher for WindowsPlatform {
    fn open(&self, path: &LocalPath, parent: ParentWindow) -> io::Result<()> {
        shell::open(path, parent)
    }

    fn open_url(&self, url: &str) -> io::Result<()> {
        shell::open(Path::new(url), ParentWindow(0))
    }

    fn apps_for(&self, _path: &Path) -> Vec<AppInfo> {
        Vec::new()
    }

    fn folder_programs(&self) -> Vec<crate::FolderProgram> {
        folder_programs::find()
    }

    fn open_with(&self, path: &LocalPath, _app: Option<&AppInfo>, parent: ParentWindow) -> io::Result<()> {
        shell::open_with_dialog(path, parent)
    }

    fn elevation(&self) -> Option<&dyn crate::Elevation> {
        Some(self)
    }

    fn run_capture(&self, program: &str, args: &[&str], dir: &LocalPath) -> io::Result<Vec<u8>> {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: a console tool started from the GUI must not flash a console window.
        let mut command = std::process::Command::new(program);
        command.creation_flags(0x0800_0000);
        crate::capture(command, args, dir)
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
        crate::programs::find(name, ".exe", &extra)
    }

    fn hide_console(&self, command: &mut std::process::Command) {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW.
        command.creation_flags(0x0800_0000);
    }

    fn rsync_path_style(&self, program: &Path) -> filemar_core::cloud::rsync::PathStyle {
        use filemar_core::cloud::rsync::PathStyle;
        // MSYS2 (and Git for Windows, an MSYS2 build) take `/c/…`; cwRsync and other Cygwin builds `/cygdrive/c/…`.
        let text = program.to_string_lossy().to_lowercase();
        let msys = text.contains("msys") || text.contains(r"\git\") || program.with_file_name("msys-2.0.dll").exists();
        if msys { PathStyle::Msys } else { PathStyle::Cygwin }
    }

    fn launch(&self, program: &str, args: &[String], dir: &LocalPath, elevated: bool) -> io::Result<()> {
        shell::launch(program, args, dir, elevated)
    }

    fn open_terminal(&self, dir: &LocalPath) -> io::Result<()> {
        links::open_terminal(dir)
    }

    fn is_elevated(&self) -> bool {
        shell::is_elevated()
    }
}

impl crate::Elevation for WindowsPlatform {
    fn run_as_admin(&self, path: &LocalPath, parent: ParentWindow) -> io::Result<()> {
        shell::run_as_admin(path, parent)
    }

    fn run_elevated(&self, exe: &Path, args: &str) -> io::Result<bool> {
        shell::run_elevated(exe, args)
    }

    fn run_as_user(&self, exe: &LocalPath) -> io::Result<()> {
        shell::run_as_user(exe)
    }
}

impl System for WindowsPlatform {
    fn register_restart(&self) {
        use windows::Win32::System::Recovery::{RESTART_NO_CRASH, RESTART_NO_HANG, RegisterApplicationRestart};
        let args = windows::core::HSTRING::from(crate::RESTART_SWITCH);
        // SAFETY: a valid NUL-terminated string; only restarts after a system restart or update, not after a
        // crash or hang.
        if let Err(e) = unsafe { RegisterApplicationRestart(&args, RESTART_NO_CRASH | RESTART_NO_HANG) } {
            eprintln!("cannot register for restart after a Windows restart: {e}");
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

    fn installation(&self) -> Option<crate::Installation> {
        let exe = std::env::current_exe().ok()?;
        Some(crate::Installation { exe, kind: filemar_core::update::PackageKind::Zip })
    }

    fn download(&self, url: &str, out: &mut dyn io::Write, control: &filemar_core::control::Control) -> io::Result<()> {
        update::download(url, out, control)
    }

    fn limit_memory(&self) {
        // Large pages need a privilege and are never used implicitly on Windows.
    }

    fn raw_command_line(&self) -> Option<String> {
        explorer_args::raw_command_line()
    }

    fn hand_off_command_line(&self, raw: &str) -> io::Result<()> {
        explorer_args::hand_off(raw)
    }

    fn ui_language(&self) -> String {
        fonts::ui_language()
    }

    fn accent_colors(&self) -> Option<crate::AccentColors> {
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
    fn shells(&self) -> Vec<filemar_core::terminal::shell::ShellInfo> {
        pty::shells()
    }

    fn spawn_shell(
        &self,
        shell: &filemar_core::terminal::shell::ShellInfo,
        dir: &LocalPath,
        size: crate::pty::PtySize,
    ) -> io::Result<crate::pty::SpawnedPty> {
        pty::spawn(shell, dir, size)
    }
}
