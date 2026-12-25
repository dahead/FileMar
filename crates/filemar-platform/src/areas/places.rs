use crate::common::cloud_sources::CloudSources;
use crate::types::{DevicePath, DiskSpace, Location, ThisPcDrive, Volume};
use filemar_fs::path::LocalPath;
use std::io;
use std::path::{Path, PathBuf};

/// Locations, drives and volumes ([`crate::Platform::places`]).
pub trait Places: Send + Sync {
    /// Ejects the removable or optical drive at `path` ("Safely remove": Linux unmounts it and powers the
    /// drive off or ejects the medium). Blocking: workers only.
    fn eject(&self, path: &Path) -> io::Result<()>;
    /// Calls `changed` (from a background thread) when volumes come or go: a stick plugged in, a volume mounted.
    fn watch_volumes(&self, _changed: Box<dyn Fn() + Send>) {}
    /// The folder of a shell location (`shell:Downloads`, `::{CLSID}`), `None` when it is no file system folder.
    fn shell_folder(&self, name: &str) -> Option<PathBuf>;
    /// Sidebar locations: user folders, cloud folders, bookmarks, drives/mounts, network. Fast: never waits for
    /// a network server (reachability is checked separately).
    fn locations(&self) -> Vec<Location>;
    /// Only the drives / mounts and the network locations of [`Places::locations`]: what the network monitor
    /// reads every round, without reading the user folders, cloud folders and bookmarks again. Fast as well.
    fn drive_locations(&self) -> Vec<Location>;
    /// The items of "This PC": the drives and mounted volumes of [`Places::drive_locations`], each root once, with
    /// its display name ("System (C:)"). Fast as well.
    fn this_pc(&self) -> Vec<ThisPcDrive> {
        crate::common::virtual_folders::list_drives(&self.drive_locations())
    }
    /// Where the cloud folders of [`Places::locations`] come from (sync clients: OneDrive, Nextcloud, Dropbox, the
    /// Cloud Files API's sync roots, …): the network monitor reads them anew when [`Places::cloud_stamp`] changed.
    fn cloud_sources(&self) -> CloudSources;
    /// A number that changes when the sync clients' configuration changed; cheap (one `stat` per configuration
    /// file, on Windows the sync root registry key's last-write time).
    fn cloud_stamp(&self) -> u64;
    /// Folders pinned in the system's file manager (Explorer's Quick access; GTK bookmarks on Linux), for
    /// "Import from the system" in Settings → Favorites. Blocking: call it from a worker.
    fn system_pinned_folders(&self) -> Vec<PathBuf>;
    /// Size and free space of the volume holding `path`. May block on network paths.
    fn disk_space(&self, path: &LocalPath) -> Option<DiskSpace>;
}

/// Mounting and unmounting volumes by the user ([`crate::Platform::volumes`]; Linux UDisks2, macOS `diskutil`).
pub trait Volumes: Send + Sync {
    /// The volume mounted at `path` may be unmounted by the user (not the system's root).
    fn can_unmount(&self, path: &LocalPath) -> bool;
    /// Unmounts the volume mounted at `path`. Blocking: workers only.
    fn unmount(&self, path: &LocalPath) -> io::Result<()>;
    /// Volumes that are present but not mounted. Blocking: workers only.
    fn mountable_volumes(&self) -> Vec<Volume>;
    /// Mounts the volume `device` and returns where. Blocking: workers only.
    fn mount(&self, device: &DevicePath) -> io::Result<LocalPath>;
}
