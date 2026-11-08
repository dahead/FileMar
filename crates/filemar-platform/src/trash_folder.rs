//! The recycle bin / trash as a folder: its items, restoring them and deleting them for good, through the `trash`
//! crate (Windows shell Recycle Bin, freedesktop trash with `.trashinfo` files on Linux). Each item carries the
//! path of its content inside the trash (from [`crate::Platform::trash_content`]), so it can be opened, previewed
//! and copied out like any file.

use crate::TrashEntry;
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

/// Deletes the items `ids` for good; `None` empties the trash.
pub fn purge(ids: Option<&[OsString]>) -> Result<(), String> {
    let items = matching(ids)?;
    if items.is_empty() {
        return Ok(());
    }
    trash::os_limited::purge_all(items).map_err(|e| message(&e))
}

fn matching(ids: Option<&[OsString]>) -> Result<Vec<trash::TrashItem>, String> {
    let items = trash::os_limited::list().map_err(|e| message(&e))?;
    Ok(match ids {
        Some(ids) => items.into_iter().filter(|i| ids.contains(&i.id)).collect(),
        None => items,
    })
}

fn message(e: &trash::Error) -> String {
    match e {
        trash::Error::Os { description, .. } => description.clone(),
        trash::Error::RestoreCollision { path, .. } => {
            filemar_core::tf!("“{}” already exists – move it away first", path.display())
        }
        other => other.to_string(),
    }
}
