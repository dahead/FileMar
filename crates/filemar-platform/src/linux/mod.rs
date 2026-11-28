//! Linux implementation of the [`Platform`] trait.

mod accent;
mod attributes;
mod autostart;
mod clipboard;
mod connect;
mod default_fm;
mod desktop_entry;
mod details;
mod dir_reader;
mod files;
mod folder_programs;
mod fonts;
mod icons;
pub(crate) mod local_socket;
mod locations;
mod mime;
mod mime_magic;
mod netwatch;
mod pty;
mod shell;
mod shell_folders;
mod tags;
pub(crate) mod temp_folder;
mod terminal;
mod thumbnailer_sandbox;
mod thumbnailers;
mod thumbnails;
mod trash_room;
mod tray;
mod udisks;
mod update;
mod xdg;

use crate::trash::SystemTrash;
use crate::{
    AppInfo, Capabilities, ClipboardFiles, DiskSpace, Image, Location, ParentWindow, PlaceIcon, Platform, TrayCallback,
    TrayHandle, TraySpec,
};
use filemar_core::dir_reader::DirReader;
use filemar_core::file_ops::Trash;
use filemar_core::machine::FontFace;
use filemar_core::naming::NameRules;
use filemar_core::paths::PathCase;
use filemar_core::place::LocalPath;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

pub(crate) use dir_reader::LinuxDirReader;

pub(crate) struct LinuxPlatform;

impl Platform for LinuxPlatform {
    fn name(&self) -> &'static str {
        "Linux"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            run_as_admin: false,
            open_with_dialog: false,
            trash_name: tr_mark!("common.trash"),
            native_menu: false,
            shell_links: false,
            system_border: false,
            system_caption: false,
            mount_volumes: true,
            connect_server: true,
            drive_letters: false,
            preview_handlers: false,
            slash_share_lists: false,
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

    fn trash_room(&self, path: &LocalPath) -> Option<u64> {
        trash_room::room(path)
    }

    fn trash(&self) -> Arc<dyn Trash> {
        static TRASH: OnceLock<Arc<SystemTrash>> = OnceLock::new();
        TRASH.get_or_init(|| Arc::new(SystemTrash::new(PathCase::Sensitive, None))).clone()
    }

    fn files(&self) -> Arc<dyn filemar_core::file_ops::Files> {
        Arc::new(files::LinuxFiles)
    }

    fn attributes(&self) -> Arc<dyn filemar_core::file_ops::attrs::Attributes> {
        Arc::new(attributes::UnixAttributes)
    }

    fn tags(&self) -> Arc<dyn filemar_core::tags::TagStore> {
        Arc::new(tags::XattrTags)
    }

    fn type_icon(&self, ext: &str, is_dir: bool, size: u32) -> Option<Image> {
        icons::type_icon(ext, is_dir, size)
    }

    fn needs_item_icon(&self, ext: &str, _attrs: u32) -> bool {
        icons::needs_item_icon(ext)
    }

    fn item_icon(&self, path: &LocalPath, size: u32) -> Option<Image> {
        icons::item_icon(path, size)
    }

    fn program_icon(&self, program: &str, size: u32) -> Option<Image> {
        icons::program_icon(program, size)
    }

    fn place_icon(&self, place: PlaceIcon, _path: &Path, size: u32) -> Option<Image> {
        icons::place_icon(place, size)
    }

    fn type_name(&self, ext: &str, is_dir: bool) -> Option<String> {
        icons::type_name(ext, is_dir)
    }

    fn thumbnail(&self, path: &LocalPath, size: u32) -> Option<Image> {
        thumbnails::thumbnail(path, size)
    }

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

