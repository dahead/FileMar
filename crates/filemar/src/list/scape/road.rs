//! Roads in the landscape: the lines from a folder to its subfolders. The road under the pointer is lit; a click
//! chooses it, the camera flies to show it whole, it is drawn in front of the other lines and its subfolders'
//! names stand on it like street names. Esc or a click on empty ground lets it go. The choice survives scene
//! rebuilds through the folder the road starts at (blocks are numbered anew in every scene).

use super::super::FileList;
use super::super::core::NamedRef;
use super::super::geom::{V2, v2};
use super::super::text::Painter;
use super::Scape;
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::theme::scape::{self as sm, ScapeColors};
use filemar_scenes::scape;
use filemar_scenes::scape::Owner;
use filemar_scenes::scape::Projector;
use gpui::Context;

/// The folder a chosen road starts at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RoadStart {
    Root,
    /// A listing item.
    Item(NamedRef),
    /// A scan node of this scan version.
    Node {
        node: u32,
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

impl Scape {
    /// The road with a line under the window point `p`.
    pub(super) fn pick_road(&self, p: V2) -> Option<u32> {
        let pr = self.projector();
        scape::pick_road(&self.stage.scene, &pr, [p.x, p.y], sm::ROAD_PICK_PIXELS, sm::DRAW_DISTANCE)
    }

    /// The FSN view's wire under the window point `p`: road and member.
    pub(super) fn pick_way(&self, p: V2) -> Option<(u32, usize)> {
        let pr = self.projector();
        scape::pick_way(&self.stage.scene, &pr, [p.x, p.y], sm::ROAD_PICK_PIXELS, sm::DRAW_DISTANCE)
    }

    /// Chooses `road` (`None`: lets the chosen one go) and flies to show it.
    pub(super) fn choose_road(&mut self, vcx: &mut ViewMut<'_>, road: Option<u32>, cx: &mut Context<FileList>) {
        self.fx.roads.chosen = road;
        self.fx.roads.start = road.and_then(|r| self.road_start(&vcx.read(), r));
        if let Some(r) = road {
            let to = scape::road_view(&self.stage.scene, r);
            self.fly(to, cx);
        }
        cx.notify();
    }

    fn road_start(&self, vcx: &ViewRead<'_>, road: u32) -> Option<RoadStart> {
        let parent = self.stage.scene.roads()[road as usize].parent;
        Some(match self.stage.scene.blocks()[parent as usize].owner {
            Owner::Root => RoadStart::Root,
            Owner::Row(row) => {
                RoadStart::Item(vcx.core.content().named_ref(*vcx.core.shown().view().get(row as usize)?))
            }
            Owner::Node(node) => RoadStart::Node { node, tree: self.survey.tree_version },
            Owner::Behind(_) => RoadStart::Parent,
        })
    }

    /// Finds the chosen road again in a rebuilt scene (lets it go when its folder is gone; a refresh that renumbers
    /// the items finds the folder again by its name) and forgets the hovered one.
    pub(super) fn roads_rebuilt(&mut self, vcx: &mut ViewMut<'_>) {
        let owner = match &mut self.fx.roads.start {
            Some(RoadStart::Root) => Some(Owner::Root),
            Some(RoadStart::Item(r)) => vcx
                .core
                .content_mut()
                .resolve_named(r)
                .and_then(|item| filemar_fs::listing::row_of(vcx.core.shown().view(), item))
                .map(|row| Owner::Row(row as u32)),
            Some(RoadStart::Node { node, tree }) if *tree == self.survey.tree_version => Some(Owner::Node(*node)),
            Some(RoadStart::Parent) => Some(Owner::Behind(0)),
            _ => None,
        };
        let chosen = owner.and_then(|o| self.stage.scene.block_of(o)).and_then(|b| self.stage.scene.road_of(b));
        let start = chosen.and(self.fx.roads.start);
        self.fx.roads = RoadState { chosen, start, hovered: None, way: None };
    }

    /// Whether block `b` is the platform of a subfolder along the chosen road (its name stands on the road).
    pub(super) fn on_road(&self, b: u32) -> bool {
        let scene = &self.stage.scene;
        self.fx.roads.chosen.is_some_and(|r| scene.road_members(r).binary_search_by_key(&b, |m| m.block).is_ok())
    }

    /// Whether block `b` is the platform of the folder the chosen road starts at.
    pub(super) fn road_parent(&self, b: u32) -> bool {
        self.fx.roads.chosen.is_some_and(|r| self.stage.scene.roads()[r as usize].parent == b)
    }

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
            let marked = self.hover.is_hovered(m.block) || self.is_selected(vcx, owner);
            let text = if marked { c.accent } else { c.label_text };
            super::paint::label(pt, self.name(vcx, owner), v2(p[0], p[1]), text, c.label_bg, Some(c.road));
        }
    }
}
