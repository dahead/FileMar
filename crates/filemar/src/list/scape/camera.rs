//! The 3D view's camera: flights, walking, the overview and the bird's-eye view, and the wheel's dolly.

use super::super::FileList;
use super::super::geom::{Rect, v2};
use super::Scape;
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::shared::Shared;
use crate::theme::scape as sm;
use filemar_core::settings::ViewMode;
use filemar_scenes::scape;
use filemar_scenes::scape::{Camera, Flight};
use gpui::Context;

impl Scape {
    /// Starts a flight of the camera to `to`.
    pub(super) fn fly(&mut self, to: Camera, cx: &gpui::App) {
        let duration = crate::anim::duration(sm::FLIGHT, Shared::get(cx).settings());
        self.rig.flight = Some(Flight::new(self.rig.camera, to, crate::anim::now(), duration));
        (self.rig.travel, self.placed.moved, self.rig.birds_eye) = (None, true, false);
    }

    /// The user moved the camera.
    pub(super) fn user_moved(&mut self) {
        (self.rig.flight, self.rig.travel, self.placed.moved, self.rig.birds_eye) = (None, None, true, false);
    }

    /// Whether block `b` is well inside the view and not far away.
    pub(super) fn shows(&self, b: u32) -> bool {
        let block = &self.stage.scene.blocks()[b as usize];
        let center = block.aabb.center();
        if center.distance(self.rig.camera.pos) > 60.0 {
            return false;
        }
        let a = self.paint.area;
        let inner = Rect::from_center_size(a.center(), v2(a.width() * 0.8, a.height() * 0.8));
        self.projector().point(center).is_some_and(|p| inner.contains(v2(p[0], p[1])))
    }

    /// Moves the camera along flights and walking; returns whether it keeps moving (another frame is needed).
    pub(super) fn tick(&mut self, shift: bool) -> bool {
        let now = crate::anim::now();
        if let Some(f) = self.rig.flight {
            let (camera, done) = f.at(now);
            self.rig.camera = camera;
            if done {
                self.rig.flight = None;
            }
        }
        if let Some(t) = &self.rig.travel {
            let (camera, done) = t.at(now);
            self.rig.camera = camera;
            if done {
                self.rig.travel = None;
            }
        }
        if let Some(g) = &self.rig.glide
            && !g.apply(&mut self.stage.scene, now)
        {
            self.rig.glide = None;
        }
        let dir = self.rig.keys.walk_direction(self.drops.press(), &self.rig.camera);
        let walking = dir != filemar_scenes::scape::Vec3::ZERO;
        if walking {
            let dt = self.rig.last_step.map_or(0.0, |t| (now - t) as f32).min(0.1);
            let speed = sm::WALK_SPEED * if shift { sm::SPRINT_FACTOR } else { 1.0 };
            self.user_moved();
            self.rig.camera = self.rig.camera.moved(dir * (speed * dt));
            self.rig.last_step = Some(now);
        } else {
            self.rig.last_step = None;
        }
        self.rig.flight.is_some() || self.rig.travel.is_some() || self.rig.glide.is_some() || walking
    }

    /// The overview of the shown folder: the landscape's, or the FSN view's fitted to the view's width.
    pub(super) fn overview_pose(&self, vcx: &ViewRead<'_>) -> Camera {
        if vcx.core.mode() != ViewMode::Fsn {
            return scape::overview(&self.stage.scene);
        }
        let a = self.paint.area;
        let aspect = if a.height() > 0.0 { a.width() / a.height() } else { 1.6 };
        scape::fsn_overview(&self.stage.scene, aspect)
    }

    /// Zoom in the landscape: the camera moves forward (`true`) or back one step.
    pub(in crate::list) fn zoom_step(&mut self, forward: bool, cx: &mut Context<FileList>) {
        self.dolly(if forward { 1.0 } else { -1.0 }, cx);
    }

    pub(in crate::list) fn dolly(&mut self, notches: f32, cx: &mut Context<FileList>) {
        self.user_moved();
        self.rig.camera = self.rig.camera.moved(self.rig.camera.forward() * (notches * sm::WHEEL_STEP));
        cx.notify();
    }

    /// Flies back to the overview of the shown folder (Home).
    pub(in crate::list) fn overview(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        let to = self.overview_pose(&vcx.read());
        self.fly(to, cx);
        cx.notify();
    }

    /// Flies to the bird's-eye view, high above the shown folder looking straight down, or back to the overview
    /// when the camera is already there.
    pub(in crate::list) fn toggle_birds_eye(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        if !self.is_landscape(&vcx.read()) {
            return;
        }
        if self.rig.birds_eye {
            return self.overview(vcx, cx);
        }
        let to = scape::birds_eye(&self.stage.scene);
        self.fly(to, cx);
        self.rig.birds_eye = true;
        cx.notify();
    }

    /// Whether the landscape's camera is in (or flying to) the bird's-eye view.
    pub(in crate::list) fn in_birds_eye(&self, vcx: &ViewRead<'_>) -> bool {
        self.is_landscape(vcx) && self.rig.birds_eye
    }
}
