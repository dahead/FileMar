//! The cloud clients' accounts and synced folders, and what the settings keep about them and the rsync pairs.

use super::provider::CloudProvider;
use super::rsync::{SyncPair, SyncPairId};
use super::server;
use super::virtual_files::VirtualFiles;
use filemar_fs::path::{LocalPath, PathCase};
use filemar_fs::server::{ServerAddress, UserName};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::PathBuf;

/// A stable id of one sync client's account or folder. Written as `<kind>:<rest>`:
/// `onedrive:<account>`, `nextcloud:<user>@<server>`, `googledrive:<rclone remote>:`, `onedrive:<mount point>`, `syncroot:<id>`, `cloudstorage:<folder>`, `dropbox:<personal|business>`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CloudId {
    /// An account of a provider with accounts of its own (OneDrive, Google Drive by drive letter, Nextcloud,
    /// ownCloud), by the name the client gives it, where it names one; for cloud storage mounted on
    /// Linux the rclone remote (`gdrive:`) or the mount point.
    Account {
        provider: CloudProvider,
        account: Option<String>,
    },
    /// A Cloud Files API sync root, by its id (`OneDrive!S-1-5-…!Business1`).
    SyncRoot(String),
    /// A folder in macOS' `~/Library/CloudStorage`.
    CloudStorage(StorageFolder),
    Dropbox(DropboxAccount),
}

/// The two folders Dropbox's client can keep.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DropboxAccount {
    Personal,
    Business,
}

impl DropboxAccount {
    pub const ALL: [DropboxAccount; 2] = [DropboxAccount::Personal, DropboxAccount::Business];

    /// Its key in Dropbox's `info.json` and in the stored [`CloudId`].
    pub fn key(self) -> &'static str {
        match self {
            DropboxAccount::Personal => "personal",
            DropboxAccount::Business => "business",
        }
    }
}

/// Kinds of [`CloudId`] other than a provider's account.
const SYNC_ROOT_KIND: &str = "syncroot";
const CLOUD_STORAGE_KIND: &str = "cloudstorage";

/// The name of a folder in macOS' `~/Library/CloudStorage`: the client, mostly followed by the account
/// (`GoogleDrive-alice@example.com`, `OneDrive-Personal`, `Dropbox`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StorageFolder(String);

impl StorageFolder {
    /// The folder called `name`; `None` for a hidden one and for a name that starts with no client.
    pub fn new(name: &str) -> Option<StorageFolder> {
        (!name.is_empty() && !name.starts_with(['.', '-'])).then(|| StorageFolder(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The client's part of the name.
    pub fn client(&self) -> &str {
        self.0.split_once('-').map_or(&self.0, |(client, _)| client)
    }

    /// The account's part of the name.
    pub fn account(&self) -> Option<&str> {
        self.0.split_once('-').map(|(_, account)| account).filter(|a| !a.is_empty())
    }

    pub fn provider(&self) -> CloudProvider {
        CloudProvider::from_client_name(self.client())
    }
}

impl CloudId {
    /// Who keeps the account's or entry's folders in sync.
    pub fn provider(&self) -> CloudProvider {
        match self {
            CloudId::Account { provider, .. } => *provider,
            CloudId::SyncRoot(id) => CloudProvider::from_client_name(id),
            CloudId::CloudStorage(folder) => folder.provider(),
            CloudId::Dropbox(_) => CloudProvider::Dropbox,
        }
    }
}

impl fmt::Display for CloudId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CloudId::Account { provider, account } => {
                write!(f, "{}:{}", provider.key(), account.as_deref().unwrap_or_default())
            }
            CloudId::SyncRoot(id) => write!(f, "{SYNC_ROOT_KIND}:{id}"),
            CloudId::CloudStorage(folder) => write!(f, "{CLOUD_STORAGE_KIND}:{}", folder.as_str()),
            CloudId::Dropbox(account) => write!(f, "{}:{}", CloudProvider::Dropbox.key(), account.key()),
        }
    }
}

