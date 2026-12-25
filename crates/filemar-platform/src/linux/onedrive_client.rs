//! The folders the OneDrive client for Linux ("onedrive" by abraunegg) keeps. It has one configuration folder per
//! account: `~/.config/onedrive`, others beside it under names the user chose, and those OneDriveGUI makes in
//! `~/.config/onedrive/accounts`. The client is told of the others only when it is started, so they are found by
//! the sign-in it leaves in each.

use super::xdg;
use crate::common::cloud_sources::CloudSource;
use crate::types::{CloudEntry, CloudId, CloudProvider, Location};
use filemar_core::cloud::onedrive_sync_dir;
use filemar_fs::path::LocalPath;
use std::path::{Path, PathBuf};

/// The name of the client's own configuration folder.
const DEFAULT_FOLDER: &str = "onedrive";
/// Where in it OneDriveGUI makes one per account.
const GUI_ACCOUNTS: &str = "accounts";
/// The configuration file in each folder.
const CONFIG: &str = "config";
/// The system's configuration file, for users whose [`DEFAULT_FOLDER`] has none.
const SYSTEM_CONFIG: &str = "/etc/onedrive/config";
/// What the client stores once the user has signed in, by the way of signing in.
const SIGN_INS: [&str; 2] = ["refresh_token", "intune_account"];

/// The accounts of the OneDrive client.
pub(super) struct OneDriveClient;

impl CloudSource for OneDriveClient {
    fn folders(&self) -> Vec<Location> {
        let base = xdg::config_home();
        let default = base.join(DEFAULT_FOLDER);
        let mut accounts = Account::all_in(&base);
        accounts.extend(Account::all_in(&default.join(GUI_ACCOUNTS)));
        accounts.sort_by(|a, b| a.config.cmp(&b.config));
        accounts.iter().filter_map(|account| account.location(account.config == default)).collect()
    }
}

/// An account the user has signed in to.
struct Account {
    /// Its configuration folder.
    config: PathBuf,
}

impl Account {
    /// The accounts with a configuration folder in `base`.
    fn all_in(base: &Path) -> Vec<Account> {
        let Ok(entries) = std::fs::read_dir(base) else { return Vec::new() };
        let account = |config: PathBuf| SIGN_INS.iter().any(|f| config.join(f).is_file()).then_some(Account { config });
        entries.flatten().filter_map(|e| account(e.path())).collect()
    }

    /// The folder the account is kept in, if it is there; `default`: it is the client's own account, which has no
    /// name.
    fn location(&self, default: bool) -> Option<Location> {
        let system = || default.then(|| std::fs::read_to_string(SYSTEM_CONFIG).ok()).flatten();
        let config = std::fs::read_to_string(self.config.join(CONFIG)).ok().or_else(system).unwrap_or_default();
        let folder = onedrive_sync_dir(&config, &xdg::home());
        if !folder.is_dir() {
            return None;
        }
        let account = self.config.file_name().filter(|_| !default).map(|n| n.to_string_lossy().into_owned());
        let name = folder.file_name()?.to_string_lossy().into_owned();
        let id = CloudId::Account { provider: CloudProvider::OneDrive, account: account.clone() };
        Some(Location::cloud(name, LocalPath::from_system(folder), CloudEntry { id, account }))
    }
}
