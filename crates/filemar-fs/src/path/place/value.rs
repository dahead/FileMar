//! The place a list or tab shows, as one value per kind of place: a folder on this computer, a folder inside an
//! archive file, a folder on a server, or one of the virtual places (This PC, the trash, the jobs view, a server's
//! share list, a tag's items, a saved search's results, a comparison's result). Code asks the place what it allows
//! instead of looking at a text; the text form is written and read only where a place leaves or enters filemar's
//! types.

use super::text_form::{archive_named, archive_of};
use super::{ArchiveFile, ArchivePath, FolderFormat, ItemPath, LocalPath, PlaceRules, RemotePath, ServerName};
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
    SavedSearch(SearchView),
    /// The result of a comparison of files, kept in memory with its job.
    Compare(JobId),
}

/// A saved search as a tab shows it: the search, and for one without a folder of its own (it searches the folder
/// shown where it is opened) the folder shown there. The same search opened in two folders is two places.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SearchView {
    pub id: SavedSearchId,
    /// The folder shown where the search was opened; `None` for a search with a folder of its own, and where no
    /// folder was shown.
    pub shown: Option<LocalPath>,
}

impl SearchView {
    /// The search `id` before it is opened anywhere: nothing shown yet.
    pub fn of(id: SavedSearchId) -> Self {
        SearchView { id, shown: None }
    }
}

/// A folder inside an archive file: the archive file on this computer, its format, and the folder inside it (the
/// archive's root is [`ArchivePath::root`]). An archive inside an archive is part of `inner` (`a.zip/b.zip/docs`);
/// the archive reader opens it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ArchiveLocation {
    pub file: LocalPath,
    pub format: FolderFormat,
    pub inner: ArchivePath,
}

impl ArchiveLocation {
    /// The archive file this folder lies in.
    pub fn archive(&self) -> ArchiveFile {
        ArchiveFile { path: self.file.clone(), format: self.format.into() }
    }

    /// The first archive inside the archive file on the way to `inner` (`b.zip` of `a.zip/b.zip/docs`); `None`
    /// when the way leads through none. An archive is told by its name; `is_folder` tells which items with such a
    /// name are folders in the archive file (`old.zip/` of `a.zip/old.zip/docs`), asked only for those.
    pub fn nested(&self, mut is_folder: impl FnMut(&ArchivePath) -> bool) -> Option<NestedArchive> {
        let archive = |item: &ArchivePath| FolderFormat::from_name(item.name()?).filter(|_| !is_folder(item));
        let (entry, format, inner) = self.inner.split_at(archive)?;
        Some(NestedArchive { entry, format, inner })
    }
}

