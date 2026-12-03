//! Parsers of the sync clients' configuration files (no I/O; the platform layer reads the files):
//! Nextcloud's `nextcloud.cfg` and ownCloud's `owncloud.cfg` (Qt settings with the accounts and their synced
//! folders) and Dropbox's `info.json` (the personal and business folders).

use super::model::{CloudFolder, CloudId, CloudProvider, DropboxAccount};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The kind of a sync client's configuration file, which says how it is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientConfig {
    /// Qt settings of a Nextcloud-like client (`nextcloud.cfg`, `owncloud.cfg`); the provider names the client.
    Qt(CloudProvider),
    /// Dropbox's `info.json`.
    DropboxInfo,
}

impl ClientConfig {
    /// The synced folders listed in `text`, the content of a file of this kind.
    pub fn parse(self, text: &str) -> Vec<CloudFolder> {
        match self {
            Self::Qt(provider) => parse_qt(text, provider),
            Self::DropboxInfo => parse_dropbox_info(text),
        }
    }
}

/// The synced folders of a Nextcloud or ownCloud configuration (`provider` says which). Keys of the `[Accounts]`
/// group look like `0\url`, `0\dav_user`, `0\Folders\1\localPath` (and `FoldersWithPlaceholders`,
/// `Multifolders` for the other folder kinds); paused folders are listed as well.
fn parse_qt(text: &str, provider: CloudProvider) -> Vec<CloudFolder> {
    #[derive(Default)]
    struct Account {
        url: String,
        user: String,
        display: String,
        folders: BTreeMap<(String, String), PathBuf>,
    }
    let mut accounts: BTreeMap<String, Account> = BTreeMap::new();
    let mut in_accounts = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_accounts = line.eq_ignore_ascii_case("[Accounts]");
            continue;
        }
        let Some((key, value)) = line.split_once('=').filter(|_| in_accounts) else { continue };
        let value = unquote(value.trim());
        let parts: Vec<&str> = key.trim().split(['\\', '/']).collect();
        match parts.as_slice() {
            [n, "url"] => accounts.entry((*n).into()).or_default().url = value,
            [n, "dav_user"] => accounts.entry((*n).into()).or_default().user = value,
            [n, "webflow_user" | "http_user" | "user"] => {
                let account = accounts.entry((*n).into()).or_default();
                if account.user.is_empty() {
                    account.user = value;
                }
            }
            [n, "displayName"] => accounts.entry((*n).into()).or_default().display = value,
            [n, kind, folder, "localPath"]
                if (kind.starts_with("Folders") || *kind == "Multifolders") && !value.is_empty() =>
            {
                let key = ((*kind).to_owned(), (*folder).to_owned());
                accounts.entry((*n).into()).or_default().folders.insert(key, PathBuf::from(value));
            }
            _ => {}
        }
    }
    let mut result = Vec::new();
    for account in accounts.into_values() {
        let server = host_of(&account.url);
        let user = if account.user.is_empty() { account.display.clone() } else { account.user.clone() };
        let label = match (user.is_empty(), server.is_empty()) {
            (false, false) => format!("{user}@{server}"),
            (true, false) => server.to_owned(),
            _ => user.clone(),
        };
        let id = CloudId::Account { provider, account: label.clone() };
        for path in account.folders.into_values() {
            let path = filemar_fs::path::trim_trailing_separator(&path);
            result.push(CloudFolder {
                provider,
                id: id.clone(),
                account: label.clone(),
                name: folder_name(&path),
                path,
                sync_state: false,
            });
        }
    }
    result
}

/// Qt writes values with special characters in quotes (`"C:/Users/A B/Nextcloud"`).
fn unquote(value: &str) -> String {
    value.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(value).replace("\\\\", "\\")
}

/// `https://cloud.example.com:8443/nc/` -> `cloud.example.com:8443`.
fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split('/').next().unwrap_or_default()
}

fn folder_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned())
}

/// Dropbox's `info.json`: `{"personal": {"path": …}, "business": {"path": …}}`.
fn parse_dropbox_info(text: &str) -> Vec<CloudFolder> {
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let mut result = Vec::new();
    for account in DropboxAccount::ALL {
        let Some(path) = map.get(account.key()).and_then(|a| a.get("path")).and_then(|p| p.as_str()) else { continue };
        if path.is_empty() {
            continue;
        }
        let path = PathBuf::from(path);
        result.push(CloudFolder {
            provider: CloudProvider::Dropbox,
            id: CloudId::Dropbox(account),
            account: folder_name(&path),
            name: folder_name(&path),
            path,
            sync_state: false,
        });
    }
    result
}
