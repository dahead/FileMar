//! The 3D view's camera: flights, walking, the overview and the bird's-eye view, and the wheel's dolly.

use super::super::FileList;
use super::super::geom::{Rect, v2};
use super::Scape;
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::shared::Shared;
use crate::theme::scape as sm;
use filemar_core::scape::camera::{Camera, Flight};
use filemar_core::scape::view;
use filemar_core::settings::ViewMode;
use gpui::Context;

impl Scape {
    /// Starts a flight of the camera to `to`.
    pub(super) fn fly(&mut self, to: Camera, cx: &gpui::App) {
        let duration = crate::anim::duration(sm::FLIGHT, &Shared::get(cx).settings);
        self.flight = Some(Flight::new(self.camera, to, crate::anim::now(), duration));
        (self.travel, self.moved, self.birds_eye) = (None, true, false);
    }

    /// The user moved the camera.
    pub(super) fn user_moved(&mut self) {
        (self.flight, self.travel, self.moved, self.birds_eye) = (None, None, true, false);
    }

    /// Whether block `b` is well inside the view and not far away.
    pub(super) fn shows(&self, b: u32) -> bool {
        let block = &self.scene.blocks()[b as usize];
        let center = block.aabb.center();
        if center.distance(self.camera.pos) > 60.0 {
            return false;
        }
        let a = self.area;
        let inner = Rect::from_center_size(a.center(), v2(a.width() * 0.8, a.height() * 0.8));
        self.projector().point(center).is_some_and(|p| inner.contains(v2(p[0], p[1])))
    }

    /// Moves the camera along flights and walking; returns whether it keeps moving (another frame is needed).
    pub(super) fn tick(&mut self, shift: bool) -> bool {
        let now = crate::anim::now();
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
            && !g.apply(&mut self.scene, now)
        {
            self.glide = None;
        }
        let dir = self.input.walk_direction(&self.camera);
        let walking = dir != filemar_core::scape::math::Vec3::ZERO;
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

    /// The overview of the shown folder: the landscape's, or the FSN view's fitted to the view's width.
    pub(super) fn overview_pose(&self, vcx: &ViewRead<'_>) -> Camera {
        if vcx.core.mode() != ViewMode::Fsn {
            return view::overview(&self.scene);
        }
        let a = self.area;
        let aspect = if a.height() > 0.0 { a.width() / a.height() } else { 1.6 };
        view::fsn_overview(&self.scene, aspect)
    }

    /// Zoom in the landscape: the camera moves forward (`true`) or back one step.
    pub(in crate::list) fn zoom_step(&mut self, forward: bool, cx: &mut Context<FileList>) {
        self.dolly(if forward { 1.0 } else { -1.0 }, cx);
    }

    pub(in crate::list) fn dolly(&mut self, notches: f32, cx: &mut Context<FileList>) {
        self.user_moved();
        self.camera = self.camera.moved(self.camera.forward() * (notches * sm::WHEEL_STEP));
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
        if self.birds_eye {
            return self.overview(vcx, cx);
        }
        let to = view::birds_eye(&self.scene);
        self.fly(to, cx);
        self.birds_eye = true;
        cx.notify();
    }

    /// Whether the landscape's camera is in (or flying to) the bird's-eye view.
    pub(in crate::list) fn in_birds_eye(&self, vcx: &ViewRead<'_>) -> bool {
        self.is_landscape(vcx) && self.birds_eye
    }
}
