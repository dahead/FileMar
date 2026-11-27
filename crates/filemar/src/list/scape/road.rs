//! Roads in the landscape: the lines from a folder to its subfolders. The road under the pointer is lit; a click
//! chooses it, the camera flies to show it whole, it is drawn in front of the other lines and its subfolders'
//! names stand on it like street names. Esc or a click on empty ground lets it go. The choice survives scene
//! rebuilds through the folder the road starts at (blocks are numbered anew in every scene).

use super::super::FileList;
use super::super::geom::{V2, v2};
use super::super::text::Painter;
use crate::theme::scape::{self as sm, ScapeColors};
use filemar_core::scape::project::Projector;
use filemar_core::scape::scene::Owner;
use filemar_core::scape::view;
use gpui::Context;

/// The folder a chosen road starts at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RoadStart {
    Root,
    /// A listing item of this load generation.
    Item {
        item: u32,
        generation: u64,
    },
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
    pub chosen: Option<u32>,
    start: Option<RoadStart>,
    /// The road under the pointer.
    pub hovered: Option<u32>,
    /// The FSN view's wire under the pointer: road and member (a click rides along it).
    pub way: Option<(u32, usize)>,
}

impl FileList {
    /// The road with a line under the window point `p`.
    pub(super) fn scape_pick_road(&self, p: V2) -> Option<u32> {
        let pr = self.views.scape.projector();
        view::pick_road(&self.views.scape.scene, &pr, [p.x, p.y], sm::ROAD_PICK_PIXELS, sm::DRAW_DISTANCE)
    }

    /// The FSN view's wire under the window point `p`: road and member.
    pub(super) fn scape_pick_way(&self, p: V2) -> Option<(u32, usize)> {
        let pr = self.views.scape.projector();
        view::pick_way(&self.views.scape.scene, &pr, [p.x, p.y], sm::ROAD_PICK_PIXELS, sm::DRAW_DISTANCE)
    }

    /// Chooses `road` (`None`: lets the chosen one go) and flies to show it.
    pub(super) fn scape_choose_road(&mut self, road: Option<u32>, cx: &mut Context<Self>) {
        self.views.scape.roads.chosen = road;
        self.views.scape.roads.start = road.and_then(|r| self.scape_road_start(r));
        if let Some(r) = road {
            let to = view::road(&self.views.scape.scene, r);
            self.views.scape.fly(to, cx);
        }
        cx.notify();
    }

    fn scape_road_start(&self, road: u32) -> Option<RoadStart> {
        let parent = self.views.scape.scene.roads[road as usize].parent;
        Some(match self.views.scape.scene.blocks[parent as usize].owner {
            Owner::Root => RoadStart::Root,
            Owner::Row(row) => {
                RoadStart::Item { item: *self.core.view.get(row as usize)?, generation: self.core.load_generation }
            }
            Owner::Node(node) => RoadStart::Node { node, tree: self.views.scape.tree_version },
            Owner::Behind(_) => RoadStart::Parent,
        })
    }

    /// Finds the chosen road again in a rebuilt scene (lets it go when its folder is gone) and forgets the
    /// hovered one.
    pub(super) fn scape_roads_rebuilt(&mut self) {
        let s = &*self.views.scape;
        let owner = match s.roads.start {
            Some(RoadStart::Root) => Some(Owner::Root),
            Some(RoadStart::Item { item, generation }) if generation == self.core.load_generation => {
                super::super::selection::row_of(&self.core.view, item).map(|row| Owner::Row(row as u32))
            }
            Some(RoadStart::Node { node, tree }) if tree == s.tree_version => Some(Owner::Node(node)),
            Some(RoadStart::Parent) => Some(Owner::Behind(0)),
            _ => None,
        };
        let chosen = owner.and_then(|o| s.scene.block_of(o)).and_then(|b| s.scene.road_of(b));
        let start = chosen.and(s.roads.start);
        self.views.scape.roads = RoadState { chosen, start, hovered: None, way: None };
    }

    /// Whether block `b` is the platform of a subfolder along the chosen road (its name stands on the road).
    pub(super) fn scape_on_road(&self, b: u32) -> bool {
        let scene = &self.views.scape.scene;
        self.views
            .scape
            .roads
            .chosen
            .is_some_and(|r| scene.road_members(r).binary_search_by_key(&b, |m| m.block).is_ok())
    }

    /// Whether block `b` is the platform of the folder the chosen road starts at.
    pub(super) fn scape_road_parent(&self, b: u32) -> bool {
        self.views.scape.roads.chosen.is_some_and(|r| self.views.scape.scene.roads[r as usize].parent == b)
    }

    /// The names of the chosen road's subfolders on their stubs, far ones first so near ones stay readable;
    /// `order` is a buffer kept across frames.
    pub(super) fn paint_road_labels(
        &self,
        pt: &mut Painter,
        pr: &Projector,
        order: &mut Vec<(u32, f32)>,
        c: &ScapeColors,
    ) {
        let Some(r) = self.views.scape.roads.chosen else { return };
        let members = self.views.scape.scene.road_members(r);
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
            let Some(p) = pr.point(m.sign).filter(|p| self.views.scape.area.contains(v2(p[0], p[1]))) else { continue };
            let owner = self.views.scape.scene.blocks[m.block as usize].owner;
            let marked = self.views.scape.hovered == Some(m.block) || self.scape_is_selected(owner);
            let text = if marked { c.accent } else { c.label_text };
            super::paint::label(pt, self.scape_name(owner), v2(p[0], p[1]), text, c.label_bg, Some(c.road));
        }
    }
}
