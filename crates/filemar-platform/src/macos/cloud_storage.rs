//! The cloud folders macOS itself has a place for: iCloud Drive, and `~/Library/CloudStorage`, where the clients that
//! use Apple's File Provider (OneDrive, Google Drive, Dropbox, Box, …) get one folder per account. Which client a
//! folder there belongs to is read from its name, so a client filemar does not know is listed as well.
//! macOS marks the files in both that are only online, so a listing tells their state.

use crate::LocationName;
use crate::common::cloud_sources::CloudSource;
use crate::types::{CloudEntry, CloudId, CloudProvider, Location};
use filemar_core::cloud::StorageFolder;
use filemar_fs::path::LocalPath;

/// iCloud Drive's folder in the home folder.
const ICLOUD_DRIVE: &str = "Library/Mobile Documents/com~apple~CloudDocs";
/// The folder in the home folder that holds the File Provider clients' folders.
const CLOUD_STORAGE: &str = "Library/CloudStorage";

/// The files of iCloud Drive, there once the user has turned it on.
pub(super) struct ICloudDrive;

impl CloudSource for ICloudDrive {
    fn folders(&self) -> Vec<Location> {
        let Some(path) = dirs::home_dir().map(|h| h.join(ICLOUD_DRIVE)).filter(|p| p.is_dir()) else {
            return Vec::new();
        };
        let id = CloudId::Account { provider: CloudProvider::ICloud, account: None };
        let entry = CloudEntry { id, account: None };
        vec![Location {
            sync_state: true,
            ..Location::cloud(LocationName::OfKind, LocalPath::from_system(path), entry)
        }]
    }
}

/// The folders in `~/Library/CloudStorage`.
pub(super) struct CloudStorage;

impl CloudSource for CloudStorage {
    fn folders(&self) -> Vec<Location> {
        let Some(base) = dirs::home_dir().map(|h| h.join(CLOUD_STORAGE)) else { return Vec::new() };
        let Ok(entries) = std::fs::read_dir(&base) else { return Vec::new() };
        // Only listed, never opened: macOS may ask the user before a program reads a client's folder.
        let mut folders: Vec<StorageFolder> = entries
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| e.file_name().to_str().and_then(StorageFolder::new))
            .collect();
        folders.sort();
        let location = |folder: &StorageFolder| {
            let path = LocalPath::from_system(base.join(folder.as_str()));
            let account = folder.account().map(str::to_owned);
            let entry = CloudEntry { id: CloudId::CloudStorage(folder.clone()), account };
            Location { sync_state: true, ..Location::cloud(name(folder, &folders), path, entry) }
        };
        folders.iter().map(location).collect()
    }
}

/// What `folder`, one of `all`, is called: by its client, or by its whole name when the client has several.
fn name(folder: &StorageFolder, all: &[StorageFolder]) -> LocationName {
    let alone = all.iter().filter(|f| f.client() == folder.client()).count() == 1;
    match (alone, folder.provider()) {
        (false, _) => LocationName::from(folder.as_str()),
        (true, CloudProvider::Other) => LocationName::from(folder.client()),
        (true, _) => LocationName::OfKind,
    }
}
