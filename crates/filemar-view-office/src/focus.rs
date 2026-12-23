//! What the keyboard is on ([`Stop`]): what is on the calendar and the board and the things in the room, one after the
//! other. The chosen one has a frame, which follows it while the viewer moves.

use crate::OfficeView;
use crate::board::{Pinboard, Pinned};
use crate::model::{DeskPaper, Furnishing, Paging, Sheet};
use crate::paint::{aspect, gait};
use crate::room::Thing;
use crate::viewer::Stand;
use crate::wall_calendar::CalendarUse;
use filemar_ui_base::geom::{Rect, V2, v2};
use gpui::space::glam::Vec3;
use gpui::{App, BorderStyle, Rgba, Window, px, quad};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Stop {
    /// A place on the calendar.
    Calendar(CalendarUse),
    /// Something on the pinboard.
    Board(Pinned),
    /// A paper on the desk.
    Document(DeskPaper),
    Thing(Thing),
}

/// The things of the room in the order the keyboard goes through them, after what hangs on the wall.
const THINGS: [Thing; 25] = [
    Thing::Standing(Furnishing::StickyPad),
    Thing::Standing(Furnishing::WallCalendar),
    Thing::Standing(Furnishing::Pinboard),
    Thing::Standing(Furnishing::WallClock),
    Thing::Standing(Furnishing::SeasonsPicture),
    Thing::Standing(Furnishing::Water),
    Thing::Standing(Furnishing::Cup),
    Thing::Standing(Furnishing::Glasses),
    Thing::Standing(Furnishing::Timer),
    Thing::WindingKey,
    Thing::Standing(Furnishing::Radio),
    Thing::Standing(Furnishing::TearCalendar),
    Thing::Standing(Furnishing::DeskLamp),
    Thing::Standing(Furnishing::Plant),
    Thing::Standing(Furnishing::Monitor),
    Thing::Standing(Furnishing::Keyboard),
    Thing::Standing(Furnishing::Mouse),
    Thing::Standing(Furnishing::TapeMeasure),
    Thing::Standing(Furnishing::FirstFrame),
    Thing::Standing(Furnishing::SecondFrame),
    Thing::Standing(Furnishing::ThirdFrame),
    Thing::Standing(Furnishing::Tower),
    Thing::Standing(Furnishing::Basket),
    Thing::Window,
    Thing::LightSwitch,
];

impl Stop {
    /// Where one goes to see it, if it is not in view.
    fn stand(&self) -> Stand {
        match self {
            Stop::Thing(Thing::Standing(Furnishing::Tower | Furnishing::Basket)) => Stand::UnderDesk,
            Stop::Thing(Thing::Window) => Stand::Window,
            Stop::Thing(Thing::LightSwitch) => Stand::Door,
            Stop::Calendar(_) => Stand::Near(Furnishing::WallCalendar),
            Stop::Document(_) => Stand::Desk,
            Stop::Thing(_) | Stop::Board(_) => Stand::Overview,
        }
    }

    /// The sheet that is thrown away with it.
    pub(crate) fn sheet(&self, board: &Pinboard, cx: &App) -> Option<Sheet> {
        match self {
            Stop::Calendar(place) => place.project().map(Sheet::Project),
            Stop::Board(pinned) => board.sheet_of(pinned, cx),
            Stop::Document(_) | Stop::Thing(_) => None,
        }
    }
}

impl OfficeView {
    fn stops(&self, cx: &App) -> Vec<Stop> {
        if self.is_placing() {
            let there = Furnishing::ALL.into_iter().filter(|thing| self.desk.has(*thing));
            return there.map(|thing| Stop::Thing(Thing::Standing(thing))).collect();
        }
        let things = THINGS.into_iter().filter(|thing| match thing {
            // They are on the user's nose.
            Thing::Standing(Furnishing::Glasses) => self.viewer.stand() != Stand::Reading,
            Thing::Standing(thing) => self.desk.has(*thing),
            _ => true,
        });
        let on_calendar = self.calendar.stops().into_iter().map(Stop::Calendar);
        let on_board = self.board.stops(cx).into_iter().map(Stop::Board);
        let on_desk = self.documents.stops().into_iter().map(Stop::Document);
        on_calendar.chain(on_board).chain(on_desk).chain(things.map(Stop::Thing)).collect()
    }

    /// Chooses the next or the one before; the first key starts at an end.
    pub(crate) fn choose_neighbor(&mut self, paging: Paging, area: Rect, cx: &App) {
        let stops = self.stops(cx);
        let at = self.chosen.as_ref().and_then(|chosen| stops.iter().position(|stop| stop == chosen));
        let next = match (at, paging) {
            (None, Paging::On) => self.first_stop(&stops),
            (None, Paging::Back) => stops.len() - 1,
            (Some(at), Paging::On) => (at + 1) % stops.len(),
            (Some(at), Paging::Back) => (at + stops.len() - 1) % stops.len(),
        };
        self.chosen = stops.into_iter().nth(next);
        self.see_chosen(area);
    }

