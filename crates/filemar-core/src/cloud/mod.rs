//! Cloud and remote locations (phase 27). filemar speaks no cloud protocol: it shows the folders that sync clients
//! (OneDrive, Nextcloud, Dropbox, …) keep on the disk and runs rsync as an external program. This module holds the
//! model without any I/O: providers, stable ids for hiding entries, the settings, the parsers of the clients'
//! configuration files (`clients`) and of rsync's output (`rsync`).

pub mod clients;
pub mod rsync;
pub mod server;

use crate::paths::PathCase;
use crate::tr_mark;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;

pub use rsync::{Direction, SyncPair, SyncRun};

/// Who keeps a cloud folder in sync.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CloudProvider {
    OneDrive,
    GoogleDrive,
    Nextcloud,
    OwnCloud,
    Dropbox,
    ICloud,
    Box,
    /// An rsync sync pair (filemar runs it).
    Rsync,
    /// A sync client filemar does not know by name (a Cloud Files API sync root of another provider).
    Other,
}

impl CloudProvider {
    pub const ALL: [CloudProvider; 9] = [
        CloudProvider::OneDrive,
        CloudProvider::GoogleDrive,
        CloudProvider::Nextcloud,
        CloudProvider::OwnCloud,
        CloudProvider::Dropbox,
        CloudProvider::ICloud,
        CloudProvider::Box,
        CloudProvider::Rsync,
        CloudProvider::Other,
    ];

    /// The provider's name (message id, translated with `t`; product names stay as they are in every language).
    pub fn title(self) -> &'static str {
        match self {
            CloudProvider::OneDrive => tr_mark!("cloud.provider_onedrive"),
            CloudProvider::GoogleDrive => tr_mark!("cloud.provider_google_drive"),
            CloudProvider::Nextcloud => tr_mark!("cloud.provider_nextcloud"),
            CloudProvider::OwnCloud => tr_mark!("cloud.provider_owncloud"),
            CloudProvider::Dropbox => tr_mark!("cloud.provider_dropbox"),
            CloudProvider::ICloud => tr_mark!("cloud.provider_icloud"),
            CloudProvider::Box => tr_mark!("cloud.provider_box"),
            CloudProvider::Rsync => tr_mark!("cloud.provider_rsync"),
            CloudProvider::Other => tr_mark!("cloud.provider_other"),
        }
    }

    /// The provider of a Cloud Files API sync root id (`OneDrive!S-1-5-…!Business1`, `GoogleDriveFS!…`,
    /// `Nextcloud-…`, `Dropbox!…`, `iCloudDrive!…`, `Box!…`): its first word, compared without case.
    pub fn from_sync_root_id(id: &str) -> CloudProvider {
        let head = id.split(['!', '-', '_', ' ']).next().unwrap_or_default().to_ascii_lowercase();
        match head.as_str() {
            "onedrive" | "sharepoint" => CloudProvider::OneDrive,
            "googledrivefs" | "googledrive" => CloudProvider::GoogleDrive,
            "nextcloud" => CloudProvider::Nextcloud,
            "owncloud" => CloudProvider::OwnCloud,
            "dropbox" => CloudProvider::Dropbox,
            "iclouddrive" | "icloud" => CloudProvider::ICloud,
            "box" | "boxdrive" => CloudProvider::Box,
            _ => CloudProvider::Other,
        }
    }

    /// The settings name of the provider (`hidden_providers`).
    pub fn key(self) -> &'static str {
        match self {
            CloudProvider::OneDrive => "onedrive",
            CloudProvider::GoogleDrive => "googledrive",
            CloudProvider::Nextcloud => "nextcloud",
            CloudProvider::OwnCloud => "owncloud",
            CloudProvider::Dropbox => "dropbox",
            CloudProvider::ICloud => "icloud",
            CloudProvider::Box => "box",
            CloudProvider::Rsync => "rsync",
            CloudProvider::Other => "other",
        }
    }
}

