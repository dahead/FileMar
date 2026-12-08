//! Bringing the 3D view's scene up to date before a frame: rebuilt when the shown items or the scan changed, its
//! blocks indexed by item and by scan node ([`Stage`]), the camera placed for a new folder and sent to the cursor item.

use super::{NO_BLOCK, Placed, PlacedFor, Scape, ScapeMode, SceneKey, Sight, Stage, picked::Picked};
use crate::model;
use crate::model::Projector;
use crate::model::Vec3;
use crate::model::{EntryKind, Owner, RootEntries, RootEntry};
use crate::theme as sm;
use filemar_fs::listing::ItemIx;
use filemar_fs::time::Timestamp;
use filemar_fs::tree::{NodeFlags, NodeId};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_view::core::ListCore;
use filemar_view::layout::Layout;
use filemar_view::view_cx::{ListRequest, ViewMut, ViewRead};
use gpui::App;

/// The shown items as the scene reads them: names only of the items it places.
pub(super) struct Shown<'a, 'b> {
    pub(super) list: &'a ViewRead<'b>,
}

impl RootEntries for Shown<'_, '_> {
    fn count(&self) -> usize {
        self.list.core.shown().view().len()
    }

    fn is_folder(&self, row: usize) -> bool {
        self.list.core.listing().item(self.list.core.shown().view()[row]).is_dir()
    }

    fn entry(&self, row: usize) -> RootEntry<'_> {
        let i = self.list.core.shown().view()[row];
        let it = self.list.core.listing().item(i);
        // A folder's size is its total only once it was calculated.
        let kind = match it.is_dir() {
            false => EntryKind::File(it.size),
            true => EntryKind::Folder(self.list.folder_size_known(i).then_some(it.size)),
        };
        let flags = NodeFlags::of_item(it.is_hidden(), it.is_link());
        let name = self.list.core.listing().name(i);
        RootEntry { name, kind, modified: it.modified, flags }
    }
}

impl Stage {
    /// Whether the scene is the one of the list as it is now (`key`): an older one would name other items.
    pub(super) fn is_current(&self, key: SceneKey) -> bool {
        self.built == Some(key)
    }

    /// The block of scan node `node`.
    pub(super) fn block_of_node(&self, node: NodeId) -> Option<u32> {
        self.node_blocks.get(node.index()).copied().filter(|&b| b != NO_BLOCK)
    }

    /// The block of the shown item `item`, while the scene is the one of the list as it is now (`key`).
    pub(super) fn block_of_item(&self, key: SceneKey, item: ItemIx) -> Option<u32> {
        self.item_blocks.get(key)?.get(&item).copied()
    }

    /// The block under the window point `p`, seen through `pr` from `eye`.
    pub(super) fn pick(&self, pr: &Projector, eye: Vec3, p: V2) -> Option<u32> {
        self.scene.pick(eye, pr.ray([p.x, p.y]))
    }

    /// The row of the shown item block `b` stands for.
    pub(super) fn row_of(&self, vcx: &ViewRead<'_>, b: u32) -> Option<usize> {
        match self.scene.blocks()[b as usize].owner {
            Owner::Row(row) => Some(row as usize).filter(|&r| r < vcx.core.shown().view().len()),
            _ => None,
        }
    }

    /// The block the arrow keys start from and that carries the strong light cone: the cursor item's while
    /// something is selected, else the last picked item's, else the shown folder's platform.
    pub(super) fn current(&self, vcx: &ViewRead<'_>, key: SceneKey, picked: &Picked) -> u32 {
        if vcx.core.has_selection()
            && let Some(b) = vcx.core.sel().cursor().and_then(|i| self.block_of_item(key, i))
        {
            return b;
        }
        picked.last().and_then(|n| self.block_of_node(n)).unwrap_or(0)
    }

