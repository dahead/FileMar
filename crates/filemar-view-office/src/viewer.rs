//! The user in the office ([`Viewer`]): they stand at one of a few places ([`Stand`]), walk on from there with the
//! wheel, look around by dragging, and their head follows the mouse a little. Moving to another place takes a moment.

use crate::desk::{TABLE, placement};
use crate::model::{Arrangement, Base, Furnishing};
use crate::room::{BOARD_HEIGHT, BOARD_WIDTH, LEFT_WALL, SCREEN_SIZE, screen_front, screen_middle};
use filemar_core::keys::Key;
use filemar_ui_base::geom::{Rect, V2, v2};
use gpui::space::Camera;
use gpui::space::glam::{Affine3A, Vec2, Vec3};

/// The angle seen from the bottom to the top of the picture, in degrees.
const FIELD_OF_VIEW: f32 = 45.0;
/// Below this width over height the view is narrow, and the board is seen only in part.
const NARROW: f32 = 1.1;
/// How fast the viewer gets where they want: after 1 / this many seconds about two thirds of the way are gone.
const MOVE_RATE: f32 = 5.5;
const WALK_RATE: f32 = 9.0;
/// Closer than this (meters) to the goal, the viewer is there.
const ARRIVED: f32 = 0.0006;
/// How far (meters) one notch of the wheel goes for each meter of distance from the board, and the distance added.
const STRIDE: f32 = 0.1;
const STRIDE_FROM: f32 = 0.5;
/// Notches taken at once at most.
const MOST_NOTCHES: f32 = 2.0;
/// The room's part one can walk in.
const WALKABLE: (Vec3, Vec3) = (Vec3::new(-2.2, 0.3, 0.45), Vec3::new(3.1, 2.35, 4.3));
/// How far (radians) one looks around at most, as (to the left or down, to the right or up).
const LOOK_ASIDE: (f32, f32) = (-1.5, 1.2);
const LOOK_UP: (f32, f32) = (-0.7, 0.35);

/// A direction to turn to from where one stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    Left,
    Right,
    Up,
    Down,
}

impl Turn {
    /// Where an arrow key points.
    pub(crate) fn of(key: Key) -> Option<Turn> {
        match key {
            Key::ArrowLeft => Some(Turn::Left),
            Key::ArrowRight => Some(Turn::Right),
            Key::ArrowUp => Some(Turn::Up),
            Key::ArrowDown => Some(Turn::Down),
            _ => None,
        }
    }
}

/// A place in the room with something to look at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Stand {
    /// In front of the desk, with calendar and pinboard in view.
    #[default]
    Overview,
    /// Close to the pinboard.
    Pinboard,
    /// With the reading glasses on: closer to the pinboard, where the head goes along with the mouse.
    Reading,
    /// Bent over the desk with the papers on it.
    Desk,
    /// Close to one of the furnishings; before the monitor with the calendar still in view beside it.
    Near(Furnishing),
    /// So close to the monitor that its screen fills the picture.
    Screen,
    /// Looking under the desk.
    UnderDesk,
    /// Turned to the window.
    Window,
    /// Turned to the door and the light switch.
    Door,
}

impl Stand {
    /// The place one turns to; `None`: there is nothing more to see there.
    fn turned(self, turn: Turn) -> Option<Stand> {
        use Stand::*;
        match (self, turn) {
            (Screen, Turn::Down) => Some(Desk),
            (Screen, Turn::Left | Turn::Right | Turn::Up) => Some(Near(Furnishing::Monitor)),
            (Near(Furnishing::Monitor), Turn::Left) => Some(Window),
            (Near(Furnishing::Monitor), Turn::Right | Turn::Up) => Some(Overview),
            (Near(Furnishing::WallCalendar), Turn::Left) => Some(Window),
            (Near(Furnishing::WallCalendar), Turn::Right) => Some(Pinboard),
            (Near(thing), _) if thing.base() == Base::Floor => (turn != Turn::Down).then_some(UnderDesk),
            (Near(_), Turn::Up | Turn::Left | Turn::Right) => Some(Overview),
            (Near(_), Turn::Down) => Some(Desk),
            (Overview | Pinboard, Turn::Left) => Some(Near(Furnishing::WallCalendar)),
            (Overview, Turn::Right) => Some(Pinboard),
            (Desk | UnderDesk, Turn::Left) => Some(Window),
            (Pinboard | Desk | UnderDesk, Turn::Right) => Some(Door),
            // The glasses are taken off.
            (Reading, Turn::Left | Turn::Right | Turn::Up | Turn::Down) => Some(Pinboard),
            (Pinboard, Turn::Up) | (Desk, Turn::Up) => Some(Overview),
            (Window, Turn::Right) | (Door, Turn::Left) => Some(Overview),
            (Overview | Pinboard | Window | Door, Turn::Down) | (UnderDesk, Turn::Up) => Some(Desk),
            (Desk, Turn::Down) => Some(UnderDesk),
            (Overview | Window | Door, Turn::Up) | (UnderDesk, Turn::Down) => None,
            (Window, Turn::Left) | (Door, Turn::Right) => None,
        }
    }

