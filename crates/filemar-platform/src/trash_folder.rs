//! The recycle bin / trash as a folder: its items, restoring them and deleting them for good, through the `trash`
//! crate (Windows shell Recycle Bin, freedesktop trash with `.trashinfo` files on Linux). Each item carries the
//! path of its content inside the trash (from [`crate::Platform::trash_content`]), so it can be opened, previewed
//! and copied out like any file.

use crate::{TrashEntry, TrashRestored};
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

/// Deletes the items `ids` for good; `None` empties the trash.
pub fn purge(ids: Option<&[OsString]>) -> Result<(), String> {
    let items = matching(ids)?;
    if items.is_empty() {
        return Ok(());
    }
    trash::os_limited::purge_all(items).map_err(|e| message(&e))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trash::SystemTrash;
    use filemar_core::file_ops::Trash;
    use std::path::PathBuf;

    /// Restores items by id with one listing: each id is reported in order, and the caller can stop.
    #[test]
    fn restore_each_reports_every_id_and_stops_when_asked() {
        let dir = tempfile::tempdir().unwrap();
        // The trash records long paths; the temporary folder may be named with a short one (Windows 8.3).
        let probe = crate::trash::canonical(&dir.path().join("x"));
        let base = probe.parent().unwrap();
        let files: Vec<PathBuf> =
            (0..3).map(|i| base.join(format!("filemar-restore-each-{}-{i}", std::process::id()))).collect();
        for f in &files {
            std::fs::write(f, "x").unwrap();
        }
        let failed = SystemTrash::new(crate::current().path_case()).trash(&files);
        if !failed.is_empty() {
            eprintln!("trash not available here: {failed:?}");
            return;
        }
        let items = list(&|id| PathBuf::from(id)).unwrap();
        let id_of = |f: &PathBuf| items.iter().find(|i| &i.original == f).map(|i| i.id.clone()).unwrap();
        std::fs::write(&files[1], "in the way").unwrap();
        let ids = [OsString::from("no such item"), id_of(&files[0]), id_of(&files[1]), id_of(&files[2])];
        let mut seen = Vec::new();
        restore_each(&ids, &mut |i, what| {
            seen.push((i, what));
            i < 2
        });
        let taken = filemar_core::i18n::t("common.already_exists").to_owned();
        let expected = vec![
            (0, TrashRestored::NotFound),
            (1, TrashRestored::Done(files[0].clone())),
            (2, TrashRestored::Failed(files[1].clone(), taken)),
        ];
        assert_eq!(seen, expected);
        assert_eq!(std::fs::read_to_string(&files[0]).unwrap(), "x");
        assert!(!files[2].exists(), "stopped before the last one");
        purge(Some(&ids[2..])).unwrap();
    }
}
