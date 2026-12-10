//! What the FSN view shows of its objects that changes without a new scene: which items are cut, the folder colors
//! and the tags. The shown items take them from the list; for the scanned subfolders they are worked out here once
//! per change of their source or of the scan, never per frame: the cut nodes from the clipboard's cut mark, each
//! folder node's color (its own or its nearest colored ancestor's), and the tag sets of the nodes the tag index
//! knows (read on the scan's worker).

use super::NodeTags;

use crate::model::Owner;
use filemar_core::folder_colors::{FolderColors, Rgb};
use filemar_fs::tags::TagSet;
use filemar_fs::tree::{NodeId, Tree};
use filemar_view::view_cx::{ViewMut, ViewRead};
use gpui::App;
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Default)]
pub(super) struct States {
    /// Cut scan nodes, and the cut mark and the scan they were found for.
    cut: HashSet<NodeId>,
    cut_key: Option<SyncedFor>,
    /// The folder color of each scan node (empty without colors), the shown folder's own, and the colors and the
    /// scan they follow.
    colors: Vec<Option<Rgb>>,
    root_color: Option<Rgb>,
    colors_key: Option<SyncedFor>,
    /// The tags of scan nodes (by node) and a counter of their changes; their tag sets (only of tagged nodes) and
    /// the settings and the values those follow.
    tag_values: NodeTags,
    values_version: u64,
    sets: HashMap<NodeId, TagSet>,
    sets_key: Option<SyncedFor>,
}

/// What one of the states was worked out for: the version of its source (the cut mark, the folder colors, the
/// settings) and of what it is applied to (the scan, the tags' values).
#[derive(Clone, Copy, PartialEq, Eq)]
struct SyncedFor {
    source: Option<u64>,
    target: u64,
}

impl States {
    /// Brings the cut nodes, the folder colors and the tag sets of the scan `tree` (version `version`) up to date
    /// (only what changed).
    pub(super) fn sync(&mut self, vcx: &mut ViewMut<'_>, tree: Option<&Tree>, version: u64, cx: &App) {
        let prefs = vcx.host().prefs(cx);
        let s = self;
        let cut = vcx.host().cut_marks(cx);
        let key = SyncedFor { source: cut.map(|c| c.version), target: version };
        if s.cut_key != Some(key) {
            s.cut_key = Some(key);
            s.cut.clear();
            if let (Some(cut), Some(tree)) = (cut, tree)
                && let Some(folder) = tree.find(vcx.core.folder(), cut.folder)
            {
                s.cut.extend(tree.children(folder).filter(|&c| cut.names.contains(tree.name(c))));
            }
        }
        let colors = &prefs.folder_colors;
        let key = SyncedFor { source: Some(colors.version()), target: version };
        if s.colors_key != Some(key) {
            s.colors_key = Some(key);
            s.root_color = colors.inherited(vcx.core.folder());
            s.colors.clear();
            if !colors.is_empty()
                && let Some(tree) = tree
            {
                s.colors = node_colors(tree, vcx.core.folder(), colors, s.root_color);
            }
        }
        let key = SyncedFor { source: None, target: s.values_version };
        if s.sets_key != Some(key) {
            s.sets_key = Some(key);
            let sets = s.tag_values.iter().map(|(n, tags)| (*n, prefs.tags.set_of(tags)));
            s.sets = sets.filter(|(_, set)| !set.is_empty()).collect();
        }
    }

    /// The settings changed: the tag list may be another, so the tag sets are worked out again.
    pub(super) fn settings_changed(&mut self) {
        self.sets_key = None;
    }

    /// The tags of a new scan's nodes arrived with it.
    pub(super) fn set_node_tags(&mut self, tags: NodeTags) {
        let s = self;
        if !(tags.is_empty() && s.tag_values.is_empty()) {
            s.tag_values = tags;
            s.values_version += 1;
        }
    }

    /// Whether the item `owner` stands for is cut.
    pub(super) fn cut(&self, vcx: &ViewRead<'_>, owner: Owner) -> bool {
        match owner {
            Owner::Row(row) => vcx.is_cut(vcx.core.shown().view()[row]),
            Owner::Node(n) => !self.cut.is_empty() && self.cut.contains(&n),
            Owner::Root | Owner::Behind(_) => false,
        }
    }

    /// The tags of the item `owner` stands for.
    pub(super) fn tags(&self, vcx: &ViewRead<'_>, owner: Owner) -> TagSet {
        match owner {
            Owner::Row(row) => vcx.tag_set(vcx.core.shown().view()[row]),
            Owner::Node(n) => self.sets.get(&n).copied().unwrap_or_default(),
            Owner::Root | Owner::Behind(_) => TagSet::EMPTY,
        }
    }

    /// The color the user gave the folder `owner` stands for (or its nearest colored ancestor).
    pub(super) fn folder_color(&self, vcx: &ViewRead<'_>, owner: Owner) -> Option<Rgb> {
        match owner {
            Owner::Root => self.root_color,
            Owner::Row(row) => vcx.folder_color(vcx.core.shown().view()[row]),
            Owner::Node(n) => self.colors.get(n.index()).copied().flatten(),
            Owner::Behind(_) => None,
        }
    }
}

/// The color of every node of `tree` below `root`: a folder's own, else its parent's (`inherited` above the top
/// folders); a parent always comes before its children.
fn node_colors(tree: &Tree, root: &Path, colors: &FolderColors, inherited: Option<Rgb>) -> Vec<Option<Rgb>> {
    let mut out: Vec<Option<Rgb>> = Vec::with_capacity(tree.nodes().len());
    for i in tree.ids() {
        let n = &tree[i];
        let parent = match n.parent {
            None => inherited,
            Some(p) => out[p.index()],
        };
        let own = if n.is_folder() { colors.get(&tree.path(root, i)) } else { None };
        out.push(own.or(parent));
    }
    out
}