    /// Whether the pointer at the picture's edge turns the viewer away, while they drag files or not.
    fn turns_at_edges(self, hand: Hand) -> bool {
        match self {
            // With the glasses on, the edges show the rest of the board.
            Stand::Reading => false,
            // What is at the edges of the screen is used, but files are taken from it to the desk.
            Stand::Screen => hand == Hand::Files,
            Stand::Overview | Stand::Pinboard | Stand::Desk | Stand::Near(_) => true,
            Stand::UnderDesk | Stand::Window | Stand::Door => true,
        }
    }

    /// Whether one uses the computer from here.
    pub(crate) fn is_at_computer(self) -> bool {
        matches!(self, Stand::Near(Furnishing::Monitor) | Stand::Screen)
    }

    /// Whether the wheel leads on from here: before the full screen it would only blur it.
    fn lets_walk(self) -> bool {
        self != Stand::Screen
    }

    /// Where the eyes are and look, for a picture `aspect` times as wide as high and the head turned to `head`
    /// (x to the right, y down, each from -1 to 1), with everything where `arrangement` has it.
    fn pose(self, aspect: f32, head: Vec2, arrangement: &Arrangement) -> Pose {
        let seen = 2.0 * (FIELD_OF_VIEW.to_radians() / 2.0).tan();
        let across = seen * aspect;
        let pose = |eye: [f32; 3], target: [f32; 3]| Pose { eye: eye.into(), target: target.into() };
        let board = Vec3::from(placement(Furnishing::Pinboard, arrangement).translation).with_z(0.0);
        match self {
            Stand::Overview => {
                /// How much higher than what they look at the eyes are, and how much lower they look.
                const OVER: f32 = 0.22;
                const BELOW: f32 = 0.06;
                let view = View { middle: Vec3::new(-0.3, 1.3, 0.0), size: v2(3.95, 1.75), least: 1.7 };
                let Pose { eye, target } = view.pose(across, seen, head);
                Pose { eye: eye + Vec3::Y * OVER, target: target - Vec3::Y * BELOW }
            }
            Stand::Pinboard | Stand::Near(Furnishing::Pinboard) => {
                View { middle: board, size: v2(2.05, 1.3), least: 1.0 }.pose(across, seen, head)
            }
            Stand::Near(Furnishing::WallCalendar) => {
                const BELOW: f32 = 0.03;
                let calendar = Vec3::from(placement(Furnishing::WallCalendar, arrangement).translation);
                View { middle: calendar - Vec3::Y * BELOW, size: v2(0.8, 1.42), least: 0.8 }.pose(across, seen, head)
            }
            Stand::Reading => {
                /// The part of the distance to the pinboard without the glasses.
                const PART: f32 = 0.5;
                /// How far (meters) one sees beyond the board's edges.
                const ASIDE: f32 = 0.12;
                const OVER: f32 = 0.1;
                let away = ((BOARD_WIDTH + 0.3) / across).max((BOARD_HEIGHT + 0.4) / seen).clamp(1.5, 3.9) * PART;
                let room = |size: f32, seen: f32, more: f32| ((size - seen) / 2.0 + more).max(0.0);
                let x = room(BOARD_WIDTH, away * across, ASIDE) * head.x;
                let y = -room(BOARD_HEIGHT, away * seen, OVER) * head.y;
                pose([x, y, away], [x, y, 0.0]).moved(board)
            }
            Stand::Near(Furnishing::Monitor) => {
                /// The part of the picture's width and height the screen takes, and how far it stays from the edge
                /// (radians). A narrow picture shows nothing but the screen.
                const PART: V2 = v2(0.46, 0.8);
                const NARROW_PART: f32 = 0.94;
                const EDGE: f32 = 0.035;
                const FAR: f32 = 2.0;
                let narrow = aspect < NARROW;
                let part = if narrow { NARROW_PART } else { PART.x };
                let away = (SCREEN_SIZE.x / part / across).max(SCREEN_SIZE.y / PART.y / seen);
                let monitor = placement(Furnishing::Monitor, arrangement);
                let front = screen_front(monitor);
                let (aside, up) = match narrow {
                    true => (0.0, -0.1),
                    false => ((across / 2.0).atan() - (SCREEN_SIZE.x / 2.0 / away).atan() - EDGE, 0.06),
                };
                let turned = (-front.x).atan2(front.z) + aside;
                let eye = screen_middle(monitor) + front * away + Vec3::Y * 0.09;
                Pose { eye, target: eye + Vec3::new(turned.sin() * FAR, up, -turned.cos() * FAR) }
            }
            Stand::Screen => {
                let away = (SCREEN_SIZE.x / across).max(SCREEN_SIZE.y / seen);
                let monitor = placement(Furnishing::Monitor, arrangement);
                let target = screen_middle(monitor);
                Pose { eye: target + screen_front(monitor) * away, target }
            }
            Stand::Desk => {
                /// The middle of the papers, how much of the desk is seen (across and up in the picture), and how
                /// far (radians) one looks down on it.
                const MIDDLE: Vec3 = Vec3::new(0.27, TABLE, 0.55);
                const SIZE: V2 = v2(1.72, 0.86);
                const DOWN: f32 = 0.977;
                /// Further off the eyes would be in the lamp. What a narrow picture has no room for then comes into
                /// view with the head.
                const FARTHEST: f32 = 1.45;
                let away = (SIZE.x / across).max(SIZE.y / seen).min(FARTHEST);
                let aside = ((SIZE.x - away * across) / 2.0).max(0.0) * head.x;
                let target = MIDDLE + Vec3::new(aside + head.x * 0.05, 0.0, head.y * 0.03);
                let above = Vec3::new(aside + head.x * 0.1, DOWN.sin() * away, DOWN.cos() * away);
                Pose { eye: MIDDLE + above, target }
            }
            Stand::Near(Furnishing::Timer) => {
                const EYE: Vec3 = Vec3::new(-0.04, 0.17, 0.31);
                const TARGET: Vec3 = Vec3::new(-0.045, 0.03, 0.02);
                /// How much further off a narrow picture is seen from, so that the key stays in it.
                const NARROW_AWAY: f32 = 1.5;
                let away = if aspect < NARROW { NARROW_AWAY } else { 1.0 };
                let sway = Vec3::new(head.x * 0.02, -head.y * 0.015, 0.0);
                let timer = placement(Furnishing::Timer, arrangement);
                let eye = timer.transform_point3(TARGET + (EYE - TARGET) * away + sway);
                Pose { eye, target: timer.transform_point3(TARGET) }
            }
            Stand::Near(thing) => {
                let CloseUp { height, away, up } = CloseUp::of(thing);
                let target = Vec3::from(placement(thing, arrangement).translation) + Vec3::Y * height;
                // Always from the user's side, however the thing is turned.
                let from = Vec3::new(head.x * 0.12, up - head.y * 0.08, 1.0).normalize();
                Pose { eye: target + from * away, target }
            }
            Stand::UnderDesk => pose([-0.2 + head.x * 0.1, 1.12, 2.65], [-0.2 + head.x * 0.25, 0.42, 0.4]),
            Stand::Window => pose([-0.35, 1.38, 2.1], [LEFT_WALL + 0.1 + head.x * 0.3, 1.36 - head.y * 0.15, 0.95]),
            Stand::Door => pose([0.55, 1.36, 2.2], [1.75 + head.x * 0.3, 1.2 - head.y * 0.15, 0.0]),
        }
    }
}

