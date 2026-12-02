//! The camera over the level and the door transition: the camera follows the character with a look ahead, a door
//! closes a circle around the character before the next level and opens it again once that is read.

use super::Then;
use crate::theme as tp;
use filemar_scenes::plat::{Body, TILE_PX};

const T: f32 = TILE_PX as f32;

/// The camera: the level pixel at the image's top left (`None`: jump to the character), when it last moved (`None`:
/// it has settled; its own clock, as the player's `last` is already this frame's time when the camera follows), a
/// door's closing circle (start time, what follows) and the opening one after it (start time).
#[derive(Default)]
pub(crate) struct PlatCamera {
    pub(crate) cam: Option<(f32, f32)>,
    cam_at: Option<f64>,
    pub(crate) transition: Option<(f64, Then)>,
    pub(crate) opened: Option<f64>,
}

impl PlatCamera {
    /// Moves the camera towards the character `b` in a level `width` pixels wide, on an image of `(w, h)` pixels
    /// shown at `px` window pixels each (a look ahead where it walks); returns whether it still moves.
    /// Upright the camera holds the baseline a tile above the bottom bar, so the highest pedestal with its file and
    /// bell and the houses fit above it (the vertical budget of core `plat::terrain`); only where the view is too
    /// low for that does it follow the character up.
    pub(crate) fn follow(&mut self, (w, h): (f32, f32), px: f32, b: Body, width: f32, now: f64, reduce: bool) -> bool {
        let ahead = if b.vx().abs() > 0.5 { b.facing() * tp::LOOK_AHEAD * T } else { 0.0 };
        let mut tx = b.x() * T + ahead - w / 2.0;
        tx = if width <= w { (width - w) / 2.0 } else { tx.clamp(0.0, width - w) };
        let px = px.max(0.01);
        let resting = filemar_scenes::plat::GROUND * T + T + tp::STRIP_HEIGHT / px - h;
        let head_room = b.y() * T - tp::HEAD_ROOM * T - tp::HUD_HEIGHT / px;
        let ty = resting.min(head_room);
        let dt = self.cam_at.map_or(1.0 / 60.0, |t| ((now - t) as f32).clamp(0.0, tp::STEP_MAX));
        let (cx, cy) = match self.cam {
            Some((cx, cy)) if !reduce => {
                let kx = 1.0 - (-tp::FOLLOW_X * dt).exp();
                let ky = 1.0 - (-tp::FOLLOW_Y * dt).exp();
                (cx + (tx - cx) * kx, cy + (ty - cy) * ky)
            }
            _ => (tx, ty),
        };
        let settled = (cx - tx).abs() < 0.5 && (cy - ty).abs() < 0.5;
        self.cam = Some(if settled { (tx, ty) } else { (cx, cy) });
        self.cam_at = (!settled).then_some(now);
        !settled
    }

    /// The door transition: the circle's opening (`None`: no transition) and whether it still moves (`loading`: the
    /// next folder is still read).
    pub(crate) fn iris(&mut self, loading: bool, now: f64, reduce: bool) -> (Option<f32>, bool) {
        if reduce {
            self.opened = None;
            return (None, self.transition.is_some());
        }
        if let Some((t0, _)) = &self.transition {
            let k = ((now - t0) as f32 / tp::IRIS).clamp(0.0, 1.0);
            return (Some(1.0 - k), true);
        }
        if let Some(t0) = self.opened {
            // A slow folder keeps a small circle around the character until it is read (no frames meanwhile).
            if loading {
                self.opened = Some(now);
                return (Some(tp::IRIS_WAITING), false);
            }
            let k = tp::IRIS_WAITING + ((now - t0) as f32 / tp::IRIS).clamp(0.0, 1.0) * (1.0 - tp::IRIS_WAITING);
            if k >= 1.0 {
                self.opened = None;
            }
            return (Some(k), true);
        }
        (None, false)
    }

    /// The closed door's transition is over at `now`: what follows it (the circle opens from here).
    pub(crate) fn closed(&mut self, now: f64) -> Option<Then> {
        let (t0, _) = self.transition.as_ref()?;
        if ((now - t0) as f32) < tp::IRIS {
            return None;
        }
        let (_, then) = self.transition.take()?;
        self.opened = Some(now);
        Some(then)
    }
}
