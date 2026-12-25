//! The room behind the window's panes, for looks that have a [`Stage`]: sheets of light seen through a camera that
//! follows the pointer. Only the camera moves, never a pane. It follows with an easing, comes back to the middle
//! when the pointer leaves the window, and asks for frames only until it has arrived.

use crate::app_state::settings_store::SettingsStore;
use filemar_core::settings::Parallax;
use filemar_ui_base::anim;
use filemar_ui_base::theme::{self, look::Stage};
use gpui::{
    Context, Entity, IntoElement, LayeredLight, MouseExitEvent, MouseMoveEvent, ParentElement as _, Pixels, Point,
    Render, Styled as _, Window, canvas, div, point,
};

/// How long the camera takes for about two thirds of the way to the pointer, in seconds.
const EASING: f32 = 0.09;
/// The share of the vertical way: rooms are wider than high, and the eye minds the vertical more.
const VERTICAL: f32 = 0.7;
/// Where the camera has arrived: the rest of the way moves nothing by as much as a quarter of a pixel.
const ARRIVED: f32 = 0.002;
/// The longest step in time, so that the camera does not jump after a pause.
const LONGEST_STEP: f32 = 0.05;

/// The camera, from -1 to 1 to the right and down.
#[derive(Default)]
struct Camera {
    at: Point<f32>,
    /// Where the pointer asks it to go.
    goal: Point<f32>,
    /// When it last moved; `None`: it rests.
    moved: Option<f64>,
}

impl Camera {
    /// Aims at the pointer at `pointer` in `window`.
    fn aim(&mut self, pointer: Point<Pixels>, window: &Window) {
        let size = window.viewport_size();
        let share = |at: Pixels, of: Pixels| (f32::from(at) / f32::from(of).max(1.0) * 2.0 - 1.0).clamp(-1.0, 1.0);
        self.goal = point(share(pointer.x, size.width), share(pointer.y, size.height) * VERTICAL);
    }

    fn has_arrived(&self) -> bool {
        (self.goal.x - self.at.x).abs() < ARRIVED && (self.goal.y - self.at.y).abs() < ARRIVED
    }

    /// Goes on towards its goal; returns whether there is way left.
    fn step(&mut self, now: f64) -> bool {
        if self.has_arrived() {
            self.moved = None;
            return false;
        }
        if let Some(moved) = self.moved {
            let share = 1.0 - (-((now - moved) as f32).min(LONGEST_STEP) / EASING).exp();
            self.at.x += (self.goal.x - self.at.x) * share;
            self.at.y += (self.goal.y - self.at.y) * share;
        }
        self.moved = Some(now);
        true
    }
}

/// The room and its camera, one for each window.
#[derive(Default)]
pub(super) struct Backdrop {
    camera: Camera,
}

impl Backdrop {
    /// Points the camera and asks for a frame if it has to move.
    fn follow(&mut self, aim: impl FnOnce(&mut Camera), cx: &mut Context<Self>) {
        aim(&mut self.camera);
        if !self.camera.has_arrived() {
            cx.notify();
        }
    }

    /// Follows the pointer from the next frame on.
    fn listen(this: &Entity<Self>, window: &mut Window) {
        let weak = this.downgrade();
        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
            if phase.capture() {
                let _ = weak.update(cx, |room, cx| room.follow(|camera| camera.aim(e.position, window), cx));
            }
        });
        let weak = this.downgrade();
        window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
            if phase.capture() {
                let _ = weak.update(cx, |room, cx| room.follow(|camera| camera.goal = Point::default(), cx));
            }
        });
    }
}

impl Render for Backdrop {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = SettingsStore::read(cx);
        let p = theme::palette_behind(settings.appearance.theme, window, cx);
        let parallax: Parallax = settings.appearance.parallax;
        let still = anim::transitions_off(settings) || parallax.share() == 0.0;
        let room = div().absolute().inset_0();
        let Some(Stage { sky, deep, lit, .. }) = p.stage() else { return room };
        if still {
            self.camera = Camera::default();
        } else if self.camera.step(anim::now()) {
            anim::request_frame(window, cx);
        }
        let camera = self.camera.at.map(|way| way * parallax.share());
        let room = room.bg(LayeredLight {
            sky,
            deep: deep.into(),
            lit: lit.into(),
            camera,
            scale_factor: window.scale_factor(),
        });
        if still {
            return room;
        }
        let this = cx.entity();
        room.child(canvas(|_, _, _| {}, move |_, (), window, _| Self::listen(&this, window)).size_0())
    }
}
