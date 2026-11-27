//! The place a list or tab shows (not a favorite: those are [`crate::places`]): its path as text, as it travels
//! through filemar (tabs, history, session, address bar), and its kind, parsed once from that text. Code asks the
//! kind what it may do with the place instead of looking at the text. The text stays exactly as it came (a
//! server's subfolder joined on Windows keeps its `\`), so [`Place::path`] gives back what was parsed.

use crate::remote::{self, RemotePath};
use crate::virtual_folder;
use std::path::{Path, PathBuf};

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

/// The folders named like an archive (`backup.zip/`) that the folder readers found to be real folders. Core does no
/// I/O to find out; the app keeps what its readers learned.
pub trait RealFolders {
    fn is_real_folder(&self, path: &Path) -> bool;
}

/// No folder named like an archive is known to be real: every such name is taken as an archive.
pub struct NoRealFolders;

impl RealFolders for NoRealFolders {
    fn is_real_folder(&self, _path: &Path) -> bool {
        false
    }
}

/// A place: its text and its kind, always in step (the fields are only set together, by [`Place::parse`] or the
/// constructors).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    path: PathBuf,
    kind: PlaceKind,
}

impl Default for Place {
    /// No place yet (an empty path, a list before its first folder).
    fn default() -> Self {
        Place { path: PathBuf::new(), kind: PlaceKind::Local }
    }
}

impl AsRef<Path> for Place {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl Place {
    /// The place `path` names. No I/O; `real` tells real folders named like archives from archives.
    pub fn parse(path: impl Into<PathBuf>, real: &dyn RealFolders) -> Place {
        let path = path.into();
        let kind = kind_of(&path, real);
        Place { path, kind }
    }

    /// The same text parsed again: an archive's kind may have changed since `real` learned more folders.
    pub fn reparse(self, real: &dyn RealFolders) -> Place {
        Place::parse(self.path, real)
    }

    pub fn this_pc() -> Place {
        made(PathBuf::from(virtual_folder::THIS_PC), PlaceKind::ThisPc)
    }

    pub fn trash() -> Place {
        made(PathBuf::from(virtual_folder::TRASH), PlaceKind::Trash)
    }

    pub fn jobs() -> Place {
        made(PathBuf::from(virtual_folder::JOBS), PlaceKind::Jobs)
    }

    /// The items carrying the tag `name` (not empty).
    pub fn tag(name: &str) -> Place {
        made(virtual_folder::tag_path(name), PlaceKind::Tag)
    }

    /// The results of the saved search `name` (not empty).
    pub fn saved_search(name: &str) -> Place {
        made(virtual_folder::search_path(name), PlaceKind::Search)
    }

    /// The result of compare job `id`.
    pub fn compare(id: u64) -> Place {
        made(virtual_folder::compare_path(id), PlaceKind::Compare(id))
    }

    /// A folder on a server.
    pub fn remote(at: RemotePath) -> Place {
        made(at.to_path(), PlaceKind::Remote(at))
    }

    /// The text, exactly as parsed.
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn into_path(self) -> PathBuf {
        self.path
    }

    pub fn kind(&self) -> &PlaceKind {
        &self.kind
    }

    /// No folder of the file system (This PC, the trash, a share list, a tag, search or compare view, the jobs
    /// view, a pane entry): read-only, not watched, no folder sizes.
    pub fn is_virtual(&self) -> bool {
        use PlaceKind as K;
        match self.kind {
            K::ThisPc | K::Trash | K::Shares | K::Tag | K::Search | K::Compare(_) | K::Jobs | K::PaneEntry => true,
            K::Local | K::Archive { .. } | K::Remote(_) | K::BadRemote => false,
        }
    }

    /// On a server (also a server address that does not parse).
    pub fn is_remote(&self) -> bool {
        matches!(self.kind, PlaceKind::Remote(_) | PlaceKind::BadRemote)
    }

    /// The server folder, if this is one.
    pub fn remote_path(&self) -> Option<&RemotePath> {
        match &self.kind {
            PlaceKind::Remote(at) => Some(at),
            _ => None,
        }
    }

    /// Inside an archive file (as far as the names tell).
    pub fn in_archive(&self) -> bool {
        matches!(self.kind, PlaceKind::Archive { .. })
    }

    /// The folder can take new items (create, paste, drop, move into): a folder on this computer or a server.
    pub fn takes_items(&self) -> bool {
        matches!(self.kind, PlaceKind::Local | PlaceKind::Remote(_) | PlaceKind::BadRemote)
    }

