//! macOS' trash: `~/.Trash` for the volume the system started from, `.Trashes/<uid>` on every other one. Its items lie
//! there under their names, and only the Finder knows where the ones it moved came from; for its own, filemar keeps
//! that itself ([`Origins`]). Listing `~/.Trash` needs Full Disk Access.

use super::origins::{Origin, Origins};
use super::{file_url, mounts};
use crate::types::{PurgeScope, TrashEntry, TrashId, TrashPurged, TrashRestored};
use filemar_fs::path::LocalPath;
use filemar_fs::time::Timestamp;
use filemar_fs::transfer::{OpCause, OpError, Trash};
use objc2::rc::autoreleasepool;
use objc2_foundation::{NSFileManager, NSURLAddedToDirectoryDateKey};
use rustix::fs::{CWD, RenameFlags, renameat_with};
use rustix::io::Errno;
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

/// The Finder's own file in every folder it showed.
const FINDER_FILE: &str = ".DS_Store";

/// The trash as the system's file manager object (`NSFileManager`) fills it: unlike asking the Finder it needs no
/// permission to control another program.
pub(super) struct FileManagerTrash;

impl Trash for FileManagerTrash {
    fn trash(&self, paths: &[PathBuf]) -> Vec<OpError> {
        let (mut moved, mut errors) = (Vec::new(), Vec::new());
        for path in paths {
            match move_there(path) {
                Ok(content) => moved.extend(content.and_then(|content| Origin::of(content, path.clone()))),
                Err(e) => errors.push(OpError::new(path.clone(), e)),
            }
        }
        // The items are in the trash all the same; without this they cannot be put back.
        if let Err(e) = Origins::current().add(moved) {
            errors.push(OpError::whole(e));
        }
        errors
    }

    fn restore(&self, originals: &[PathBuf]) -> Vec<OpError> {
        if originals.is_empty() {
            return Vec::new();
        }
        // Of several items from one place the one deleted last, which comes last, wins.
        let known: HashMap<PathBuf, PathBuf> =
            Origins::current().read().into_iter().map(|origin| (origin.original, origin.content)).collect();
        let put_back = |original: &PathBuf| match known.get(original) {
            Some(content) => put_back(content, original).err(),
            None => Some(OpCause::NotFoundInTrash),
        };
        originals.iter().filter_map(|path| Some(OpError::new(path.clone(), put_back(path)?))).collect()
    }
}

/// Moves `path` to its volume's trash and returns where it lies there, if the system says.
fn move_there(path: &Path) -> io::Result<Option<PathBuf>> {
    autoreleasepool(|_| {
        let mut content = None;
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&*file_url::of(path)?, Some(&mut content))
            .map_err(|e| file_url::failure(&e))?;
        Ok(content.and_then(|url| url.to_file_path()))
    })
}

/// Moves the trashed item `content` back to `original`, never over another item.
fn put_back(content: &Path, original: &Path) -> Result<(), OpCause> {
    if let Some(folder) = original.parent() {
        std::fs::create_dir_all(folder)?;
    }
    match renameat_with(CWD, content, CWD, original, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(()),
        Err(Errno::EXIST) => Err(OpCause::OriginalPlaceTaken),
        Err(e) => Err(io::Error::from(e).into()),
    }
}

/// The trash folders of this user: the home folder's, then those of the other volumes.
fn folders() -> Vec<PathBuf> {
    let uid = rustix::process::getuid().as_raw().to_string();
    let volumes = mounts::mounts().into_iter().filter(|m| m.browsable() && !m.is_root() && !m.is_network());
    let home = dirs::home_dir().map(|home| home.join(".Trash"));
    home.into_iter().chain(volumes.map(|m| m.point.join(".Trashes").join(&uid))).collect()
}

/// Every item in the trash, newest first. Fails when the home folder's trash may not be read; other volumes' are
/// left out then.
pub(super) fn list() -> io::Result<Vec<TrashEntry>> {
    let mut origins: HashMap<PathBuf, PathBuf> =
        Origins::current().read().into_iter().map(|origin| (origin.content, origin.original)).collect();
    let mut found = Vec::new();
    for (i, folder) in folders().iter().enumerate() {
        let entries = match std::fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(e) if i == 0 && e.kind() != io::ErrorKind::NotFound => return Err(e),
            Err(_) => continue,
        };
        for item in entries.flatten().filter(|item| item.file_name() != FINDER_FILE) {
            let content = item.path();
            let original = origins.remove(&content);
            found.extend(entry(content, original));
        }
    }
    found.sort_by_key(|entry| std::cmp::Reverse(entry.deleted));
    Ok(found)
}

/// The item at `content` in the trash; `None` when it is gone.
fn entry(content: PathBuf, original: Option<PathBuf>) -> Option<TrashEntry> {
    let meta = content.symlink_metadata().ok()?;
    let name = original.as_deref().unwrap_or(&content).file_name()?.to_owned();
    // SAFETY: a constant of the framework.
    let added = |url: &_| file_url::time(url, unsafe { NSURLAddedToDirectoryDateKey });
    Some(TrashEntry {
        id: TrashId::new(content.clone().into_os_string()),
        name,
        original,
        deleted: autoreleasepool(|_| added(&*file_url::of(&content).ok()?)).and_then(Timestamp::from_unix),
        size: if meta.is_dir() { 0 } else { meta.len() },
        is_dir: meta.is_dir(),
        real: LocalPath::from_system(content),
    })
}

/// Puts the items `ids` back one by one ([`crate::TrashBin::trash_restore_each`]).
pub(super) fn restore_each(ids: &[TrashId], each: &mut dyn FnMut(usize, TrashRestored) -> bool) {
    let origins: HashMap<PathBuf, PathBuf> =
        Origins::current().read().into_iter().map(|origin| (origin.content, origin.original)).collect();
    for (i, id) in ids.iter().enumerate() {
        let content = Path::new(id.as_os_str());
        let what = match origins.get(content) {
            _ if content.symlink_metadata().is_err() => TrashRestored::NotFound,
            None => TrashRestored::Failed(OpError::new(content.to_path_buf(), OpCause::OriginalPlaceUnknown)),
            Some(original) => match put_back(content, original) {
                Ok(()) => TrashRestored::Done(original.clone()),
                Err(cause) => TrashRestored::Failed(OpError::new(original.clone(), cause)),
            },
        };
        if !each(i, what) {
            return;
        }
    }
}

/// Deletes the items `scope` names for good one by one ([`crate::TrashBin::trash_purge_each`]).
pub(super) fn purge_each(scope: &PurgeScope, each: &mut dyn FnMut(TrashPurged) -> bool) -> io::Result<()> {
    let mut items = list()?;
    if let PurgeScope::Items(ids) = scope {
        items.retain(|item| ids.contains(&item.id));
    }
    if !each(TrashPurged::Count(items.len())) {
        return Ok(());
    }
    for item in items {
        let shown = item.original.unwrap_or_else(|| item.real.to_path_buf());
        if !each(TrashPurged::Started(shown.clone())) {
            break;
        }
        let deleted = match item.is_dir {
            true => std::fs::remove_dir_all(&item.real),
            false => std::fs::remove_file(&item.real),
        };
        let what = match deleted {
            Ok(()) => TrashPurged::Done(shown),
            Err(e) => TrashPurged::Failed(OpError::new(shown, e)),
        };
        if !each(what) {
            break;
        }
    }
    Ok(())
}
