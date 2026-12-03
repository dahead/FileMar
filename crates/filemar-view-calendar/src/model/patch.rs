//! Brings the root folder of a calendar table up to date with its items as a listing holds them (after the watcher
//! saw a change there), without walking every folder again: the root's files come from the items, subfolders keep
//! their files by name, new subfolders are walked on their own (`scan_new`; one it does not enter is left out, as
//! the walk leaves it) and gone ones take their files with them. The table is built anew from that, so the day
//! counts are right again. Only a table that kept every file can be patched (else its counts hold files it does not
//! know).

use super::scan::KEEP;
use super::table::{Builder, Dates, Table};
use filemar_fs::listing::ATTR_DIRECTORY;
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;

/// A folder that is left out.
const GONE: u32 = u32::MAX;

/// The table of `old` with the root's items replaced by `items` (`(name, bytes, attributes, dates)` each);
/// `scan_new` walks a subfolder that is not in the table yet (name, attributes), `None` where it is not entered.
/// `None` where `old` or a new subfolder's table did not keep every file: the caller walks it all again.
pub(crate) fn patch_root<'a>(
    old: &Table,
    items: impl Iterator<Item = (&'a OsStr, u64, u32, Dates)>,
    scan_new: &mut dyn FnMut(&OsStr, u32) -> Option<Table>,
) -> Option<Table> {
    if !old.complete() {
        return None;
    }
    let mut b = Builder::new(old.root().to_path_buf(), KEEP);
    let mut root_files = Vec::new();
    let mut folders: HashMap<&OsStr, u32> = HashMap::new();
    for (name, size, attrs, dates) in items {
        if attrs & ATTR_DIRECTORY != 0 {
            folders.insert(name, attrs);
        } else {
            root_files.push((name, size, dates));
        }
    }
    // The old folders that stay, under their new numbers (a parent always comes before its children).
    let mut map = vec![GONE; old.folder_count()];
    map[0] = 0;
    let mut known = HashSet::new();
    for i in 1..old.folder_count() {
        let (parent, name) = (old.folder_parent(i as u32), old.folder_os_name(i as u32));
        let stays = if parent == 0 { folders.contains_key(name) } else { map[parent as usize] != GONE };
        if parent == 0 {
            known.insert(name);
        }
        if stays {
            map[i] = b.folder(map[parent as usize], name);
        }
    }
    for (f, row) in old.files().iter().enumerate() {
        let folder = map[row.folder() as usize];
        if row.folder() != 0 && folder != GONE {
            b.file(folder, old.os_name(f as u32), row.size(), row.dates());
        }
    }
    for (name, size, dates) in root_files {
        b.file(0, name, size, dates);
    }
    for (&name, &attrs) in folders.iter().filter(|(name, _)| !known.contains(*name)) {
        let Some(sub) = scan_new(name, attrs) else { continue };
        if !sub.complete() {
            return None;
        }
        let mut sub_map = vec![0; sub.folder_count()];
        sub_map[0] = b.folder(0, name);
        for i in 1..sub.folder_count() {
            sub_map[i] = b.folder(sub_map[sub.folder_parent(i as u32) as usize], sub.folder_os_name(i as u32));
        }
        for (f, row) in sub.files().iter().enumerate() {
            b.file(sub_map[row.folder() as usize], sub.os_name(f as u32), row.size(), row.dates());
        }
    }
    Some(b.finish())
}
