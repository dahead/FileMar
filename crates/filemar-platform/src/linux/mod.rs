//! Linux implementation of the [`Platform`] trait.

mod accent;
#[cfg(test)]
mod archive_tests;
mod attributes;
mod autostart;
mod bookmarks;
mod clipboard;
mod connect;
mod default_fm;
mod desktop_entry;
mod details;
mod dir_reader;
mod files;
#[cfg(test)]
mod files_tests;
mod fonts;
mod icons;
pub mod local_socket;
mod locations;
mod memory;
mod mime;
mod mime_magic;
mod netwatch;
mod pty;
mod secrets;
mod shell;
mod shell_folders;
pub mod temp_folder;
mod terminal;
mod thumbnailer_sandbox;
mod thumbnailers;
mod thumbnails;
mod tray;
mod udisks;
mod update;
mod xdg;

use crate::trash::SystemTrash;
use crate::{
    AppInfo, Capabilities, ClipboardFiles, DiskSpace, Image, Location, ParentWindow, Platform, TrayCallback,
    TrayHandle, TraySpec,
};
use filemar_core::dir_reader::DirReader;
use filemar_core::file_ops::Trash;
use filemar_core::machine::FontFace;
use filemar_core::naming::NameRules;
use filemar_core::paths::PathCase;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

pub use dir_reader::LinuxDirReader;

pub struct LinuxPlatform;