/// What the user has in their hand while the pointer moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hand {
    Free,
    /// Files they drag.
    Files,
}

/// A part of the wall to look at from straight before it.
struct View {
    middle: Vec3,
    size: V2,
    /// How close (meters) one goes at least.
    least: f32,
}

impl View {
    /// Where one sees all of it in a picture that takes in `across` and `seen` for each meter of distance. What a narrow
    /// picture has no room for comes into view with the head.
    fn pose(&self, across: f32, seen: f32, head: Vec2) -> Pose {
        const FARTHEST: f32 = 4.2;
        const SWAY: V2 = v2(0.08, 0.05);
        /// The part of the head's way the eyes' target goes along.
        const LOOK_ALONG: f32 = 0.25;
        let away = (self.size.x / across).max(self.size.y / seen).max(self.least).min(FARTHEST);
        let aside = ((self.size.x - away * across) / 2.0).max(0.0) * head.x;
        let eye = self.middle + Vec3::new(aside + head.x * SWAY.x, -head.y * SWAY.y, away);
        Pose { eye, target: self.middle + Vec3::X * (aside + head.x * SWAY.x * LOOK_ALONG) }
    }
}

/// How a thing is looked at from nearby.
struct CloseUp {
    /// The height of its middle over what it stands on, and how far from that the eyes are, in meters.
    height: f32,
    away: f32,
    /// How far above it the eyes are for each meter before it.
    up: f32,
}

