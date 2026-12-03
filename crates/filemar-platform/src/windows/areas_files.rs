//! Windows implementation of the areas about files and places: trash, icons, clipboard, items, places, network.

use super::{
    WindowsPlatform, clipboard, details, drive_watch, drives, eject, explorer_args, icons, links, locations, netwatch,
    network, pins, place_icons, recycle, sync_roots, trash_room,
};
use crate::areas::{Clipboard, Icons, Items, Network, Places, TrashBin};
use crate::common::trash::SystemTrash;
use crate::types::{ClipboardFiles, DiskSpace, Image, Location, PlaceIcon};
use filemar_fs::listing::{Attrs, ItemKind};
use filemar_fs::path::LocalPath;
use filemar_fs::path::PathCase;
use filemar_fs::transfer::Trash;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

impl TrashBin for WindowsPlatform {
    fn trash_content(&self, id: &std::ffi::OsStr) -> PathBuf {
        // The id is the item's parsing name: its path inside `$Recycle.Bin`.
        PathBuf::from(id)
    }

    fn trash_room(&self, path: &LocalPath) -> Option<u64> {
        trash_room::room(path)
    }

    fn trash(&self) -> Arc<dyn Trash> {
        // Made on first use; one trash per system, shared by every caller.
        static TRASH: OnceLock<Arc<SystemTrash>> = OnceLock::new();
        TRASH.get_or_init(|| Arc::new(SystemTrash::new(PathCase::Insensitive, Some(recycle::deleted_ticks)))).clone()
    }
}

impl Icons for WindowsPlatform {
    fn type_icon(&self, ext: &str, is_dir: bool, size: u32) -> Option<Image> {
        icons::type_icon(ext, is_dir, size)
    }

    fn needs_item_icon(&self, ext: &str, kind: ItemKind, attrs: Attrs) -> bool {
        icons::needs_item_icon(ext, kind, attrs)
    }

    fn item_icon(&self, path: &LocalPath, size: u32) -> Option<Image> {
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

    fn thumbnail(&self, path: &LocalPath, size: u32) -> Option<Image> {
        icons::thumbnail(path, size)
    }
}

impl Clipboard for WindowsPlatform {
    fn set_clipboard_files(&self, paths: &[PathBuf], cut: bool) -> io::Result<()> {
        clipboard::set_files(paths, cut)
    }

    fn clipboard_files(&self) -> io::Result<Option<ClipboardFiles>> {
        clipboard::files()
    }
}

impl Items for WindowsPlatform {
    fn file_details(&self, path: &LocalPath) -> crate::types::FileDetails {
        details::file_details(path)
    }

    fn set_permissions(&self, _path: &LocalPath, _mode: u32) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, filemar_i18n::t("platform.no_unix_permissions")))
    }

    fn create_link(&self, target: &Path, link: &LocalPath) -> io::Result<()> {
        links::create_shortcut(target, link)
    }

    fn create_symlink(&self, target: &Path, link: &LocalPath) -> io::Result<()> {
        links::create_symlink(target, link)
    }

    fn shortcut_target(&self, link: &LocalPath) -> Option<PathBuf> {
        let is_lnk = link.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
        if is_lnk { links::shortcut_target(link) } else { None }
    }
}

impl Places for WindowsPlatform {
    fn eject(&self, path: &Path) -> io::Result<()> {
        eject::eject(path)
    }

    fn watch_volumes(&self, changed: Box<dyn Fn() + Send>) {
        drive_watch::watch(changed);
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
        let case = filemar_fs::path::PathCase::Insensitive;
        let mut others = sync_roots::sync_roots();
        others.extend(sync_roots::google_drive());
        others.extend(crate::common::cloud_clients::folders());
        let known = |f: &filemar_core::cloud::CloudFolder| onedrive.iter().any(|l| case.is_under(&f.path, &l.path));
        let others = filemar_core::cloud::merge(others.into_iter().filter(|f| !known(f)).collect(), case);
        onedrive.into_iter().chain(others.into_iter().map(crate::common::cloud_clients::location)).collect()
    }

    fn cloud_stamp(&self) -> u64 {
        crate::common::cloud_clients::stamp() ^ sync_roots::stamp().rotate_left(1)
    }

    fn drive_locations(&self) -> Vec<Location> {
        drives::drives()
    }

    fn disk_space(&self, path: &LocalPath) -> Option<DiskSpace> {
        drives::disk_space(path)
    }

    fn shell_folder(&self, name: &str) -> Option<PathBuf> {
        explorer_args::shell_folder(name)
    }
}

impl Network for WindowsPlatform {
    fn connect_server(&self, request: &crate::types::ConnectRequest) -> io::Result<PathBuf> {
        network::connect(request)
    }

    fn ssh_agent(&self) -> io::Result<Box<dyn crate::types::Duplex>> {
        // The agent of Windows' own OpenSSH (service "ssh-agent").
        let pipe = std::fs::OpenOptions::new().read(true).write(true).open(r"\\.\pipe\openssh-ssh-agent")?;
        Ok(Box::new(pipe))
    }

    fn server_schemes(&self) -> &'static [filemar_fs::server::Scheme] {
        use filemar_fs::server::Scheme;
        &[Scheme::Smb, Scheme::Dav, Scheme::Davs]
    }

    fn free_drive_letters(&self) -> Option<Vec<char>> {
        Some(network::free_drive_letters())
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
}
