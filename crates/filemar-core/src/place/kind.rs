//! The kinds of places, parsed from a path's text, and what each kind allows.

use super::RealFolders;
use super::text as v;
use crate::remote::{self, RemotePath};
use std::path::{Component, Path, PathBuf};

/// What kind of place a path names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaceKind {
    /// A folder on this computer: also a drive root and a share (`\\server\share`) with its folders.
    Local,
    /// A folder inside an archive file (`backup.zip/docs`), guessed by the names: `archive` is the outermost
    /// component named like an archive that is not known to be a real folder ([`RealFolders`]). Only the folder
    /// reader finds out on the disk (it may learn that `backup.zip` is a real folder; parse again then).
    Archive { archive: PathBuf },
    /// A folder on a server (`sftp://user@host/path`).
    Remote(RemotePath),
    /// A path with a server's scheme that is no valid server address (`sftp://` without a host): treated as a
    /// server by every check but read as a local folder.
    BadRemote,
    /// "This PC": the drives (`::ThisPC`).
    ThisPc,
    /// The recycle bin / trash (`::Trash`).
    Trash,
    /// A server's share list (`\\server`).
    Shares,
    /// The items carrying a tag (`::Tag:Red`).
    Tag,
    /// A saved search's results (`::Search:Photos`), searched again when shown.
    Search,
    /// The result of compare job `id` (`::Compare:12`).
    Compare(u64),
    /// The jobs view (`::Jobs`): a tab without a file list.
    Jobs,
    /// The text of a navigation pane entry (`::Mount:/dev/sdb1`, `::Server:smb://nas`) that reached navigation as
    /// a path (typed): no place, nothing can be done there.
    PaneEntry,
}

impl PlaceKind {
    /// The kind of place `path` names, without keeping the path (allocates only for a server or an archive). No
    /// I/O; `real` tells real folders named like archives from archives.
    pub fn of(path: &Path, real: &dyn RealFolders) -> PlaceKind {
        if v::is_this_pc(path) {
            PlaceKind::ThisPc
        } else if v::is_trash(path) {
            PlaceKind::Trash
        } else if v::is_jobs(path) {
            PlaceKind::Jobs
        } else if v::mount_device(path).is_some() || v::remembered_server(path).is_some() {
            PlaceKind::PaneEntry
        } else if v::tag_name(path).is_some() {
            PlaceKind::Tag
        } else if v::search_name(path).is_some() {
            PlaceKind::Search
        } else if let Some(id) = v::compare_job(path) {
            PlaceKind::Compare(id)
        } else if remote::is_remote(path) {
            RemotePath::parse(path).map_or(PlaceKind::BadRemote, PlaceKind::Remote)
        } else if v::server_root(path).is_some() {
            PlaceKind::Shares
        } else if let Some(archive) = archive_of(path, real) {
            PlaceKind::Archive { archive }
        } else {
            PlaceKind::Local
        }
    }

    /// No folder of the file system (This PC, the trash, a share list, a tag, search or compare view, the jobs
    /// view, a pane entry): read-only, not watched, no folder sizes.
    pub fn is_virtual(&self) -> bool {
        use PlaceKind as K;
        match self {
            K::ThisPc | K::Trash | K::Shares | K::Tag | K::Search | K::Compare(_) | K::Jobs | K::PaneEntry => true,
            K::Local | K::Archive { .. } | K::Remote(_) | K::BadRemote => false,
        }
    }

    /// On a server (also a server address that does not parse).
    pub fn is_remote(&self) -> bool {
        matches!(self, PlaceKind::Remote(_) | PlaceKind::BadRemote)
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
        matches!(self, PlaceKind::Archive { .. })
    }

    /// The folder can take new items (create, paste, drop, move into): a folder on this computer or a server.
    pub fn takes_items(&self) -> bool {
        matches!(self, PlaceKind::Local | PlaceKind::Remote(_) | PlaceKind::BadRemote)
    }

    /// The items can be renamed (and deleted, cut): those of a folder that takes items, and a saved search's
    /// results (real files).
    pub fn items_renamable(&self) -> bool {
        self.takes_items() || *self == PlaceKind::Search
    }

    /// The items can be deleted, cut and moved: also a compare view's (files with real paths).
    pub fn items_removable(&self) -> bool {
        self.items_renamable() || matches!(self, PlaceKind::Compare(_))
    }

    /// The items are files on this computer in this folder, to be read and changed in place (thumbnails, media
    /// facts, folder sizes, links): a local folder's.
    pub fn items_local(&self) -> bool {
        *self == PlaceKind::Local
    }

    /// The items are files on this computer with real paths, possibly from many folders: a local folder's, and
    /// those of a tag, search or compare view.
    pub fn items_real(&self) -> bool {
        matches!(self, PlaceKind::Local | PlaceKind::Tag | PlaceKind::Search | PlaceKind::Compare(_))
    }

    /// The path of each item is the folder joined with its name (not so in the trash and in tag, search and
    /// compare views, whose items lie elsewhere).
    pub fn items_in_folder(&self) -> bool {
        use PlaceKind as K;
        match self {
            K::Local | K::Archive { .. } | K::Remote(_) | K::BadRemote | K::ThisPc | K::Shares => true,
            K::Trash | K::Tag | K::Search | K::Compare(_) | K::Jobs | K::PaneEntry => false,
        }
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

    /// The name a tag view or a saved search's view shows, read from its path (`::Tag:Red` → `Red`); for a share
    /// list its server (`\\nas` → `nas`).
    pub fn name_in<'a>(&self, path: &'a Path) -> Option<&'a str> {
        match self {
            PlaceKind::Tag => v::tag_name(path),
            PlaceKind::Search => v::search_name(path),
            PlaceKind::Shares => v::server_root(path),
            _ => None,
        }
    }

    /// The job whose result a compare view shows.
    pub fn compare_job(&self) -> Option<u64> {
        match self {
            PlaceKind::Compare(id) => Some(*id),
            _ => None,
        }
    }
}

/// The outermost component of `path` named like an archive that is not a known real folder (the path up to it).
fn archive_of(path: &Path, real: &dyn RealFolders) -> Option<PathBuf> {
    let named =
        |c: Component| c.as_os_str().to_str().is_some_and(|s| crate::archive::ArchiveFormat::browsable(s).is_some());
    if !path.components().any(named) {
        return None;
    }
    let mut prefix = PathBuf::with_capacity(path.as_os_str().len());
    for c in path.components() {
        prefix.push(c);
        if named(c) && !real.is_real_folder(&prefix) {
            return Some(prefix);
        }
    }
    None
}
