//! The camera over the level and the door transition: the camera follows the character with a look ahead, a door
//! closes a circle around the character before the next level and opens it again once that is read.

use super::Then;
use crate::model::{Body, TILE_PX};
use crate::theme as tp;
use filemar_ui_base::geom::{V2, v2};

const T: f32 = TILE_PX as f32;

/// A door's closing circle: when it started and what follows it.
pub(crate) struct Transition {
    pub(crate) started: f64,
    pub(crate) then: Then,
}

/// The door transition's circle this frame.
#[derive(Clone, Copy)]
pub(crate) struct Iris {
    /// How far the circle is open (1: fully, 0: closed; `None`: no transition).
    pub(crate) opening: Option<f32>,
    /// Whether it still moves.
    pub(crate) moving: bool,
}

/// What the view shows of the level at once: its size (level pixels) and how many window pixels each of them takes.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct LevelWindow {
    pub(crate) size: V2,
    pub(crate) px: f32,
}

impl LevelWindow {
    /// Where the camera wants to be for the character `b` in a level `width` pixels wide (a look ahead where it
    /// walks). Upright it holds the ground's top a tile above the bottom bar, so the files with their bells and the
    /// houses fit above it (the vertical budget of the pixel-size setting); only where the view is too low for that
    /// does it follow the character up.
    fn goal(self, b: Body, width: f32) -> V2 {
        let (w, h, px) = (self.size.x, self.size.y, self.px.max(0.01));
        let ahead = if b.vx().abs() > 0.5 { b.facing().sign() * tp::LOOK_AHEAD * T } else { 0.0 };
        let x = b.x() * T + ahead - w / 2.0;
        let x = if width <= w { (width - w) / 2.0 } else { x.clamp(0.0, width - w) };
        let resting = crate::model::GROUND * T + T + tp::STRIP_HEIGHT / px - h;
        let head_room = b.y() * T - tp::HEAD_ROOM * T - tp::HUD_HEIGHT / px;
        v2(x, resting.min(head_room))
    }
}

/// The camera: the level pixel at the image's top left (`None`: jump to the character), what the view showed when it
/// was placed there, when it last moved (`None`: it has settled; its own clock, as the player's `last` is already
/// this frame's time when the camera follows), a door's closing circle and the opening one after it (start time), and
/// how far it is zoomed and the size on its way there.
#[derive(Default)]
pub(crate) struct PlatCamera {
    pub(crate) cam: Option<V2>,
    pub(crate) zoom: super::zoom::LevelZoom,
    pub(crate) glide: super::zoom::ZoomGlide,
    window: Option<LevelWindow>,
    cam_at: Option<f64>,
    pub(crate) transition: Option<Transition>,
    pub(crate) opened: Option<f64>,
}

impl PlatCamera {
    /// Moves the camera towards the character `b` in a level `width` pixels wide, of which the view shows `window`;
    /// returns whether it still moves.
    pub(crate) fn follow(&mut self, window: LevelWindow, b: Body, width: f32, now: f64, reduce: bool) -> bool {
        let goal = window.goal(b, width);
        let dt = self.cam_at.map_or(1.0 / 60.0, |t| ((now - t) as f32).clamp(0.0, tp::STEP_MAX));
        let at = match self.kept(window, b, width) {
            Some(cam) if !reduce => {
                let kx = 1.0 - (-tp::FOLLOW_X * dt).exp();
                let ky = 1.0 - (-tp::FOLLOW_Y * dt).exp();
                v2(cam.x + (goal.x - cam.x) * kx, cam.y + (goal.y - cam.y) * ky)
            }
            _ => goal,
        };
        let settled = (at.x - goal.x).abs() < 0.5 && (at.y - goal.y).abs() < 0.5;
        self.cam = Some(if settled { goal } else { at });
        self.window = Some(window);
        self.cam_at = (!settled).then_some(now);
        !settled
    }

    /// The level point shown at the view's top left. At rest it is a whole level pixel, so the image's pixels lie on
    /// the screen's; while the zoom glides it is exact, as rounding to pixels of a changing size would tremble.
    pub(crate) fn corner(&self) -> V2 {
        let cam = self.cam.unwrap_or_default();
        if self.glide.is_moving() { cam } else { v2(cam.x.round(), cam.y.round()) }
    }

    /// The whole level pixel the image starts with: the corner's, or the one the corner lies in.
    pub(crate) fn image_corner(&self) -> V2 {
        let corner = self.corner();
        v2(corner.x.floor(), corner.y.floor())
    }

    /// The camera's place carried over to `window`: after a zoom or a change of the view's size it is as many window
    /// pixels away from its goal as before, so a settled camera stays settled and the character does not jump.
    fn kept(&self, window: LevelWindow, b: Body, width: f32) -> Option<V2> {
        let cam = self.cam?;
        let Some(before) = self.window.filter(|&before| before != window) else { return Some(cam) };
        let (was, goal) = (before.goal(b, width), window.goal(b, width));
        let k = before.px / window.px.max(0.01);
        Some(v2(goal.x + (cam.x - was.x) * k, goal.y + (cam.y - was.y) * k))
    }

    /// The door transition's circle at `now` (`loading`: the next folder is still read).
    pub(crate) fn iris(&mut self, loading: bool, now: f64, reduce: bool) -> Iris {
        if reduce {
            self.opened = None;
            return Iris { opening: None, moving: self.transition.is_some() };
        }
        if let Some(t) = &self.transition {
            let k = ((now - t.started) as f32 / tp::IRIS).clamp(0.0, 1.0);
            return Iris { opening: Some(1.0 - k), moving: true };
        }
        if let Some(t0) = self.opened {
            // A slow folder keeps a small circle around the character until it is read (no frames meanwhile).
            if loading {
                self.opened = Some(now);
                return Iris { opening: Some(tp::IRIS_WAITING), moving: false };
            }
            let k = tp::IRIS_WAITING + ((now - t0) as f32 / tp::IRIS).clamp(0.0, 1.0) * (1.0 - tp::IRIS_WAITING);
            if k >= 1.0 {
                self.opened = None;
            }
            return Iris { opening: Some(k), moving: true };
        }
        Iris { opening: None, moving: false }
    }

    /// The closed door's transition is over at `now`: what follows it (the circle opens from here).
    pub(crate) fn closed(&mut self, now: f64) -> Option<Then> {
        let closing = self.transition.take_if(|t| ((now - t.started) as f32) >= tp::IRIS)?;
        self.opened = Some(now);
        Some(closing.then)
    }
}
