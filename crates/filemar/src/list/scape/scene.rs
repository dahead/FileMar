//! Bringing the 3D view's scene up to date before a frame: rebuilt when the shown items or the scan changed, its
//! blocks indexed by item and by scan node, the camera placed for a new folder and sent to the cursor item.

use super::super::FileList;
use super::super::core::ListCore;
use super::super::geom::v2;
use super::super::layout::Layout;
use super::{NO_BLOCK, Scape, SceneKey, road, unix_now};
use crate::list::view_cx::{ViewMut, ViewRead};
use filemar_core::settings::ViewMode;
use filemar_fs::listing::ItemIx;
use filemar_scenes::scape;
use filemar_scenes::scape::Node;
use filemar_scenes::scape::{Owner, RootEntries, RootEntry};
use gpui::Context;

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
        let size = if !it.is_dir() || self.list.folder_size_known(i) { it.size } else { 0 };
        let hidden = if it.is_hidden() { Node::HIDDEN } else { 0 };
        let flags = hidden | if it.is_link() { Node::LINK } else { 0 };
        let name = self.list.core.listing().name(i);
        RootEntry { name, size, modified: it.modified, folder: it.is_dir(), flags }
    }
}

impl Scape {
    /// Indexes a new scene's blocks by item (`view`: the shown items it was built from) and by scan node, and
    /// counts the columns of the shown folder's file field (the arrow keys move through it).
    pub(super) fn index_blocks(&mut self, key: SceneKey, view: &[ItemIx]) {
        let mut item_blocks = self.stage.item_blocks.rebuild(key);
        if let Some(blocks) = item_blocks.as_mut() {
            blocks.clear();
        }
        self.stage.node_blocks.clear();
        let mut files = 0usize;
        for (b, block) in self.stage.scene.blocks().iter().enumerate() {
            match block.owner {
                Owner::Row(row) => {
                    files += usize::from(!block.is_platform());
                    if let (Some(&item), Some(blocks)) = (view.get(row as usize), item_blocks.as_mut()) {
                        blocks.entry(item).or_insert(b as u32);
                    }
                }
                Owner::Node(n) => {
                    let n = n as usize;
                    if self.stage.node_blocks.len() <= n {
                        self.stage.node_blocks.resize(n + 1, NO_BLOCK);
                    }
                    if self.stage.node_blocks[n] == NO_BLOCK {
                        self.stage.node_blocks[n] = b as u32;
                    }
                }
                Owner::Root | Owner::Behind(_) => {}
            }
        }
        self.stage.root_cols = (files as f32).sqrt().ceil().max(1.0) as usize;
    }

    /// The camera counts the cursor item as followed (it flies there, or the user put it there).
    pub(super) fn follows_cursor(&mut self, core: &ListCore) {
        self.placed.followed = core.sel().cursor().map(|c| core.content().named_ref(c));
    }

    /// Brings the scene and the camera up to date before a frame: rebuilds the scene when the shown items or the
    /// scan changed, places the camera for a new folder, and flies to the cursor item when it moved out of sight.
    pub(super) fn sync(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        let new_folder =
            self.placed.folder != vcx.core.folder() || self.placed.fsn != (vcx.core.mode() == ViewMode::Fsn);
        if new_folder {
            self.placed.folder = vcx.core.folder().to_path_buf();
            self.placed.fsn = vcx.core.mode() == ViewMode::Fsn;
            self.fx.roads = road::RoadState::default();
            self.forget_scan();
        }
        if vcx.core.has_selection() {
            self.picked.clear();
        }
        self.scan(vcx);
        let key = self.scene_key(&vcx.read());
        let rebuilt = self.stage.built != Some(key);
        if rebuilt {
            // Only a prune changed: the tree glides into its new layout.
            let pruning = self
                .stage
                .built
                .is_some_and(|k| k.5 != key.5 && (k.0, k.1, k.2, k.3, k.4) == (key.0, key.1, key.2, key.3, key.4));
            self.stage.built = Some(key);
            self.rig.glide = None;
            let now = unix_now();
            let scene = if vcx.core.mode() == ViewMode::Fsn {
                self.build(&vcx.read(), now)
            } else {
                let mut scene =
                    filemar_scenes::scape::build(&Shown { list: &vcx.read() }, self.survey.tree.as_deref(), now);
                if let Some(h) = self.survey.behind.as_deref() {
                    h.place(&mut scene, now);
                }
                scene
            };
            let old = std::mem::replace(&mut self.stage.scene, scene);
            self.index_blocks(key, vcx.core.shown().view());
            if pruning {
                self.glide_from(&old, cx);
            }
            self.hover.set_hovered(None);
            self.drops.set_drop(None);
            self.roads_rebuilt(vcx);
            self.trail_rebuilt(vcx);
            self.live_rebuilt(&vcx.read());
            if !self.placed.moved {
                // Unmoved, the camera keeps to the overview while items stream in (a flight heads for it).
                let to = self.overview_pose(&vcx.read());
                match self.rig.flight {
                    Some(f) => self.rig.flight = Some(f.retarget(to, crate::anim::now())),
                    None => self.rig.camera = to,
                }
            }
        }
        if new_folder {
            self.rig.camera = self.overview_pose(&vcx.read());
            (self.rig.flight, self.rig.travel, self.placed.moved, self.rig.birds_eye) = (None, None, false, false);
            self.follows_cursor(vcx.core);
        }
        if rebuilt || new_folder {
            self.arrive(vcx, cx);
        }
        self.update_beams(vcx, cx);
        if vcx.core.mode() == ViewMode::Fsn {
            self.sync_states(vcx, cx);
        }
        // A refresh that renumbers the items finds the followed file again by its name.
        let moved = match self.placed.followed.as_mut().map(|r| vcx.core.content_mut().resolve_named(r)) {
            // Removed: not a move of the cursor.
            Some(None) => {
                self.follows_cursor(vcx.core);
                false
            }
            followed => followed.flatten() != vcx.core.sel().cursor(),
        };
        if moved {
            self.follows_cursor(vcx.core);
            if let Some(b) = vcx.core.sel().cursor().and_then(|item| self.block_of_item(&vcx.read(), item))
                && !self.shows(b)
            {
                let to = if vcx.core.mode() == ViewMode::Fsn {
                    scape::fsn_focus(&self.stage.scene, b, &self.rig.camera)
                } else {
                    scape::focus_view(&self.stage.scene, b)
                };
                self.fly(to, cx);
            }
        }
        vcx.core.viewport_mut().set_layout(Layout::Grid { cell: v2(1.0, 1.0), cols: self.stage.root_cols.max(1) });
        vcx.core.viewport_mut().scroll_mut().to_item = None;
    }

    /// What the scene is built from.
    pub(super) fn scene_key(&self, vcx: &ViewRead<'_>) -> SceneKey {
        (
            vcx.core.shown().version(),
            vcx.core.content().index_stamp(),
            self.survey.tree_version,
            vcx.sized_count(),
            vcx.core.mode() == ViewMode::Fsn,
            self.fsn.prune_version,
        )
    }
}
