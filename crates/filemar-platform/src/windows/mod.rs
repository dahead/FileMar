//! Windows implementation of the [`Platform`] trait.

mod attributes;
mod autostart;
mod border;
mod clipboard;
mod context_menu;
mod default_fm;
mod details;
mod dir_reader;
mod dnd;
mod drive_watch;
mod drives;
mod eject;
mod explorer_args;
mod files;
mod folder_programs;
mod fonts;
mod gdi;
mod icons;
mod input;
mod links;
pub mod local_socket;
mod locations;
mod memory;
mod netwatch;
mod network;
mod pidl;
mod pins;
mod pipe_security;
mod place_icons;
mod preview_host;
mod pty;
mod pty_tree;
mod recycle;
mod registry;
mod shell;
mod sync_roots;
mod tags;
pub mod temp_folder;
mod trash_room;
mod tray;
mod update;
mod util;

use crate::dnd::DragEnded;
use crate::trash::SystemTrash;
use crate::{
    AppInfo, Capabilities, ClipboardFiles, DiskSpace, Image, Location, NativeWindow, ParentWindow, PlaceIcon, Platform,
    TrayCallback, TrayHandle, TraySpec,
};
use filemar_core::dir_reader::DirReader;
use filemar_core::file_ops::Trash;
use filemar_core::machine::FontFace;
use filemar_core::naming::NameRules;
use filemar_core::paths::PathCase;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

pub use dir_reader::WindowsDirReader;

pub struct WindowsPlatform;

