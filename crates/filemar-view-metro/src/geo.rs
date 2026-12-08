//! The map's geometry in one frame: where the layout's stations stand on screen (gliding to their places), how large
//! they are, the map's extent and what lies under a screen point. A read-only view over the plan, the camera, the
//! travel and the map's area, made where it is needed; it holds no state of its own.

use super::camera::Camera;
use super::plan::Plan;
use super::travel::Travel;
use crate::model::{MapPoint, StationId};
use crate::theme as tm;
use filemar_ui_base::axis::Orientation;
use filemar_ui_base::geom::{Rect, V2, v2};

/// A "+n" count on screen: its rectangle and the station it counts the left out subfolders of.
#[derive(Clone, Copy)]
pub(super) struct CountHit {
    pub(super) rect: Rect,
    pub(super) station: StationId,
}

#[derive(Clone, Copy)]
pub(super) struct Geo<'a> {
    pub(super) plan: &'a Plan,
    pub(super) camera: &'a Camera,
    pub(super) travel: &'a Travel,
    /// The map's area on screen (the view without the board).
    pub(super) area: Rect,
}

impl Geo<'_> {
    fn orientation(&self) -> Orientation {
        self.plan.orientation()
    }

    /// World point of layout point `p`.
    pub(super) fn world(&self, p: MapPoint) -> V2 {
        match self.orientation() {
            Orientation::Vertical => v2(p.b, p.d),
            Orientation::Horizontal => v2(p.d, p.b),
        }
    }

    /// Screen point of layout point `p`.
    pub(super) fn at(&self, p: MapPoint) -> V2 {
        self.camera.screen(self.area, self.world(p))
    }

    /// World point of station `s` at its place in the layout (not gliding).
    pub(super) fn place(&self, s: StationId) -> V2 {
        self.world(self.plan.map()[s].at)
    }

    /// Screen point of station `s` in this frame (gliding to its place).
    pub(super) fn station_screen(&self, s: StationId) -> V2 {
        self.at(self.travel.spot(self.plan.map(), s))
    }

    /// The radius of station `s` on screen.
    pub(super) fn station_radius(&self, s: StationId) -> f32 {
        tm::radius(self.plan.map()[s].kind) * self.camera.zoom
    }

    /// The map's extent in world coordinates (names and the "YOU" halo included).
    pub(super) fn bounds(&self) -> Rect {
        let m = self.plan.map();
        // Before the top: its name (left to right: beside it, else above it and the "YOU" tag); after the deepest
        // level: the names standing below their stations (left to right) or the halo of "YOU".
        let (before, after) = match self.orientation() {
            Orientation::Horizontal => (tm::TOP_RADIUS + tm::LABEL_GAP + tm::LABEL_MAX, tm::LABEL_MAX_HORIZONTAL),
            Orientation::Vertical => (tm::TOP_ROOM, tm::STOP_RADIUS * tm::YOU_HALO),
        };
        let pad = tm::STOP_RADIUS * tm::YOU_HALO;
        let a = self.world(MapPoint { d: -before, b: m.breadth.lo - pad });
        let b = self.world(MapPoint { d: m.depth() + after, b: m.breadth.hi + pad });
        Rect::from_two_pos(a, b)
    }

    /// The station under screen point `p`.
    pub(super) fn station_at(&self, p: V2) -> Option<StationId> {
        // A station whose folder is gone stays drawn until the next paint builds the map again: no target.
        let standing = self.plan.map().iter().filter(|(_, st)| st.node.is_some());
        standing.map(|(s, _)| s).find(|&s| {
            let r = self.station_radius(s) + tm::HIT_SLACK;
            let d = self.station_screen(s) - p;
            d.x * d.x + d.y * d.y <= r * r
        })
    }

    /// The station whose "+n" count is under screen point `p` (`counts`: the counts on screen).
    pub(super) fn count_at(&self, counts: &[CountHit], p: V2) -> Option<StationId> {
        let slack = v2(-tm::COUNT_SLACK, -tm::COUNT_SLACK);
        let here = |s: StationId| self.plan.map().get(s).is_some_and(|st| st.node.is_some());
        counts.iter().find(|c| here(c.station) && c.rect.shrink2(slack).contains(p)).map(|c| c.station)
    }

    /// Where the context menu opens below station `s`, if that is on the map.
    pub(super) fn below(&self, s: StationId) -> Option<gpui::Point<gpui::Pixels>> {
        let p = self.station_screen(s);
        let at = v2(p.x, p.y + self.station_radius(s));
        self.area.contains(at).then(|| at.to_point())
    }
}
