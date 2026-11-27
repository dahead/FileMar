//! The FSN view's own ways of moving (`ViewMode::Fsn`, after SGI's File System Navigator): a click selects an object
//! and flies it to the middle of the view without turning the view (the original's "select and zoom in"); a click
//! on a wire rides along it to the subfolder at its end (from that subfolder: back to its folder) and lights it on
//! the trail; the arrow keys step through the tree (core `Scene::step`). Prune hides the subfolders of the selected
//! folders behind a cut wire stub and Unprune shows them again (else all pruned ones), the rest of the tree gliding
//! into its new place; the pruned folders are kept as paths for as long as the tab lives.

use super::super::FileList;
use super::arrive::names;
use super::live::find_node;
use crate::shared::Shared;
use crate::theme::scape as sm;
use filemar_core::scape::camera::Travel;
use filemar_core::scape::glide::Glide;
use filemar_core::scape::math::length;
use filemar_core::scape::scene::{Owner, Scene};
use filemar_core::scape::steps::Step;
use filemar_core::scape::view;
use gpui::Context;
use std::collections::HashSet;
use std::path::PathBuf;

impl FileList {
    /// The block the arrow keys start from and that carries the strong light cone: the cursor item's while
    /// something is selected, else the last picked item's, else the shown folder's platform.
    pub(super) fn fsn_current(&self) -> u32 {
        if self.has_selection()
            && let Some(b) = self.core.sel.cursor.and_then(|i| self.scape_block_of_item(i))
        {
            return b;
        }
        let picked = self.views.scape.picked.last().and_then(|&n| self.views.scape.block_of_node(n));
        picked.unwrap_or(0)
    }

    /// Selects the object of block `b` alone (the shown folder's platform: nothing) and flies it to the middle of the
    /// view, looking the same way.
    pub(super) fn fsn_go_to(&mut self, b: u32, cx: &mut Context<Self>) {
        self.fsn_select(b);
        let to = view::fsn_focus(&self.views.scape.scene, b, &self.views.scape.camera);
        self.views.scape.fly(to, cx);
        cx.notify();
    }

    fn fsn_select(&mut self, b: u32) {
        match self.views.scape.scene.blocks[b as usize].owner {
            Owner::Row(row) => {
                self.views.scape.picked.clear();
                if let Some(&item) = self.core.view.get(row as usize) {
                    self.core.sel.select_only(item);
                }
            }
            Owner::Node(n) => self.scape_pick_node(n, false),
            Owner::Root | Owner::Behind(_) => {
                self.core.sel.clear();
                self.views.scape.picked.clear();
            }
        }
        // The camera does not chase what it already flies to.
        self.views.scape.followed = self.core.sel.cursor;
    }

