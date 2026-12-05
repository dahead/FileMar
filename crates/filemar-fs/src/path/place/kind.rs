//! The kind of place a text names, for the code that still passes places as paths and asks what the place allows
//! without keeping it; read from the [`Place`] the text names.

use super::remote_url::RemotePath;
use super::rules::PlaceRules;
use super::value::Place;
use crate::transfer::JobId;
use std::path::Path;

/// What kind of place a path names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaceKind {
    /// A folder on this computer: also a drive root and a share (`\\server\share`) with its folders.
    Local,
    /// A folder inside an archive file (`backup.zip/docs`).
    Archive,
    /// A folder on a server (`sftp://user@host/path`).
    Remote(RemotePath),
    /// A text that names no place (empty, a server's scheme without a valid address, a saved search by its name):
    /// nothing can be read or created there.
    NoPlace,
    /// "This PC": the drives.
    ThisPc,
    /// The recycle bin / trash.
    Trash,
    /// A server's share list (`\\server`).
    Shares,
    /// The items carrying a tag.
    Tag,
    /// A saved search's results.
    Search,
    /// The result of compare job `id`.
    Compare(JobId),
    /// The jobs view: a tab without a file list.
    Jobs,
}

impl PlaceKind {
    /// The kind of place `path` names. No I/O.
    pub fn of(path: &Path, rules: &dyn PlaceRules) -> PlaceKind {
        Self::of_place(Place::from_path(path, rules).ok().as_ref())
    }

    /// The kind of `place` (none: [`PlaceKind::NoPlace`]).
    pub fn of_place(place: Option<&Place>) -> PlaceKind {
        let Some(place) = place else { return PlaceKind::NoPlace };
        match place {
            Place::Folder(_) => PlaceKind::Local,
            Place::Archive(_) => PlaceKind::Archive,
            Place::Remote(at) => PlaceKind::Remote(at.clone()),
            Place::ThisPc => PlaceKind::ThisPc,
            Place::Trash => PlaceKind::Trash,
            Place::Jobs => PlaceKind::Jobs,
            Place::Shares(_) => PlaceKind::Shares,
            Place::Tag(_) => PlaceKind::Tag,
            Place::SavedSearch(_) => PlaceKind::Search,
            Place::Compare(id) => PlaceKind::Compare(*id),
        }
    }

    /// [`Place::is_virtual`].
    pub fn is_virtual(&self) -> bool {
        use PlaceKind as K;
        match self {
            K::ThisPc | K::Trash | K::Shares | K::Tag | K::Search | K::Compare(_) | K::Jobs => true,
            K::Local | K::Archive | K::Remote(_) | K::NoPlace => false,
        }
    }

    /// [`Place::is_remote`].
    pub fn is_remote(&self) -> bool {
        matches!(self, PlaceKind::Remote(_))
    }

    /// The server folder, if this is one.
    pub fn remote_path(&self) -> Option<&RemotePath> {
        match self {
            PlaceKind::Remote(at) => Some(at),
            _ => None,
        }
    }

    /// Inside an archive file (as far as the names tell).
    pub fn in_archive(&self) -> bool {
        matches!(self, PlaceKind::Archive)
    }

    /// [`Place::takes_items`].
    pub fn takes_items(&self) -> bool {
        matches!(self, PlaceKind::Local | PlaceKind::Remote(_))
    }

    /// [`Place::items_renamable`].
    pub fn items_renamable(&self) -> bool {
        self.takes_items() || *self == PlaceKind::Search
    }

    /// [`Place::items_removable`].
    pub fn items_removable(&self) -> bool {
        self.items_renamable() || matches!(self, PlaceKind::Compare(_))
    }

    /// [`Place::items_local`].
    pub fn items_local(&self) -> bool {
        *self == PlaceKind::Local
    }

    pub fn is_this_pc(&self) -> bool {
        *self == PlaceKind::ThisPc
    }

    pub fn is_trash(&self) -> bool {
        *self == PlaceKind::Trash
    }

    pub fn is_jobs(&self) -> bool {
        *self == PlaceKind::Jobs
    }

    /// The job whose result a compare view shows.
    pub fn compare_job(&self) -> Option<JobId> {
        match self {
            PlaceKind::Compare(id) => Some(*id),
            _ => None,
        }
    }
}
