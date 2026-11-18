//! Sync clients that keep their folders on the disk and say so in a configuration file, alike on Linux and
//! Windows: Nextcloud, ownCloud (`nextcloud.cfg` / `owncloud.cfg`) and Dropbox (`info.json`). The files are parsed
//! by core `cloud::clients`; [`stamp`] tells the network monitor whether any of them changed since the last read
//! (one `stat` per file), so the cloud folders are read again only then.

use crate::{Location, LocationGroup, LocationKind};
use filemar_core::cloud::{CloudFolder, CloudProvider, clients};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;

/// Where the clients keep their configuration: the config folder (Linux `~/.config`, Windows the roaming
/// AppData), the local AppData on Windows (newer ownCloud and Dropbox), the Flatpak of the Nextcloud client and
/// Dropbox's own `~/.dropbox` on Linux.
fn sources() -> Vec<(PathBuf, Option<CloudProvider>)> {
    let mut files = Vec::new();
    let mut add_cfg = |base: PathBuf| {
        files.push((base.join("Nextcloud").join("nextcloud.cfg"), Some(CloudProvider::Nextcloud)));
        files.push((base.join("ownCloud").join("owncloud.cfg"), Some(CloudProvider::OwnCloud)));
    };
    let config = dirs::config_dir();
    let local = dirs::data_local_dir().filter(|l| Some(l) != config.as_ref());
    config.iter().chain(local.iter()).for_each(|b| add_cfg(b.clone()));
    if let Some(home) = dirs::home_dir() {
        add_cfg(home.join(".var/app/com.nextcloud.desktopclient.nextcloud/config"));
        files.push((home.join(".dropbox").join("info.json"), None));
    }
    for base in config.iter().chain(local.iter()) {
        files.push((base.join("Dropbox").join("info.json"), None));
    }
    files
}

/// The configuration files that are looked at.
pub fn config_files() -> Vec<PathBuf> {
    sources().into_iter().map(|(p, _)| p).collect()
}

/// The synced folders of all clients found (folders that do not exist are left out).
pub fn folders() -> Vec<CloudFolder> {
    let mut result = Vec::new();
    for (file, provider) in sources() {
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        let found = match provider {
            Some(provider) => clients::parse_nextcloud_cfg(&text, provider),
            None => clients::parse_dropbox_info(&text),
        };
        result.extend(found.into_iter().filter(|f| f.path.is_dir()));
    }
    result
}

/// A number that changes when one of the configuration files appears, disappears or is written.
pub fn stamp() -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    for file in config_files() {
        let meta = std::fs::metadata(&file).ok();
        (meta.as_ref().map(|m| m.len()), meta.and_then(|m| m.modified().ok())).hash(&mut hasher);
    }
    hasher.finish()
}

/// The navigation pane's entry of a synced folder; the account is shown in its tooltip (`remote`).
pub fn location(folder: CloudFolder) -> Location {
    let kind = LocationKind::Cloud(folder.provider);
    Location {
        remote: Some(folder.account).filter(|a| !a.is_empty()),
        cloud: Some(folder.id),
        sync_state: folder.sync_state,
        ..Location::new(folder.name, folder.path, LocationGroup::Cloud, kind)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn sources_and_stamp() {
        let files = super::config_files();
        assert!(files.iter().any(|f| f.ends_with("Nextcloud/nextcloud.cfg") || f.ends_with("nextcloud.cfg")));
        assert_eq!(super::stamp(), super::stamp());
        let _ = super::folders(); // must not fail without any client
    }
}