impl Platform for LinuxPlatform {
    fn name(&self) -> &'static str {
        "Linux"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            run_as_admin: false,
            open_with_dialog: false,
            trash_name: tr_mark!("Trash"),
            native_menu: false,
            network_dialogs: false,
            shell_links: false,
            system_border: false,
            system_caption: false,
            mount_volumes: true,
            connect_server: true,
            system_pins: false,
            bookmarks: true,
            preview_handlers: false,
        }
    }

    fn path_case(&self) -> PathCase {
        PathCase::Sensitive
    }

    fn name_rules(&self) -> NameRules {
        NameRules::POSIX
    }

    fn dir_reader(&self) -> Arc<dyn DirReader> {
        Arc::new(LinuxDirReader)
    }

    fn trash_content(&self, id: &std::ffi::OsStr) -> PathBuf {
        // `<trash>/info/<name>.trashinfo` -> `<trash>/files/<name>`.
        let info = Path::new(id);
        let name = info.file_stem().unwrap_or_default();
        info.parent().and_then(Path::parent).map_or_else(|| info.to_path_buf(), |t| t.join("files").join(name))
    }

    fn trash(&self) -> Arc<dyn Trash> {
        static TRASH: OnceLock<Arc<SystemTrash>> = OnceLock::new();
        TRASH.get_or_init(|| Arc::new(SystemTrash::new(PathCase::Sensitive))).clone()
    }

    fn files(&self) -> Arc<dyn filemar_core::file_ops::Files> {
        Arc::new(files::LinuxFiles)
    }

    fn trash_id_text(&self, id: &std::ffi::OsStr) -> String {
        attributes::trash_id_text(id)
    }

    fn trash_id_from_text(&self, text: &str) -> Option<std::ffi::OsString> {
        attributes::trash_id_from_text(text)
    }

    fn attributes(&self) -> Arc<dyn filemar_core::file_ops::attrs::Attributes> {
        Arc::new(attributes::UnixAttributes)
    }

    fn type_icon(&self, ext: &str, is_dir: bool, size: u32) -> Option<Image> {
        icons::type_icon(ext, is_dir, size)
    }

    fn needs_item_icon(&self, ext: &str, _attrs: u32) -> bool {
        icons::needs_item_icon(ext)
    }

    fn item_icon(&self, path: &Path, size: u32) -> Option<Image> {
        icons::item_icon(path, size)
    }

    fn program_icon(&self, program: &str, size: u32) -> Option<Image> {
        icons::program_icon(program, size)
    }

    fn type_name(&self, ext: &str, is_dir: bool) -> Option<String> {
        icons::type_name(ext, is_dir)
    }

    fn thumbnail(&self, path: &Path, size: u32) -> Option<Image> {
        thumbnails::thumbnail(path, size)
    }

    fn open(&self, path: &Path, _parent: ParentWindow) -> io::Result<()> {
        shell::open(path)
    }

    fn apps_for(&self, path: &Path) -> Vec<AppInfo> {
        desktop_entry::apps_for(path)
    }

    fn open_with(&self, path: &Path, app: Option<&AppInfo>, _parent: ParentWindow) -> io::Result<()> {
        match app {
            Some(app) => shell::open_with(path, app),
            None => Err(io::Error::new(io::ErrorKind::Unsupported, "no system \"Open with\" dialog on Linux")),
        }
    }

    fn run_as_admin(&self, _path: &Path, _parent: ParentWindow) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "not supported on Linux"))
    }

    fn run_elevated(&self, _exe: &Path, _args: &str) -> io::Result<bool> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "not supported on Linux"))
    }

    fn network_dialog(&self, _map: bool) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "no network drive dialogs on Linux"))
    }

    fn reconnect_network(&self, _path: &Path, _remote: &str, _interactive: bool) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "network mounts are reconnected by the system on Linux"))
    }

    fn watch_network(&self, changed: Box<dyn Fn() + Send>) {
        netwatch::watch(changed);
    }

    fn eject(&self, path: &Path) -> io::Result<()> {
        udisks::unmount(path, true)
    }

    fn unmount(&self, path: &Path) -> io::Result<()> {
        udisks::unmount(path, false)
    }

    fn mountable_volumes(&self) -> Vec<crate::Volume> {
        udisks::mountable()
    }

    fn mount(&self, device: &str) -> io::Result<PathBuf> {
        udisks::mount(device)
    }

    fn connect_server(&self, address: &str, user: &str, password: &str) -> io::Result<PathBuf> {
        connect::connect(address, user, password)
    }

    fn watch_volumes(&self, changed: Box<dyn Fn() + Send>) {
        udisks::watch(changed);
    }

    fn disconnect_network(&self, path: &Path) -> io::Result<()> {
        // GVFS mounts (and most user mounts) unmount with gio; system mounts need umount (and rights).
        let dir = Path::new("/");
        let arg = path.to_string_lossy();
        self.run_capture("gio", &["mount", "-u", &arg], dir)
            .or_else(|_| self.run_capture("umount", &[&arg], dir))
            .map(drop)
    }

    fn run_capture(&self, program: &str, args: &[&str], dir: &Path) -> io::Result<Vec<u8>> {
        let command = std::process::Command::new(program);
        crate::capture(command, args, dir)
    }

    fn file_details(&self, path: &Path) -> crate::FileDetails {
        details::file_details(path)
    }

    fn set_permissions(&self, path: &Path, mode: u32) -> io::Result<()> {
        details::set_permissions(path, mode)
    }

    fn launch(&self, program: &str, args: &[String], dir: &Path, elevated: bool) -> io::Result<()> {
        if elevated {
            return Err(io::Error::new(io::ErrorKind::Unsupported, "not supported on Linux"));
        }
        shell::launch(program, args, dir)
    }

    fn open_terminal(&self, dir: &Path) -> io::Result<()> {
        terminal::open(dir)
    }

    fn create_link(&self, target: &Path, link: &Path) -> io::Result<()> {
        std::os::unix::fs::symlink(target, link)
    }

    fn create_symlink(&self, target: &Path, link: &Path) -> io::Result<()> {
        std::os::unix::fs::symlink(target, link)
    }

    fn run_as_user(&self, _exe: &Path) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "not supported on Linux"))
    }

    fn is_elevated(&self) -> bool {
        rustix::process::geteuid().is_root()
    }

    fn set_clipboard_files(&self, paths: &[PathBuf], cut: bool) -> io::Result<()> {
        clipboard::set_files(paths, cut)
    }

    fn show_native_menu(&self, _paths: &[PathBuf], _parent: ParentWindow, _at: (i32, i32)) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn clipboard_files(&self) -> io::Result<Option<ClipboardFiles>> {
        clipboard::files()
    }

    fn default_file_manager(&self, _exe: &Path) -> bool {
        default_fm::is_default()
    }

    fn set_default_file_manager(&self, exe: Option<&Path>) -> io::Result<()> {
        default_fm::set(exe)
    }

    fn system_pinned_folders(&self) -> Vec<PathBuf> {
        locations::bookmarks().into_iter().map(|l| l.path).collect()
    }

    fn set_system_pinned(&self, _path: &Path, _pin: bool) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn bookmarks(&self) -> Vec<Location> {
        locations::bookmarks()
    }

    fn edit_bookmarks(&self, edit: &crate::BookmarkEdit) -> io::Result<()> {
        bookmarks::edit(edit)
    }

    fn locations(&self) -> Vec<Location> {
        let mut all = locations::user_folders();
        all.extend(locations::bookmarks());
        all.extend(locations::mounts());
        all
    }

    fn drive_locations(&self) -> Vec<Location> {
        locations::mounts()
    }

    fn disk_space(&self, path: &Path) -> Option<DiskSpace> {
        locations::disk_space(path)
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

    fn memory_usage(&self) -> Option<(u64, u64)> {
        memory::memory_usage()
    }

    fn private_memory(&self) -> Option<u64> {
        memory::private_memory()
    }

    fn named_memory(&self, name: &str) -> Option<u64> {
        memory::named_memory(name)
    }

    fn secret_set(&self, name: &str, secret: &str) -> io::Result<()> {
        secrets::set(name, secret)
    }

    fn secret_get(&self, name: &str) -> io::Result<Option<filemar_core::secret::Secret>> {
        secrets::get(name)
    }

    fn secret_delete(&self, name: &str) -> io::Result<()> {
        secrets::delete(name)
    }

    fn limit_memory(&self) {
        // Applies to the whole process (every thread, every mapping) from the next page fault on.
        let _ = rustix::thread::disable_transparent_huge_pages(true);
    }

    fn raw_command_line(&self) -> Option<String> {
        None
    }

    fn shell_folder(&self, name: &str) -> Option<PathBuf> {
        shell_folders::shell_folder(name)
    }

    fn hand_off_command_line(&self, _raw: &str) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "no system file manager to hand off to"))
    }

    fn has_preview_handler(&self, _path: &Path) -> bool {
        false
    }

    fn attach_preview_host(
        &self,
        _window: crate::NativeWindow,
        _repaint: crate::Repaint,
    ) -> Option<Box<dyn crate::preview_host::PreviewHost>> {
        None
    }

    fn ui_language(&self) -> String {
        fonts::ui_language()
    }

    fn accent_colors(&self) -> Option<crate::AccentColors> {
        accent::accent_colors()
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
