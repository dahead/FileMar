//! Roads in the landscape: the lines from a folder to its subfolders. The road under the pointer is lit; a click
//! chooses it, the camera flies to show it whole, it is drawn in front of the other lines and its subfolders'
//! names stand on it like street names. Esc or a click on empty ground lets it go. The choice survives scene
//! rebuilds through the folder the road starts at (blocks are numbered anew in every scene).

use super::paint::Frame;
use super::{Scape, Sight};
use crate::model;
use crate::model::Projector;
use crate::model::{Owner, Scene};
use crate::theme::{self as sm, ScapeColors};
use filemar_fs::tree::NodeId;
use filemar_ui_base::geom::{V2, v2};
use filemar_ui_base::text::Painter;
use filemar_view::core::NamedRef;
use filemar_view::view_cx::{ViewMut, ViewRead};
use gpui::App;

/// The folder a chosen road starts at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RoadStart {
    Root,
    /// A listing item.
    Item(NamedRef),
    /// A scan node of this scan version.
    Node {
        node: NodeId,
        tree: u64,
    },
    /// The parent folder in the hinterland.
    Parent,
}

#[derive(Default)]
pub(super) struct RoadState {
    /// The chosen road and the folder it starts at.
    pub(crate) chosen: Option<u32>,
    start: Option<RoadStart>,
    /// The road under the pointer.
    pub(crate) hovered: Option<u32>,
    /// The FSN view's wire under the pointer: road and member (a click rides along it).
    pub(crate) way: Option<(u32, usize)>,
}

/// The road of `scene` with a line under the window point `p`, seen through `pr`.
pub(super) fn pick_road(scene: &Scene, pr: &Projector, p: V2) -> Option<u32> {
    model::pick_road(scene, pr, [p.x, p.y], sm::ROAD_PICK_PIXELS, sm::DRAW_DISTANCE)
}

/// The FSN view's wire of `scene` under the window point `p`, seen through `pr`: road and member.
pub(super) fn pick_way(scene: &Scene, pr: &Projector, p: V2) -> Option<(u32, usize)> {
    model::pick_way(scene, pr, [p.x, p.y], sm::ROAD_PICK_PIXELS, sm::DRAW_DISTANCE)
}

impl RoadState {
    /// Chooses `road` of the scene (`None`: lets the chosen one go).
    fn choose(&mut self, vcx: &ViewRead<'_>, sight: Sight<'_>, road: Option<u32>) {
        self.chosen = road;
        self.start = road.and_then(|r| Self::road_start(vcx, sight, r));
    }

    fn road_start(vcx: &ViewRead<'_>, sight: Sight<'_>, road: u32) -> Option<RoadStart> {
        let scene = &sight.stage.scene;
        let parent = scene.roads()[road as usize].parent;
        Some(match scene.blocks()[parent as usize].owner {
            Owner::Root => RoadStart::Root,
            Owner::Row(row) => {
                RoadStart::Item(vcx.core.content().named_ref(*vcx.core.shown().view().get(row as usize)?))
            }
            Owner::Node(node) => RoadStart::Node { node, tree: sight.survey.tree_version },
            Owner::Behind(_) => RoadStart::Parent,
        })
    }

    /// Finds the chosen road again in the rebuilt `scene` (scan version `tree_version`; lets it go when its folder
    /// is gone; a refresh that renumbers the items finds the folder again by its name) and forgets the hovered one.
    pub(super) fn rebuilt(&mut self, vcx: &mut ViewMut<'_>, scene: &Scene, tree_version: u64) {
        let owner = match &mut self.start {
            Some(RoadStart::Root) => Some(Owner::Root),
            Some(RoadStart::Item(r)) => vcx
                .core
                .content_mut()
                .resolve_named(r)
                .and_then(|item| filemar_fs::listing::row_of(vcx.core.shown().view(), item))
                .map(|row| Owner::Row(row.as_usize() as u32)),
            Some(RoadStart::Node { node, tree }) if *tree == tree_version => Some(Owner::Node(*node)),
            Some(RoadStart::Parent) => Some(Owner::Behind(0)),
            _ => None,
        };
        let chosen = owner.and_then(|o| scene.block_of(o)).and_then(|b| scene.road_of(b));
        let start = chosen.and(self.start);
        *self = RoadState { chosen, start, hovered: None, way: None };
    }

    /// Whether block `b` of `scene` is the platform of a subfolder along the chosen road (its name stands on it).
    pub(super) fn on_road(&self, scene: &Scene, b: u32) -> bool {
        self.chosen.is_some_and(|r| scene.road_members(r).binary_search_by_key(&b, |m| m.block).is_ok())
    }

    /// Whether block `b` of `scene` is the platform of the folder the chosen road starts at.
    pub(super) fn starts_at(&self, scene: &Scene, b: u32) -> bool {
        self.chosen.is_some_and(|r| scene.roads()[r as usize].parent == b)
    }
}

impl Scape {
    /// Chooses `road` (`None`: lets the chosen one go) and flies to show it.
    pub(super) fn choose_road(&mut self, vcx: &mut ViewMut<'_>, road: Option<u32>, cx: &mut App) {
        let sight = Sight { stage: &self.stage, survey: &self.survey };
        self.fx.roads.choose(&vcx.read(), sight, road);
        if let Some(r) = road {
            let to = model::road_view(&self.stage.scene, r);
            self.rig.fly(to, vcx.host().settings(cx));
        }
        vcx.notify();
    }
}

impl Frame<'_> {
    /// The names of the chosen road's subfolders on their stubs, far ones first so near ones stay readable;
    /// `order` is a buffer kept across frames.
    pub(super) fn paint_road_labels(
        &self,
        vcx: &ViewRead<'_>,
        pt: &mut Painter,
        pr: &Projector,
        order: &mut Vec<(u32, f32)>,
        c: &ScapeColors,
    ) {
        let Some(r) = self.fx.roads.chosen else { return };
        let members = self.stage.scene.road_members(r);
        let eye = pr.eye();
        order.clear();
        for (i, m) in members.iter().enumerate() {
            let dist = m.sign.distance(eye);
            if dist <= sm::DRAW_DISTANCE {
                order.push((i as u32, dist));
            }
        }
        order.sort_unstable_by(|a, b| b.1.total_cmp(&a.1));
        for &(i, _) in order.iter() {
            let m = members[i as usize];
            let Some(p) = pr.point(m.sign).filter(|p| self.paint.area.contains(v2(p[0], p[1]))) else { continue };
            let owner = self.stage.scene.blocks()[m.block as usize].owner;
            let marked = self.hover.is_hovered(m.block) || self.picked.is_selected(vcx, owner);
            let text = if marked { c.accent } else { c.label_text };
            super::paint::label(pt, self.survey.name(vcx, owner), v2(p[0], p[1]), text, c.label_bg, Some(c.road));
        }
    }
}