impl std::str::FromStr for CloudId {
    type Err = filemar_fs::ids::NotAnId;

    fn from_str(text: &str) -> Result<CloudId, Self::Err> {
        let not_an_id = filemar_fs::ids::NotAnId;
        let (kind, rest) = text.split_once(':').ok_or(not_an_id)?;
        if kind == SYNC_ROOT_KIND {
            return Ok(CloudId::SyncRoot(rest.to_owned()));
        }
        if kind == CLOUD_STORAGE_KIND {
            return StorageFolder::new(rest).map(CloudId::CloudStorage).ok_or(not_an_id);
        }
        let provider = CloudProvider::ALL.into_iter().find(|p| p.key() == kind).ok_or(not_an_id)?;
        Ok(match provider {
            CloudProvider::Dropbox => {
                CloudId::Dropbox(DropboxAccount::ALL.into_iter().find(|a| a.key() == rest).ok_or(not_an_id)?)
            }
            CloudProvider::OneDrive
            | CloudProvider::GoogleDrive
            | CloudProvider::Nextcloud
            | CloudProvider::OwnCloud
            | CloudProvider::ICloud
            | CloudProvider::Box
            | CloudProvider::Other => {
                CloudId::Account { provider, account: Some(rest.to_owned()).filter(|a| !a.is_empty()) }
            }
        })
    }
}

/// An entry of the navigation pane's Cloud section, by which the settings hide it. Stored as the [`CloudId`] of a sync
/// client's, `rsync:<pair id>` for a pair.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CloudSectionEntry {
    /// The folders of a sync client's account.
    Client(CloudId),
    /// An rsync pair, which filemar runs itself: no sync client stands behind it.
    Pair(SyncPairId),
}

/// Kind of a stored rsync pair, next to the kinds of [`CloudId`].
const PAIR_KIND: &str = "rsync";

impl CloudSectionEntry {
    /// The sync client behind the entry; none for an rsync pair.
    fn provider(&self) -> Option<CloudProvider> {
        match self {
            CloudSectionEntry::Client(id) => Some(id.provider()),
            CloudSectionEntry::Pair(_) => None,
        }
    }
}

impl fmt::Display for CloudSectionEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CloudSectionEntry::Client(id) => id.fmt(f),
            CloudSectionEntry::Pair(pair) => write!(f, "{PAIR_KIND}:{pair}"),
        }
    }
}

impl std::str::FromStr for CloudSectionEntry {
    type Err = filemar_fs::ids::NotAnId;

    fn from_str(text: &str) -> Result<CloudSectionEntry, Self::Err> {
        match text.split_once(':') {
            Some((PAIR_KIND, pair)) => pair.parse().map(CloudSectionEntry::Pair),
            _ => text.parse().map(CloudSectionEntry::Client),
        }
    }
}

impl Serialize for CloudSectionEntry {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for CloudSectionEntry {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<CloudSectionEntry, D::Error> {
        String::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}

/// One folder a sync client keeps on the disk, as read from its configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudFolder {
    pub id: CloudId,
    /// The account as the user knows it (`alice@cloud.example.com`, "Personal"), where the client names one; the row above
    /// its folders.
    pub account: Option<String>,
    /// The folder's display name.
    pub name: String,
    pub path: PathBuf,
    /// How the client keeps its files that are only online.
    pub virtual_files: VirtualFiles,
}

/// `Settings.cloud`: what the navigation pane hides and the rsync pairs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CloudSettings {
    /// Providers whose entries the navigation pane leaves out.
    pub hidden_providers: Vec<CloudProvider>,
    /// Accounts and rsync pairs the navigation pane leaves out.
    pub hidden_accounts: Vec<CloudSectionEntry>,
    pub rsync: RsyncSettings,
    /// Servers "Connect to server" remembers (address and user, no password).
    pub servers: Vec<server::RememberedServer>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RsyncSettings {
    pub program: RsyncProgram,
    pub pairs: Vec<SyncPair>,
}

/// Which rsync program the pairs run. Stored as its path, empty for the lookup.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum RsyncProgram {
    /// Looked up in `PATH` (and the usual places on Windows).
    #[default]
    Lookup,
    /// The program at this path.
    Path(LocalPath),
}

