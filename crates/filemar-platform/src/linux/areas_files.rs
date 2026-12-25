//! Linux implementation of the areas about files and places: trash, icons, clipboard, items, places, network.

use super::cloud_mounts::CloudMounts;
use super::onedrive_client::OneDriveClient;
use super::{
    LinuxPlatform, accounts, clipboard, connect, icons, locations, netwatch, shell_folders, thumbnails, trash_room,
    udisks,
};
use crate::areas::{Clipboard, Icons, Items, Launcher, Network, Places, Platform, TrashBin};
use crate::common::cloud_sources::{CloudSource, CloudSources};
use crate::listed_trash::folder;
use crate::listed_trash::undo::SystemTrash;
use crate::types::{ClipboardFiles, DiskSpace, Image, LaunchRequest, Location, PlaceIcon, RunAs};
use crate::unix::{details, ssh_agent};
use filemar_fs::listing::{Attrs, Ext, FileType, ItemKind, UnixMode};
use filemar_fs::path::LocalPath;
use filemar_fs::path::PathCase;
use filemar_fs::transfer::{Trash, TrashRoom};
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

impl TrashBin for LinuxPlatform {
    fn trash_content(&self, id: &crate::types::TrashId) -> PathBuf {
        // `<trash>/info/<name>.trashinfo` -> `<trash>/files/<name>`.
        let info = Path::new(id.as_os_str());
        let name = info.file_stem().unwrap_or_default();
        info.parent().and_then(Path::parent).map_or_else(|| info.to_path_buf(), |t| t.join("files").join(name))
    }

    fn trash_room(&self, path: &LocalPath) -> TrashRoom {
        trash_room::room(path)
    }

