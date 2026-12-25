//! What rclone's configuration (`rclone.conf`) says about its remotes: which of them are cloud storage, and whose
//! (no I/O; the platform layer reads the file and the mounts). An encrypted configuration names no remotes.

use super::provider::CloudProvider;
use std::collections::HashMap;
use std::fmt;

/// A remote, as a path of rclone (`gdrive:folder`) or a mount's source names it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RcloneRemote {
    /// A section of the configuration.
    Configured(String),
    /// Written out in the path without a section (`:drive,shared_with_me:`), by its backend.
    OnTheFly(String),
}

impl RcloneRemote {
    /// The remote of `path`: what stands before the first colon, without the options (`remote,option=value:`) or
    /// their hash (`remote{Srj1p}:`). `None` for a path on this computer.
    pub fn of_path(path: &str) -> Option<RcloneRemote> {
        let (on_the_fly, rest) = path.strip_prefix(':').map_or((false, path), |rest| (true, rest));
        let end = rest.find([':', ',', '{', '/'])?;
        let name = &rest[..end];
        if name.is_empty() || rest[end..].starts_with('/') || !rest[end..].contains(':') {
            return None;
        }
        let name = name.to_owned();
        Some(if on_the_fly { RcloneRemote::OnTheFly(name) } else { RcloneRemote::Configured(name) })
    }
}

/// As rclone writes a remote: `gdrive:`, `:drive:`.
impl fmt::Display for RcloneRemote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RcloneRemote::Configured(name) => write!(f, "{name}:"),
            RcloneRemote::OnTheFly(backend) => write!(f, ":{backend}:"),
        }
    }
}

/// What a remote stores its files in.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Storage {
    Cloud(CloudProvider),
    /// Another remote, which this one encrypts, splits, renames or the like.
    Within(RcloneRemote),
    /// A server, a bucket, several remotes at once or a folder of this computer.
    Elsewhere,
}

impl Storage {
    /// The storage of rclone's `backend` with the options of its section.
    fn new(backend: &str, options: &HashMap<&str, &str>) -> Storage {
        match backend {
            "drive" => Storage::Cloud(CloudProvider::GoogleDrive),
            "onedrive" => Storage::Cloud(CloudProvider::OneDrive),
            "dropbox" => Storage::Cloud(CloudProvider::Dropbox),
            "box" => Storage::Cloud(CloudProvider::Box),
            "iclouddrive" => Storage::Cloud(CloudProvider::ICloud),
            "pcloud" | "mega" | "protondrive" | "jottacloud" | "koofr" | "yandex" | "mailru" | "hidrive" | "zoho"
            | "sugarsync" | "seafile" | "opendrive" | "putio" | "pikpak" | "sharefile" | "premiumizeme" => {
                Storage::Cloud(CloudProvider::Other)
            }
            "webdav" => match options.get("vendor").copied() {
                Some("nextcloud") => Storage::Cloud(CloudProvider::Nextcloud),
                Some("owncloud" | "infinitescale") => Storage::Cloud(CloudProvider::OwnCloud),
                Some("sharepoint" | "sharepoint-ntlm") => Storage::Cloud(CloudProvider::OneDrive),
                _ => Storage::Elsewhere,
            },
            "crypt" | "alias" | "cache" | "chunker" | "compress" | "hasher" => options
                .get("remote")
                .and_then(|path| RcloneRemote::of_path(path))
                .map_or(Storage::Elsewhere, Storage::Within),
            _ => Storage::Elsewhere,
        }
    }
}

/// The remotes of an `rclone.conf`.
#[derive(Clone, Debug, Default)]
pub struct RcloneConfig {
    remotes: HashMap<String, Storage>,
}

impl RcloneConfig {
    /// Reads the content of an `rclone.conf`: a section per remote, its backend under `type`.
    pub fn parse(text: &str) -> RcloneConfig {
        let mut sections: Vec<(&str, HashMap<&str, &str>)> = Vec::new();
        for line in text.lines().map(str::trim).filter(|l| !l.starts_with(['#', ';'])) {
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                sections.push((name, HashMap::new()));
            } else if let (Some((key, value)), Some((_, options))) = (line.split_once('='), sections.last_mut()) {
                options.insert(key.trim(), value.trim());
            }
        }
        let remote = |(name, options): (&str, HashMap<&str, &str>)| {
            let backend = options.get("type").copied()?;
            Some((name.to_owned(), Storage::new(backend, &options)))
        };
        RcloneConfig { remotes: sections.into_iter().filter_map(remote).collect() }
    }

    /// Whose cloud storage holds the files of `remote`; `None` if they are in no cloud storage, or nothing is known
    /// about it.
    pub fn provider(&self, remote: &RcloneRemote) -> Option<CloudProvider> {
        let mut storage = self.storage(remote)?;
        // Each remote is passed at most once, so that remotes within each other end as well.
        for _ in 0..=self.remotes.len() {
            match storage {
                Storage::Cloud(provider) => return Some(provider),
                Storage::Within(inner) => storage = self.storage(&inner)?,
                Storage::Elsewhere => return None,
            }
        }
        None
    }

    fn storage(&self, remote: &RcloneRemote) -> Option<Storage> {
        match remote {
            RcloneRemote::Configured(name) => self.remotes.get(name).cloned(),
            RcloneRemote::OnTheFly(backend) => Some(Storage::new(backend, &HashMap::new())),
        }
    }
}
