//! Roads in the landscape: the lines from a folder to its subfolders. The road under the pointer is lit; a click
//! chooses it, the camera flies to show it whole, it is drawn in front of the other lines and its subfolders'
//! names stand on it like street names. Esc or a click on empty ground lets it go. The choice survives scene
//! rebuilds through the folder the road starts at (blocks are numbered anew in every scene).

use super::paint::Frame;
use super::{Scape, Sight};
use crate::model;
use crate::model::Projector;
use crate::model::{Behind, BlockId, MemberIx, Owner, RoadId, Scene, Seen};
use crate::screen::v2_of;
use crate::theme::{self as sm, ScapeColors};
use filemar_fs::tree::NodeId;
use filemar_ui_base::geom::V2;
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
    pub(crate) chosen: Option<RoadId>,
    start: Option<RoadStart>,
    /// The line under the pointer.
    pub(crate) under: Option<LineUnder>,
}

/// A line on the ground under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LineUnder {
    /// A road of the landscape (a click chooses it).
    Road(RoadId),
    /// A wire of the FSN view: the road member it leads to (a click rides along it).
    Wire(MemberIx),
}

impl LineUnder {
    /// The road under the pointer.
    pub(super) fn road(self) -> Option<RoadId> {
        match self {
            LineUnder::Road(road) => Some(road),
            LineUnder::Wire(_) => None,
        }
    }

    /// The wire under the pointer.
    pub(super) fn wire(self) -> Option<MemberIx> {
        match self {
            LineUnder::Wire(member) => Some(member),
            LineUnder::Road(_) => None,
        }
    }
}

/// The road of `scene` with a line under the window point `p`, seen through `pr`.
pub(super) fn pick_road(scene: &Scene, pr: &Projector, p: V2) -> Option<RoadId> {
    model::pick_road(scene, pr, [p.x, p.y], sm::ROAD_PICK_PIXELS, sm::DRAW_DISTANCE)
}

/// The FSN view's wire of `scene` under the window point `p`, seen through `pr`: the road member it leads to.
pub(super) fn pick_way(scene: &Scene, pr: &Projector, p: V2) -> Option<MemberIx> {
    model::pick_way(scene, pr, [p.x, p.y], sm::ROAD_PICK_PIXELS, sm::DRAW_DISTANCE)
}

impl RoadState {
    /// Chooses `road` of the scene (`None`: lets the chosen one go).
    fn choose(&mut self, vcx: &ViewRead<'_>, sight: Sight<'_>, road: Option<RoadId>) {
        self.chosen = road;
        self.start = road.and_then(|r| Self::road_start(vcx, sight, r));
    }

    fn road_start(vcx: &ViewRead<'_>, sight: Sight<'_>, road: RoadId) -> Option<RoadStart> {
        let scene = &sight.stage.scene;
        Some(match scene[scene[road].parent].owner {
            Owner::Root => RoadStart::Root,
            Owner::Row(row) => RoadStart::Item(vcx.core.content().named_ref(row.item(vcx.core.shown().view())?)),
            Owner::Node(node) => RoadStart::Node { node, tree: sight.survey.tree_version },
            Owner::Behind(Behind::Parent | Behind::Sibling(_) | Behind::File(_)) => RoadStart::Parent,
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
                .map(Owner::Row),
            Some(RoadStart::Node { node, tree }) => (*tree == tree_version).then_some(Owner::Node(*node)),
            Some(RoadStart::Parent) => Some(Owner::Behind(Behind::Parent)),
            None => None,
        };
        let chosen = owner.and_then(|o| scene.block_of(o)).and_then(|b| scene.road_of(b));
        let start = chosen.and(self.start);
        *self = RoadState { chosen, start, under: None };
    }

    /// Whether block `b` of `scene` is the platform of a subfolder along the chosen road (its name stands on it).
    pub(super) fn on_road(&self, scene: &Scene, b: BlockId) -> bool {
        self.chosen.is_some_and(|r| scene.road_members(r).binary_search_by_key(&b, |m| m.block).is_ok())
    }

    /// Whether block `b` of `scene` is the platform of the folder the chosen road starts at.
    pub(super) fn starts_at(&self, scene: &Scene, b: BlockId) -> bool {
        self.chosen.is_some_and(|r| scene[r].parent == b)
    }
}

impl Scape {
    /// Chooses `road` (`None`: lets the chosen one go) and flies to show it.
    pub(super) fn choose_road(&mut self, vcx: &mut ViewMut<'_>, road: Option<RoadId>, cx: &mut App) {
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
        order: &mut Vec<Seen<MemberIx>>,
        c: &ScapeColors,
    ) {
        let Some(r) = self.fx.roads.chosen else { return };
        let scene = &self.stage.scene;
        let eye = pr.eye();
        order.clear();
        for i in scene.road_member_ids(r) {
            let dist = scene[i].sign.distance(eye);
            if dist <= sm::DRAW_DISTANCE {
                order.push(Seen { what: i, dist });
            }
        }
        order.sort_unstable_by(|a, b| b.dist.total_cmp(&a.dist));
        for seen in order.iter() {
            let m = scene[seen.what];
            let Some(p) = pr.point(m.sign).map(v2_of).filter(|&p| self.paint.area.contains(p)) else { continue };
            let owner = scene[m.block].owner;
            let marked = self.hover.is_hovered(m.block) || self.picked.is_selected(vcx, owner);
            let text = if marked { c.accent } else { c.label_text };
            super::paint::label(pt, self.survey.name(vcx, owner), p, text, c.label_bg, Some(c.road));
        }
    }
}