impl RsyncProgram {
    /// The program a typed or stored text names (blanks around it ignored, empty for the lookup).
    pub fn parse(text: &str) -> RsyncProgram {
        match text.trim() {
            "" => RsyncProgram::Lookup,
            path => RsyncProgram::Path(LocalPath::stored(path)),
        }
    }
}

impl From<String> for RsyncProgram {
    fn from(text: String) -> Self {
        RsyncProgram::parse(&text)
    }
}

impl From<RsyncProgram> for String {
    fn from(program: RsyncProgram) -> Self {
        program.to_string()
    }
}

/// The path as typed; nothing for the lookup.
impl fmt::Display for RsyncProgram {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RsyncProgram::Lookup => Ok(()),
            RsyncProgram::Path(path) => write!(f, "{}", path.display()),
        }
    }
}

impl CloudSettings {
    /// Whether the navigation pane shows `entry`.
    pub fn is_shown(&self, entry: &CloudSectionEntry) -> bool {
        let provider_hidden = entry.provider().is_some_and(|p| self.hidden_providers.contains(&p));
        !provider_hidden && !self.hidden_accounts.contains(entry)
    }

    /// Hides (`true`) or shows a provider.
    pub fn set_provider_hidden(&mut self, provider: CloudProvider, hidden: bool) {
        self.hidden_providers.retain(|p| *p != provider);
        if hidden {
            self.hidden_providers.push(provider);
            self.hidden_providers.sort();
        }
    }

    /// Hides (`true`) or shows an account or an rsync pair.
    pub fn set_entry_hidden(&mut self, entry: &CloudSectionEntry, hidden: bool) {
        self.hidden_accounts.retain(|a| a != entry);
        if hidden {
            self.hidden_accounts.push(entry.clone());
            self.hidden_accounts.sort_by_cached_key(CloudSectionEntry::to_string);
        }
    }

    /// Remembers a server (once per address).
    pub fn remember_server(&mut self, address: ServerAddress, user: Option<UserName>) {
        let entry = server::RememberedServer { address, user };
        match self.servers.iter_mut().find(|s| s.address == entry.address) {
            Some(old) => *old = entry,
            None => self.servers.push(entry),
        }
    }

    pub fn forget_server(&mut self, address: &ServerAddress) {
        self.servers.retain(|s| s.address != *address);
    }

    /// The remembered server at `address`.
    pub fn remembered_server(&self, address: &ServerAddress) -> Option<&server::RememberedServer> {
        self.servers.iter().find(|s| s.address == *address)
    }

    pub fn pair(&self, id: SyncPairId) -> Option<&SyncPair> {
        self.rsync.pairs.iter().find(|p| p.id == id)
    }

    /// Adds `pair` or replaces the pair with its id.
    pub fn put_pair(&mut self, pair: SyncPair) {
        match self.rsync.pairs.iter_mut().find(|p| p.id == pair.id) {
            Some(old) => *old = pair,
            None => self.rsync.pairs.push(pair),
        }
    }

    pub fn remove_pair(&mut self, id: SyncPairId) {
        self.rsync.pairs.retain(|p| p.id != id);
        self.hidden_accounts.retain(|a| *a != CloudSectionEntry::Pair(id));
    }

    /// The pair whose local folder holds `folder` (the deepest one when pairs are nested).
    pub fn pair_of(&self, folder: &std::path::Path, case: PathCase) -> Option<&SyncPair> {
        self.rsync
            .pairs
            .iter()
            .filter_map(|p| Some((p, p.local.as_ref().filter(|local| case.is_under(folder, local))?)))
            .max_by_key(|(_, local)| local.as_os_str().len())
            .map(|(p, _)| p)
    }
}
