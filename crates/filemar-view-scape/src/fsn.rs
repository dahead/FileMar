//! The FSN view's own ways of moving (`FSN`, after SGI's File System Navigator): a click selects an object and flies it
//! to the middle of the view without turning the view (the original's "select and zoom in"); a click on a wire rides
//! along it to the subfolder at its end (from that subfolder: back to its folder) and lights it on the trail; the arrow
//! keys step through the tree (`model::Scene::step`). Prune hides the subfolders of the selected folders behind a cut
//! wire stub and Unprune shows them again (else all pruned ones), the rest of the tree gliding into its new place; the
//! pruned folders are kept as paths for as long as the tab lives ([`FsnState`]).

use super::beams::Beams;
use super::live::find_node;
use super::picked::Picked;
use super::road::pick_way;
use super::sight::Descent;
use super::trail::TrailStep;
use super::{FsnState, Scape, ScapeMode, Sight, Stage, is_landscape};
use crate::model::Step;
use crate::model::Travel;
use crate::model::length;
use crate::model::{BlockId, MemberIx, Owner, Scene};
use crate::theme as sm;
use filemar_core::keys::Key;
use filemar_fs::listing::Row;
use filemar_fs::time::Timestamp;
use filemar_fs::tree::Tree;
use filemar_ui_base::geom::V2;
use filemar_view::core::ItemRef;
use filemar_view::view_cx::{ViewMut, ViewRead};
use gpui::App;
use std::collections::HashSet;
use std::path::PathBuf;

/// The step through the tree of an arrow key, Page Up or Page Down.
pub(super) fn step_of(key: Option<Key>) -> Option<Step> {
    Some(match key? {
        Key::ArrowLeft => Step::Left,
        Key::ArrowRight => Step::Right,
        Key::ArrowUp => Step::Up,
        Key::ArrowDown => Step::Down,
        Key::PageUp => Step::LevelUp,
        Key::PageDown => Step::LevelDown,
        _ => return None,
    })
}

/// The platforms of the selected folders and of the picked ones.
fn targets<'a>(stage: &'a Stage, picked: &'a Picked, vcx: &'a ViewRead<'_>) -> impl Iterator<Item = BlockId> + 'a {
    let scene = &stage.scene;
    // In the landscape, picks count only without a selection (as the commands see them).
    let picks = is_landscape(vcx) && !picked.is_empty() && !vcx.core.has_selection();
    scene.groups().iter().map(|g| g.platform).filter(move |&b| match scene[b].owner {
        Owner::Row(row) => row.item(vcx.core.shown().view()).is_some_and(|i| vcx.core.sel().is_selected(i)),
        Owner::Node(n) => picks && picked.contains(&n),
        Owner::Root | Owner::Behind(_) => false,
    })
}

/// Whether Prune can run in the FSN view: a selected or picked folder has subfolders shown.
pub(super) fn can_prune(stage: &Stage, picked: &Picked, vcx: &ViewRead<'_>) -> bool {
    ScapeMode::ruling(vcx.core.mode()).navigates_tree()
        && targets(stage, picked, vcx).any(|b| stage.scene.road_of(b).is_some())
}

impl FsnState {
    /// Whether Unprune can run in the FSN view: some folder is pruned.
    pub(super) fn can_unprune(&self, vcx: &ViewRead<'_>) -> bool {
        ScapeMode::ruling(vcx.core.mode()).navigates_tree() && !self.pruned.is_empty()
    }

    /// Prune in the FSN view: the selected (or picked) folders show none of their subfolders.
    pub(super) fn prune(&mut self, vcx: &mut ViewMut<'_>, sight: Sight<'_>, picked: &Picked) {
        let read = vcx.read();
        let scene = &sight.stage.scene;
        let paths: Vec<PathBuf> = targets(sight.stage, picked, &read)
            .filter(|&b| scene.road_of(b).is_some())
            .filter_map(|b| sight.block_path(&read, b))
            .collect();
        for path in paths {
            if !self.pruned.contains(&path) {
                self.pruned.push(path);
            }
        }
        self.prune_version += 1;
        vcx.notify();
    }

    /// Unprune in the FSN view: the selected (or picked) pruned folders show their subfolders again; without such
    /// a folder in the selection, every pruned folder does.
    pub(super) fn unprune(&mut self, vcx: &mut ViewMut<'_>, sight: Sight<'_>, picked: &Picked) {
        let read = vcx.read();
        let targets: Vec<PathBuf> =
            targets(sight.stage, picked, &read).filter_map(|b| sight.block_path(&read, b)).collect();
        let before = self.pruned.len();
        self.pruned.retain(|p| !targets.contains(p));
        if self.pruned.len() == before {
            self.pruned.clear();
        }
        self.prune_version += 1;
        vcx.notify();
    }

