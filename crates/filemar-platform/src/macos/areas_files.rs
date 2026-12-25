//! macOS implementation of the areas about files and places: trash, icons, clipboard, items, places, network.

use super::trash::FileManagerTrash;
use super::{
    MacPlatform, accounts, alias, clipboard, cloud_storage, connect, finder_favorites, icons, locations, netwatch,
    share_list, thumbnails, trash, volumes,
};
use crate::areas::{Clipboard, Icons, Items, Network, Places, Platform, ShareLists, TrashBin};
use crate::common::cloud_clients;
use crate::common::cloud_sources::{CloudSource, CloudSources};
use crate::types::{
    ClipboardFiles, ClipboardIntent, ConnectRequest, Credentials, DiskSpace, Duplex, FileDetails, Image, Interaction,
    Location, NetworkSource, PlaceIcon, PurgeScope, TrashEntry, TrashId, TrashPurged, TrashRestored,
};
use crate::unix::{details, ssh_agent};
use filemar_fs::cache_folder::CacheFolder;
use filemar_fs::listing::{Attrs, Ext, FileType, ItemKind, UnixMode};
use filemar_fs::path::{DriveLetter, LocalPath};
use filemar_fs::server::{ShareName, ShareServer};
use filemar_fs::transfer::{Trash, TrashRoom};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

impl TrashBin for MacPlatform {
    fn trash(&self) -> Arc<dyn Trash> {
        Arc::new(FileManagerTrash)
    }

    /// Every volume has a trash of its own; one that has none (a network share) refuses the item.
    fn trash_room(&self, _path: &LocalPath) -> TrashRoom {
        TrashRoom::Unlimited
    }

    fn trash_content(&self, id: &TrashId) -> PathBuf {
        PathBuf::from(id.as_os_str())
    }

    fn trash_items(&self) -> io::Result<Vec<TrashEntry>> {
        trash::list()
    }

    fn trash_restore_each(&self, ids: &[TrashId], each: &mut dyn FnMut(usize, TrashRestored) -> bool) {
        trash::restore_each(ids, each);
    }

    fn trash_purge_each(&self, scope: &PurgeScope, each: &mut dyn FnMut(TrashPurged) -> bool) -> io::Result<()> {
        trash::purge_each(scope, each)
    }
}

impl Icons for MacPlatform {
    fn type_icon(&self, ty: &FileType, size: u32) -> Option<Image> {
        icons::type_icon(ty, size)
    }

    fn needs_item_icon(&self, ext: Option<&Ext>, kind: ItemKind, _attrs: Attrs) -> bool {
        icons::has_own(ext, kind)
    }

    fn item_icon(&self, path: &LocalPath, size: u32) -> Option<Image> {
        icons::item_icon(path, size)
    }

    fn program_icon(&self, program: &str, size: u32) -> Option<Image> {
        icons::program_icon(program, size)
    }

    fn place_icon(&self, place: PlaceIcon, path: &Path, size: u32) -> Option<Image> {
        icons::place_icon(place, path, size)
    }

    fn type_name(&self, ty: &FileType) -> Option<String> {
        icons::type_name(ty)
    }

    /// Images Quick Look has nothing for filemar decodes itself.
    fn thumbnail(&self, path: &LocalPath, size: u32) -> Option<Image> {
        thumbnails::thumbnail(path, size).or_else(|| crate::common::image_thumbnail(path, size))
    }

    fn thumbnail_cache(&self) -> Option<CacheFolder> {
        None
    }
}

impl Clipboard for MacPlatform {
    fn set_clipboard_files(&self, paths: &[PathBuf], intent: ClipboardIntent) -> io::Result<()> {
        clipboard::set_files(paths, intent)
    }

    fn clipboard_files(&self) -> io::Result<Option<ClipboardFiles>> {
        Ok(clipboard::files())
    }
}

impl Items for MacPlatform {
    fn file_details(&self, path: &LocalPath) -> FileDetails {
        details::file_details(path, &accounts::DirectoryService)
    }

    fn set_permissions(&self, path: &LocalPath, mode: UnixMode) -> io::Result<()> {
        details::set_permissions(path, mode)
    }

    fn create_link(&self, target: &Path, link: &LocalPath) -> io::Result<()> {
        std::os::unix::fs::symlink(target, link)
    }

    fn create_symlink(&self, target: &Path, link: &LocalPath) -> io::Result<()> {
        std::os::unix::fs::symlink(target, link)
    }

    fn shortcut_target(&self, link: &LocalPath) -> Option<PathBuf> {
        alias::target(link)
    }

    fn is_package(&self, path: &LocalPath) -> bool {
        super::file_url::is_package(path)
    }
}

impl Places for MacPlatform {
    fn eject(&self, path: &Path) -> io::Result<()> {
        volumes::eject(path)
    }

    fn watch_volumes(&self, changed: Box<dyn Fn() + Send>) {
        volumes::watch(changed);
    }

    /// Explorer's names lead nowhere here.
    fn shell_folder(&self, _name: &str) -> Option<PathBuf> {
        None
    }

    fn locations(&self) -> Vec<Location> {
        let mut all = locations::user_folders();
        all.extend(self.cloud_sources().folders());
        all.extend(locations::volumes());
        all
    }

    fn drive_locations(&self) -> Vec<Location> {
        locations::volumes()
    }

    fn cloud_sources(&self) -> CloudSources {
        // The clients' configuration files first: they name the accounts and each synced folder.
        let mut sources: Vec<Box<dyn CloudSource>> = cloud_clients::ConfigFile::sources().collect();
        sources.push(Box::new(cloud_storage::ICloudDrive));
        sources.push(Box::new(cloud_storage::CloudStorage));
        CloudSources::new(self.path_case(), sources)
    }

    fn system_pinned_folders(&self) -> io::Result<Vec<PathBuf>> {
        finder_favorites::folders()
    }

    fn disk_space(&self, path: &LocalPath) -> Option<DiskSpace> {
        locations::disk_space(path)
    }
}

impl Network for MacPlatform {
    fn reconnect_network(&self, _source: &NetworkSource, _interaction: Interaction) -> io::Result<()> {
        Err(crate::PlatformError::SystemReconnects.into())
    }

    /// Network volumes are taken out like disks.
    fn disconnect_network(&self, path: &Path) -> io::Result<()> {
        volumes::eject(path)
    }

    fn connect_server(&self, request: &ConnectRequest) -> io::Result<LocalPath> {
        connect::connect(request)
    }

    fn share_lists(&self) -> Option<&dyn ShareLists> {
        Some(self)
    }

    /// SFTP and FTP filemar speaks itself (`filemar-remote`).
    fn server_schemes(&self) -> &'static [filemar_fs::server::Scheme] {
        connect::SCHEMES
    }

    fn ssh_agent(&self) -> io::Result<Box<dyn Duplex>> {
        Ok(Box::new(ssh_agent::connect()?))
    }

    fn free_drive_letters(&self) -> Option<Vec<DriveLetter>> {
        None
    }

    fn watch_network(&self, changed: Box<dyn Fn() + Send>) {
        netwatch::watch(changed);
    }
}

impl ShareLists for MacPlatform {
    fn share_names(&self, server: &ShareServer, credentials: &Credentials) -> io::Result<Vec<ShareName>> {
        share_list::share_names(server, credentials)
    }
}
