//! Archives (ZIP, tar, tar.gz/xz/zst) as read-only folders: recognizing paths that lead into an archive (by name, so
//! the UI thread does no I/O, corrected by the real folders with an archive ending the folder readers have seen), and
//! extracting nested archives to a cache folder so one archive level is left.

use crate::remote_files::MaterializeError;
use filemar_core::settings::LearnedFolders as Bound;
use filemar_fs::archive::{self, ArchiveFile, Existing, FolderFormat};
use filemar_fs::control::Control;
use filemar_fs::path::{ArchiveLocation, ArchivePath, ItemLocation, ItemPath, LocalPath, Place};
use filemar_fs::stamp::FileStamp;
use filemar_i18n::t;
use std::collections::{HashSet, VecDeque};
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

/// Real folders whose name has an archive ending (`backup.zip/`), as the folder readers found them. A static, not a
/// GPUI global: the folder readers record them on their worker threads. Bounded by the setting
/// `list.max_learned_folders`, which each read hands in ([`learn`], [`note_folder`]); the ones learned longest ago
/// go first, and a forgotten folder is checked again on the next visit.
static REAL_FOLDERS: LazyLock<Mutex<Learned>> = LazyLock::new(Default::default);

/// A set that remembers the order its paths came in.
#[derive(Default)]
struct Learned {
    set: HashSet<PathBuf>,
    order: VecDeque<PathBuf>,
}

impl Learned {
    fn contains(&self, path: &Path) -> bool {
        self.set.contains(path)
    }

    /// Adds `path`; beyond `bound` the oldest paths are forgotten.
    fn insert(&mut self, path: PathBuf, bound: Bound) {
        if self.set.contains(&path) {
            return;
        }
        self.set.insert(path.clone());
        self.order.push_back(path);
        while self.order.len() > bound.get() {
            if let Some(old) = self.order.pop_front() {
                self.set.remove(&old);
            }
        }
    }

    fn remove(&mut self, path: &Path) {
        // Seldom (a name that turned out to be an archive file after all): the walk of the order is fine.
        if self.set.remove(path) {
            self.order.retain(|p| p != path);
        }
    }
}

fn real_folders() -> std::sync::MutexGuard<'static, Learned> {
    REAL_FOLDERS.lock().unwrap_or_else(|e| e.into_inner())
}

/// A name ending like an archive that opens as a folder (ZIP, tar, tar.gz/xz/zst).
fn archive_named(name: &OsStr) -> bool {
    name.to_str().and_then(FolderFormat::from_name).is_some()
}

/// The system's rules for places with the folders named like archives that the folder readers found to be real
/// ([`learn`], [`note_folder`]), for telling archives from folders when a path's kind is parsed.
pub(crate) struct LearnedFolders;

impl filemar_fs::path::PlaceRules for LearnedFolders {
    fn is_real_folder(&self, path: &Path) -> bool {
        real_folders().contains(path)
    }

    fn slash_share_lists(&self) -> bool {
        filemar_platform::place_rules().slash_share_lists
    }
}

/// `place` with archives told from real folders by what the folder readers learned so far ([`Place::settled`]):
/// how an item of a folder becomes the place it opens as, and how a read corrects the place it was asked for. No
/// I/O.
pub(crate) fn settle(place: Place) -> Place {
    place.settled(&LearnedFolders)
}

/// The place the item at `item` of kind `kind` opens as when it is entered: a folder, or an archive file that opens as
/// one (not on a server: a file there); `None` for any other file. No I/O.
pub(crate) fn opens_as(item: Place, kind: filemar_fs::listing::ItemKind) -> Option<Place> {
    // A file inside an archive would otherwise read as a folder of that archive.
    if !kind.is_folder() && !item.name().is_some_and(archive_named) {
        return None;
    }
    let place = settle(item);
    (kind.is_folder() || matches!(place, Place::Archive(_))).then_some(place)
}