    /// Whether block `b` is well inside the view's `area` and not far away from the camera at `eye`.
    pub(super) fn shows(&self, b: u32, pr: &Projector, eye: Vec3, area: Rect) -> bool {
        let center = self.scene.blocks()[b as usize].aabb.center();
        if center.distance(eye) > 60.0 {
            return false;
        }
        let inner = Rect::from_center_size(area.center(), v2(area.width() * 0.8, area.height() * 0.8));
        pr.point(center).is_some_and(|p| inner.contains(v2(p[0], p[1])))
    }

    /// Whether the middle of block `b` is on the screen (the view's `area`).
    pub(super) fn in_view(&self, b: u32, pr: &Projector, area: Rect) -> bool {
        let center = self.scene.blocks()[b as usize].aabb.center();
        pr.point(center).is_some_and(|p| area.contains(v2(p[0], p[1])))
    }

    /// Where the rename field goes in the landscape: over the label of the renamed item.
    pub(super) fn field_rect(&self, key: SceneKey, item: ItemIx, pr: &Projector, area: Rect, h: f32) -> Option<Rect> {
        let b = self.block_of_item(key, item)?;
        let anchor = self.scene.blocks()[b as usize].label_anchor();
        let p = pr.point(anchor)?;
        let r = Rect::from_center_size(v2(p[0], p[1] - h / 2.0), v2(sm::RENAME_WIDTH, h));
        area.contains(r.center()).then_some(r)
    }

    /// Indexes a new scene's blocks by item (`view`: the shown items it was built from) and by scan node, and
    /// counts the columns of the shown folder's file field (the arrow keys move through it).
    fn index_blocks(&mut self, key: SceneKey, view: &[ItemIx]) {
        let mut item_blocks = self.item_blocks.rebuild(key);
        if let Some(blocks) = item_blocks.as_mut() {
            blocks.clear();
        }
        self.node_blocks.clear();
        let mut files = 0usize;
        for (b, block) in self.scene.blocks().iter().enumerate() {
            match block.owner {
                Owner::Row(row) => {
                    files += usize::from(!block.is_platform());
                    if let (Some(&item), Some(blocks)) = (view.get(row as usize), item_blocks.as_mut()) {
                        blocks.entry(item).or_insert(b as u32);
                    }
                }
                Owner::Node(n) => {
                    let n = n.index();
                    if self.node_blocks.len() <= n {
                        self.node_blocks.resize(n + 1, NO_BLOCK);
                    }
                    if self.node_blocks[n] == NO_BLOCK {
                        self.node_blocks[n] = b as u32;
                    }
                }
                Owner::Root | Owner::Behind(_) => {}
            }
        }
        self.root_cols = (files as f32).sqrt().ceil().max(1.0) as usize;
    }

    /// Puts the scene built for `key` in place (`view`: the shown items it was built from) and returns the old one.
    pub(super) fn replace(&mut self, key: SceneKey, scene: model::Scene, view: &[ItemIx]) -> model::Scene {
        self.built = Some(key);
        let old = std::mem::replace(&mut self.scene, scene);
        self.index_blocks(key, view);
        old
    }
}

impl Placed {
    /// Whether the camera was placed for `folder` shown in `mode`.
    pub(super) fn is_for(&self, folder: &std::path::Path, mode: ScapeMode) -> bool {
        self.place.as_ref().is_some_and(|p| p.folder == folder && p.mode == mode)
    }

    /// The camera counts the cursor item as followed (it flies there, or the user put it there).
    pub(super) fn follows_cursor(&mut self, core: &ListCore) {
        self.followed = core.sel().cursor().map(|c| core.content().named_ref(c));
    }

    /// Whether the cursor item moved since the camera last followed it (a refresh that renumbers the items finds
    /// the followed one again by its name); notes it as followed when it did.
    fn cursor_moved(&mut self, vcx: &mut ViewMut<'_>) -> bool {
        let moved = match self.followed.as_mut().map(|r| vcx.core.content_mut().resolve_named(r)) {
            // Removed: not a move of the cursor.
            Some(None) => {
                self.follows_cursor(vcx.core);
                false
            }
            followed => followed.flatten() != vcx.core.sel().cursor(),
        };
        if moved {
            self.follows_cursor(vcx.core);
        }
        moved
    }
}

