//! The recycle bin / trash as a folder: its items, restoring them and deleting them for good, through the `trash`
//! crate (Windows shell Recycle Bin, freedesktop trash with `.trashinfo` files on Linux). Each item carries the
//! path of its content inside the trash (from [`crate::Platform::trash_content`]), so it can be opened, previewed
//! and copied out like any file.

use crate::{TrashEntry, TrashPurged, TrashRestored};
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::io;

/// Every item in the trash, newest first. Blocking: call it from a worker.
pub fn list(content: &dyn Fn(&OsStr) -> std::path::PathBuf) -> io::Result<Vec<TrashEntry>> {
    let mut items = trash::os_limited::list().map_err(|e| io::Error::other(e.to_string()))?;
    items.sort_by_key(|i| std::cmp::Reverse(i.time_deleted));
    Ok(items
        .into_iter()
        .map(|item| {
            let real = content(&item.id);
            let meta = real.symlink_metadata().ok();
            let is_dir = meta.as_ref().is_some_and(std::fs::Metadata::is_dir);
            TrashEntry {
                original: item.original_path(),
                size: meta.filter(|_| !is_dir).map_or(0, |m| m.len()),
                is_dir,
                real,
                deleted: item.time_deleted,
                name: item.name,
                id: item.id,
            }
        })
        .collect())
}

/// Puts the items `ids` back where they were. Fails for items whose original place is taken.
pub fn restore(ids: &[OsString]) -> Result<(), String> {
    let items = matching(Some(ids))?;
    trash::os_limited::restore_all(items).map_err(|e| message(&e))
}

/// Deletes the items `ids` for good one by one (`None`: every item), so the caller can show progress and stop
/// between items (see [`crate::Platform::trash_purge_each`]).
pub fn purge_each(ids: Option<&[OsString]>, each: &mut dyn FnMut(TrashPurged) -> bool) -> Result<(), String> {
    let items = matching(ids)?;
    if !each(TrashPurged::Count(items.len())) {
        return Ok(());
    }
    for item in items {
        let original = item.original_path();
        if !each(TrashPurged::Started(original.clone())) {
            break;
        }
        let what = match trash::os_limited::purge_all([item]) {
            Ok(()) => TrashPurged::Done(original),
            Err(e) => TrashPurged::Failed(original, message(&e)),
        };
        if !each(what) {
            break;
        }
    }
    Ok(())
}

/// Puts the items `ids` back one by one, with one listing of the trash for all of them (see
/// [`crate::Platform::trash_restore_each`]).
pub fn restore_each(ids: &[OsString], each: &mut dyn FnMut(usize, TrashRestored) -> bool) {
    let mut items: HashMap<OsString, trash::TrashItem> = match trash::os_limited::list() {
        Ok(items) => {
            let wanted: HashSet<&OsString> = ids.iter().collect();
            items.into_iter().filter(|i| wanted.contains(&i.id)).map(|i| (i.id.clone(), i)).collect()
        }
        Err(e) => {
            let text = message(&e);
            for i in 0..ids.len() {
                if !each(i, TrashRestored::Failed(std::path::PathBuf::new(), text.clone())) {
                    return;
                }
            }
            return;
        }
    };
    for (i, id) in ids.iter().enumerate() {
        let what = match items.remove(id) {
            None => TrashRestored::NotFound,
            Some(item) => {
                let original = item.original_path();
                if original.symlink_metadata().is_ok() {
                    TrashRestored::Failed(original, filemar_core::i18n::t("common.already_exists").into())
                } else {
                    match trash::os_limited::restore_all([item]) {
                        Ok(()) => TrashRestored::Done(original),
                        Err(e) => TrashRestored::Failed(original, message(&e)),
                    }
                }
            }
        };
        if !each(i, what) {
            return;
        }
    }
}

fn matching(ids: Option<&[OsString]>) -> Result<Vec<trash::TrashItem>, String> {
    let items = trash::os_limited::list().map_err(|e| message(&e))?;
    Ok(match ids {
        Some(ids) => {
            let wanted: HashSet<&OsString> = ids.iter().collect();
            items.into_iter().filter(|i| wanted.contains(&i.id)).collect()
        }
        None => items,
    })
}

fn message(e: &trash::Error) -> String {
    match e {
        trash::Error::Os { description, .. } => description.clone(),
        trash::Error::RestoreCollision { path, .. } => {
            filemar_core::tf!("platform.already_exists_move_away", path.display())
        }
        other => other.to_string(),
    }
}
