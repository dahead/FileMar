//! What the FSN view shows of its objects that changes without a new scene: which items are cut, the folder colors
//! and the tags. The shown items take them from the list; for the scanned subfolders they are worked out here once
//! per change of their source or of the scan, never per frame: the cut nodes from the clipboard's cut mark, each
//! folder node's color (its own or its nearest colored ancestor's), and the tag masks of the nodes the tag index
//! knows (read on the scan's worker).

use super::super::FileList;
use super::NodeTags;
use crate::ops::clip::CutMark;
use crate::shared::Shared;
use filemar_core::folder_colors::{FolderColors, Rgb};
use filemar_core::scape::scan::{NONE, Tree};
use filemar_core::scape::scene::Owner;
use filemar_core::tags::{self, TagMask};
use gpui::Context;
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Default)]
pub(super) struct States {
    /// Cut scan nodes, and the (cut version, scan version) they were found for.
    cut: HashSet<u32>,
    cut_key: Option<(u64, u64)>,
    /// The folder color of each scan node (empty without colors), the shown folder's own, and the (colors version,
    /// scan version) they follow.
    colors: Vec<Option<Rgb>>,
    root_color: Option<Rgb>,
    colors_key: Option<(u64, u64)>,
    /// Stored tag values of scan nodes (by node) and a counter of their changes; their tag masks (only nonzero
    /// ones) and the (settings version, values version) those follow.
    tag_values: NodeTags,
    values_version: u64,
    masks: HashMap<u32, TagMask>,
    masks_key: Option<(u64, u64)>,
}

impl FileList {
    /// Brings the cut nodes, the folder colors and the tag masks up to date (only what changed).
    pub(super) fn scape_sync_states(&mut self, cx: &Context<Self>) {
        let (shared, version) = (Shared::get(cx), self.views.scape.tree_version);
        let scape = &mut *self.views.scape;
        let s = &mut scape.states;
        let cut = cx.try_global::<CutMark>();
        let key = (cut.map_or(0, |c| c.version), version);
        if s.cut_key != Some(key) {
            s.cut_key = Some(key);
            s.cut.clear();
            if let (Some(cut), Some(tree)) = (cut, scape.tree.as_deref())
                && let Some(folder) = tree.find(&self.core.folder, &cut.folder)
            {
                s.cut.extend(tree.children(folder).filter(|&c| cut.names.contains(tree.name(c))));
            }
        }
        let colors = &shared.settings.folder_colors;
        let key = (colors.version(), version);
        if s.colors_key != Some(key) {
            s.colors_key = Some(key);
            s.root_color = colors.inherited(&self.core.folder);
            s.colors.clear();
            if !colors.is_empty()
                && let Some(tree) = scape.tree.as_deref()
            {
                s.colors = node_colors(tree, &self.core.folder, colors, s.root_color);
            }
        }
        let key = (shared.settings_version, s.values_version);
        if s.masks_key != Some(key) {
            s.masks_key = Some(key);
            let list = shared.settings.tags.as_deref().unwrap_or_default();
            let masks = s.tag_values.iter().map(|(n, value)| (*n, tags::mask(list, value)));
            s.masks = masks.filter(|(_, mask)| *mask != 0).collect();
        }
    }

    /// The tags of a new scan's nodes arrived with it.
    pub(super) fn scape_set_node_tags(&mut self, tags: NodeTags) {
        let s = &mut self.views.scape.states;
        if !(tags.is_empty() && s.tag_values.is_empty()) {
            s.tag_values = tags;
            s.values_version += 1;
        }
    }

    /// Whether the item `owner` stands for is cut.
    pub(super) fn scape_cut(&self, owner: Owner) -> bool {
        match owner {
            Owner::Row(row) => !self.cut.items.is_empty() && self.cut.items.contains(&self.core.view[row as usize]),
            Owner::Node(n) => !self.views.scape.states.cut.is_empty() && self.views.scape.states.cut.contains(&n),
            Owner::Root | Owner::Behind(_) => false,
        }
    }

    /// The tags of the item `owner` stands for, as bits by tag list position.
    pub(super) fn scape_tags(&self, owner: Owner) -> TagMask {
        match owner {
            Owner::Row(row) => self.tag_mask(self.core.view[row as usize]),
            Owner::Node(_) if self.views.scape.states.masks.is_empty() => 0,
            Owner::Node(n) => self.views.scape.states.masks.get(&n).copied().unwrap_or(0),
            Owner::Root | Owner::Behind(_) => 0,
        }
    }

    /// The color the user gave the folder `owner` stands for (or its nearest colored ancestor).
    pub(super) fn scape_folder_color(&self, owner: Owner) -> Option<Rgb> {
        match owner {
            Owner::Root => self.views.scape.states.root_color,
            Owner::Row(row) => self.folder_color(self.core.view[row as usize]),
            Owner::Node(n) => self.views.scape.states.colors.get(n as usize).copied().flatten(),
            Owner::Behind(_) => None,
        }
    }
}

/// The color of every node of `tree` below `root`: a folder's own, else its parent's (`inherited` above the top
/// folders); a parent always comes before its children.
fn node_colors(tree: &Tree, root: &Path, colors: &FolderColors, inherited: Option<Rgb>) -> Vec<Option<Rgb>> {
    let mut out: Vec<Option<Rgb>> = Vec::with_capacity(tree.nodes.len());
    for (i, n) in tree.nodes.iter().enumerate() {
        let parent = if n.parent == NONE { inherited } else { out[n.parent as usize] };
        let own = if n.is_folder() { colors.get(&tree.path(root, i as u32)) } else { None };
        out.push(own.or(parent));
    }
    out
}