    fn reconnect_network(&self, _path: &Path, _remote: &str, _interactive: bool) -> io::Result<()> {
        Err(unsupported(tr_mark!("platform.system_reconnects_network")))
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

    fn connect_server(&self, request: &crate::ConnectRequest) -> io::Result<PathBuf> {
        // A user typed into the address (`sftp://alice@host`) counts when the user field is empty.
        let user = match (&request.user, &request.address.user) {
            (u, Some(from_address)) if u.is_empty() => from_address.clone(),
            (u, _) => u.clone(),
        };
        connect::connect(&request.address.uri(), &user, &request.password)
    }

    fn ssh_agent(&self) -> io::Result<Box<dyn crate::Duplex>> {
        let socket = std::env::var_os("SSH_AUTH_SOCK")
            .filter(|s| !s.is_empty())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, filemar_core::i18n::t("platform.no_ssh_agent")))?;
        Ok(Box::new(std::os::unix::net::UnixStream::connect(socket)?))
    }

    fn server_schemes(&self) -> &'static [filemar_core::cloud::server::Scheme] {
        use filemar_core::cloud::server::Scheme;
        // SFTP and FTP are not mounted: filemar speaks them itself on both systems (`filemar-remote`).
        &[Scheme::Smb, Scheme::Dav, Scheme::Davs]
    }

    fn watch_volumes(&self, changed: Box<dyn Fn() + Send>) {
        udisks::watch(changed);
    }

    fn disconnect_network(&self, path: &Path) -> io::Result<()> {
        // GVFS mounts (and most user mounts) unmount with gio; system mounts need umount (and rights).
        let dir = &LocalPath::from_system("/");
        let arg = path.to_string_lossy();
        self.run_capture("gio", &["mount", "-u", &arg], dir)
            .or_else(|_| self.run_capture("umount", &[&arg], dir))
            .map(drop)
    }

    fn run_capture(&self, program: &str, args: &[&str], dir: &LocalPath) -> io::Result<Vec<u8>> {
        let command = std::process::Command::new(program);
        crate::capture(command, args, dir)
    }

    fn find_program(&self, name: &str) -> Option<PathBuf> {
        crate::programs::find(name, "", &[])
    }

    fn file_details(&self, path: &LocalPath) -> crate::FileDetails {
        details::file_details(path)
    }

    fn set_permissions(&self, path: &LocalPath, mode: u32) -> io::Result<()> {
        details::set_permissions(path, mode)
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

    fn create_link(&self, target: &Path, link: &LocalPath) -> io::Result<()> {
        std::os::unix::fs::symlink(target, link)
    }

    fn create_symlink(&self, target: &Path, link: &LocalPath) -> io::Result<()> {
        std::os::unix::fs::symlink(target, link)
    }

    fn run_as_user(&self, _exe: &LocalPath) -> io::Result<()> {
        Err(unsupported(tr_mark!("common.not_supported_system")))
    }

    fn is_elevated(&self) -> bool {
        rustix::process::geteuid().is_root()
    }

    fn set_clipboard_files(&self, paths: &[PathBuf], cut: bool) -> io::Result<()> {
        clipboard::set_files(paths, cut)
    }

    fn show_native_menu(&self, _paths: &[PathBuf], _parent: ParentWindow, _at: (i32, i32)) -> io::Result<()> {
        Err(crate::unsupported())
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

    fn locations(&self) -> Vec<Location> {
        let mut all = locations::user_folders();
        all.extend(self.cloud_locations());
        all.extend(locations::mounts());
        all
    }

    fn cloud_locations(&self) -> Vec<Location> {
        let folders = filemar_core::cloud::merge(crate::cloud_clients::folders(), self.path_case());
        folders.into_iter().map(crate::cloud_clients::location).collect()
    }

    fn cloud_stamp(&self) -> u64 {
        crate::cloud_clients::stamp()
    }

    fn drive_locations(&self) -> Vec<Location> {
        locations::mounts()
    }

    fn disk_space(&self, path: &LocalPath) -> Option<DiskSpace> {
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
        Err(unsupported(tr_mark!("platform.no_file_manager_hand_off")))
    }

    fn has_preview_handler(&self, _path: &LocalPath) -> bool {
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
        dir: &LocalPath,
        size: crate::pty::PtySize,
    ) -> io::Result<crate::pty::SpawnedPty> {
        pty::spawn(shell, dir, size)
    }

    fn create_tray(&self, spec: TraySpec, on_event: TrayCallback) -> io::Result<Box<dyn TrayHandle>> {
        tray::create(spec, on_event)
    }

    fn host_names(&self) -> Vec<String> {
        pty::host_names()
    }
}

/// An "unsupported" error with the translated text of message id `id`.
fn unsupported(id: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, filemar_core::i18n::t(id))
}