impl Scape {
    /// Brings the scene and the camera up to date before a frame: rebuilds the scene when the shown items or the
    /// scan changed, places the camera for a new folder, and flies to the cursor item when it moved out of sight.
    pub(super) fn sync(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) {
        let mode = ScapeMode::ruling(vcx.core.mode());
        let new_folder = !self.placed.is_for(vcx.core.folder(), mode);
        if new_folder {
            self.placed.place = Some(PlacedFor { folder: vcx.core.folder().to_path_buf(), mode });
            self.fx.roads = Default::default();
            self.survey.forget_scan();
            self.picked.clear();
            vcx.request(ListRequest::KeepWhileFiltering(None));
        }
        if vcx.core.has_selection() {
            self.picked.clear();
        }
        self.survey.scan(vcx);
        let key = self.key(&vcx.read());
        let rebuilt = !self.stage.is_current(key);
        if rebuilt {
            // Only a prune changed: the tree glides into its new layout.
            let pruning = self.stage.built.is_some_and(|k| k.differs_only_in_prune(&key));
            self.rig.glide = None;
            let now = Timestamp::now();
            let scene = match mode {
                ScapeMode::Fsn => self.fsn.build(&vcx.read(), self.survey.tree.as_deref(), now),
                ScapeMode::Landscape => {
                    let mut scene = crate::model::build(&Shown { list: &vcx.read() }, self.survey.tree.as_deref(), now);
                    if let Some(h) = self.survey.behind.as_deref() {
                        h.place(&mut scene, now);
                    }
                    scene
                }
            };
            let old = self.stage.replace(key, scene, vcx.core.shown().view());
            if pruning {
                self.rig.glide_from(&old, &mut self.stage.scene, vcx.host().settings(cx));
            }
            self.hover.set_hovered(None);
            self.drops.set_drop(None);
            let tree_version = self.survey.tree_version;
            self.fx.roads.rebuilt(vcx, &self.stage.scene, tree_version);
            self.fx.trail.rebuilt(&vcx.read(), Sight { stage: &self.stage, survey: &self.survey });
            self.fx.live.rebuilt(&vcx.read(), &self.stage, key, tree_version);
            // Unmoved, the camera keeps to the overview while items stream in (a flight heads for it).
            self.rig.follow_overview(mode.overview(&self.stage.scene, self.paint.area));
        }
        if new_folder {
            self.rig.place(mode.overview(&self.stage.scene, self.paint.area));
            self.placed.follows_cursor(vcx.core);
        }
        if rebuilt || new_folder {
            self.arrive(vcx, cx);
        }
        self.fx.beams.update(vcx, Sight { stage: &self.stage, survey: &self.survey }, key);
        if mode.shows_states() {
            let (tree, version) = (self.survey.tree.as_deref(), self.survey.tree_version);
            self.fsn.states.sync(vcx, tree, version, cx);
        }
        if self.placed.cursor_moved(vcx) {
            let pr = self.paint.projector(&self.rig.camera);
            if let Some(b) = vcx.core.sel().cursor().and_then(|item| self.stage.block_of_item(key, item))
                && !self.stage.shows(b, &pr, self.rig.camera.pos, self.paint.area)
            {
                let to = mode.focus(&self.stage.scene, b, &self.rig.camera);
                self.rig.fly(to, vcx.host().settings(cx));
            }
        }
        vcx.core.viewport_mut().set_layout(Layout::Grid { cell: v2(1.0, 1.0), cols: self.stage.root_cols.max(1) });
        vcx.core.viewport_mut().scroll_mut().to_item = None;
    }
}
