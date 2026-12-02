//! The map's geometry in one frame: where the layout's stations stand on screen (gliding to their places), how large
//! they are, the map's extent and what lies under a screen point. A read-only view over the plan, the camera, the
//! travel and the map's area, made where it is needed; it holds no state of its own.

use super::camera::Camera;
use super::plan::Plan;
use super::travel::Travel;
use crate::theme as tm;
use filemar_scenes::metro::{Orientation, StationKind};
use filemar_scenes::scape::NONE;
use filemar_ui_base::geom::{Rect, V2, v2};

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

    /// World point of layout point `(d, b)`.
    pub(super) fn world(&self, d: f32, b: f32) -> V2 {
        match self.orientation() {
            Orientation::TopDown => v2(b, d),
            Orientation::LeftRight => v2(d, b),
        }
    }

    /// Screen point of layout point `(d, b)`.
    pub(super) fn at(&self, d: f32, b: f32) -> V2 {
        self.camera.screen(self.area, self.world(d, b))
    }

    /// World point of station `s` at its place in the layout (not gliding).
    pub(super) fn place(&self, s: u32) -> V2 {
        let st = self.plan.map().stations[s as usize];
        self.world(st.d, st.b)
    }

    /// Screen point of station `s` in this frame (gliding to its place).
    pub(super) fn station_screen(&self, s: u32) -> V2 {
        let (d, b) = self.travel.spot(self.plan.map(), s);
        self.at(d, b)
    }

    /// The radius of station `s` on screen.
    pub(super) fn station_radius(&self, s: u32) -> f32 {
        let top = self.plan.map().stations[s as usize].kind == StationKind::Top;
        (if top { tm::TOP_RADIUS } else { tm::STOP_RADIUS }) * self.camera.zoom
    }

    /// The map's extent in world coordinates (names and the "YOU" halo included).
    pub(super) fn bounds(&self) -> Rect {
        let m = self.plan.map();
        let horizontal = self.orientation() == Orientation::LeftRight;
        // Before the top: its name (left to right: beside it, else above it and the "YOU" tag); after the deepest
        // level: the names standing below their stations (left to right) or the halo of "YOU".
        let before = if horizontal { tm::TOP_RADIUS + tm::LABEL_GAP + tm::LABEL_MAX } else { tm::TOP_ROOM };
        let after = if horizontal { tm::LABEL_MAX_HORIZONTAL } else { tm::STOP_RADIUS * tm::YOU_HALO };
        let (b0, b1) = m.breadth;
        let pad = tm::STOP_RADIUS * tm::YOU_HALO;
        let (a, b) = (self.world(-before, b0 - pad), self.world(m.depth() + after, b1 + pad));
        Rect::from_two_pos(a, b)
    }

    /// The station under screen point `p`.
    pub(super) fn station_at(&self, p: V2) -> Option<u32> {
        let stations = &self.plan.map().stations;
        // A station whose folder is gone stays drawn until the next paint builds the map again: no target.
        (0..stations.len() as u32).filter(|&s| stations[s as usize].node != NONE).find(|&s| {
            let r = self.station_radius(s) + tm::HIT_SLACK;
            let d = self.station_screen(s) - p;
            d.x * d.x + d.y * d.y <= r * r
        })
    }

    /// The station whose "+n" count is under screen point `p` (`counts`: the counts on screen with their stations).
    pub(super) fn count_at(&self, counts: &[(Rect, u32)], p: V2) -> Option<u32> {
        let slack = v2(-tm::COUNT_SLACK, -tm::COUNT_SLACK);
        let here = |s: u32| self.plan.map().stations.get(s as usize).is_some_and(|st| st.node != NONE);
        counts.iter().find(|(r, s)| here(*s) && r.shrink2(slack).contains(p)).map(|&(_, s)| s)
    }

    /// Where the context menu opens below station `s`, if that is on the map.
    pub(super) fn below(&self, s: u32) -> Option<gpui::Point<gpui::Pixels>> {
        let p = self.station_screen(s);
        let at = v2(p.x, p.y + self.station_radius(s));
        self.area.contains(at).then(|| at.to_point())
    }
}