impl Platform for WindowsPlatform {
    fn name(&self) -> &'static str {
        "Windows"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            run_as_admin: true,
            open_with_dialog: true,
            trash_name: tr_mark!("common.recycle_bin"),
            native_menu: true,
            shell_links: true,
            system_border: true,
            system_caption: true,
            mount_volumes: false,
            connect_server: true,
            drive_letters: true,
            preview_handlers: true,
        }
    }

    fn path_case(&self) -> PathCase {
        PathCase::Insensitive
    }

    fn name_rules(&self) -> NameRules {
        NameRules::WINDOWS
    }

    fn dir_reader(&self) -> Arc<dyn DirReader> {
        Arc::new(WindowsDirReader)
    }

    fn trash_content(&self, id: &std::ffi::OsStr) -> PathBuf {
        // The id is the item's parsing name: its path inside `$Recycle.Bin`.
        PathBuf::from(id)
    }

    fn trash_room(&self, path: &std::path::Path) -> Option<u64> {
        trash_room::room(path)
    }

    fn trash(&self) -> Arc<dyn Trash> {
        static TRASH: OnceLock<Arc<SystemTrash>> = OnceLock::new();
        TRASH
            .get_or_init(|| Arc::new(SystemTrash::with_precise_time(PathCase::Insensitive, recycle::deleted_ticks)))
            .clone()
    }

    fn files(&self) -> Arc<dyn filemar_core::file_ops::Files> {
        Arc::new(files::WindowsFiles)
    }

    fn attributes(&self) -> Arc<dyn filemar_core::file_ops::attrs::Attributes> {
        Arc::new(attributes::WindowsAttributes)
    }

    fn tags(&self) -> Arc<dyn filemar_core::tags::TagStore> {
        Arc::new(tags::StreamTags)
    }

    fn type_icon(&self, ext: &str, is_dir: bool, size: u32) -> Option<Image> {
        icons::type_icon(ext, is_dir, size)
    }

    fn needs_item_icon(&self, ext: &str, attrs: u32) -> bool {
        icons::needs_item_icon(ext, attrs)
    }

    fn item_icon(&self, path: &Path, size: u32) -> Option<Image> {
        icons::item_icon(path, size)
    }

    fn program_icon(&self, program: &str, size: u32) -> Option<Image> {
        icons::program_icon(program, size)
    }

    fn place_icon(&self, place: PlaceIcon, path: &Path, size: u32) -> Option<Image> {
        place_icons::place_icon(place, path, size)
    }

    fn type_name(&self, ext: &str, is_dir: bool) -> Option<String> {
        icons::type_name(ext, is_dir)
    }

    fn thumbnail(&self, path: &Path, size: u32) -> Option<Image> {
        icons::thumbnail(path, size)
    }

    fn open(&self, path: &Path, parent: ParentWindow) -> io::Result<()> {
        shell::open(path, parent)
    }

    fn apps_for(&self, _path: &Path) -> Vec<AppInfo> {
        Vec::new()
    }

    fn folder_programs(&self) -> Vec<crate::FolderProgram> {
        folder_programs::find()
    }

    fn open_with(&self, path: &Path, _app: Option<&AppInfo>, parent: ParentWindow) -> io::Result<()> {
        shell::open_with_dialog(path, parent)
    }

    fn run_as_admin(&self, path: &Path, parent: ParentWindow) -> io::Result<()> {
        shell::run_as_admin(path, parent)
    }

    fn run_elevated(&self, exe: &Path, args: &str) -> io::Result<bool> {
        shell::run_elevated(exe, args)
    }

    fn connect_server(&self, request: &crate::ConnectRequest) -> io::Result<PathBuf> {
        network::connect(request)
    }

    fn ssh_agent(&self) -> io::Result<Box<dyn crate::Duplex>> {
        // The agent of Windows' own OpenSSH (service "ssh-agent").
        let pipe = std::fs::OpenOptions::new().read(true).write(true).open(r"\\.\pipe\openssh-ssh-agent")?;
        Ok(Box::new(pipe))
    }

    fn server_schemes(&self) -> &'static [filemar_core::cloud::server::Scheme] {
        use filemar_core::cloud::server::Scheme;
        &[Scheme::Smb, Scheme::Dav, Scheme::Davs]
    }

    fn free_drive_letters(&self) -> Vec<char> {
        network::free_drive_letters()
    }

    fn reconnect_network(&self, path: &Path, remote: &str, interactive: bool) -> io::Result<()> {
        network::reconnect(path, remote, interactive)
    }

    fn disconnect_network(&self, path: &Path) -> io::Result<()> {
        network::disconnect(path)
    }

    fn watch_network(&self, changed: Box<dyn Fn() + Send>) {
        netwatch::watch(changed);
    }

    fn register_restart(&self) {
        use windows::Win32::System::Recovery::{RESTART_NO_CRASH, RESTART_NO_HANG, RegisterApplicationRestart};
        let args = windows::core::HSTRING::from(crate::RESTART_SWITCH);
        // SAFETY: a valid NUL-terminated string; only restarts after a system restart or update, not after a
        // crash or hang.
        if let Err(e) = unsafe { RegisterApplicationRestart(&args, RESTART_NO_CRASH | RESTART_NO_HANG) } {
            eprintln!("cannot register for restart after a Windows restart: {e}");
        }
    }

    fn run_capture(&self, program: &str, args: &[&str], dir: &Path) -> io::Result<Vec<u8>> {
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

    fn file_details(&self, path: &Path) -> crate::FileDetails {
        details::file_details(path)
    }

    fn set_permissions(&self, _path: &Path, _mode: u32) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, filemar_core::i18n::t("platform.no_unix_permissions")))
    }

    fn launch(&self, program: &str, args: &[String], dir: &Path, elevated: bool) -> io::Result<()> {
        shell::launch(program, args, dir, elevated)
    }

    fn open_terminal(&self, dir: &Path) -> io::Result<()> {
        links::open_terminal(dir)
    }

    fn create_link(&self, target: &Path, link: &Path) -> io::Result<()> {
        links::create_shortcut(target, link)
    }

    fn eject(&self, path: &Path) -> io::Result<()> {
        eject::eject(path)
    }

    fn watch_volumes(&self, changed: Box<dyn Fn() + Send>) {
        drive_watch::watch(changed);
    }

    fn create_symlink(&self, target: &Path, link: &Path) -> io::Result<()> {
        links::create_symlink(target, link)
    }

    fn shortcut_target(&self, link: &Path) -> Option<PathBuf> {
        let is_lnk = link.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
        if is_lnk { links::shortcut_target(link) } else { None }
    }

    fn run_as_user(&self, exe: &Path) -> io::Result<()> {
        shell::run_as_user(exe)
    }

    fn is_elevated(&self) -> bool {
        shell::is_elevated()
    }

    fn set_clipboard_files(&self, paths: &[PathBuf], cut: bool) -> io::Result<()> {
        clipboard::set_files(paths, cut)
    }

    fn start_file_drag(&self, paths: &[PathBuf], allowed: crate::dnd::DropEffects, ended: DragEnded) -> io::Result<()> {
        dnd::start_file_drag(paths, allowed, ended)
    }

    fn show_native_menu(&self, paths: &[PathBuf], parent: ParentWindow, at: (i32, i32)) -> io::Result<()> {
        context_menu::show(paths, parent, at)
    }

    fn clipboard_files(&self) -> io::Result<Option<ClipboardFiles>> {
        clipboard::files()
    }

    fn default_file_manager(&self, exe: &Path) -> bool {
        default_fm::is_default(exe)
    }

    fn set_default_file_manager(&self, exe: Option<&Path>) -> io::Result<()> {
        default_fm::set(exe)
    }

    fn system_pinned_folders(&self) -> Vec<PathBuf> {
        pins::pinned_folders()
    }

    fn locations(&self) -> Vec<Location> {
        let mut all = locations::user_folders();
        all.extend(self.cloud_locations());
        all.extend(drives::drives());
        all
    }

    fn cloud_locations(&self) -> Vec<Location> {
        // OneDrive's own reading first (grouped by organization), then the other sync roots, then the clients'
        // configuration files; a folder found twice keeps its first entry.
        let onedrive = locations::cloud_folders();
        let case = filemar_core::paths::PathCase::Insensitive;
        let mut others = sync_roots::sync_roots();
        others.extend(sync_roots::google_drive());
        others.extend(crate::cloud_clients::folders());
        let known = |f: &filemar_core::cloud::CloudFolder| onedrive.iter().any(|l| case.is_under(&f.path, &l.path));
        let others = filemar_core::cloud::merge(others.into_iter().filter(|f| !known(f)).collect(), case);
        onedrive.into_iter().chain(others.into_iter().map(crate::cloud_clients::location)).collect()
    }

    fn cloud_stamp(&self) -> u64 {
        crate::cloud_clients::stamp() ^ sync_roots::stamp().rotate_left(1)
    }

    fn drive_locations(&self) -> Vec<Location> {
        drives::drives()
    }

    fn disk_space(&self, path: &Path) -> Option<DiskSpace> {
        drives::disk_space(path)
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

    fn memory_usage(&self) -> Option<(u64, u64)> {
        memory::memory_usage()
    }

    fn private_memory(&self) -> Option<u64> {
        memory::private_memory()
    }

    fn named_memory(&self, _name: &str) -> Option<u64> {
        None
    }

    fn limit_memory(&self) {
        // Large pages need a privilege and are never used implicitly on Windows.
    }

    fn raw_command_line(&self) -> Option<String> {
        explorer_args::raw_command_line()
    }

    fn shell_folder(&self, name: &str) -> Option<PathBuf> {
        explorer_args::shell_folder(name)
    }

    fn hand_off_command_line(&self, raw: &str) -> io::Result<()> {
        explorer_args::hand_off(raw)
    }

    fn has_preview_handler(&self, path: &Path) -> bool {
        preview_host::handler_for(path).is_some()
    }

    fn attach_preview_host(
        &self,
        window: NativeWindow,
        repaint: crate::Repaint,
    ) -> Option<Box<dyn crate::preview_host::PreviewHost>> {
        preview_host::Host::attach(window, repaint).map(|h| Box::new(h) as Box<dyn crate::preview_host::PreviewHost>)
    }

    fn ui_language(&self) -> String {
        fonts::ui_language()
    }

    fn accent_colors(&self) -> Option<crate::AccentColors> {
        fonts::accent_colors()
    }

    fn set_window_border_color(&self, window: NativeWindow, rgb: Option<[u8; 3]>) {
        border::set_window_border_color(window, rgb);
    }

    fn toggle_maximized(&self, window: NativeWindow) -> bool {
        border::toggle_maximized(window)
    }

    fn begin_window_drag(&self, window: NativeWindow, drag: crate::WindowDrag) -> bool {
        border::begin_window_drag(window, drag)
    }

    fn accept_virtual_files(&self, window: NativeWindow) -> bool {
        dnd::accept_virtual_files(window)
    }

    fn window_snapping(&self) -> Option<bool> {
        input::window_snapping()
    }

    fn send_chord(&self, keys: &[&str]) -> bool {
        input::send_chord(keys)
    }

    fn send_click(&self, window: NativeWindow, at: (i32, i32), count: u32) -> bool {
        input::send_click(window, at, count)
    }

    fn shells(&self) -> Vec<filemar_core::terminal::shell::ShellInfo> {
        pty::shells()
    }

    fn spawn_shell(
        &self,
        shell: &filemar_core::terminal::shell::ShellInfo,
        dir: &Path,
        size: crate::pty::PtySize,
    ) -> io::Result<crate::pty::SpawnedPty> {
        pty::spawn(shell, dir, size)
    }

    fn create_tray(&self, spec: TraySpec, on_event: TrayCallback) -> io::Result<Box<dyn TrayHandle>> {
        tray::create(spec, on_event)
    }
}
