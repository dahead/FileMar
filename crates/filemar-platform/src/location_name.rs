//! What a sidebar location is called ([`LocationName`]): the name the system or the folder gives, or one the UI words
//! in the user's language when it is shown, where the system gives none. The locations are read before the app has
//! set its language, and the language can change while it runs, so the adapters never word a name themselves.

use crate::types::{Location, LocationKind};
use filemar_fs::path::DriveLetter;
use filemar_i18n::{t, tf};
use std::borrow::Cow;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocationName {
    /// The system's name (already in the user's language) or the folder's own name.
    Given(String),
    /// The file system's root (`/`).
    FileSystem,
    /// A user or cloud folder the system names no other way: worded by its kind (Desktop, Documents, iCloud Drive, …).
    OfKind,
    /// A drive by its label or (none) by its kind, with its letter: "Local Disk (C:)".
    Drive { label: Option<String>, letter: DriveLetter },
    /// The folder of OneDrive's personal account.
    OneDrivePersonal,
}

impl From<String> for LocationName {
    fn from(name: String) -> Self {
        LocationName::Given(name)
    }
}

impl From<&str> for LocationName {
    fn from(name: &str) -> Self {
        LocationName::Given(name.to_owned())
    }
}

impl Location {
    /// The name to show, in the user's language.
    pub fn label(&self) -> Cow<'_, str> {
        match &self.name {
            LocationName::Given(name) => Cow::Borrowed(name.as_str()),
            LocationName::FileSystem => Cow::Borrowed(t("places.file_system")),
            LocationName::OfKind => Cow::Borrowed(kind_word(self.kind)),
            LocationName::Drive { label: Some(label), letter } => Cow::Owned(format!("{label} ({letter})")),
            LocationName::Drive { label: None, letter } => {
                Cow::Owned(tf!("places.drive_letter", kind_word(self.kind), letter))
            }
            LocationName::OneDrivePersonal => Cow::Borrowed(t("places.onedrive_personal")),
        }
    }
}

/// The word for a location of `kind` that has no name of its own.
fn kind_word(kind: LocationKind) -> &'static str {
    match kind {
        LocationKind::Desktop => t("places.desktop"),
        LocationKind::Documents => t("places.documents"),
        LocationKind::Downloads => t("places.downloads"),
        LocationKind::Pictures => t("places.pictures"),
        LocationKind::Music => t("places.music"),
        LocationKind::Videos => t("places.videos"),
        LocationKind::RemovableDrive => t("places.usb_drive"),
        LocationKind::OpticalDrive => t("places.dvd_drive"),
        LocationKind::Cloud(provider) => t(provider.title()),
        LocationKind::Home | LocationKind::Folder | LocationKind::FixedDrive | LocationKind::NetworkDrive { .. } => {
            t("places.local_disk")
        }
    }
}
