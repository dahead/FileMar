//! Changes under a map that stays: the watcher's changes of the tab's folder are grafted onto the map's tree (core
//! `metro::live`: a new subfolder comes as a folder not read yet, a deleted one goes with everything below it), and a
//! new scan of the same anchor (a refresh, hidden items shown or hidden) replaces the tree read before. Either way the
//! old tree's folders are found again in the new one by their names, so what was unfolded, picked and focused stays,
//! and the next layout glides from the old one: a new station grows out of its line, a gone one shrinks away. Deeper
//! changes are picked up by the next scan.

use super::super::scape::NodeTags;
use super::Metro;
use crate::list::view_cx::ViewMut;
use filemar_core::settings::ViewMode;
use filemar_fs::listing::Applied;
use filemar_fs::listing::ItemIx;
use filemar_scenes::metro::{remap, with_changes};
use filemar_scenes::scape::{NONE, Tree};
use std::ffi::OsStr;
use std::sync::Arc;

impl Metro {
    /// The watcher changed the tab's folder: called after `applied` reached the listing (the removed items are still
    /// in it) and before the view is built anew.
    pub(in crate::list) fn changes(&mut self, vcx: &mut ViewMut<'_>, applied: &Applied) {
        if vcx.core.mode() != ViewMode::Metro {
            return;
        }
        let (Some(anchor), Some(tree)) = (self.slot.root(), self.slot.model().cloned()) else {
            return;
        };
        let Some(node) = Self::node_of(&tree, anchor, vcx.core.folder()) else { return };
        let listing = vcx.core.listing();
        let folder = |&&i: &&ItemIx| listing[i].is_dir();
        let shown = |&&i: &&ItemIx| vcx.core.shown().show_hidden() || !listing[i].is_hidden();
        let removed: Vec<&OsStr> = applied.removed.iter().filter(folder).map(|&i| listing.os_name(i)).collect();
        let added: Vec<&OsStr> =
            applied.added.iter().filter(folder).filter(shown).map(|&i| listing.os_name(i)).collect();
        if removed.is_empty() && added.is_empty() {
            return;
        }
        let new = Arc::new(with_changes(&tree, node, &removed, &added));
        self.swap_tree(new, None);
    }

    /// Puts `tree` under the map with the tags of its folders (`None`: the old tree's, found again in the new one).
    /// Replacing a tree of the same anchor finds its folders again: the stations, the unfolded, picked and focused
    /// folders and "YOU" of the last layout then name the new tree's nodes (gone ones none).
    pub(super) fn swap_tree(&mut self, tree: Arc<Tree>, tags: Option<NodeTags>) {
        let old = self.slot.model().cloned();
        self.slot.put_model(tree.clone());
        let Some(old) = old else {
            self.travel.set_carried(false);
            self.set_node_tags(tags.unwrap_or_default());
            return;
        };
        let map = remap(&old, &tree);
        let node = |n: u32| map.get(n as usize).copied().unwrap_or(NONE);
        self.plan.remap(node);
        self.stations.remap_picked(node);
        self.picks.set_cursor(self.picks.cursor().map(node).filter(|&n| n != NONE));
        let tip = self.hover.tip().map(|(r, n)| (r, node(n))).filter(|t| t.1 != NONE);
        self.hover.set(self.hover.hovered(), tip);
        self.travel.set_carried(true);
        let tags = tags.unwrap_or_else(|| {
            let old = self.node_tags();
            let mut tags: NodeTags =
                old.iter().filter(|(n, _)| node(*n) != NONE).map(|(n, v)| (node(*n), v.clone())).collect();
            tags.sort_unstable_by_key(|(n, _)| *n);
            tags
        });
        self.set_node_tags(tags);
    }
}
