//! Items found by the subfolder scan in the landscape: a click picks one (Ctrl or Shift adds or removes), apart
//! from the list's own selection, which a pick replaces ([`Picked`]). Open, Open in new tab, Open file location, Copy
//! path and Copy name work on the picked items from their context menu, the menu bar, the palette and the shortcuts.
//! A drag of files onto any platform, a scanned subfolder's too, drops them into its folder (onto a file: into the
//! folder it stands in), and that platform rises while the drag hovers over it. The hinterland's platforms take
//! drops too.

use super::Sight;
use crate::model::{Owner, Scene};
use filemar_fs::listing::ItemKind;
use filemar_fs::listing::Row;
use filemar_fs::path::Item;
use filemar_fs::path::ItemPath;
use filemar_fs::path::Place;
use filemar_fs::tree::{NodeId, Tree};
use filemar_view::view_cx::{ViewMut, ViewRead};

/// The picked scanned items (scan nodes), in the order they were picked.
#[derive(Default)]
pub(super) struct Picked {
    nodes: Vec<NodeId>,
}

impl Picked {
    pub(super) fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub(super) fn contains(&self, node: &NodeId) -> bool {
        self.nodes.contains(node)
    }

    /// The last picked node.
    pub(super) fn last(&self) -> Option<NodeId> {
        self.nodes.last().copied()
    }

    pub(super) fn clear(&mut self) {
        self.nodes.clear();
    }

    /// The picked items of `tree` (below the shown folder).
    pub(super) fn items(&self, vcx: &ViewRead<'_>, tree: Option<&Tree>) -> Vec<Item> {
        let Some(tree) = tree else { return Vec::new() };
        let kind = |n: NodeId| if tree[n].is_folder() { ItemKind::Folder } else { ItemKind::File };
        self.nodes.iter().map(|&n| Item::new(tree.path(vcx.core.folder(), n), kind(n))).collect()
    }

    /// Picks the scanned item `node` alone, or (`toggle`) adds or removes it; the list's selection goes.
    pub(super) fn pick_node(&mut self, vcx: &mut ViewMut<'_>, node: NodeId, toggle: bool) {
        vcx.core.sel_mut().clear();
        let picked = &mut self.nodes;
        match (toggle, picked.iter().position(|&n| n == node)) {
            (true, Some(pos)) => {
                picked.remove(pos);
            }
            (true, None) => picked.push(node),
            (false, _) => {
                picked.clear();
                picked.push(node);
            }
        }
    }

    /// Selects the object of block `b` of `scene` alone: a list item, a scanned item picked, or nothing for the
    /// shown folder's platform and the hinterland.
    pub(super) fn select_block(&mut self, vcx: &mut ViewMut<'_>, scene: &Scene, b: u32) {
        match scene.blocks()[b as usize].owner {
            Owner::Row(row) => {
                self.clear();
                if let Some(&item) = vcx.core.shown().view().get(row as usize) {
                    vcx.core.sel_mut().select_only(item);
                }
            }
            Owner::Node(n) => self.pick_node(vcx, n, false),
            Owner::Root | Owner::Behind(_) => {
                vcx.core.sel_mut().clear();
                self.clear();
            }
        }
    }

    /// Whether the item `owner` stands for is selected (or, found in the subfolders, picked).
    pub(super) fn is_selected(&self, vcx: &ViewRead<'_>, owner: Owner) -> bool {
        match owner {
            Owner::Row(r) => vcx.core.sel().is_selected(vcx.core.shown().view()[r as usize]),
            Owner::Node(n) => self.contains(&n),
            Owner::Root | Owner::Behind(_) => false,
        }
    }
}

/// The folder a drop onto block `b` (`None`: no block of the current scene under the pointer) goes to in the
/// landscape, with the platform that takes it: the platform under the pointer, or the one the file under it stands
/// on, else the shown folder; no folder refuses a folder dropped onto itself or into a folder below it.
pub(super) fn drop_target(
    vcx: &mut ViewMut<'_>,
    sight: Sight<'_>,
    b: Option<u32>,
    dragged: &[ItemPath],
) -> (Option<Place>, Option<u32>) {
    let Some(b) = b else { return (vcx.core.place().cloned(), None) };
    let scene = &sight.stage.scene;
    let platform = if scene.blocks()[b as usize].is_platform() { b } else { scene.group_of(b).map_or(0, |g| g.first) };
    let place = match scene.blocks()[platform as usize].owner {
        Owner::Root => return (vcx.core.place().cloned(), None),
        Owner::Row(row) => {
            let Some(&item) = vcx.core.shown().view().get(row as usize) else { return (None, None) };
            vcx.core.viewport_mut().set_drop_row(Some(Row::new(row as usize)));
            vcx.item_place(item)
        }
        Owner::Node(n) => {
            let Some(tree) = sight.survey.tree.as_deref() else { return (None, None) };
            vcx.place_at(&tree.path(vcx.core.folder(), n))
        }
        Owner::Behind(i) => {
            let Some(path) = sight.survey.behind_drop(i) else { return (None, None) };
            vcx.place_at(&path)
        }
    };
    if place.as_ref().is_none_or(|place| filemar_view::view_parts::into_itself(place, dragged, vcx.host().path_case()))
    {
        vcx.core.viewport_mut().set_drop_row(None);
        return (None, None);
    }
    (place, Some(platform))
}