    /// The pruned folders below (or at) the shown one as owners of the scene about to be built.
    fn pruned_owners(&self, vcx: &ViewRead<'_>, tree: Option<&Tree>) -> HashSet<Owner> {
        let mut owners = HashSet::new();
        for path in &self.pruned {
            let Some(down) = Descent::between(vcx.core.folder(), path) else { continue };
            let owner = match down.names() {
                [] => Some(Owner::Root),
                [name] => vcx
                    .core
                    .shown()
                    .view()
                    .iter()
                    .position(|&i| vcx.core.listing().item(i).is_dir() && vcx.core.listing().os_name(i) == name)
                    .map(|row| Owner::Row(Row::new(row))),
                _ => tree.and_then(|t| find_node(t, &down)).map(Owner::Node),
            };
            owners.extend(owner);
        }
        owners
    }

    /// The FSN view's scene of the shown items and the scan `tree`.
    pub(super) fn build(&self, vcx: &ViewRead<'_>, tree: Option<&Tree>, now: Timestamp) -> Scene {
        let shown = super::Shown { list: vcx };
        crate::model::build_fsn(&shown, tree, now, &self.pruned_owners(vcx, tree))
    }
}

impl Scape {
    /// Selects the object of block `b` alone (the shown folder's platform: nothing) and flies it to the middle of the
    /// view, looking the same way.
    pub(super) fn go_to(&mut self, vcx: &mut ViewMut<'_>, b: BlockId, cx: &mut App) {
        self.picked.select_block(vcx, &self.stage.scene, b);
        // The camera does not chase what it already flies to.
        self.placed.follows_cursor(vcx.core);
        let to = ScapeMode::Fsn.focus(&self.stage.scene, b, &self.rig.camera);
        self.rig.fly(to, vcx.host().settings(cx));
        vcx.notify();
    }

    /// Goes to the block `target` finds from the current one (an arrow key's step, the next match), while the scene
    /// is the one of the list as it is now (an older one would name other items; the next frame builds it).
    pub(super) fn jump(
        &mut self,
        vcx: &mut ViewMut<'_>,
        cx: &mut App,
        target: impl FnOnce(&Scene, &Beams, BlockId) -> Option<BlockId>,
    ) {
        let key = self.key(&vcx.read());
        if !self.stage.is_current(key) {
            return;
        }
        let current = self.stage.current(&vcx.read(), key, &self.picked);
        if let Some(b) = target(&self.stage.scene, &self.fx.beams, current) {
            vcx.core.viewport_mut().set_keyboard_focus(true);
            self.go_to(vcx, b, cx);
        }
    }

    /// A click on the wire of road member `member`: rides along it to the subfolder at its end, or back to the folder
    /// when the subfolder is where the user is; the wire joins the lit trail.
    pub(super) fn travel(&mut self, vcx: &mut ViewMut<'_>, member: MemberIx, cx: &mut App) {
        let scene = &self.stage.scene;
        let Some(road) = scene.road_with(member) else { return };
        let (m, parent) = (scene[member], scene[road].parent);
        let key = self.key(&vcx.read());
        let current = self.stage.current(&vcx.read(), key, &self.picked);
        let back = scene.group_of(current).is_some_and(|g| g.platform == m.block);
        let mut way = scene.way(&m).to_vec();
        let target = if back {
            way.reverse();
            parent
        } else {
            m.block
        };
        let to = ScapeMode::Fsn.focus(scene, target, &self.rig.camera);
        let base = (sm::TRAVEL_BASE + sm::TRAVEL_PER_UNIT.mul_f32(length(&way))).min(sm::TRAVEL_MAX);
        let duration = filemar_ui_base::anim::duration(base, vcx.host().settings(cx));
        let sight = Sight { stage: &self.stage, survey: &self.survey };
        if let (Some(folder), Some(sub)) =
            (sight.block_path(&vcx.read(), parent), sight.block_path(&vcx.read(), m.block))
        {
            self.fx.trail.note_step(TrailStep { folder, sub });
            self.fx.trail.rebuilt(&vcx.read(), sight);
        }
        self.picked.select_block(vcx, &self.stage.scene, target);
        self.placed.follows_cursor(vcx.core);
        self.rig.ride(Travel::new(self.rig.camera, to, way, filemar_ui_base::anim::now(), duration));
        vcx.notify();
    }

    /// A plain click in the FSN view, released on `owner`'s block (pressed on the already selected item
    /// `pending_single`): selects it and flies it to the middle of the view; on a wire, rides along it; on empty
    /// ground, lets the selection go.
    pub(super) fn click(
        &mut self,
        vcx: &mut ViewMut<'_>,
        owner: Option<Owner>,
        pending_single: Option<ItemRef>,
        p: V2,
        cx: &mut App,
    ) {
        if let Some(item) = pending_single.and_then(|r| vcx.core.content().resolve(r)) {
            vcx.core.sel_mut().select_only(item);
        }
        match owner.and_then(|o| self.stage.scene.block_of(o)) {
            Some(b) => self.go_to(vcx, b, cx),
            None => match pick_way(&self.stage.scene, &self.paint.projector(&self.rig.camera), p) {
                Some(member) => self.travel(vcx, member, cx),
                None => {
                    vcx.core.sel_mut().clear();
                    self.picked.clear();
                }
            },
        }
    }
}
