//! Brings the root folder of a calendar table up to date with its items as a listing holds them (after the watcher
//! saw a change there), without walking every folder again: the root's files come from the items, subfolders keep
//! their files by name, new subfolders are walked on their own (`scan_new`; one it does not enter is left out, as
//! the walk leaves it) and gone ones take their files with them. The table is built anew from that, so the day
//! counts are right again. Only a table that kept every file can be patched (else its counts hold files it does not
//! know).

use super::scan::KEEP;
use super::table::{Builder, Dates, FlatFile, FolderId, Table};
use filemar_fs::listing::{Attrs, ItemMeta};
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;

/// An item of the root folder as the listing holds it.
pub(crate) struct RootItem<'a> {
    pub(crate) name: &'a OsStr,
    pub(crate) meta: ItemMeta,
}

/// The folders of one table as folders of the table being built; a folder without one is left out, and with it
/// every folder in it.
struct Renumbered(Vec<Option<FolderId>>);

impl Renumbered {
    /// Nothing but `table`'s root, which is `root` in the new table.
    fn new(table: &Table, root: FolderId) -> Renumbered {
        let mut folders = vec![None; table.folder_count()];
        folders[FolderId::ROOT.index()] = Some(root);
        Renumbered(folders)
    }

    fn get(&self, folder: FolderId) -> Option<FolderId> {
        self.0[folder.index()]
    }

    fn set(&mut self, folder: FolderId, new: FolderId) {
        self.0[folder.index()] = Some(new);
    }
}

/// The table of `old` with the root's items replaced by `items`; `scan_new` walks a subfolder that is not in the
/// table yet (name, attributes), `None` where it is not entered.
/// `None` where `old` or a new subfolder's table did not keep every file: the caller walks it all again.
pub(crate) fn patch_root<'a>(
    old: &Table,
    items: impl Iterator<Item = RootItem<'a>>,
    scan_new: &mut dyn FnMut(&OsStr, Attrs) -> Option<Table>,
) -> Option<Table> {
    if !old.complete() {
        return None;
    }
    let mut b = Builder::new(old.root().to_path_buf(), KEEP);
    let mut root_files = Vec::new();
    let mut folders: HashMap<&OsStr, Attrs> = HashMap::new();
    for RootItem { name, meta } in items {
        if meta.kind.is_folder() {
            folders.insert(name, meta.attrs);
        } else {
            root_files.push(FlatFile { name, size: meta.size, dates: Dates::of_meta(&meta) });
        }
    }
    // The old folders that stay (a folder always comes after the one it lies in).
    let mut stays = Renumbered::new(old, FolderId::ROOT);
    let mut known = HashSet::new();
    for folder in old.subfolders() {
        let (parent, name) = (old.folder_parent(folder), old.folder_os_name(folder));
        let new_parent = if parent.is_root() {
            known.insert(name);
            folders.contains_key(name).then_some(FolderId::ROOT)
        } else {
            stays.get(parent)
        };
        if let Some(new_parent) = new_parent {
            stays.set(folder, b.folder(new_parent, name));
        }
    }
    for (file, row) in old.files() {
        if !row.folder().is_root()
            && let Some(folder) = stays.get(row.folder())
        {
            b.file(folder, old.os_name(file), row.size(), row.dates());
        }
    }
    for file in root_files {
        b.file(FolderId::ROOT, file.name, file.size, file.dates);
    }
    for (&name, &attrs) in folders.iter().filter(|(name, _)| !known.contains(*name)) {
        let Some(sub) = scan_new(name, attrs) else { continue };
        if !sub.complete() {
            return None;
        }
        let mut placed = Renumbered::new(&sub, b.folder(FolderId::ROOT, name));
        for folder in sub.subfolders() {
            if let Some(parent) = placed.get(sub.folder_parent(folder)) {
                placed.set(folder, b.folder(parent, sub.folder_os_name(folder)));
            }
        }
        for (file, row) in sub.files() {
            if let Some(folder) = placed.get(row.folder()) {
                b.file(folder, sub.os_name(file), row.size(), row.dates());
            }
        }
    }
    Some(b.finish())
}