impl CloseUp {
    fn of(thing: Furnishing) -> CloseUp {
        /// Something flat is looked at from above.
        const FLAT: f32 = 1.3;
        const UPRIGHT: f32 = 0.42;
        let (height, away, up) = match thing {
            Furnishing::Monitor => (0.34, 1.0, UPRIGHT),
            Furnishing::Keyboard => (0.01, 0.55, FLAT),
            Furnishing::Mouse => (0.015, 0.32, FLAT),
            Furnishing::Timer => (0.04, 0.35, UPRIGHT),
            Furnishing::Radio => (0.06, 0.45, UPRIGHT),
            Furnishing::StickyPad => (0.02, 0.38, FLAT),
            Furnishing::TearCalendar => (0.08, 0.4, UPRIGHT),
            Furnishing::DeskLamp => (0.2, 0.95, UPRIGHT),
            Furnishing::Plant => (0.1, 0.55, UPRIGHT),
            Furnishing::Cup => (0.045, 0.36, UPRIGHT),
            Furnishing::Water => (0.055, 0.36, UPRIGHT),
            Furnishing::Glasses => (0.02, 0.42, FLAT),
            Furnishing::TapeMeasure => (0.03, 0.3, UPRIGHT),
            Furnishing::FirstFrame | Furnishing::SecondFrame | Furnishing::ThirdFrame => (0.095, 0.4, UPRIGHT),
            Furnishing::Tower => (0.22, 1.0, UPRIGHT),
            Furnishing::Basket => (0.16, 0.85, UPRIGHT),
            Furnishing::WallCalendar => (0.0, 0.8, 0.0),
            Furnishing::Pinboard => (0.0, 1.5, 0.0),
            Furnishing::WallClock => (0.0, 0.7, 0.0),
            Furnishing::SeasonsPicture => (0.0, 0.75, 0.0),
        };
        CloseUp { height, away, up }
    }
}

/// Where the eyes are and what they look at.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    eye: Vec3,
    target: Vec3,
}

impl Pose {
    fn moved(self, by: Vec3) -> Pose {
        Pose { eye: self.eye + by, target: self.target + by }
    }

    /// The pose looking `look` further to the side and up.
    fn turned(self, look: Look) -> Pose {
        let ahead = self.target - self.eye;
        let far = ahead.length();
        let aside = ahead.x.atan2(-ahead.z) + look.aside;
        let up = (ahead.y / far).asin() + look.up;
        let towards = Vec3::new(aside.sin() * up.cos(), up.sin(), -aside.cos() * up.cos());
        Pose { eye: self.eye, target: self.eye + towards * far }
    }

    fn towards(self, goal: Pose, part: f32) -> Pose {
        let next = Pose { eye: self.eye.lerp(goal.eye, part), target: self.target.lerp(goal.target, part) };
        let there = next.eye.distance(goal.eye) < ARRIVED && next.target.distance(goal.target) < ARRIVED;
        if there { goal } else { next }
    }

