//! Linux implementation of the areas about programs and the process: launcher, system, shells.

use super::{
    LinuxPlatform, accent, autostart, default_fm, desktop_entry, folder_programs, fonts, pty, shell, terminal, tray,
    unsupported, update,
};
use crate::{AppInfo, Launcher, ParentWindow, Shells, System, TrayCallback, TrayHandle, TraySpec};
use filemar_core::machine::FontFace;
use filemar_core::place::LocalPath;
use std::io;
use std::path::{Path, PathBuf};

impl Launcher for LinuxPlatform {
    fn open(&self, path: &LocalPath, _parent: ParentWindow) -> io::Result<()> {
        shell::open(path)
    }

    fn open_url(&self, url: &str) -> io::Result<()> {
        shell::open(Path::new(url))
    }

    fn apps_for(&self, path: &Path) -> Vec<AppInfo> {
        desktop_entry::apps_for(path)
    }

    fn folder_programs(&self) -> Vec<crate::FolderProgram> {
        folder_programs::find()
    }

    fn open_with(&self, path: &LocalPath, app: Option<&AppInfo>, _parent: ParentWindow) -> io::Result<()> {
        match app {
            Some(app) => shell::open_with(path, app),
            None => Err(unsupported(tr_mark!("platform.no_open_with_dialog"))),
        }
    }

    fn run_as_admin(&self, _path: &LocalPath, _parent: ParentWindow) -> io::Result<()> {
        Err(unsupported(tr_mark!("common.not_supported_system")))
    }

    fn run_elevated(&self, _exe: &Path, _args: &str) -> io::Result<bool> {
        Err(unsupported(tr_mark!("common.not_supported_system")))
    }

    fn run_capture(&self, program: &str, args: &[&str], dir: &LocalPath) -> io::Result<Vec<u8>> {
        let command = std::process::Command::new(program);
        crate::capture(command, args, dir)
    }

    fn find_program(&self, name: &str) -> Option<PathBuf> {
        crate::programs::find(name, "", &[])
    }

    fn launch(&self, program: &str, args: &[String], dir: &LocalPath, elevated: bool) -> io::Result<()> {
        if elevated {
            return Err(unsupported(tr_mark!("common.not_supported_system")));
        }
        shell::launch(program, args, dir)
    }

    fn open_terminal(&self, dir: &LocalPath) -> io::Result<()> {
        terminal::open(dir)
    }

    fn run_as_user(&self, _exe: &LocalPath) -> io::Result<()> {
        Err(unsupported(tr_mark!("common.not_supported_system")))
    }

    fn is_elevated(&self) -> bool {
        rustix::process::geteuid().is_root()
    }
}

impl System for LinuxPlatform {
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
        autostart::set(exe)
    }

    fn ui_font(&self) -> Option<FontFace> {
        fonts::ui_font()
    }

    fn installation(&self) -> Option<crate::Installation> {
        update::installation()
    }

    fn download(&self, url: &str, out: &mut dyn io::Write, control: &filemar_core::control::Control) -> io::Result<()> {
        update::download(url, out, control)
    }

    fn limit_memory(&self) {
        // Applies to the whole process (every thread, every mapping) from the next page fault on.
        let _ = rustix::thread::disable_transparent_huge_pages(true);
    }

    fn raw_command_line(&self) -> Option<String> {
        None
    }

    fn hand_off_command_line(&self, _raw: &str) -> io::Result<()> {
        Err(unsupported(tr_mark!("platform.no_file_manager_hand_off")))
    }

    fn ui_language(&self) -> String {
        fonts::ui_language()
    }

    fn accent_colors(&self) -> Option<crate::AccentColors> {
        accent::accent_colors()
    }

    fn create_tray(&self, spec: TraySpec, on_event: TrayCallback) -> io::Result<Box<dyn TrayHandle>> {
        tray::create(spec, on_event)
    }

    fn host_names(&self) -> Vec<String> {
        pty::host_names()
    }
}

impl Shells for LinuxPlatform {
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
