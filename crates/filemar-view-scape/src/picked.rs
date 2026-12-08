//! Items found by the subfolder scan in the landscape: a click picks one (Ctrl or Shift adds or removes), apart
//! from the list's own selection, which a pick replaces ([`Picked`]). Open, Open in new tab, Open file location, Copy
//! path and Copy name work on the picked items from their context menu, the menu bar, the palette and the shortcuts.
//! A drag of files onto any platform, a scanned subfolder's too, drops them into its folder (onto a file: into the
//! folder it stands in), and that platform rises while the drag hovers over it. The hinterland's platforms take
//! drops too.

use super::Sight;
use crate::model::{BlockId, Owner, Scene};
use filemar_fs::listing::ItemKind;
use filemar_fs::path::Item;
use filemar_fs::path::ItemPath;
use filemar_fs::path::Place;
use filemar_fs::tree::{NodeId, Tree};
use filemar_view::view_cx::{ViewMut, ViewRead};

/// How a click picks a scanned item.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Pick {
    /// Only it is picked.
    Alone,
    /// It joins the picked ones, or leaves them.
    Toggle,
}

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

    /// Picks the scanned item `node` as `pick` says; the list's selection goes.
    pub(super) fn pick_node(&mut self, vcx: &mut ViewMut<'_>, node: NodeId, pick: Pick) {
        vcx.core.sel_mut().clear();
        let picked = &mut self.nodes;
        match (pick, picked.iter().position(|&n| n == node)) {
            (Pick::Toggle, Some(pos)) => {
                picked.remove(pos);
            }
            (Pick::Toggle, None) => picked.push(node),
            (Pick::Alone, _) => {
                picked.clear();
                picked.push(node);
            }
        }
    }

    /// Selects the object of block `b` of `scene` alone: a list item, a scanned item picked, or nothing for the
    /// shown folder's platform and the hinterland.
    pub(super) fn select_block(&mut self, vcx: &mut ViewMut<'_>, scene: &Scene, b: BlockId) {
        match scene[b].owner {
            Owner::Row(row) => {
                self.clear();
                if let Some(item) = row.item(vcx.core.shown().view()) {
                    vcx.core.sel_mut().select_only(item);
                }
            }
            Owner::Node(n) => self.pick_node(vcx, n, Pick::Alone),
            Owner::Root | Owner::Behind(_) => {
                vcx.core.sel_mut().clear();
                self.clear();
            }
        }
    }

    /// Whether the item `owner` stands for is selected (or, found in the subfolders, picked).
    pub(super) fn is_selected(&self, vcx: &ViewRead<'_>, owner: Owner) -> bool {
        match owner {
            Owner::Row(r) => vcx.core.sel().is_selected(vcx.core.shown().view()[r]),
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
    b: Option<BlockId>,
    dragged: &[ItemPath],
) -> DropTarget {
    let shown = |vcx: &ViewMut<'_>| DropTarget { place: vcx.core.place().cloned(), platform: None };
    let scene = &sight.stage.scene;
    let Some(platform) = b.and_then(|b| scene.group_of(b)).map(|g| g.platform) else { return shown(vcx) };
    let place = match scene[platform].owner {
        Owner::Root => return shown(vcx),
        Owner::Row(row) => {
            let Some(item) = row.item(vcx.core.shown().view()) else { return DropTarget::NONE };
            vcx.core.viewport_mut().set_drop_row(Some(row));
            vcx.item_place(item)
        }
        Owner::Node(n) => {
            let Some(tree) = sight.survey.tree.as_deref() else { return DropTarget::NONE };
            vcx.place_at(&tree.path(vcx.core.folder(), n))
        }
        Owner::Behind(i) => {
            let Some(path) = sight.survey.behind_drop(i) else { return DropTarget::NONE };
            vcx.place_at(&path)
        }
    };
    if place.as_ref().is_none_or(|place| filemar_view::view_parts::into_itself(place, dragged, vcx.host().path_case()))
    {
        vcx.core.viewport_mut().set_drop_row(None);
        return DropTarget::NONE;
    }
    DropTarget { place, platform: Some(platform) }
}

/// Where a drop goes: the folder (`None`: it is refused) and the platform that rises for it (`None`: the shown
/// folder takes it, nothing rises).
pub(super) struct DropTarget {
    pub(super) place: Option<Place>,
    pub(super) platform: Option<BlockId>,
}

impl DropTarget {
    /// The drop is refused.
    const NONE: DropTarget = DropTarget { place: None, platform: None };
}
