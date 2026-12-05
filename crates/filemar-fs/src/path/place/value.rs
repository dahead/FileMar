//! The place a list or tab shows, as one value per kind of place: a folder on this computer, a folder inside an
//! archive file, a folder on a server, or one of the virtual places (This PC, the trash, the jobs view, a server's
//! share list, a tag's items, a saved search's results, a comparison's result). Code asks the place what it allows
//! instead of looking at a text; the text form is written and read only where a place leaves or enters filemar's
//! types.

use super::{ArchiveFormat, ArchivePath, ItemPath, LocalPath, RemotePath, ServerName};
use crate::path::{FileName, PathCase, UncPath};
use crate::search::SavedSearchId;
use crate::tags::TagId;
use crate::transfer::JobId;
use std::ffi::OsStr;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    /// A folder on this computer: also a drive root and a share (`\\server\share`) with its folders.
    Folder(LocalPath),
    /// A folder inside an archive file (`backup.zip/docs`).
    Archive(ArchiveLocation),
    /// A folder on a server (`sftp://user@host/path`).
    Remote(RemotePath),
    /// "This PC": the drives.
    ThisPc,
    /// The recycle bin / trash.
    Trash,
    /// The jobs view: every file operation of the process (a tab without a file list).
    Jobs,
    /// A server's share list (`\\server`).
    Shares(ServerName),
    /// The items carrying a tag.
    Tag(TagId),
    /// A saved search's results, searched again when shown.
    SavedSearch(SavedSearchId),
    /// The result of a comparison of files, kept in memory with its job.
    Compare(JobId),
}

/// A folder inside an archive file: the archive file on this computer, its format, and the folder inside it (the
/// archive's root is [`ArchivePath::root`]). An archive inside an archive is part of `inner` (`a.zip/b.zip/docs`);
/// the archive reader opens it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ArchiveLocation {
    pub file: LocalPath,
    pub format: ArchiveFormat,
    pub inner: ArchivePath,
}

impl Place {
    /// Where a window without tabs starts: the home folder, or This PC on a system without one.
    pub fn home_or_this_pc() -> Place {
        std::env::home_dir().map_or(Place::ThisPc, |home| Place::Folder(LocalPath::from_system(home)))
    }

    /// The subfolder `name` of this place as its folder reader lists it: a folder below a folder, inside an archive
    /// or on a server; a drive of This PC (named by its root path); a share of a share list. `None` for a place
    /// without subfolders and a name that is no plain name.
    pub fn child(&self, name: &OsStr) -> Option<Place> {
        let plain = || name.to_str().and_then(FileName::new);
        match self {
            Place::Folder(path) => Some(Place::Folder(path.join(plain()?.as_str()))),
            Place::Archive(at) => {
                let inner = at.inner.join(plain()?.as_str());
                Some(Place::Archive(ArchiveLocation { inner, ..at.clone() }))
            }
            Place::Remote(at) => Some(Place::Remote(at.join(&plain()?))),
            Place::ThisPc => Some(Place::Folder(LocalPath::from_system(name))),
            Place::Shares(server) => {
                Some(Place::Folder(UncPath::new(server.clone(), plain()?.as_str(), [])?.local_path()))
            }
            Place::Trash | Place::Jobs | Place::Tag(_) | Place::SavedSearch(_) | Place::Compare(_) => None,
        }
    }

    /// No folder of the file system (This PC, the trash, a share list, a tag, search or compare view, the jobs
    /// view): read-only, not watched, no folder sizes.
    pub fn is_virtual(&self) -> bool {
        match self {
            Place::ThisPc
            | Place::Trash
            | Place::Jobs
            | Place::Shares(_)
            | Place::Tag(_)
            | Place::SavedSearch(_)
            | Place::Compare(_) => true,
            Place::Folder(_) | Place::Archive(_) | Place::Remote(_) => false,
        }
    }

    /// On a server: writable, but its items are not on this computer (no tags, media facts, folder sizes, links or
    /// thumbnails; opened through a temporary copy).
    pub fn is_remote(&self) -> bool {
        matches!(self, Place::Remote(_))
    }

    /// The folder can take new items (create, paste, drop, move into): a folder on this computer or a server.
    pub fn takes_items(&self) -> bool {
        matches!(self, Place::Folder(_) | Place::Remote(_))
    }

    /// The items can be renamed (and deleted, cut): those of a folder that takes items, and a saved search's
    /// results (real files).
    pub fn items_renamable(&self) -> bool {
        self.takes_items() || matches!(self, Place::SavedSearch(_))
    }

