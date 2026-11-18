//! Parsers of the sync clients' configuration files (no I/O; the platform layer reads the files):
//! Nextcloud's `nextcloud.cfg` and ownCloud's `owncloud.cfg` (Qt settings with the accounts and their synced
//! folders) and Dropbox's `info.json` (the personal and business folders).

use super::{CloudFolder, CloudId, CloudProvider};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The synced folders of a Nextcloud or ownCloud configuration (`provider` says which). Keys of the `[Accounts]`
/// group look like `0\url`, `0\dav_user`, `0\Folders\1\localPath` (and `FoldersWithPlaceholders`,
/// `Multifolders` for the other folder kinds); paused folders are listed as well.
pub fn parse_nextcloud_cfg(text: &str, provider: CloudProvider) -> Vec<CloudFolder> {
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
        let id = CloudId::new(provider.key(), &label);
        for path in account.folders.into_values() {
            let path = crate::paths::trim_trailing_separator(&path);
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
pub fn parse_dropbox_info(text: &str) -> Vec<CloudFolder> {
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let mut result = Vec::new();
    for kind in ["personal", "business"] {
        let Some(path) = map.get(kind).and_then(|a| a.get("path")).and_then(|p| p.as_str()) else { continue };
        if path.is_empty() {
            continue;
        }
        let path = PathBuf::from(path);
        result.push(CloudFolder {
            provider: CloudProvider::Dropbox,
            id: CloudId::new("dropbox", kind),
            account: folder_name(&path),
            name: folder_name(&path),
            path,
            sync_state: false,
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEXTCLOUD: &str = r#"[General]
clientVersion=3.14.0

[Accounts]
0\Folders\1\localPath=/home/alice/Nextcloud/
0\Folders\1\paused=false
0\Folders\2\localPath="/home/alice/Work Files/"
0\dav_user=alice
0\displayName=Alice
0\url=https://cloud.example.com
1\FoldersWithPlaceholders\1\localPath=C:/Users/bob/Nextcloud2/
1\url=https://nc.other.org:8443/nc/
1\webflow_user=bob
2\url=https://empty.example.com
version=2

[Proxy]
0\Folders\1\localPath=/not/an/account
"#;

    #[test]
    fn nextcloud_accounts_and_folders() {
        let f = parse_nextcloud_cfg(NEXTCLOUD, CloudProvider::Nextcloud);
        assert_eq!(f.len(), 3, "{f:?}");
        assert_eq!(f[0].path, PathBuf::from("/home/alice/Nextcloud"));
        assert_eq!(f[0].account, "alice@cloud.example.com");
        assert_eq!(f[0].id.as_str(), "nextcloud:alice@cloud.example.com");
        assert_eq!(f[1].name, "Work Files");
        assert_eq!(f[2].account, "bob@nc.other.org:8443");
        assert_eq!(f[2].path, PathBuf::from("C:/Users/bob/Nextcloud2"));
        assert!(f.iter().all(|f| f.provider == CloudProvider::Nextcloud && !f.sync_state));
        let own = parse_nextcloud_cfg(NEXTCLOUD, CloudProvider::OwnCloud);
        assert_eq!(own[0].id.as_str(), "owncloud:alice@cloud.example.com");
        assert!(parse_nextcloud_cfg("garbage\n[Accounts]\nx", CloudProvider::Nextcloud).is_empty());
    }

    #[test]
    fn dropbox_personal_and_business() {
        let json = r#"{"personal": {"path": "/home/a/Dropbox", "host": 1, "is_team": false},
                       "business": {"path": "/home/a/Dropbox (Acme)", "host": 2, "is_team": true}}"#;
        let f = parse_dropbox_info(json);
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].id.as_str(), "dropbox:personal");
        assert_eq!(f[1].name, "Dropbox (Acme)");
        assert!(parse_dropbox_info("{").is_empty());
        assert!(parse_dropbox_info(r#"{"personal": {"path": ""}}"#).is_empty());
    }
}
