//! Windows implementation of the areas about files and places: trash, icons, clipboard, items, places, network.

use super::{
    WindowsPlatform, clipboard, details, drive_watch, drives, eject, explorer_args, icons, links, locations, netwatch,
    network, pins, place_icons, recycle, sync_roots, trash_room,
};
use crate::areas::{Clipboard, Icons, Items, Network, Places, TrashBin};
use crate::common::cloud_sources::{CloudSource, CloudSources};
use crate::listed_trash::folder;
use crate::listed_trash::undo::SystemTrash;
use crate::types::{ClipboardFiles, DiskSpace, Image, Location, PlaceIcon};
use filemar_fs::listing::{Attrs, Ext, FileType, ItemKind, UnixMode};
use filemar_fs::path::LocalPath;
use filemar_fs::path::PathCase;
use filemar_fs::transfer::{Trash, TrashRoom};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

impl TrashBin for WindowsPlatform {
    fn trash_content(&self, id: &crate::types::TrashId) -> PathBuf {
        // The id is the item's parsing name: its path inside `$Recycle.Bin`.
        PathBuf::from(id.as_os_str())
    }

    fn trash_room(&self, path: &LocalPath) -> TrashRoom {
        trash_room::room(path)
    }

    fn trash(&self) -> Arc<dyn Trash> {
        // Made on first use; one trash per system, shared by every caller.
        static TRASH: OnceLock<Arc<SystemTrash>> = OnceLock::new();
        TRASH.get_or_init(|| Arc::new(SystemTrash::new(PathCase::Insensitive, Some(recycle::deleted_ticks)))).clone()
    }

    fn trash_items(&self) -> io::Result<Vec<crate::types::TrashEntry>> {
        folder::list(&|id| self.trash_content(id))
    }

    fn trash_restore_each(
        &self,
        ids: &[crate::types::TrashId],
        each: &mut dyn FnMut(usize, crate::types::TrashRestored) -> bool,
    ) {
        folder::restore_each(ids, each);
    }

    fn trash_purge_each(
        &self,
        scope: &crate::types::PurgeScope,
        each: &mut dyn FnMut(crate::types::TrashPurged) -> bool,
    ) -> io::Result<()> {
        folder::purge_each(scope, each)
    }
}

impl Icons for WindowsPlatform {
    fn type_icon(&self, ty: &FileType, size: u32) -> Option<Image> {
        icons::type_icon(ty, size)
    }

    fn needs_item_icon(&self, ext: Option<&Ext>, kind: ItemKind, attrs: Attrs) -> bool {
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

    fn type_name(&self, ty: &FileType) -> Option<String> {
        icons::type_name(ty)
    }

    fn thumbnail(&self, path: &LocalPath, size: u32) -> Option<Image> {
        icons::thumbnail(path, size)
    }

    /// Windows keeps the thumbnails itself.
    fn thumbnail_cache(&self) -> Option<filemar_fs::cache_folder::CacheFolder> {
        None
    }
}

impl Clipboard for WindowsPlatform {
    fn set_clipboard_files(&self, paths: &[PathBuf], intent: crate::types::ClipboardIntent) -> io::Result<()> {
        clipboard::set_files(paths, intent)
    }

    fn clipboard_files(&self) -> io::Result<Option<ClipboardFiles>> {
        clipboard::files()
    }
}

impl Items for WindowsPlatform {
    fn file_details(&self, path: &LocalPath) -> crate::types::FileDetails {
        details::file_details(path)
    }

    fn set_permissions(&self, _path: &LocalPath, _mode: UnixMode) -> io::Result<()> {
        Err(crate::PlatformError::NoUnixPermissions.into())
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

    fn system_pinned_folders(&self) -> io::Result<Vec<PathBuf>> {
        Ok(pins::pinned_folders())
    }

    fn locations(&self) -> Vec<Location> {
        let mut all = locations::user_folders();
        all.extend(self.cloud_sources().folders());
        all.extend(drives::drives());
        all
    }

    fn cloud_sources(&self) -> CloudSources {
        // OneDrive's own reading first (grouped by organization), then the other sync roots, then the clients'
        // configuration files.
        let mut sources: Vec<Box<dyn CloudSource>> = vec![
            Box::new(locations::OneDrive),
            Box::new(sync_roots::SyncRoots),
            Box::new(sync_roots::GoogleDriveVolume),
        ];
        sources.extend(crate::common::cloud_clients::ConfigFile::sources());
        CloudSources::new(PathCase::Insensitive, sources)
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
    fn shares(
        &self,
        server: &filemar_fs::path::ServerName,
        visit: &mut dyn FnMut(&std::ffi::OsStr, filemar_fs::listing::ItemMeta),
    ) -> io::Result<()> {
        network::list_shares(server, visit)
    }

    fn share_lists(&self) -> Option<&dyn crate::areas::ShareLists> {
        Some(self)
    }

    fn connect_server(&self, request: &crate::types::ConnectRequest) -> io::Result<LocalPath> {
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

    fn free_drive_letters(&self) -> Option<Vec<filemar_fs::path::DriveLetter>> {
        Some(network::free_drive_letters())
    }

    fn reconnect_network(
        &self,
        source: &crate::types::NetworkSource,
        interaction: crate::types::Interaction,
    ) -> io::Result<()> {
        network::reconnect(source, interaction)
    }

    fn disconnect_network(&self, path: &Path) -> io::Result<()> {
        network::disconnect(path)
    }

    fn watch_network(&self, changed: Box<dyn Fn() + Send>) {
        netwatch::watch(changed);
    }
}

impl crate::areas::ShareLists for WindowsPlatform {
    fn share_names(
        &self,
        server: &filemar_fs::server::ShareServer,
        credentials: &crate::types::Credentials,
    ) -> io::Result<Vec<filemar_fs::server::ShareName>> {
        network::share_names(server, credentials)
    }
}