/// A stable id of one account or entry, for hiding it and for its actions: `onedrive:<account>`,
/// `syncroot:<id>`, `nextcloud:<user>@<server>`, `dropbox:<personal|business>`, `rsync:<pair id>`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CloudId(pub String);

impl CloudId {
    pub fn new(kind: &str, account: &str) -> Self {
        CloudId(format!("{kind}:{account}"))
    }

    /// The id of an rsync pair.
    pub fn rsync(pair_id: &str) -> Self {
        Self::new("rsync", pair_id)
    }

    /// The pair id of an rsync entry.
    pub fn rsync_pair(&self) -> Option<&str> {
        self.0.strip_prefix("rsync:")
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One folder a sync client keeps on the disk, as read from its configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudFolder {
    pub provider: CloudProvider,
    pub id: CloudId,
    /// The account as the user knows it (`alice@cloud.example.com`, "Personal"); the row above its folders.
    pub account: String,
    /// The folder's display name.
    pub name: String,
    pub path: PathBuf,
    /// The folder carries the Cloud Files API's sync attributes (the Status column shows them).
    pub sync_state: bool,
}

/// `folders` without the ones whose path an earlier one already has (the first source wins: Windows lists the
/// Cloud Files API sync roots first, whose entries carry the sync state).
pub fn merge(folders: Vec<CloudFolder>, case: PathCase) -> Vec<CloudFolder> {
    let mut seen = HashSet::new();
    folders.into_iter().filter(|f| seen.insert(case.path_key(&f.path))).collect()
}

/// `Settings.cloud`: what the navigation pane hides and the rsync pairs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CloudSettings {
    /// Providers whose entries the navigation pane leaves out.
    pub hidden_providers: Vec<CloudProvider>,
    /// Accounts and entries ([`CloudId`]) the navigation pane leaves out.
    pub hidden_accounts: Vec<CloudId>,
    pub rsync: RsyncSettings,
    /// Servers "Connect to server" remembers (address and user, no password).
    pub servers: Vec<server::RememberedServer>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RsyncSettings {
    /// The rsync program; empty: looked up in `PATH` (and the usual places on Windows).
    pub program: String,
    pub pairs: Vec<SyncPair>,
}

impl CloudSettings {
    /// Whether the navigation pane shows an entry of `provider` with `id`.
    pub fn is_shown(&self, provider: CloudProvider, id: Option<&CloudId>) -> bool {
        !self.hidden_providers.contains(&provider) && id.is_none_or(|id| !self.hidden_accounts.contains(id))
    }

    /// Hides (`true`) or shows a provider.
    pub fn set_provider_hidden(&mut self, provider: CloudProvider, hidden: bool) {
        self.hidden_providers.retain(|p| *p != provider);
        if hidden {
            self.hidden_providers.push(provider);
            self.hidden_providers.sort();
        }
    }

    /// Hides (`true`) or shows an account or entry.
    pub fn set_account_hidden(&mut self, id: &CloudId, hidden: bool) {
        self.hidden_accounts.retain(|a| a != id);
        if hidden {
            self.hidden_accounts.push(id.clone());
            self.hidden_accounts.sort();
        }
    }

    /// Remembers a server (once per address).
    pub fn remember_server(&mut self, address: &str, user: &str) {
        let entry = server::RememberedServer { address: address.trim().to_owned(), user: user.trim().to_owned() };
        match self.servers.iter_mut().find(|s| s.address == entry.address) {
            Some(old) => *old = entry,
            None => self.servers.push(entry),
        }
    }

    pub fn forget_server(&mut self, address: &str) {
        self.servers.retain(|s| s.address != address);
    }

    pub fn pair(&self, id: &str) -> Option<&SyncPair> {
        self.rsync.pairs.iter().find(|p| p.id == id)
    }

    /// Adds `pair` or replaces the pair with its id.
    pub fn put_pair(&mut self, pair: SyncPair) {
        match self.rsync.pairs.iter_mut().find(|p| p.id == pair.id) {
            Some(old) => *old = pair,
            None => self.rsync.pairs.push(pair),
        }
    }

    pub fn remove_pair(&mut self, id: &str) {
        self.rsync.pairs.retain(|p| p.id != id);
        self.hidden_accounts.retain(|a| a.rsync_pair() != Some(id));
    }

    /// The pair whose local folder holds `folder` (the deepest one when pairs are nested).
    pub fn pair_of(&self, folder: &std::path::Path, case: PathCase) -> Option<&SyncPair> {
        self.rsync
            .pairs
            .iter()
            .filter(|p| !p.local.is_empty() && case.is_under(folder, std::path::Path::new(&p.local)))
            .max_by_key(|p| p.local.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(provider: CloudProvider, path: &str) -> CloudFolder {
        CloudFolder {
            provider,
            id: CloudId::new(provider.key(), "a"),
            account: "a".into(),
            name: "n".into(),
            path: path.into(),
            sync_state: false,
        }
    }

    #[test]
    fn merge_keeps_the_first_entry_per_path() {
        let all = vec![
            folder(CloudProvider::Other, "/Users/a/Nextcloud"),
            folder(CloudProvider::Nextcloud, "/users/a/nextcloud/"),
            folder(CloudProvider::Dropbox, "/Users/a/Dropbox"),
        ];
        let merged = merge(all.clone(), PathCase::Insensitive);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].provider, CloudProvider::Other);
        assert_eq!(merge(all, PathCase::Sensitive).len(), 3);
    }

    #[test]
    fn sync_root_ids_name_their_provider() {
        assert_eq!(CloudProvider::from_sync_root_id("OneDrive!S-1-5-21!Personal"), CloudProvider::OneDrive);
        assert_eq!(CloudProvider::from_sync_root_id("GoogleDriveFS!S-1!x"), CloudProvider::GoogleDrive);
        assert_eq!(CloudProvider::from_sync_root_id("Nextcloud-abc"), CloudProvider::Nextcloud);
        assert_eq!(CloudProvider::from_sync_root_id("iCloudDrive!S-1"), CloudProvider::ICloud);
        assert_eq!(CloudProvider::from_sync_root_id("Dropbox!S-1!1"), CloudProvider::Dropbox);
        assert_eq!(CloudProvider::from_sync_root_id("Acme!1"), CloudProvider::Other);
    }

    #[test]
    fn hiding_providers_and_accounts() {
        let mut s = CloudSettings::default();
        let id = CloudId::new("dropbox", "personal");
        assert!(s.is_shown(CloudProvider::Dropbox, Some(&id)));
        s.set_account_hidden(&id, true);
        s.set_account_hidden(&id, true);
        assert_eq!(s.hidden_accounts.len(), 1);
        assert!(!s.is_shown(CloudProvider::Dropbox, Some(&id)));
        assert!(s.is_shown(CloudProvider::Dropbox, None));
        s.set_provider_hidden(CloudProvider::Dropbox, true);
        assert!(!s.is_shown(CloudProvider::Dropbox, None));
        s.set_provider_hidden(CloudProvider::Dropbox, false);
        s.set_account_hidden(&id, false);
        assert!(s.is_shown(CloudProvider::Dropbox, Some(&id)));
    }

    #[test]
    fn pairs_are_found_by_folder() {
        let mut s = CloudSettings::default();
        let pair = |id: &str, local: &str| SyncPair { id: id.into(), local: local.into(), ..Default::default() };
        s.put_pair(pair("1", "/home/a/work"));
        s.put_pair(pair("2", "/home/a/work/site"));
        s.put_pair(pair("1", "/home/a/work2"));
        assert_eq!(s.rsync.pairs.len(), 2);
        let case = PathCase::Sensitive;
        assert_eq!(s.pair_of(std::path::Path::new("/home/a/work/site/css"), case).map(|p| p.id.as_str()), Some("2"));
        assert!(s.pair_of(std::path::Path::new("/home/a/work"), case).is_none());
        s.set_account_hidden(&CloudId::rsync("2"), true);
        s.remove_pair("2");
        assert!(s.hidden_accounts.is_empty() && s.pair("2").is_none());
    }
}
