//! Sync clients that keep their folders on the disk and say so in a configuration file, alike on every system:
//! Nextcloud, ownCloud (`nextcloud.cfg` / `owncloud.cfg`) and Dropbox (`info.json`). The files are parsed by core
//! `cloud::clients`.

use super::cloud_sources::CloudSource;
use crate::types::{CloudEntry, Location};
use filemar_core::cloud::{ClientConfig, CloudFolder, CloudProvider};
use filemar_fs::path::LocalPath;
use std::path::{Path, PathBuf};

/// A sync client's configuration file, which need not exist.
pub(crate) struct ConfigFile {
    path: PathBuf,
    config: ClientConfig,
}

impl ConfigFile {
    fn nextcloud(base: &Path) -> ConfigFile {
        let path = base.join("Nextcloud").join("nextcloud.cfg");
        ConfigFile { path, config: ClientConfig::Qt(CloudProvider::Nextcloud) }
    }

    fn own_cloud(base: &Path) -> ConfigFile {
        let path = base.join("ownCloud").join("owncloud.cfg");
        ConfigFile { path, config: ClientConfig::Qt(CloudProvider::OwnCloud) }
    }

    /// Dropbox's file in its own folder `folder`.
    fn dropbox(folder: &Path) -> ConfigFile {
        ConfigFile { path: folder.join("info.json"), config: ClientConfig::DropboxInfo }
    }

    /// Where the clients keep their configuration: the config folder (Linux `~/.config`, Windows the roaming
    /// AppData, macOS `~/Library/Application Support`), the preferences folder on macOS (Nextcloud and ownCloud), the
    /// local AppData on Windows (newer ownCloud and Dropbox), the Flatpak of the Nextcloud client and
    /// Dropbox's own `~/.dropbox` on Linux.
    fn all() -> Vec<ConfigFile> {
        // On most systems some of these are the same folder.
        let mut bases: Vec<PathBuf> = Vec::new();
        for base in [dirs::config_dir(), dirs::preference_dir(), dirs::data_local_dir()].into_iter().flatten() {
            if !bases.contains(&base) {
                bases.push(base);
            }
        }
        let home = dirs::home_dir();
        let flatpak = home.as_ref().map(|h| h.join(".var/app/com.nextcloud.desktopclient.nextcloud/config"));
        let mut files: Vec<ConfigFile> =
            bases.iter().chain(&flatpak).flat_map(|b| [Self::nextcloud(b), Self::own_cloud(b)]).collect();
        files.extend(home.map(|h| Self::dropbox(&h.join(".dropbox"))));
        files.extend(bases.iter().map(|b| Self::dropbox(&b.join("Dropbox"))));
        files
    }

    /// The clients' files as sources.
    pub(crate) fn sources() -> impl Iterator<Item = Box<dyn CloudSource>> {
        Self::all().into_iter().map(|f| Box::new(f) as Box<dyn CloudSource>)
    }
}

impl CloudSource for ConfigFile {
    /// The synced folders the file lists (none when the client is not set up).
    fn folders(&self) -> Vec<Location> {
        let Ok(text) = std::fs::read_to_string(&self.path) else { return Vec::new() };
        self.config.parse(&text).into_iter().filter(|f| f.path.is_dir()).map(location).collect()
    }
}

/// The navigation pane's entry of a synced folder, with its account for the tooltip.
fn location(folder: CloudFolder) -> Location {
    let entry = CloudEntry { id: folder.id, account: folder.account };
    let sync_state = folder.virtual_files.tells_state();
    Location { sync_state, ..Location::cloud(folder.name, LocalPath::from_system(folder.path), entry) }
}
