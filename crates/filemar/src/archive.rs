//! Archives (ZIP, tar, tar.gz/xz/zst) as read-only folders: recognizing paths that lead into an archive (by name, so
//! the UI thread does no I/O, corrected by the real folders with an archive ending the folder readers have seen), and
//! extracting nested archives to a cache folder so one archive level is left.

use crate::remote_files::MaterializeError;
use filemar_core::settings::LearnedFolders as Bound;
use filemar_fs::archive::{self, ArchiveFormat, Existing, FolderFormat};
use filemar_fs::control::Control;
use filemar_fs::path::ArchivePath;
use filemar_fs::path::{ArchiveLocation, ItemLocation, ItemPath, LocalPath, Place};
use filemar_i18n::t;
use std::collections::{HashSet, VecDeque};
use std::ffi::OsStr;
use std::io;
use std::path::{Component, Path, PathBuf};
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

/// An archive that opens as a folder (ZIP, tar, tar.gz/xz/zst).
pub(crate) fn is_archive_name(name: &str) -> bool {
    FolderFormat::from_name(name).is_some()
}

/// An archive filemar can extract (also 7z).
pub(crate) fn is_extractable(name: &str) -> bool {
    ArchiveFormat::from_name(name).is_some()
}

fn archive_named(c: Component) -> bool {
    c.as_os_str().to_str().is_some_and(is_archive_name)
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
        if !archive_named(c) {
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
    if name.to_str().is_some_and(is_archive_name) {
        real_folders().insert(folder.join(name), bound);
    }
}

/// A folder or item inside nested archives (`outer.zip/inner.zip/docs`) with every archive but the innermost
/// extracted to a cache folder, so that only one archive level is left (`<cache>/inner.zip/docs`); one archive level
/// is returned as it is. Blocking (extracts on first use); call it from a worker.
pub(crate) fn resolve_nested(at: &ArchiveLocation) -> Result<ArchiveLocation, MaterializeError> {
    let mut current = at.clone();
    // Each round removes one archive level; the bound only guards against surprises.
    for _ in 0..32 {
        let parts: Vec<&str> = current.inner.parts().collect();
        let Some((k, format)) = parts.iter().enumerate().find_map(|(k, p)| Some((k, FolderFormat::from_name(p)?)))
        else {
            return Ok(current);
        };
        let nested = ArchivePath::normalized(&parts[..=k].join("/"));
        let cache = nested_cache(&current.file, nested.as_str())?;
        let file = cache.join(parts[k]);
        if !file.is_file() {
            let control = Control::new();
            let files = filemar_platform::current().files();
            let result = archive::extract(
                &current.archive(),
                std::slice::from_ref(&nested),
                &cache,
                Existing::Replace,
                &control,
                files.as_ref(),
            )?;
            if let Some(e) = result.errors.into_iter().next() {
                return Err(MaterializeError::Extract(Box::new(e)));
            }
        }
        // Extracted into filemar's own temporary folder.
        let inner = ArchivePath::normalized(&parts[k + 1..].join("/"));
        current = ArchiveLocation { file: LocalPath::from_system(file), format, inner };
    }
    Err(MaterializeError::TooDeep)
}

/// Cache folder of an archive inside `archive`: keyed by the outer archive's path, size and time, so a changed
/// archive gets a fresh copy. It lies in filemar's own temporary folder (closed to other users, removed at exit).
fn nested_cache(archive: &Path, inner: &str) -> io::Result<PathBuf> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    archive.hash(&mut h);
    inner.hash(&mut h);
    if let Ok(meta) = std::fs::metadata(archive) {
        meta.len().hash(&mut h);
        meta.modified().ok().hash(&mut h);
    }
    Ok(filemar_platform::temp::dir()?.join("nested").join(format!("{:016x}", h.finish())))
}