    /// The items can be deleted, cut and moved: also a compare view's (files with real paths).
    pub fn items_removable(&self) -> bool {
        self.items_renamable() || matches!(self, Place::Compare(_))
    }

    /// The items are files on this computer in this folder, to be read and changed in place (thumbnails, media
    /// facts, folder sizes, links): a local folder's.
    pub fn items_local(&self) -> bool {
        matches!(self, Place::Folder(_))
    }

    /// The folder on this computer that the system can open and watch.
    pub fn local_folder(&self) -> Option<&LocalPath> {
        match self {
            Place::Folder(path) => Some(path),
            _ => None,
        }
    }

    /// The folder a shell can change into for this place: a local folder itself, for a folder inside an archive the
    /// folder the archive lies in; `None` for every other place.
    pub fn shell_folder(&self) -> Option<LocalPath> {
        match self {
            Place::Folder(path) => Some(path.clone()),
            Place::Archive(at) => parent_folder(&at.file).map(LocalPath::parsed),
            _ => None,
        }
    }

    /// Whether this is the same place as `other`: a folder on this computer (and an archive file) compared under
    /// `case`, every other place exactly.
    pub fn same(&self, other: &Place, case: PathCase) -> bool {
        match (self, other) {
            (Place::Folder(a), Place::Folder(b)) => a.same(b, case),
            (Place::Archive(a), Place::Archive(b)) => a.file.same(&b.file, case) && a.inner == b.inner,
            _ => self == other,
        }
    }

    /// Where this place is after the item `from` was renamed or moved to `to`: a folder at or below it, a folder
    /// inside an archive at or below it, or a server folder at or below it; `None` for every other place.
    pub fn rebased(&self, from: &ItemPath, to: &ItemPath, case: PathCase) -> Option<Place> {
        match (self, from, to) {
            (Place::Folder(path), ItemPath::Local(from), ItemPath::Local(to)) => {
                path.rebased(from, to, case).map(Place::Folder)
            }
            (Place::Archive(at), ItemPath::Local(from), ItemPath::Local(to)) => {
                let file = at.file.rebased(from, to, case)?;
                Some(Place::Archive(ArchiveLocation { file, ..at.clone() }))
            }
            (Place::Remote(path), ItemPath::Remote(from), ItemPath::Remote(to)) => {
                path.rebased(from, to).map(Place::Remote)
            }
            _ => None,
        }
    }

    /// The folder "Up" leads to: the parent folder (inside an archive up to its root, then the archive's folder; on
    /// a server up to its root); from a share its server's share list; from a drive root or the file system root
    /// "This PC" (with `drives_in_this_pc`); none from a virtual place.
    pub fn parent(&self, drives_in_this_pc: bool) -> Option<Place> {
        match self {
            Place::Folder(path) => local_parent(path, drives_in_this_pc),
            Place::Archive(at) => match at.inner.parent() {
                Some(inner) => Some(Place::Archive(ArchiveLocation { inner, ..at.clone() })),
                None => parent_folder(&at.file).map(|p| Place::Folder(LocalPath::parsed(p))),
            },
            Place::Remote(at) => at.parent().map(Place::Remote),
            Place::ThisPc
            | Place::Trash
            | Place::Jobs
            | Place::Shares(_)
            | Place::Tag(_)
            | Place::SavedSearch(_)
            | Place::Compare(_) => None,
        }
    }
}

/// The folder `path` lies in, if it names one (a relative name has none).
fn parent_folder(path: &Path) -> Option<std::path::PathBuf> {
    path.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf)
}

/// [`Place::parent`] of a folder on this computer. Its parent is a folder too: an archive above it would have made
/// it a place inside that archive.
fn local_parent(path: &Path, drives_in_this_pc: bool) -> Option<Place> {
    if let Some(parent) = parent_folder(path) {
        return Some(Place::Folder(LocalPath::parsed(parent)));
    }
    // `\\server\share` has no parent in std: its server lists the shares.
    match share_server(path).and_then(ServerName::new) {
        Some(server) => Some(Place::Shares(server)),
        None => drives_in_this_pc.then_some(Place::ThisPc),
    }
}

/// The server of a share root (`\\server\share`).
fn share_server(path: &Path) -> Option<&str> {
    let s = path.to_str()?;
    let rest = s.strip_prefix(r"\\").or_else(|| s.strip_prefix("//"))?;
    let mut parts = rest.trim_end_matches(['\\', '/']).split(['\\', '/']);
    let (server, share) = (parts.next()?, parts.next()?);
    (parts.next().is_none() && !share.is_empty()).then_some(server)
}
