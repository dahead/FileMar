//! The sync clients filemar knows: how each is called, recognized and stored, and what its icon looks like. A new one
//! is added here alone (and its name to the texts).

use filemar_i18n::tr_mark;
use serde::{Deserialize, Serialize};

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
    /// A sync client filemar does not know by name (a Cloud Files API sync root or macOS cloud storage folder of
    /// another provider).
    Other,
}

impl CloudProvider {
    pub const ALL: [CloudProvider; 8] = [
        CloudProvider::OneDrive,
        CloudProvider::GoogleDrive,
        CloudProvider::Nextcloud,
        CloudProvider::OwnCloud,
        CloudProvider::Dropbox,
        CloudProvider::ICloud,
        CloudProvider::Box,
        CloudProvider::Other,
    ];

    /// Whether the navigation pane groups an account's single folders below a row of their common folder. OneDrive
    /// comes grouped from the platform.
    pub fn groups_accounts(self) -> bool {
        self != CloudProvider::OneDrive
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
            CloudProvider::Other => tr_mark!("cloud.provider_other"),
        }
    }

    /// The provider of a Cloud Files API sync root id (`OneDrive!S-1-5-…!Business1`, `GoogleDriveFS!…`,
    /// `Nextcloud-…`, `Dropbox!…`, `iCloudDrive!…`, `Box!…`) or of a client's name in macOS' cloud storage
    /// (`GoogleDrive`): its first word, compared without case.
    pub(super) fn from_client_name(id: &str) -> CloudProvider {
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
            CloudProvider::Other => "other",
        }
    }

    /// Names of the provider's folder icon in a freedesktop icon theme, the most specific first: its own folder
    /// (Papirus, Breeze and others ship them), then the generic cloud folder, then the plain one.
    pub fn theme_icons(self) -> &'static [&'static str] {
        match self {
            CloudProvider::OneDrive => &["folder-onedrive", "folder-cloud", "folder-remote", "folder"],
            CloudProvider::GoogleDrive => &["folder-gdrive", "folder-google-drive", "folder-cloud", "folder"],
            CloudProvider::Nextcloud => &["folder-nextcloud", "folder-cloud", "folder-remote", "folder"],
            CloudProvider::OwnCloud => &["folder-owncloud", "folder-cloud", "folder-remote", "folder"],
            CloudProvider::Dropbox => &["folder-dropbox", "folder-cloud", "folder-remote", "folder"],
            CloudProvider::ICloud => &["folder-icloud", "folder-cloud", "folder-remote", "folder"],
            CloudProvider::Box => &["folder-box", "folder-cloud", "folder-remote", "folder"],
            CloudProvider::Other => &["folder-cloud", "folder-remote", "folder"],
        }
    }

    /// The sign in the cloud that filemar draws on the provider's folder while the system has no icon of it.
    pub fn sign(self) -> CloudSign {
        match self {
            CloudProvider::OneDrive | CloudProvider::Other => CloudSign::Blank,
            CloudProvider::GoogleDrive => CloudSign::Triangle,
            CloudProvider::Nextcloud | CloudProvider::OwnCloud => CloudSign::TwoDots,
            CloudProvider::Dropbox => CloudSign::Square,
            CloudProvider::ICloud => CloudSign::Dot,
            CloudProvider::Box => CloudSign::Bar,
        }
    }
}

/// What a drawn cloud carries to tell the providers apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloudSign {
    /// The bare cloud.
    Blank,
    Triangle,
    TwoDots,
    /// An outlined square.
    Square,
    Dot,
    /// A filled, flat bar.
    Bar,
}
