//! Every node's folder color, and the tree (counted by arrival) and the colors' version they were found for.

use crate::model;
use filemar_core::folder_colors::{FolderColors, Rgb};
use filemar_fs::usage::{UsageId, UsageTree};

#[derive(Default)]
pub(super) struct NodeColors {
    colors: Vec<Option<Rgb>>,
    key: Option<(u64, u64)>,
}

impl NodeColors {
    /// Finds the colors again for `tree` (arrival `tree_key`) where it or the colors changed.
    pub(super) fn sync(&mut self, tree: &UsageTree, tree_key: u64, colors: &FolderColors) {
        let key = (tree_key, colors.version());
        if self.key != Some(key) {
            let below = colors.below(&tree.root);
            let below = below.iter().map(|f| (f.key.as_path(), f.color));
            self.colors = model::folder_colors(tree, colors.inherited(&tree.root), below, colors.case());
            self.key = Some(key);
        }
    }

    /// A new tree: the colors are found again at the next sync.
    pub(super) fn forget(&mut self) {
        self.key = None;
    }

    /// The folder color of `node`.
    pub(super) fn get(&self, node: UsageId) -> Option<Rgb> {
        self.colors.get(node.index()).copied().flatten()
    }
}