/// An archive that lies inside an archive file, on the way to a folder in it ([`ArchiveLocation::nested`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NestedArchive {
    /// Where the archive lies in the archive file.
    pub entry: ArchivePath,
    pub format: FolderFormat,
    /// The folder inside it.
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

    /// Where the item `name` that this folder lists lies: what [`Place::child`] says, on this computer also for a name
    /// that is no valid Unicode. `None` for a virtual place.
    pub fn entry(&self, name: &OsStr) -> Option<Place> {
        match self {
            Place::Folder(path) => Some(Place::Folder(path.join(name))),
            Place::Archive(_) | Place::Remote(_) => self.child(name),
            Place::ThisPc
            | Place::Trash
            | Place::Jobs
            | Place::Shares(_)
            | Place::Tag(_)
            | Place::SavedSearch(_)
            | Place::Compare(_) => None,
        }
    }

    /// The folder `rel` names below this place, one subfolder per part ([`Place::child`]); this place for an empty
    /// `rel`. `None` for a part that is no plain name and below a place without subfolders.
    pub fn below(&self, rel: &Path) -> Option<Place> {
        rel.components().try_fold(self.clone(), |place, c| match c {
            std::path::Component::Normal(name) => place.child(name),
            _ => None,
        })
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

    /// The items can be put on the shelf: real files and folders that stay where they are (not the trash's, not the
    /// drives of This PC, not an archive's entries).
    pub fn items_shelvable(&self) -> bool {
        !matches!(self, Place::Trash | Place::ThisPc | Place::Archive(_))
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

    /// What a transfer may do with the items lying here.
    pub fn item_access(&self) -> ItemAccess {
        ItemAccess::removable_if(self.items_removable())
    }

    /// The items are files on this computer at paths of their own: a local folder's, and those of the views over
    /// many folders (a tag's items, a saved search's results, a comparison's files), which can be compared.
    pub fn items_have_real_paths(&self) -> bool {
        match self {
            Place::Folder(_) | Place::Tag(_) | Place::SavedSearch(_) | Place::Compare(_) => true,
            Place::Archive(_) | Place::Remote(_) | Place::ThisPc | Place::Trash | Place::Jobs | Place::Shares(_) => {
                false
            }
        }
    }

    /// The items' tags can be changed: a local folder's, a tag view's and a saved search's (their paths are real).
    pub fn tags_writable(&self) -> bool {
        match self {
            Place::Folder(_) | Place::Tag(_) | Place::SavedSearch(_) => true,
            Place::Archive(_)
            | Place::Remote(_)
            | Place::ThisPc
            | Place::Trash
            | Place::Jobs
            | Place::Shares(_)
            | Place::Compare(_) => false,
        }
    }

    /// The last part of a folder's path: a local folder's name (a drive's root path has none), the folder inside an
    /// archive or the archive file at its root, a server folder's name; `None` for the virtual places.
    pub fn name(&self) -> Option<&OsStr> {
        match self {
            Place::Folder(path) => path.file_name(),
            Place::Archive(at) => at.inner.name().map(OsStr::new).or_else(|| at.file.file_name()),
            Place::Remote(at) => at.path.name().map(OsStr::new),
            Place::ThisPc
            | Place::Trash
            | Place::Jobs
            | Place::Shares(_)
            | Place::Tag(_)
            | Place::SavedSearch(_)
            | Place::Compare(_) => None,
        }
    }

    /// Whether a folder on this computer or inside an archive has a part named like an archive (`backup.zip`): only
    /// the disk tells whether that part is an archive file or a real folder ([`Place::settled`]).
    pub fn named_like_archive(&self) -> bool {
        match self {
            Place::Folder(path) => archive_named(path),
            Place::Archive(_) => true,
            Place::Remote(_)
            | Place::ThisPc
            | Place::Trash
            | Place::Jobs
            | Place::Shares(_)
            | Place::Tag(_)
            | Place::SavedSearch(_)
            | Place::Compare(_) => false,
        }
    }

    /// This place decided again with what `rules` know now of the real folders named like archives: a folder whose
    /// part turned out to be an archive file lies inside that archive, a folder inside an "archive" that turned out
    /// to be a real folder is a folder. Every other place stays as it is.
    pub fn settled(self, rules: &dyn PlaceRules) -> Place {
        let path = match self {
            Place::Folder(path) => path,
            Place::Archive(at) => {
                let mut path = at.file.into_path_buf();
                path.extend(at.inner.parts());
                LocalPath::parsed(path)
            }
            other => return other,
        };
        match archive_of(&path, rules) {
            Some(at) => Place::Archive(at),
            None => Place::Folder(path),
        }
    }

    /// The items are files on this computer in this folder, to be read and changed in place (thumbnails, media
    /// facts, folder sizes, links): a local folder's.
    pub fn items_local(&self) -> bool {
        matches!(self, Place::Folder(_))
    }

    /// The folder as the path of an item a file operation works on: a folder on this computer or on a server (the
    /// places that take items); `None` for every other place.
    pub fn item_path(&self) -> Option<ItemPath> {
        match self {
            Place::Folder(path) => Some(ItemPath::Local(path.clone())),
            Place::Remote(at) => Some(ItemPath::Remote(at.clone())),
            Place::Archive(_)
            | Place::ThisPc
            | Place::Trash
            | Place::Jobs
            | Place::Shares(_)
            | Place::Tag(_)
            | Place::SavedSearch(_)
            | Place::Compare(_) => None,
        }
    }

    /// The folder on this computer that the system can open and watch.
    pub fn local_folder(&self) -> Option<&LocalPath> {
        match self {
            Place::Folder(path) => Some(path),
            _ => None,
        }
    }

    /// The folder a saved search without a folder of its own searches when opened here: the folder on this computer
    /// shown here, or the one the saved search shown here searches (opening another search from its results keeps
    /// the folder).
    pub fn search_base(&self) -> Option<&LocalPath> {
        match self {
            Place::Folder(path) => Some(path),
            Place::SavedSearch(view) => view.shown.as_ref(),
            _ => None,
        }
    }

    /// [`Place::local_folder`], taking the place.
    pub fn into_local_folder(self) -> Option<LocalPath> {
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

    /// Whether a link to this place (a row of the navigation pane) leads to what `other` shows: the same place, or the
    /// same saved search opened in any folder.
    pub fn leads_to(&self, other: &Place, case: PathCase) -> bool {
        match (self, other) {
            (Place::SavedSearch(a), Place::SavedSearch(b)) => a.id == b.id,
            _ => self.same(other, case),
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

impl From<ItemPath> for Place {
    /// The folder at an item's path: on this computer or on a server.
    fn from(path: ItemPath) -> Place {
        match path {
            ItemPath::Local(path) => Place::Folder(path),
            ItemPath::Remote(at) => Place::Remote(at),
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

/// What a transfer may do with the items it takes: move them away, or only read them (an archive's entries, which
/// are extracted and copied).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemAccess {
    Removable,
    ReadOnly,
}

impl ItemAccess {
    /// `Removable` when the items can be taken away from where they lie.
    pub fn removable_if(removable: bool) -> ItemAccess {
        if removable { ItemAccess::Removable } else { ItemAccess::ReadOnly }
    }
}
