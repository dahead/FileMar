//! Sync clients that keep their folders on the disk and say so in a configuration file, alike on every system:
//! Nextcloud, ownCloud (`nextcloud.cfg` / `owncloud.cfg`) and Dropbox (`info.json`). The files are parsed by core
//! `cloud::clients`; [`stamp`] tells the network monitor whether any of them changed since the last read (one
//! `stat` per file), so the cloud folders are read again only then.

use super::cloud_sources::CloudSource;
use crate::types::{CloudEntry, Location};
use filemar_core::cloud::{ClientConfig, CloudFolder, CloudProvider};
use filemar_fs::path::LocalPath;
use std::hash::{Hash, Hasher};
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
    /// AppData), the local AppData on Windows (newer ownCloud and Dropbox), the Flatpak of the Nextcloud client and
    /// Dropbox's own `~/.dropbox` on Linux.
    pub(crate) fn all() -> Vec<ConfigFile> {
        let config = dirs::config_dir();
        let local = dirs::data_local_dir().filter(|l| Some(l) != config.as_ref());
        let bases: Vec<PathBuf> = config.into_iter().chain(local).collect();
        let home = dirs::home_dir();
        let flatpak = home.as_ref().map(|h| h.join(".var/app/com.nextcloud.desktopclient.nextcloud/config"));
        let mut files: Vec<ConfigFile> =
            bases.iter().chain(&flatpak).flat_map(|b| [Self::nextcloud(b), Self::own_cloud(b)]).collect();
        files.extend(home.map(|h| Self::dropbox(&h.join(".dropbox"))));
        files.extend(bases.iter().map(|b| Self::dropbox(&b.join("Dropbox"))));
        files
    }

    /// [`Self::all`] as sources.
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

/// A number that changes when one of the configuration files appears, disappears or is written.
pub(crate) fn stamp() -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    for file in ConfigFile::all() {
        let meta = std::fs::metadata(&file.path).ok();
        (meta.as_ref().map(|m| m.len()), meta.and_then(|m| m.modified().ok())).hash(&mut hasher);
    }
    hasher.finish()
}

/// The navigation pane's entry of a synced folder, with its account for the tooltip.
fn location(folder: CloudFolder) -> Location {
    let entry = CloudEntry { id: folder.id, account: folder.account };
    Location::cloud(folder.name, LocalPath::from_system(folder.path), entry)
}