/// `path` as a path on this computer the system can open: a local folder or an item in one (also an archive file
/// itself); `None` for a virtual place, a server path or a path inside an archive. No I/O.
pub(crate) fn local_path(path: &Path) -> Option<LocalPath> {
    LocalPath::of(path, &LearnedFolders)
}

/// `path` as an item's path on this computer or on a server; `None` for a virtual place, a path inside an archive
/// or a server address that does not parse. No I/O.
pub(crate) fn item_path(path: &Path) -> Option<ItemPath> {
    ItemPath::of(path, &LearnedFolders)
}

/// Where the item at `path` lies: on this computer, on a server or inside an archive; `None` for a virtual place or a
/// text that names no item. No I/O.
pub(crate) fn item_location(path: &Path) -> Option<ItemLocation> {
    ItemLocation::of(path, &LearnedFolders)
}

/// Where `items` lie (an item's path, kept as text by its [`Item`]), each read as [`item_location`] does; an item
/// whose path names none is left out.
pub(crate) fn item_locations(items: &[filemar_fs::path::Item]) -> Vec<ItemLocation> {
    items.iter().filter_map(|item| item_location(&item.path)).collect()
}

/// The favorite an item at `path` of kind `kind` makes: a folder (or a link to one) by its place, a file by its path;
/// `None` when `path` names neither (an item inside an archive is no favorite). No I/O.
pub(crate) fn favorite_target(
    path: &Path,
    kind: filemar_fs::listing::ItemKind,
) -> Option<filemar_core::navigation::FavoriteTarget> {
    use filemar_core::navigation::FavoriteTarget;
    match kind.is_folder() {
        true => place_of(path).map(FavoriteTarget::Folder),
        false => item_path(path).map(FavoriteTarget::File),
    }
}

/// An item that is not on this computer where something needs it there (a program to start in it, a link to make):
/// worded when shown, in the shown language rather than the system's English text for "invalid input".
#[derive(Debug)]
pub(crate) struct NotOnThisComputer;

impl std::fmt::Display for NotOnThisComputer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(t("common.not_on_this_computer"))
    }
}

impl std::error::Error for NotOnThisComputer {}

impl From<NotOnThisComputer> for io::Error {
    fn from(e: NotOnThisComputer) -> Self {
        io::Error::new(io::ErrorKind::InvalidInput, e)
    }
}

/// [`local_path`], or the error [`NotOnThisComputer`] (carried by an `io::Error`, so it passes through the system
/// calls that follow).
pub(crate) fn require_local(path: &Path) -> io::Result<LocalPath> {
    local_path(path).ok_or_else(|| NotOnThisComputer.into())
}

/// The place `path` names (an item's or a row's path, not kept), archives told from real folders by what the folder
/// readers learned; `None` for a text that names no place. No I/O.
pub(crate) fn place_of(path: &Path) -> Option<Place> {
    Place::from_path(path, &LearnedFolders).ok()
}

/// The folder on this computer a terminal or the system's file manager opens for `place` ([`Place::shell_folder`]:
/// for a folder inside an archive the archive's folder), or the error [`require_local`] gives where there is none.
pub(crate) fn require_local_folder(place: Option<&Place>) -> io::Result<LocalPath> {
    let local = place.and_then(Place::shell_folder);
    local.ok_or_else(|| NotOnThisComputer.into())
}

/// Checks the parts of `place`'s path with an archive ending on disk (a folder on this computer or inside an
/// archive; other places have none): real folders are remembered, an archive file ends the check (and is forgotten as
/// a folder); at most `bound` folders are remembered. Blocking; the folder loader calls it on its worker.
pub(crate) fn learn(place: &Place, bound: Bound) {
    let path = match place {
        Place::Folder(_) | Place::Archive(_) => place.to_path(),
        Place::Remote(_)
        | Place::ThisPc
        | Place::Trash
        | Place::Jobs
        | Place::Shares(_)
        | Place::Tag(_)
        | Place::SavedSearch(_)
        | Place::Compare(_) => return,
    };
    let mut prefix = PathBuf::with_capacity(path.as_os_str().len());
    for c in path.components() {
        prefix.push(c);
        if !archive_named(c.as_os_str()) {
            continue;
        }
        let is_dir = std::fs::metadata(&prefix).is_ok_and(|m| m.is_dir());
        if is_dir {
            real_folders().insert(prefix.clone(), bound);
        } else {
            real_folders().remove(&prefix);
            return;
        }
    }
}