    /// How far one who is here is on the way to `goal`.
    fn progress(self, goal: Pose) -> Progress {
        /// Closer than this (meters) the rest of the way is a few pixels.
        const SETTLES: f32 = 0.004;
        if self == goal {
            Progress::Arrived
        } else if self.eye.distance(goal.eye).max(self.target.distance(goal.target)) < SETTLES {
            Progress::Settling
        } else {
            Progress::Going
        }
    }
}

/// How far the viewer looks away from what their place shows, in radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Look {
    aside: f32,
    up: f32,
}

impl Look {
    /// Radians per pixel of dragging.
    const RATE: Vec2 = Vec2::new(0.0024, 0.002);

    /// The look that brings `place` into the middle of what is seen from `pose`, which this look led to.
    fn towards(self, pose: Pose, place: Vec3) -> Look {
        let angles = |ahead: Vec3| Vec2::new(ahead.x.atan2(-ahead.z), (ahead.y / ahead.length()).asin());
        let turn = angles(place - pose.eye) - angles(pose.target - pose.eye);
        Look {
            aside: (self.aside + turn.x).clamp(LOOK_ASIDE.0, LOOK_ASIDE.1),
            up: (self.up + turn.y).clamp(LOOK_UP.0, LOOK_UP.1),
        }
    }

    /// The look after the picture was dragged by `pixels`.
    pub(crate) fn dragged(self, pixels: Vec2) -> Look {
        Look {
            aside: (self.aside - pixels.x * Self::RATE.x).clamp(LOOK_ASIDE.0, LOOK_ASIDE.1),
            up: (self.up + pixels.y * Self::RATE.y).clamp(LOOK_UP.0, LOOK_UP.1),
        }
    }
}

/// Whether the viewer moves as one does or is at once where they go ("Reduce motion").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gait {
    Smooth,
    AtOnce,
}

/// How far the viewer is on their way to where they want to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Progress {
    Going,
    /// So close that one hardly sees them move any more.
    Settling,
    Arrived,
}

/// The user in the room.
#[derive(Default)]
pub(crate) struct Viewer {
    stand: Stand,
    look: Look,
    /// How far they walked from their place.
    walked: Vec3,
    /// Where the mouse draws the head: x to the right, y down, each from -1 to 1.
    head: Vec2,
    /// Where they are on the way to where they want to be, and the time of that; `None` before the first frame.
    now: Option<(Pose, f64)>,
    /// Where the things are they go to.
    arrangement: Arrangement,
}

impl Viewer {
    pub(crate) fn stand(&self) -> Stand {
        self.stand
    }

    pub(crate) fn look(&self) -> Look {
        self.look
    }

    /// Goes to `stand` and looks straight at what is there.
    pub(crate) fn go(&mut self, stand: Stand) {
        *self = Viewer { stand, head: self.head, now: self.now, arrangement: self.arrangement, ..Viewer::default() };
    }

    /// The things are where `arrangement` has them.
    pub(crate) fn find(&mut self, arrangement: Arrangement) {
        self.arrangement = arrangement;
    }

    /// Turns to what lies there; returns whether there is something.
    pub(crate) fn turn(&mut self, turn: Turn) -> bool {
        let next = self.stand.turned(turn);
        if let Some(stand) = next {
            self.go(stand);
        }
        next.is_some()
    }

    /// The pointer rests at the edge towards `turn` with this in the `hand`: turns there if that is meant.
    pub(crate) fn turn_at_edge(&mut self, turn: Turn, hand: Hand) {
        if self.is_settled() && self.stand.turns_at_edges(hand) {
            self.turn(turn);
        }
    }

    /// Whether they stand at their place, neither walked on nor turned away.
    pub(crate) fn is_settled(&self) -> bool {
        self.walked == Vec3::ZERO && self.look == Look::default()
    }

    pub(crate) fn look_to(&mut self, look: Look) {
        self.look = look;
    }

    /// The mouse is at `at` in the picture: x to the right, y down, each from -1 to 1.
    pub(crate) fn turn_head(&mut self, at: Vec2) {
        self.head = at.clamp(Vec2::NEG_ONE, Vec2::ONE);
    }

