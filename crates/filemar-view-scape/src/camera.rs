//! The 3D view's camera ([`Rig`]): flights, rides, the glide after a prune, walking, the overview and the bird's-eye
//! view, and the wheel's dolly.

use super::Rig;
use super::input::Press;
use crate::theme as sm;
use filemar_core::settings::Settings;
use filemar_scenes::scape;
use filemar_scenes::scape::{Camera, Flight, Glide, Scene, Travel};
use filemar_ui_base::geom::Rect;

/// The overview of the shown folder's scene: the landscape's, or the FSN view's (`fsn`) fitted to the width of the
/// view's `area`.
pub(super) fn overview_pose(scene: &Scene, area: Rect, fsn: bool) -> Camera {
    if !fsn {
        return scape::overview(scene);
    }
    let aspect = if area.height() > 0.0 { area.width() / area.height() } else { 1.6 };
    scape::fsn_overview(scene, aspect)
}

impl Rig {
    /// Starts a flight of the camera to `to`.
    pub(super) fn fly(&mut self, to: Camera, settings: &Settings) {
        let duration = filemar_ui_base::anim::duration(sm::FLIGHT, settings);
        self.flight = Some(Flight::new(self.camera, to, filemar_ui_base::anim::now(), duration));
        (self.travel, self.moved, self.birds_eye) = (None, true, false);
    }

    /// Rides along a wire (`travel`, the FSN view).
    pub(super) fn ride(&mut self, travel: Travel) {
        self.travel = Some(travel);
        (self.flight, self.moved, self.birds_eye) = (None, true, false);
    }

    /// The user moved the camera.
    pub(super) fn user_moved(&mut self) {
        (self.flight, self.travel, self.moved, self.birds_eye) = (None, None, true, false);
    }

    /// The user turned the camera (pixels dragged).
    pub(super) fn turn(&mut self, dx: f32, dy: f32) {
        self.user_moved();
        self.camera = self.camera.turned(dx * sm::LOOK_PER_PIXEL, -dy * sm::LOOK_PER_PIXEL);
    }

    /// The camera stands at `to`, placed for a new folder: nothing moves, the user did not move it.
    pub(super) fn place(&mut self, to: Camera) {
        self.camera = to;
        (self.flight, self.travel, self.moved, self.birds_eye) = (None, None, false, false);
    }

    /// A rebuilt scene's overview `to`: an unmoved camera keeps to it while items stream in (a flight heads for it).
    pub(super) fn follow_overview(&mut self, to: Camera) {
        if self.moved {
            return;
        }
        match self.flight {
            Some(f) => self.flight = Some(f.retarget(to, filemar_ui_base::anim::now())),
            None => self.camera = to,
        }
    }

    /// The flight into a new folder from `start` to its overview `to`; not moved by the user, so the flight keeps
    /// heading for the overview while the items stream in.
    pub(super) fn arrive(&mut self, start: Camera, to: Camera, duration: f32) {
        self.camera = start;
        self.flight = Some(Flight::new(start, to, filemar_ui_base::anim::now(), duration));
        self.travel = None;
        self.moved = false;
    }

    /// The scene was rebuilt after a prune or unprune: the tree glides from where it stood in `old` into its new
    /// place in `scene`.
    pub(super) fn glide_from(&mut self, old: &Scene, scene: &mut Scene, settings: &Settings) {
        let duration = filemar_ui_base::anim::duration(sm::PRUNE_GLIDE, settings);
        let now = filemar_ui_base::anim::now();
        self.glide = Glide::new(old, scene, now, duration);
        if let Some(g) = &self.glide {
            g.apply(scene, now);
        }
    }

    /// Moves the camera along flights and walking (the keys count while `press` is the right button; Shift
    /// sprints) and `scene` along a glide; returns whether something keeps moving (another frame is needed).
    pub(super) fn tick(&mut self, scene: &mut Scene, press: Option<&Press>, shift: bool) -> bool {
        let now = filemar_ui_base::anim::now();
        if let Some(f) = self.flight {
            let (camera, done) = f.at(now);
            self.camera = camera;
            if done {
                self.flight = None;
            }
        }
        if let Some(t) = &self.travel {
            let (camera, done) = t.at(now);
            self.camera = camera;
            if done {
                self.travel = None;
            }
        }
        if let Some(g) = &self.glide
            && !g.apply(scene, now)
        {
            self.glide = None;
        }
        let dir = self.keys.walk_direction(press, &self.camera);
        let walking = dir != filemar_scenes::scape::Vec3::ZERO;
        if walking {
            let dt = self.last_step.map_or(0.0, |t| (now - t) as f32).min(0.1);
            let speed = sm::WALK_SPEED * if shift { sm::SPRINT_FACTOR } else { 1.0 };
            self.user_moved();
            self.camera = self.camera.moved(dir * (speed * dt));
            self.last_step = Some(now);
        } else {
            self.last_step = None;
        }
        self.flight.is_some() || self.travel.is_some() || self.glide.is_some() || walking
    }

    /// Moves the camera along its view by `notches` of the wheel (zoom: one each way).
    pub(super) fn dolly(&mut self, notches: f32) {
        self.user_moved();
        self.camera = self.camera.moved(self.camera.forward() * (notches * sm::WHEEL_STEP));
    }

    /// Flies to the bird's-eye view high above `scene` looking straight down, or back to the overview `overview`
    /// when the camera is already there.
    pub(super) fn toggle_birds_eye(&mut self, scene: &Scene, overview: Camera, settings: &Settings) {
        if self.birds_eye {
            return self.fly(overview, settings);
        }
        self.fly(scape::birds_eye(scene), settings);
        self.birds_eye = true;
    }

    /// Whether the camera is in (or flying to) the bird's-eye view.
    pub(super) fn in_birds_eye(&self) -> bool {
        self.birds_eye
    }
}