/// A folder reader listed the folder `name` in `folder`: if it has an archive ending, it is a real folder (at most
/// `bound` are remembered).
pub(crate) fn note_folder(folder: &Path, name: &OsStr, bound: Bound) {
    if archive_named(name) {
        real_folders().insert(folder.join(name), bound);
    }
}

/// A folder inside nested archives (`outer.zip/inner.zip/docs`) with every archive but the innermost
/// extracted to a cache folder, so that only one archive level is left (`<cache>/inner.zip/docs`); one archive level
/// is returned as it is. A folder that only has an archive's name (`outer.zip/old.zip/docs`) is a folder. Blocking (extracts on first use); call it from a worker.
pub(crate) fn resolve_nested(at: &ArchiveLocation) -> Result<ArchiveLocation, MaterializeError> {
    let mut current = at.clone();
    // Each round removes one archive level; the bound only guards against surprises.
    for _ in 0..32 {
        let archive = current.archive();
        // A folder with an archive's name is no archive; the index is read only when a name asks for it.
        let mut index = None;
        let is_folder = |item: &ArchivePath| {
            let index = index.get_or_insert_with(|| {
                archive::open_cached(archive.path.as_path(), current.format, &Control::new()).ok()
            });
            index.as_ref().is_some_and(|index| index.is_folder(item))
        };
        let Some(nested) = current.nested(is_folder) else { return Ok(current) };
        let cache = nested_cache(&archive, &nested.entry)?;
        // The entry has a name: an archive's name made it nested.
        let file = cache.join(nested.entry.name().unwrap_or_default());
        if !file.is_file() {
            let control = Control::new();
            let files = filemar_platform::current().files();
            let entries = std::slice::from_ref(&nested.entry);
            let result = archive::extract(&archive, entries, &cache, Existing::Replace, &control, files.as_ref())?;
            if let Some(e) = result.errors.into_iter().next() {
                return Err(MaterializeError::Extract(Box::new(e)));
            }
        }
        // Extracted into filemar's own temporary folder.
        current = ArchiveLocation { file: LocalPath::from_system(file), format: nested.format, inner: nested.inner };
    }
    Err(MaterializeError::TooDeep)
}

/// An item inside nested archives (`outer.zip/inner.zip/docs/a.txt`) in the innermost archive it lies in, the
/// archives on the way to its folder extracted ([`resolve_nested`]). An archive inside an archive
/// (`outer.zip/inner.zip`) is the archive file itself, in the archive around it – not the folder it opens as.
/// Blocking (extracts on first use); call it from a worker.
pub(crate) fn resolve_nested_item(at: &ArchiveLocation) -> Result<ArchiveLocation, MaterializeError> {
    let (Some(folder), Some(name)) = (at.inner.parent(), at.inner.name()) else { return resolve_nested(at) };
    let folder = resolve_nested(&ArchiveLocation { inner: folder, ..at.clone() })?;
    Ok(ArchiveLocation { inner: folder.inner.join(name), ..folder })
}

/// Cache folder of the archive at `entry` inside `archive`: keyed by the outer archive's path and stamp, so a changed
/// archive gets a fresh copy. It lies in filemar's own temporary folder (closed to other users, removed at exit).
fn nested_cache(archive: &ArchiveFile, entry: &ArchivePath) -> io::Result<PathBuf> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (&archive.path, entry, FileStamp::read(archive.path.as_path()).ok()).hash(&mut h);
    filemar_platform::temp::TempCache::NestedArchive.folder(h.finish())
}
