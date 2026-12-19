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

/// The camera: the level pixel at the image's top left (`None`: jump to the character), when it last moved (`None`:
/// it has settled; its own clock, as the player's `last` is already this frame's time when the camera follows), a
/// door's closing circle and the opening one after it (start time), and how far it is zoomed.
#[derive(Default)]
pub(crate) struct PlatCamera {
    pub(crate) cam: Option<V2>,
    pub(crate) zoom: super::zoom::LevelZoom,
    cam_at: Option<f64>,
    pub(crate) transition: Option<Transition>,
    pub(crate) opened: Option<f64>,
}

impl PlatCamera {
    /// Moves the camera towards the character `b` in a level `width` pixels wide, on an image of `(w, h)` pixels
    /// shown at `px` window pixels each (a look ahead where it walks); returns whether it still moves.
    /// Upright the camera holds the baseline a tile above the bottom bar, so the highest pedestal with its file and
    /// bell and the houses fit above it (the vertical budget of `model::terrain`); only where the view is too
    /// low for that does it follow the character up.
    pub(crate) fn follow(&mut self, (w, h): (f32, f32), px: f32, b: Body, width: f32, now: f64, reduce: bool) -> bool {
        let ahead = if b.vx().abs() > 0.5 { b.facing().sign() * tp::LOOK_AHEAD * T } else { 0.0 };
        let mut tx = b.x() * T + ahead - w / 2.0;
        tx = if width <= w { (width - w) / 2.0 } else { tx.clamp(0.0, width - w) };
        let px = px.max(0.01);
        let resting = crate::model::GROUND * T + T + tp::STRIP_HEIGHT / px - h;
        let head_room = b.y() * T - tp::HEAD_ROOM * T - tp::HUD_HEIGHT / px;
        let ty = resting.min(head_room);
        let dt = self.cam_at.map_or(1.0 / 60.0, |t| ((now - t) as f32).clamp(0.0, tp::STEP_MAX));
        let at = match self.cam {
            Some(cam) if !reduce => {
                let kx = 1.0 - (-tp::FOLLOW_X * dt).exp();
                let ky = 1.0 - (-tp::FOLLOW_Y * dt).exp();
                v2(cam.x + (tx - cam.x) * kx, cam.y + (ty - cam.y) * ky)
            }
            _ => v2(tx, ty),
        };
        let settled = (at.x - tx).abs() < 0.5 && (at.y - ty).abs() < 0.5;
        self.cam = Some(if settled { v2(tx, ty) } else { at });
        self.cam_at = (!settled).then_some(now);
        !settled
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