    /// An arrow key, Page Up or Page Down without modifiers; returns whether it was taken.
    pub(super) fn fsn_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let step = match key {
            "left" => Step::Left,
            "right" => Step::Right,
            "up" => Step::Up,
            "down" => Step::Down,
            "pageup" => Step::LevelUp,
            "pagedown" => Step::LevelDown,
            _ => return false,
        };
        self.type_ahead.reset();
        // A scene older than the view would name other items; the next frame builds the current one.
        if self.views.scape.built == Some(self.scape_key())
            && let Some(b) = self.views.scape.scene.step(self.fsn_current(), step)
        {
            self.core.keyboard_focus = true;
            self.fsn_go_to(b, cx);
        }
        true
    }

    /// A click on the wire of member `member` of road `road`: rides along it to the subfolder at its end, or back to
    /// the folder when the subfolder is where the user is; the wire joins the lit trail.
    pub(super) fn fsn_travel(&mut self, road: u32, member: usize, cx: &mut Context<Self>) {
        let scene = &self.views.scape.scene;
        let Some(&m) = scene.road_members(road).get(member) else { return };
        let parent = scene.roads[road as usize].parent;
        let back = scene.group_of(self.fsn_current()).is_some_and(|g| g.first == m.block);
        let mut way = scene.way(&m).to_vec();
        let target = if back {
            way.reverse();
            parent
        } else {
            m.block
        };
        let to = view::fsn_focus(scene, target, &self.views.scape.camera);
        let base = (sm::TRAVEL_BASE + length(&way) * sm::TRAVEL_PER_UNIT).min(sm::TRAVEL_MAX);
        let duration = crate::anim::duration(base, &Shared::get(cx).settings);
        if let (Some(folder), Some(sub)) = (self.scape_block_path(parent), self.scape_block_path(m.block)) {
            self.scape_note_step(folder, sub);
            self.scape_trail_rebuilt();
        }
        self.fsn_select(target);
        let s = &mut *self.views.scape;
        s.travel = Some(Travel::new(s.camera, to, way, crate::anim::now(), duration));
        (s.flight, s.moved, s.birds_eye) = (None, true, false);
        cx.notify();
    }

    /// The path of the folder or file block `b` stands for.
    pub(super) fn scape_block_path(&self, b: u32) -> Option<PathBuf> {
        match self.views.scape.scene.blocks.get(b as usize)?.owner {
            Owner::Root => Some(self.core.folder.clone()),
            Owner::Row(row) => self.core.view.get(row as usize).map(|&i| self.item_path(i as usize)),
            Owner::Node(n) => self.views.scape.tree.as_deref().map(|t| t.path(&self.core.folder, n)),
            Owner::Behind(_) => None,
        }
    }

    /// The platforms of the selected folders and of the picked ones.
    fn fsn_targets(&self) -> impl Iterator<Item = u32> + '_ {
        let scene = &self.views.scape.scene;
        let picked = self.has_picked();
        scene.groups.iter().map(|g| g.first).filter(move |&b| match scene.blocks[b as usize].owner {
            Owner::Row(row) => self.core.view.get(row as usize).is_some_and(|&i| self.core.sel.is_selected(i)),
            Owner::Node(n) => picked && self.views.scape.picked.contains(&n),
            Owner::Root | Owner::Behind(_) => false,
        })
    }

    /// Whether Prune can run: a selected or picked folder in the FSN view has subfolders shown (on the metro map:
    /// a station is unfolded).
    pub fn can_prune(&self) -> bool {
        if self.is_metro() {
            return self.read_views(|v, _| v.metro.can_fold());
        }
        self.is_fsn() && self.fsn_targets().any(|b| self.views.scape.scene.road_of(b).is_some())
    }

    /// Whether Unprune can run: some folder is pruned (on the metro map: a station to unfold leaves out subfolders).
    pub fn can_unprune(&self) -> bool {
        if self.is_metro() {
            return self.read_views(|v, vcx| v.metro.can_unfold(vcx));
        }
        self.is_fsn() && !self.views.scape.pruned.is_empty()
    }

    /// Prune: the selected (or picked) folders show none of their subfolders (on the metro map: unfolded stations
    /// fold again).
    pub fn fsn_prune(&mut self, cx: &mut Context<Self>) {
        if self.is_metro() {
            return self.with_views(cx, |v, vcx, cx| v.metro.fold(vcx, cx));
        }
        let scene = &self.views.scape.scene;
        let paths: Vec<PathBuf> = self
            .fsn_targets()
            .filter(|&b| scene.road_of(b).is_some())
            .filter_map(|b| self.scape_block_path(b))
            .collect();
        for path in paths {
            if !self.views.scape.pruned.contains(&path) {
                self.views.scape.pruned.push(path);
            }
        }
        self.views.scape.prune_version += 1;
        cx.notify();
    }

    /// Unprune: the selected (or picked) pruned folders show their subfolders again (on the metro map: stations
    /// unfold to all their subfolders); without such a folder in the
    /// selection, every pruned folder does.
    pub fn fsn_unprune(&mut self, cx: &mut Context<Self>) {
        if self.is_metro() {
            return self.with_views(cx, |v, vcx, cx| v.metro.unfold(vcx, cx));
        }
        let targets: Vec<PathBuf> = self.fsn_targets().filter_map(|b| self.scape_block_path(b)).collect();
        let before = self.views.scape.pruned.len();
        self.views.scape.pruned.retain(|p| !targets.contains(p));
        if self.views.scape.pruned.len() == before {
            self.views.scape.pruned.clear();
        }
        self.views.scape.prune_version += 1;
        cx.notify();
    }

    /// The pruned folders below (or at) the shown one as owners of the scene about to be built.
    fn fsn_pruned_owners(&self) -> HashSet<Owner> {
        let mut owners = HashSet::new();
        for path in &self.views.scape.pruned {
            let Ok(rel) = path.strip_prefix(&self.core.folder) else { continue };
            let down = names(rel);
            let owner = match &down[..] {
                [] => Some(Owner::Root),
                [name] => self
                    .core
                    .view
                    .iter()
                    .position(|&i| {
                        self.core.listing.item(i as usize).is_dir() && self.core.listing.os_name(i as usize) == name
                    })
                    .map(|row| Owner::Row(row as u32)),
                _ => self.views.scape.tree.as_deref().and_then(|t| find_node(t, &down)).map(Owner::Node),
            };
            owners.extend(owner);
        }
        owners
    }

    /// The FSN view's scene of the shown items.
    pub(super) fn fsn_build(&self, now: i64) -> Scene {
        let shown = super::Shown { list: self };
        Scene::build_fsn(&shown, self.views.scape.tree.as_deref(), now, &self.fsn_pruned_owners())
    }

    /// The scene was rebuilt after a prune or unprune: the tree glides from where it stood in `old` into its new
    /// place.
    pub(super) fn fsn_glide_from(&mut self, old: &Scene, cx: &gpui::App) {
        let duration = crate::anim::duration(sm::PRUNE_GLIDE, &Shared::get(cx).settings);
        let now = crate::anim::now();
        self.views.scape.glide = Glide::new(old, &self.views.scape.scene, now, duration);
        let scape = &mut *self.views.scape;
        if let Some(g) = &scape.glide {
            g.apply(&mut scape.scene, now);
        }
    }
}
