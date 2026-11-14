//! Entries a plugin changed in a level of its virtual file system (`entries_changed`, API 0.9): lists showing the
//! level take them in place – removed entries (named by their addresses) leave, changed ones (matched by chain
//! and id) are updated (a new label is a new item), added ones join – keeping the selection and the scroll
//! position. Levels a list caches change the same way.

use super::FileList;
use super::level::Level;
use filemar_core::listing::Listing;
use filemar_plugin_host::client::NodeList;
use gpui::{App, Context};
use std::collections::HashMap;

/// The shown entries by id; an id names several only when they lie in different chains.
type ById<'a> = HashMap<&'a str, Vec<usize>>;

/// The entry of `entries` with the id `id` in the chain `chain`.
fn find<'c>(
    by_id: &ById<'_>,
    entries: &NodeList,
    id: &str,
    chain: impl Iterator<Item = &'c str> + Clone,
) -> Option<usize> {
    by_id.get(id)?.iter().copied().find(|&i| entries.chain(i).eq(chain.clone()))
}

/// Hands the changes of the level `path` to every list showing or caching it.
pub fn apply(path: &str, added: &NodeList, changed: &NodeList, removed: &[String], cx: &mut App) {
    let handles: Vec<_> = crate::windows::Windows::get(cx).list.iter().map(|w| w.handle).collect();
    for handle in handles {
        let _ = handle.update(cx, |root, _, cx| {
            for list in root.lists() {
                list.update(cx, |l, cx| l.take_entry_changes(path, added, changed, removed, cx));
            }
        });
    }
}

/// Applies the changes to one level's listing and entries; returns the item indices removed and whether anything
/// changed.
fn change(
    path: &str,
    listing: &mut Listing,
    level: &mut Level,
    added: &NodeList,
    changed: &NodeList,
    removed: &[String],
) -> (Vec<u32>, bool) {
    let entries = &level.entries;
    let mut by_id = ById::new();
    for i in (0..entries.len().min(listing.len())).filter(|&i| !listing.item(i).is_removed()) {
        by_id.entry(entries.id(i)).or_default().push(i);
    }
    // A removed entry is named by its address: the level's path, its chain and its id.
    let removed_item = |address: &String| {
        let mut chain = filemar_core::chain::segment_list(filemar_core::chain::rest(path, address)?);
        let id = chain.pop()?;
        find(&by_id, entries, &id, chain.iter().map(String::as_str))
    };
    let mut gone: Vec<u32> = removed.iter().filter_map(removed_item).map(|i| i as u32).collect();
    let mut updates = Vec::new();
    let mut fresh: Vec<usize> = (0..added.len()).collect();
    for j in 0..changed.len() {
        match find(&by_id, entries, changed.id(j), changed.chain(j)) {
            Some(i) if listing.name(i) == changed.label(j) => updates.push((i, j)),
            Some(i) => {
                // A new label is a new name in the arena: the old item leaves, a new one takes its place.
                gone.push(i as u32);
                fresh.push(added.len() + j);
            }
            None => fresh.push(added.len() + j),
        }
    }
    let any = !gone.is_empty() || !updates.is_empty() || !fresh.is_empty();
    for &i in &gone {
        listing.mark_removed(i as usize);
    }
    for (i, j) in updates {
        listing.set_meta(i, super::loader_vfs::plugin_meta(changed, j));
        level.entries.replace_from(i, changed, j);
    }
    for k in fresh {
        let (list, j) = if k < added.len() { (added, k) } else { (changed, k - added.len()) };
        listing.push_str(list.label(j), super::loader_vfs::plugin_meta(list, j));
        level.entries.push_from(list, j);
    }
    if any {
        let plugin = filemar_core::virtual_folder::vfs_level(std::path::Path::new(path)).map(|l| l.plugin);
        level.sync_types(plugin);
    }
    (gone, any)
}

impl FileList {
    /// Takes the plugin's changes of the level `path` if this list shows or caches it.
    pub(super) fn take_entry_changes(
        &mut self,
        path: &str,
        added: &NodeList,
        changed: &NodeList,
        removed: &[String],
        cx: &mut Context<Self>,
    ) {
        for snapshot in self.cache.iter_mut().filter(|s| s.folder_is(path)) {
            snapshot.take_changes(path, added, changed, removed);
        }
        let searched = self.is_container_searched();
        if self.folder.to_str() != Some(path) || self.loader.is_some() || self.search.is_some() || searched {
            if self.folder.to_str() == Some(path) && (self.loader.is_some() || searched) {
                // A read in progress may or may not contain the changes, and what a search found may no longer
                // match: read once more afterwards.
                self.stale = true;
            }
            return;
        }
        let (gone, any) = change(path, &mut self.listing, &mut self.level, added, changed, removed);
        if !any {
            return;
        }
        self.sel.resize(self.listing.len());
        for &i in &gone {
            self.sel.set(i, false);
        }
        if self.sel.cursor.is_some_and(|c| gone.contains(&c)) {
            self.sel.cursor = None;
        }
        self.removed += gone.len();
        self.order = (0..self.listing.len() as u32).filter(|&i| !self.listing.item(i as usize).is_removed()).collect();
        self.reset_names();
        self.resort();
        // The node an operation answered may have arrived with these changes.
        self.select_answered_node(cx);
        cx.notify();
    }
}

impl super::nav::Snapshot {
    /// Takes changes of the cached level (its order is sorted again when it is shown).
    fn take_changes(&mut self, path: &str, added: &NodeList, changed: &NodeList, removed: &[String]) {
        let (_, any) = change(path, &mut self.listing, &mut self.level, added, changed, removed);
        if any {
            self.order =
                (0..self.listing.len() as u32).filter(|&i| !self.listing.item(i as usize).is_removed()).collect();
            self.sel.resize(self.listing.len());
            self.dirty = true;
        }
    }
}
