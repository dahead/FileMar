//! The FSN view's own ways of moving (`ViewMode::Fsn`, after SGI's File System Navigator): a click selects an object
//! and flies it to the middle of the view without turning the view (the original's "select and zoom in"); a click
//! on a wire rides along it to the subfolder at its end (from that subfolder: back to its folder) and lights it on
//! the trail; the arrow keys step through the tree (core `Scene::step`). Prune hides the subfolders of the selected
//! folders behind a cut wire stub and Unprune shows them again (else all pruned ones), the rest of the tree gliding
//! into its new place; the pruned folders are kept as paths for as long as the tab lives.

use super::super::FileList;
use super::Scape;
use super::arrive::names;
use super::live::find_node;
use crate::keys::Key;
use crate::list::view_cx::{ListRequest, ViewMut, ViewRead};
use crate::shared::Shared;
use crate::theme::scape as sm;
use filemar_core::settings::ViewMode;
use filemar_scenes::scape;
use filemar_scenes::scape::Glide;
use filemar_scenes::scape::Step;
use filemar_scenes::scape::Travel;
use filemar_scenes::scape::length;
use filemar_scenes::scape::{Owner, Scene};
use gpui::Context;
use std::collections::HashSet;
use std::path::PathBuf;

impl Scape {
    /// The block the arrow keys start from and that carries the strong light cone: the cursor item's while
    /// something is selected, else the last picked item's, else the shown folder's platform.
    pub(super) fn current(&self, vcx: &ViewRead<'_>) -> u32 {
        if vcx.core.has_selection()
            && let Some(b) = vcx.core.sel().cursor().and_then(|i| self.block_of_item(vcx, i))
        {
            return b;
        }
        let picked = self.picked.last().and_then(|&n| self.block_of_node(n));
        picked.unwrap_or(0)
    }

    /// Selects the object of block `b` alone (the shown folder's platform: nothing) and flies it to the middle of the
    /// view, looking the same way.
    pub(super) fn go_to(&mut self, vcx: &mut ViewMut<'_>, b: u32, cx: &mut Context<FileList>) {
        self.select(vcx, b);
        let to = scape::fsn_focus(&self.stage.scene, b, &self.rig.camera);
        self.fly(to, cx);
        cx.notify();
    }

    fn select(&mut self, vcx: &mut ViewMut<'_>, b: u32) {
        match self.stage.scene.blocks()[b as usize].owner {
            Owner::Row(row) => {
                self.picked.clear();
                if let Some(&item) = vcx.core.shown().view().get(row as usize) {
                    vcx.core.sel_mut().select_only(item);
                }
            }
            Owner::Node(n) => self.pick_node(vcx, n, false),
            Owner::Root | Owner::Behind(_) => {
                vcx.core.sel_mut().clear();
                self.picked.clear();
            }
        }
        // The camera does not chase what it already flies to.
        self.follows_cursor(vcx.core);
    }

    /// An arrow key, Page Up or Page Down without modifiers; returns whether it was taken.
    pub(super) fn arrow_key(&mut self, vcx: &mut ViewMut<'_>, key: Option<Key>, cx: &mut Context<FileList>) -> bool {
        let step = match key {
            Some(Key::ArrowLeft) => Step::Left,
            Some(Key::ArrowRight) => Step::Right,
            Some(Key::ArrowUp) => Step::Up,
            Some(Key::ArrowDown) => Step::Down,
            Some(Key::PageUp) => Step::LevelUp,
            Some(Key::PageDown) => Step::LevelDown,
            _ => return false,
        };
        vcx.request(ListRequest::EndTypeAhead);
        // A scene older than the view would name other items; the next frame builds the current one.
        if self.stage.built == Some(self.scene_key(&vcx.read()))
            && let Some(b) = step.take(&self.stage.scene, self.current(&vcx.read()))
        {
            vcx.core.viewport_mut().set_keyboard_focus(true);
            self.go_to(vcx, b, cx);
        }
        true
    }

    /// A click on the wire of member `member` of road `road`: rides along it to the subfolder at its end, or back to
    /// the folder when the subfolder is where the user is; the wire joins the lit trail.
    pub(super) fn travel(&mut self, vcx: &mut ViewMut<'_>, road: u32, member: usize, cx: &mut Context<FileList>) {
        let scene = &self.stage.scene;
        let Some(&m) = scene.road_members(road).get(member) else { return };
        let parent = scene.roads()[road as usize].parent;
        let back = scene.group_of(self.current(&vcx.read())).is_some_and(|g| g.first == m.block);
        let mut way = scene.way(&m).to_vec();
        let target = if back {
            way.reverse();
            parent
        } else {
            m.block
        };
        let to = scape::fsn_focus(scene, target, &self.rig.camera);
        let base = (sm::TRAVEL_BASE + length(&way) * sm::TRAVEL_PER_UNIT).min(sm::TRAVEL_MAX);
        let duration = crate::anim::duration(base, Shared::get(cx).settings());
        if let (Some(folder), Some(sub)) = (self.block_path(&vcx.read(), parent), self.block_path(&vcx.read(), m.block))
        {
            self.note_step(folder, sub);
            self.trail_rebuilt(vcx);
        }
        self.select(vcx, target);
        self.rig.travel = Some(Travel::new(self.rig.camera, to, way, crate::anim::now(), duration));
        (self.rig.flight, self.placed.moved, self.rig.birds_eye) = (None, true, false);
        cx.notify();
    }

