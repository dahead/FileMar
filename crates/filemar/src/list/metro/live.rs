//! Changes under a map that stays: the watcher's changes of the tab's folder are grafted onto the map's tree (core
//! `metro::live`: a new subfolder comes as a folder not read yet, a deleted one goes with everything below it), and a
//! new scan of the same anchor (a refresh, hidden items shown or hidden) replaces the tree read before. Either way the
//! old tree's folders are found again in the new one by their names, so what was unfolded, picked and focused stays,
//! and the next layout glides from the old one: a new station grows out of its line, a gone one shrinks away. Deeper
//! changes are picked up by the next scan.

use super::super::FileList;
use super::super::scape::NodeTags;
use filemar_core::listing::changes::Applied;
use filemar_core::metro::live::{remap, with_changes};
use filemar_core::scape::scan::{NONE, Tree};
use std::ffi::OsStr;
use std::sync::Arc;

impl FileList {
    /// The watcher changed the tab's folder: called after `applied` reached the listing (the removed items are still
    /// in it) and before the view is built anew.
    pub(in crate::list) fn metro_changes(&mut self, applied: &Applied) {
        if !self.is_metro() {
            return;
        }
        let (Some(anchor), Some(tree)) = (self.views.metro.anchor.as_deref(), self.views.metro.tree.clone()) else {
            return;
        };
        let Some(node) = Self::metro_node_of(&tree, anchor, &self.core.folder) else { return };
        let listing = &self.core.listing;
        let folder = |&&i: &&u32| listing.item(i as usize).is_dir();
        let shown = |&&i: &&u32| self.core.show_hidden || !listing.item(i as usize).is_hidden();
        let removed: Vec<&OsStr> =
            applied.removed.iter().filter(folder).map(|&i| listing.os_name(i as usize)).collect();
        let added: Vec<&OsStr> =
            applied.added.iter().filter(folder).filter(shown).map(|&i| listing.os_name(i as usize)).collect();
        if removed.is_empty() && added.is_empty() {
            return;
        }
        let new = Arc::new(with_changes(&tree, node, &removed, &added));
        self.metro_swap_tree(new, None);
    }

    /// Puts `tree` under the map with the tags of its folders (`None`: the old tree's, found again in the new one).
    /// Replacing a tree of the same anchor finds its folders again: the stations, the unfolded, picked and focused
    /// folders and "YOU" of the last layout then name the new tree's nodes (gone ones none).
    pub(super) fn metro_swap_tree(&mut self, tree: Arc<Tree>, tags: Option<NodeTags>) {
        let mt = &mut *self.views.metro;
        mt.trees += 1;
        let Some(old) = mt.tree.replace(tree.clone()) else {
            mt.carried = false;
            self.metro_set_node_tags(tags.unwrap_or_default());
            return;
        };
        let map = remap(&old, &tree);
        let node = |n: u32| map.get(n as usize).copied().unwrap_or(NONE);
        for st in &mut mt.map.stations {
            st.node = node(st.node);
        }
        let keep = |list: &mut Vec<u32>| {
            list.iter_mut().for_each(|n| *n = node(*n));
            list.retain(|&n| n != NONE);
        };
        keep(&mut mt.unfolded);
        keep(&mut mt.picked);
        mt.cursor = mt.cursor.map(node).filter(|&n| n != NONE);
        mt.tip = mt.tip.map(|(r, n)| (r, node(n))).filter(|t| t.1 != NONE);
        if let Some(built) = &mut mt.built {
            built.2 = built.2.map(node).filter(|&n| n != NONE);
        }
        mt.carried = true;
        let tags = tags.unwrap_or_else(|| {
            let old = self.metro_node_tags();
            let mut tags: NodeTags =
                old.iter().filter(|(n, _)| node(*n) != NONE).map(|(n, v)| (node(*n), v.clone())).collect();
            tags.sort_unstable_by_key(|(n, _)| *n);
            tags
        });
        self.metro_set_node_tags(tags);
    }
}