    /// The items can be renamed (and deleted, cut): those of a folder that takes items, and a saved search's
    /// results (real files).
    pub fn items_renamable(&self) -> bool {
        self.takes_items() || self.kind == PlaceKind::Search
    }

    /// The items can be deleted, cut and moved: also a compare view's (files with real paths).
    pub fn items_removable(&self) -> bool {
        self.items_renamable() || matches!(self.kind, PlaceKind::Compare(_))
    }

    /// The items are files on this computer in this folder, to be read and changed in place (thumbnails, media
    /// facts, folder sizes, links): a local folder's.
    pub fn items_local(&self) -> bool {
        self.kind == PlaceKind::Local
    }

    /// The items are files on this computer with real paths, possibly from many folders: a local folder's, and
    /// those of a tag, search or compare view.
    pub fn items_real(&self) -> bool {
        matches!(self.kind, PlaceKind::Local | PlaceKind::Tag | PlaceKind::Search | PlaceKind::Compare(_))
    }

    /// The path of each item is the folder joined with its name (not so in the trash and in tag, search and
    /// compare views, whose items lie elsewhere).
    pub fn items_in_folder(&self) -> bool {
        use PlaceKind as K;
        match self.kind {
            K::Local | K::Archive { .. } | K::Remote(_) | K::BadRemote | K::ThisPc | K::Shares => true,
            K::Trash | K::Tag | K::Search | K::Compare(_) | K::Jobs | K::PaneEntry => false,
        }
    }

    /// The folder on this computer (not empty) that the system can open and watch.
    pub fn local_folder(&self) -> Option<&Path> {
        (self.kind == PlaceKind::Local && !self.path.as_os_str().is_empty()).then_some(self.path.as_path())
    }

    /// The folder a shell can change into for this place: a local folder itself, for a folder inside an archive the
    /// folder the archive lies in; `None` for every other place.
    pub fn shell_folder(&self) -> Option<&Path> {
        match &self.kind {
            PlaceKind::Local => Some(&self.path),
            PlaceKind::Archive { archive } => archive.parent(),
            _ => None,
        }
    }

    pub fn is_this_pc(&self) -> bool {
        self.kind == PlaceKind::ThisPc
    }

    pub fn is_trash(&self) -> bool {
        self.kind == PlaceKind::Trash
    }

    pub fn is_jobs(&self) -> bool {
        self.kind == PlaceKind::Jobs
    }

    /// The tag a tag view shows.
    pub fn tag_name(&self) -> Option<&str> {
        (self.kind == PlaceKind::Tag).then(|| virtual_folder::tag_name(&self.path)).flatten()
    }

    /// The saved search a search view shows.
    pub fn search_name(&self) -> Option<&str> {
        (self.kind == PlaceKind::Search).then(|| virtual_folder::search_name(&self.path)).flatten()
    }

    /// The job whose result a compare view shows.
    pub fn compare_job(&self) -> Option<u64> {
        match self.kind {
            PlaceKind::Compare(id) => Some(id),
            _ => None,
        }
    }

    /// The folder "Up" leads to: the parent folder (on a server up to its root); from a share its server's share
    /// list; from a drive root or the file system root "This PC" (with `drives_in_this_pc`); none from a virtual
    /// folder.
    pub fn parent(&self, drives_in_this_pc: bool) -> Option<PathBuf> {
        match &self.kind {
            PlaceKind::Remote(at) => at.parent().map(|p| p.to_path()),
            PlaceKind::BadRemote => None,
            _ if self.is_virtual() => None,
            _ => virtual_folder::local_parent(&self.path, drives_in_this_pc),
        }
    }
}

/// A place made by a constructor: in debug builds, its text must parse back to its kind.
fn made(path: PathBuf, kind: PlaceKind) -> Place {
    debug_assert_eq!(kind_of(&path, &NoRealFolders), kind, "{path:?} does not parse back to its kind");
    Place { path, kind }
}

fn kind_of(path: &Path, real: &dyn RealFolders) -> PlaceKind {
    use virtual_folder as v;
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

/// The outermost component of `path` named like an archive that is not a known real folder (the path up to it).
fn archive_of(path: &Path, real: &dyn RealFolders) -> Option<PathBuf> {
    let named = |c: std::path::Component| {
        c.as_os_str().to_str().is_some_and(|s| crate::archive::ArchiveFormat::browsable(s).is_some())
    };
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
