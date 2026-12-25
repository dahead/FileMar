//! The cloud clients (providers, accounts, synced folders) and what the settings keep about them.

use super::rsync::{SyncPair, SyncPairId};
use super::server;
use filemar_fs::path::{LocalPath, PathCase};
use filemar_fs::server::{ServerAddress, UserName};
use filemar_i18n::tr_mark;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::PathBuf;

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
    /// A sync client filemar does not know by name (a Cloud Files API sync root or macOS cloud storage folder of
    /// another provider).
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

    /// Whether its entries come after every other provider's in the navigation pane (rsync pairs, which the user
    /// made, below the sync clients' folders).
    pub fn sorts_last(self) -> bool {
        self == CloudProvider::Rsync
    }

    /// Whether the navigation pane groups an account's single folders below a row of their common folder. OneDrive
    /// comes grouped from the platform; rsync pairs have no account.
    pub fn groups_accounts(self) -> bool {
        !matches!(self, CloudProvider::OneDrive | CloudProvider::Rsync)
    }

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
    /// `Nextcloud-…`, `Dropbox!…`, `iCloudDrive!…`, `Box!…`) or of a client's name in macOS' cloud storage
    /// (`GoogleDrive`): its first word, compared without case.
    fn from_client_name(id: &str) -> CloudProvider {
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

/// A stable id of one account or entry, for hiding it and for its actions. Stored as `<kind>:<rest>`:
/// `onedrive:<account>`, `nextcloud:<user>@<server>`, `syncroot:<id>`, `cloudstorage:<folder>`, `dropbox:<personal|business>`,
/// `rsync:<pair id>`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CloudId {
    /// An account of a provider with accounts of its own (OneDrive, Google Drive by drive letter, Nextcloud,
    /// ownCloud), by the name the client gives it, where it names one.
    Account {
        provider: CloudProvider,
        account: Option<String>,
    },
    /// A Cloud Files API sync root, by its id (`OneDrive!S-1-5-…!Business1`).
    SyncRoot(String),
    /// A folder in macOS' `~/Library/CloudStorage`.
    CloudStorage(StorageFolder),
    Dropbox(DropboxAccount),
    Rsync(SyncPairId),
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
            CloudId::Rsync(_) => CloudProvider::Rsync,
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
            CloudId::Rsync(pair) => write!(f, "{}:{pair}", CloudProvider::Rsync.key()),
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
            CloudProvider::Rsync => CloudId::Rsync(rest.parse()?),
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

impl Serialize for CloudId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for CloudId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<CloudId, D::Error> {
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
    /// Whether the navigation pane shows the account or entry `id`.
    pub fn is_shown(&self, id: &CloudId) -> bool {
        !self.hidden_providers.contains(&id.provider()) && !self.hidden_accounts.contains(id)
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
            self.hidden_accounts.sort_by_cached_key(CloudId::to_string);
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
        self.hidden_accounts.retain(|a| *a != CloudId::Rsync(id));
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