    fn trash(&self) -> Arc<dyn Trash> {
        // Made on first use; one trash per system, shared by every caller.
        static TRASH: OnceLock<Arc<SystemTrash>> = OnceLock::new();
        TRASH.get_or_init(|| Arc::new(SystemTrash::new(PathCase::Sensitive, None))).clone()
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

impl Icons for LinuxPlatform {
    fn type_icon(&self, ty: &FileType, size: u32) -> Option<Image> {
        icons::type_icon(ty, size)
    }

    fn needs_item_icon(&self, ext: Option<&Ext>, _kind: ItemKind, _attrs: Attrs) -> bool {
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

    fn type_name(&self, ty: &FileType) -> Option<String> {
        icons::type_name(ty)
    }

    fn thumbnail(&self, path: &LocalPath, size: u32) -> Option<Image> {
        thumbnails::thumbnail(path, size)
    }

    fn thumbnail_cache(&self) -> Option<filemar_fs::cache_folder::CacheFolder> {
        Some(filemar_fs::cache_folder::CacheFolder::at(thumbnails::cache_root()))
    }
}

impl Clipboard for LinuxPlatform {
    fn set_clipboard_files(&self, paths: &[PathBuf], intent: crate::types::ClipboardIntent) -> io::Result<()> {
        clipboard::set_files(paths, intent)
    }

    fn clipboard_files(&self) -> io::Result<Option<ClipboardFiles>> {
        clipboard::files()
    }
}

impl Items for LinuxPlatform {
    fn file_details(&self, path: &LocalPath) -> crate::types::FileDetails {
        details::file_details(path, &accounts::AccountFiles)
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
}

impl Places for LinuxPlatform {
    fn eject(&self, path: &Path) -> io::Result<()> {
        udisks::unmount(path, true)
    }

    fn watch_volumes(&self, changed: Box<dyn Fn() + Send>) {
        udisks::watch(changed);
    }

    fn system_pinned_folders(&self) -> io::Result<Vec<PathBuf>> {
        Ok(locations::bookmarks().into_iter().map(|l| l.path.into_path_buf()).collect())
    }

    fn locations(&self) -> Vec<Location> {
        let mut all = locations::user_folders();
        all.extend(self.cloud_sources().folders());
        all.extend(locations::mounts());
        all
    }

    fn cloud_sources(&self) -> CloudSources {
        let mut sources: Vec<Box<dyn CloudSource>> = crate::common::cloud_clients::ConfigFile::sources().collect();
        sources.push(Box::new(OneDriveClient));
        sources.push(Box::new(CloudMounts));
        CloudSources::new(self.path_case(), sources)
    }

    fn drive_locations(&self) -> Vec<Location> {
        locations::mounts()
    }

    /// Mounted cloud storage is a volume as well, so it is listed here beside its place with the cloud folders.
    fn this_pc(&self) -> Vec<crate::types::ThisPcDrive> {
        crate::common::virtual_folders::list_drives(&locations::all_mounts())
    }

    fn disk_space(&self, path: &LocalPath) -> Option<DiskSpace> {
        locations::disk_space(path)
    }

    fn shell_folder(&self, name: &str) -> Option<PathBuf> {
        shell_folders::shell_folder(name)
    }
}

impl crate::areas::Volumes for LinuxPlatform {
    fn can_unmount(&self, path: &LocalPath) -> bool {
        path.as_path() != Path::new("/")
    }

    fn unmount(&self, path: &LocalPath) -> io::Result<()> {
        udisks::unmount(path, false)
    }

    fn mountable_volumes(&self) -> Vec<crate::types::Volume> {
        udisks::mountable()
    }

    fn mount(&self, device: &crate::types::DevicePath) -> io::Result<LocalPath> {
        udisks::mount(device).map(LocalPath::from_system)
    }
}

impl Network for LinuxPlatform {
    fn reconnect_network(
        &self,
        _source: &crate::types::NetworkSource,
        _interaction: crate::types::Interaction,
    ) -> io::Result<()> {
        Err(crate::PlatformError::SystemReconnects.into())
    }

    fn watch_network(&self, changed: Box<dyn Fn() + Send>) {
        netwatch::watch(changed);
    }

    fn connect_server(&self, request: &crate::types::ConnectRequest) -> io::Result<LocalPath> {
        // A user typed into the address (`sftp://alice@host`) counts when the user field is empty.
        let user = request.credentials.user().or(request.address.server.user.as_ref());
        let password = request.credentials.password();
        connect::connect(&request.address.uri(), user, password).map(LocalPath::from_system)
    }

    fn share_lists(&self) -> Option<&dyn crate::areas::ShareLists> {
        Some(self)
    }

    fn ssh_agent(&self) -> io::Result<Box<dyn crate::types::Duplex>> {
        Ok(Box::new(ssh_agent::connect()?))
    }

    fn free_drive_letters(&self) -> Option<Vec<filemar_fs::path::DriveLetter>> {
        None
    }

    fn server_schemes(&self) -> &'static [filemar_fs::server::Scheme] {
        use filemar_fs::server::Scheme;
        // SFTP and FTP are not mounted: filemar speaks them itself on both systems (`filemar-remote`).
        &[Scheme::Smb, Scheme::Dav, Scheme::Davs]
    }

    fn disconnect_network(&self, path: &Path) -> io::Result<()> {
        // GVFS mounts (and most user mounts) unmount with gio; system mounts need umount (and rights).
        let dir = Some(LocalPath::from_system("/"));
        let arg = OsString::from(path.to_string_lossy().into_owned());
        let run = |program: &str, args: &[&OsStr]| {
            let args = args.iter().map(|&a| a.to_owned()).collect();
            let request = LaunchRequest { program: program.into(), args, dir: dir.clone(), run_as: RunAs::Normal };
            self.capture(&request)
        };
        run("gio", &["mount".as_ref(), "-u".as_ref(), &arg]).or_else(|_| run("umount", &[&arg])).map(drop)
    }
}

impl crate::areas::ShareLists for LinuxPlatform {
    fn share_names(
        &self,
        server: &filemar_fs::server::ShareServer,
        credentials: &crate::types::Credentials,
    ) -> io::Result<Vec<filemar_fs::server::ShareName>> {
        connect::share_names(server, credentials.user().or(server.user()), credentials.password())
    }
}
