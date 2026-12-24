//! The recycle bin / trash as a folder: its items, restoring them and deleting them for good, through the `trash`
//! crate (Windows shell Recycle Bin, freedesktop trash with `.trashinfo` files on Linux). Each item carries the
//! path of its content inside the trash (from [`crate::TrashBin::trash_content`]), so it can be opened, previewed
//! and copied out like any file.

use super::delete::cause;
use crate::types::{PurgeScope, TrashEntry, TrashId, TrashPurged, TrashRestored};
use filemar_fs::time::Timestamp;
use filemar_fs::transfer::{OpCause, OpError};
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::io;

/// Every item in the trash, newest first. Blocking: call it from a worker.
pub(crate) fn list(content: &dyn Fn(&TrashId) -> std::path::PathBuf) -> io::Result<Vec<TrashEntry>> {
    let mut items = trash::os_limited::list().map_err(|e| io::Error::other(e.to_string()))?;
    items.sort_by_key(|i| std::cmp::Reverse(i.time_deleted));
    Ok(items
        .into_iter()
        .map(|item| {
            let original = item.original_path();
            let id = TrashId::new(item.id);
            // The system's own folder of trashed files.
            let real = filemar_fs::path::LocalPath::from_system(content(&id));
            let meta = real.symlink_metadata().ok();
            let is_dir = meta.as_ref().is_some_and(std::fs::Metadata::is_dir);
            TrashEntry {
                original: Some(original),
                size: meta.filter(|_| !is_dir).map_or(0, |m| m.len()),
                is_dir,
                real,
                deleted: Timestamp::from_unix(item.time_deleted),
                name: item.name,
                id,
            }
        })
        .collect())
}

/// Deletes the items `scope` names for good one by one, so the caller can show progress and stop
/// between items (see [`crate::TrashBin::trash_purge_each`]).
pub(crate) fn purge_each(scope: &PurgeScope, each: &mut dyn FnMut(TrashPurged) -> bool) -> io::Result<()> {
    let items = matching(scope)?;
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
            Err(e) => TrashPurged::Failed(OpError::new(original, cause(&e))),
        };
        if !each(what) {
            break;
        }
    }
    Ok(())
}

/// Puts the items `ids` back one by one, with one listing of the trash for all of them (see
/// [`crate::TrashBin::trash_restore_each`]).
pub(crate) fn restore_each(ids: &[TrashId], each: &mut dyn FnMut(usize, TrashRestored) -> bool) {
    let mut items: HashMap<OsString, trash::TrashItem> = match trash::os_limited::list() {
        Ok(items) => {
            let wanted: HashSet<&OsStr> = ids.iter().map(TrashId::as_os_str).collect();
            items.into_iter().filter(|i| wanted.contains(&i.id.as_os_str())).map(|i| (i.id.clone(), i)).collect()
        }
        Err(e) => {
            let cause = cause(&e);
            for i in 0..ids.len() {
                if !each(i, TrashRestored::Failed(OpError::whole(cause.clone()))) {
                    return;
                }
            }
            return;
        }
    };
    for (i, id) in ids.iter().enumerate() {
        let what = match items.remove(id.as_os_str()) {
            None => TrashRestored::NotFound,
            Some(item) => {
                let original = item.original_path();
                if original.symlink_metadata().is_ok() {
                    TrashRestored::Failed(OpError::new(original, OpCause::AlreadyExists))
                } else {
                    match trash::os_limited::restore_all([item]) {
                        Ok(()) => TrashRestored::Done(original),
                        Err(e) => TrashRestored::Failed(OpError::new(original, cause(&e))),
                    }
                }
            }
        };
        if !each(i, what) {
            return;
        }
    }
}

fn matching(scope: &PurgeScope) -> io::Result<Vec<trash::TrashItem>> {
    let items = trash::os_limited::list().map_err(|e| io::Error::other(cause(&e)))?;
    Ok(match scope {
        PurgeScope::Items(ids) => {
            let wanted: HashSet<&OsStr> = ids.iter().map(TrashId::as_os_str).collect();
            items.into_iter().filter(|i| wanted.contains(&i.id.as_os_str())).collect()
        }
        PurgeScope::All => items,
    })
}