    /// The path of the folder or file block `b` stands for.
    pub(super) fn block_path(&self, vcx: &ViewRead<'_>, b: u32) -> Option<PathBuf> {
        match self.stage.scene.blocks().get(b as usize)?.owner {
            Owner::Root => Some(vcx.core.folder().to_path_buf()),
            Owner::Row(row) => vcx.core.shown().view().get(row as usize).map(|&i| vcx.item_path(i)),
            Owner::Node(n) => self.survey.tree.as_deref().map(|t| t.path(vcx.core.folder(), n)),
            Owner::Behind(_) => None,
        }
    }

    /// The platforms of the selected folders and of the picked ones.
    fn targets<'a>(&'a self, vcx: &'a ViewRead<'_>) -> impl Iterator<Item = u32> + 'a {
        let scene = &self.stage.scene;
        // In the landscape, picks count only without a selection (as the commands see them).
        let picked = self.is_landscape(vcx) && self.has_picks() && !vcx.core.has_selection();
        scene.groups().iter().map(|g| g.first).filter(move |&b| match scene.blocks()[b as usize].owner {
            Owner::Row(row) => {
                vcx.core.shown().view().get(row as usize).is_some_and(|&i| vcx.core.sel().is_selected(i))
            }
            Owner::Node(n) => picked && self.picked.contains(&n),
            Owner::Root | Owner::Behind(_) => false,
        })
    }

    /// Whether Prune can run in the FSN view: a selected or picked folder has subfolders shown.
    pub(in crate::list) fn can_prune(&self, vcx: &ViewRead<'_>) -> bool {
        vcx.core.mode() == ViewMode::Fsn && self.targets(vcx).any(|b| self.stage.scene.road_of(b).is_some())
    }

    /// Whether Unprune can run in the FSN view: some folder is pruned.
    pub(in crate::list) fn can_unprune(&self, vcx: &ViewRead<'_>) -> bool {
        vcx.core.mode() == ViewMode::Fsn && !self.fsn.pruned.is_empty()
    }

    /// Prune in the FSN view: the selected (or picked) folders show none of their subfolders.
    pub(in crate::list) fn prune(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        let scene = &self.stage.scene;
        let paths: Vec<PathBuf> = self
            .targets(&vcx.read())
            .filter(|&b| scene.road_of(b).is_some())
            .filter_map(|b| self.block_path(&vcx.read(), b))
            .collect();
        for path in paths {
            if !self.fsn.pruned.contains(&path) {
                self.fsn.pruned.push(path);
            }
        }
        self.fsn.prune_version += 1;
        cx.notify();
    }

    /// Unprune in the FSN view: the selected (or picked) pruned folders show their subfolders again; without such
    /// a folder in the selection, every pruned folder does.
    pub(in crate::list) fn unprune(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        let targets: Vec<PathBuf> = self.targets(&vcx.read()).filter_map(|b| self.block_path(&vcx.read(), b)).collect();
        let before = self.fsn.pruned.len();
        self.fsn.pruned.retain(|p| !targets.contains(p));
        if self.fsn.pruned.len() == before {
            self.fsn.pruned.clear();
        }
        self.fsn.prune_version += 1;
        cx.notify();
    }

    /// The pruned folders below (or at) the shown one as owners of the scene about to be built.
    fn pruned_owners(&self, vcx: &ViewRead<'_>) -> HashSet<Owner> {
        let mut owners = HashSet::new();
        for path in &self.fsn.pruned {
            let Ok(rel) = path.strip_prefix(vcx.core.folder()) else { continue };
            let down = names(rel);
            let owner = match &down[..] {
                [] => Some(Owner::Root),
                [name] => vcx
                    .core
                    .shown()
                    .view()
                    .iter()
                    .position(|&i| vcx.core.listing().item(i).is_dir() && vcx.core.listing().os_name(i) == name)
                    .map(|row| Owner::Row(row as u32)),
                _ => self.survey.tree.as_deref().and_then(|t| find_node(t, &down)).map(Owner::Node),
            };
            owners.extend(owner);
        }
        owners
    }

    /// The FSN view's scene of the shown items.
    pub(super) fn build(&self, vcx: &ViewRead<'_>, now: i64) -> Scene {
        let shown = super::Shown { list: vcx };
        filemar_scenes::scape::build_fsn(&shown, self.survey.tree.as_deref(), now, &self.pruned_owners(vcx))
    }

    /// The scene was rebuilt after a prune or unprune: the tree glides from where it stood in `old` into its new
    /// place.
    pub(super) fn glide_from(&mut self, old: &Scene, cx: &gpui::App) {
        let duration = crate::anim::duration(sm::PRUNE_GLIDE, Shared::get(cx).settings());
        let now = crate::anim::now();
        self.rig.glide = Glide::new(old, &self.stage.scene, now, duration);
        if let Some(g) = &self.rig.glide {
            g.apply(&mut self.stage.scene, now);
        }
    }
}