    /// Walks `notches` of the wheel along `towards`, or back, as far as the room allows.
    pub(crate) fn walk(&mut self, towards: Vec3, notches: f32, aspect: f32, gait: Gait) {
        let Some(towards) = towards.try_normalize().filter(|_| self.stand.lets_walk()) else { return };
        let from = self.goal(aspect, gait).eye;
        let mut length = notches.clamp(-MOST_NOTCHES, MOST_NOTCHES) * STRIDE * (from.z + STRIDE_FROM);
        let (low, high) = WALKABLE;
        for axis in 0..3 {
            let to = from[axis] + towards[axis] * length;
            let within = to.clamp(low[axis], high[axis]);
            if within != to {
                length = (within - from[axis]) / towards[axis];
            }
        }
        self.walked += towards * length;
    }

    /// Where they want to be.
    fn goal(&self, aspect: f32, gait: Gait) -> Pose {
        let head = match (gait, self.stand) {
            // With the glasses on, only the mouse leads over the board.
            (Gait::Smooth, _) | (Gait::AtOnce, Stand::Reading) => self.head,
            (Gait::AtOnce, _) => Vec2::ZERO,
        };
        self.stand.pose(aspect, head, &self.arrangement).moved(self.walked).turned(self.look)
    }

    /// Whether `place` is in view once they are where they go.
    pub(crate) fn sees(&self, place: Vec3, aspect: f32, gait: Gait) -> bool {
        /// What lies further from the picture's middle counts as out of view.
        const IN_VIEW: f32 = 0.92;
        let goal = self.goal(aspect, gait);
        Camera::new(goal.eye, goal.target, FIELD_OF_VIEW.to_radians())
            .and_then(|camera| camera.seen_at(place, aspect))
            .is_some_and(|at| at.abs().max_element() < IN_VIEW)
    }

    /// Turns to `place` unless it is in view.
    pub(crate) fn face(&mut self, place: Vec3, aspect: f32, gait: Gait) {
        if !self.sees(place, aspect, gait) {
            self.look = self.look.towards(self.goal(aspect, gait), place);
        }
    }

    /// Goes on until `now` (seconds).
    pub(crate) fn step(&mut self, now: f64, aspect: f32, gait: Gait) -> Progress {
        /// A longer pause between two frames counts as this long, so a hitch does not become a jump.
        const LONGEST_FRAME: f32 = 0.12;
        let goal = self.goal(aspect, gait);
        let pose = match (self.now, gait) {
            (Some((pose, since)), Gait::Smooth) => {
                let rate = if self.walked == Vec3::ZERO { MOVE_RATE } else { WALK_RATE };
                let seconds = ((now - since) as f32).clamp(0.0, LONGEST_FRAME);
                pose.towards(goal, 1.0 - (-seconds * rate).exp())
            }
            (None, _) | (_, Gait::AtOnce) => goal,
        };
        self.now = Some((pose, now));
        pose.progress(goal)
    }

    /// What they see; `None` before the first frame.
    pub(crate) fn camera(&self) -> Option<Camera> {
        let (pose, _) = self.now?;
        Camera::new(pose.eye, pose.target, FIELD_OF_VIEW.to_radians())
    }
}

/// Where the middle of a paper of `size` meters is held before the eyes of `camera`, so that it fills most of the picture
/// in `area`.
pub(crate) fn in_hand(camera: Camera, area: Rect, size: V2) -> Affine3A {
    /// The parts of the picture's width and height it takes at most.
    const PART: V2 = v2(0.9, 0.82);
    let seen = camera.half_size(area.width() / area.height()) * 2.0;
    let away = (size.x / PART.x / seen.x).max(size.y / PART.y / seen.y);
    Affine3A::from_mat4(camera.view()).inverse() * Affine3A::from_translation(Vec3::Z * -away)
}

/// Where a paper is held before the eyes of `camera` so that it takes `window`, a part of the picture in `area`: its
/// size in meters, and the placement of its middle.
pub(crate) fn before_eyes(camera: Camera, area: Rect, window: Rect) -> (V2, Affine3A) {
    /// How far (meters) from the eyes: nothing in the room comes closer to where they stand.
    const AWAY: f32 = 0.34;
    let seen = camera.half_size(area.width() / area.height()) * 2.0 * AWAY;
    let meters = |pixels: V2| v2(pixels.x / area.width() * seen.x, pixels.y / area.height() * seen.y);
    let aside = meters(window.center() - area.center());
    let eyes = Affine3A::from_mat4(camera.view()).inverse();
    (meters(window.size()), eyes * Affine3A::from_translation(Vec3::new(aside.x, -aside.y, -AWAY)))
}