    /// Where the keyboard begins: over the desk with its papers.
    fn first_stop(&self, stops: &[Stop]) -> usize {
        let is_seen_first = |stop: &Stop| self.viewer.stand() == Stand::Desk && stop.stand() == Stand::Desk;
        stops.iter().position(is_seen_first).unwrap_or(0)
    }

    /// Chooses what is left beside the chosen one, before that goes away.
    pub(crate) fn choose_beside(&mut self, cx: &App) {
        let stops = self.stops(cx);
        let at = self.chosen.as_ref().and_then(|chosen| stops.iter().position(|stop| stop == chosen));
        self.chosen = at.and_then(|at| stops.get(at + 1).or_else(|| stops.get(at.checked_sub(1)?)).cloned());
    }

    /// Goes to where the chosen one can be seen.
    fn see_chosen(&mut self, area: Rect) {
        let Some(chosen) = &self.chosen else { return };
        let points = self.points_of(chosen);
        let (low, high) = points
            .iter()
            .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(low, high), point| (low.min(*point), high.max(*point)));
        if points.is_empty() {
            return;
        }
        let (middle, stand) = ((low + high) / 2.0, chosen.stand());
        let (aspect, gait) = (aspect(area), gait(self.motion));
        if !self.viewer.sees(middle, aspect, gait) {
            self.viewer.go(stand);
            self.viewer.face(middle, aspect, gait);
        }
    }

    fn points_of(&self, stop: &Stop) -> Vec<Vec3> {
        match stop {
            // All of it moves together.
            Stop::Thing(Thing::Standing(thing)) if self.is_placing() => self.room.points_of(*thing),
            Stop::Thing(thing) => self.room.points(thing),
            Stop::Calendar(place) => self.calendar.corners(*place).map(Vec::from).unwrap_or_default(),
            Stop::Board(pinned) => self.room.points(&Thing::Pinned(pinned.clone())),
            Stop::Document(paper) => self.room.points(&Thing::Document(paper.clone())),
        }
    }

    /// Frames the chosen one in `color`, as it is seen in the picture in `area`, and while things are placed also the
    /// one in the hand or under the pointer.
    pub(crate) fn frame_chosen(&self, area: Rect, color: Rgba, window: &mut Window) {
        let under_pointer = || self.furnishing_at(self.sight(self.pointer.at()?, area)?);
        let touched = self.is_placing().then(|| self.desk.held().or_else(under_pointer)).flatten();
        let touched = touched.map(|thing| Stop::Thing(Thing::Standing(thing)));
        let chosen = self.chosen.as_ref().filter(|chosen| touched.as_ref() != Some(chosen));
        for stop in chosen.into_iter().chain(&touched) {
            self.frame(stop, area, color, window);
        }
    }

    fn frame(&self, stop: &Stop, area: Rect, color: Rgba, window: &mut Window) {
        const GAP: f32 = 5.0;
        const WIDTH: f32 = 3.0;
        const EDGE: f32 = 1.5;
        const RADIUS: f32 = 6.0;
        /// Around the frame, so that it is seen on a ground of its own color.
        const EDGE_COLOR: Rgba = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.85 };
        let Some(camera) = self.viewer.camera() else { return };
        let in_window = |point: Vec3| {
            let at = camera.seen_at(point, aspect(area))?;
            Some(area.center() + v2(at.x * area.width(), -at.y * area.height()) * 0.5)
        };
        let seen = self.points_of(stop).into_iter().filter_map(in_window);
        let around = seen.fold(None, |around: Option<(V2, V2)>, at| {
            let (low, high) = around.unwrap_or((at, at));
            Some((v2(low.x.min(at.x), low.y.min(at.y)), v2(high.x.max(at.x), high.y.max(at.y))))
        });
        let Some((low, high)) = around else { return };
        let gap = v2(GAP, GAP);
        let frame = Rect { min: low - gap, max: high + gap };
        let mut line = |more: f32, width: f32, color: Rgba| {
            let more = v2(more, more);
            let bounds = Rect { min: frame.min - more, max: frame.max + more }.bounds();
            let clear = gpui::transparent_black();
            window.paint_quad(quad(bounds, px(RADIUS), clear, px(width), color, BorderStyle::Solid));
        };
        line(EDGE, WIDTH + 2.0 * EDGE, EDGE_COLOR);
        line(0.0, WIDTH, color);
    }
}
