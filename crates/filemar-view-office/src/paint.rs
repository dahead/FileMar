//! One frame of the office: the viewer goes on for the time since the last frame, and the room is painted as they see
//! it. Frames are asked for only while the viewer moves, and one when the light outside changes.

use crate::OfficeView;
use crate::model::Daylight;
use crate::room::Thing;
use crate::viewer::Gait;
use filemar_ui_base::anim::{self, Motion};
use filemar_ui_base::geom::{Rect, V2};
use filemar_view::view_cx::ViewMut;
use filemar_view::view_roles::{FrameInfo, ViewPaint};
use gpui::space::Ray;
use gpui::space::glam::Vec2;
use gpui::{App, Bounds, CursorStyle, Hitbox, Pixels, Window};

impl ViewPaint for OfficeView {
    fn paint(
        &mut self,
        vcx: &mut ViewMut<'_>,
        bounds: Bounds<Pixels>,
        frame: FrameInfo,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let area = Rect::from_bounds(bounds);
        vcx.core.viewport_mut().set_body(area);
        vcx.core.viewport_mut().set_origin(area.min);
        if !area.is_positive() {
            return;
        }
        if let Some(turn) = self.pointer.turn(frame.now)
            && self.viewer.is_settled()
        {
            self.viewer.turn(turn);
        }
        let moves = self.viewer.step(frame.now, aspect(area), gait(self.motion));
        let space = self.room.space(Daylight::now());
        if self.next_light.is_none_or(|at| frame.now >= at) {
            let wait = Daylight::lasts();
            self.next_light = Some(frame.now + wait.as_secs_f64());
            vcx.repaint_after(wait);
        }
        if let Some(camera) = self.viewer.camera() {
            window.paint_space(bounds, space, camera, Vec::new());
        }
        if let Some(cursor) = self.cursor(area) {
            window.set_cursor_style(cursor, &hitbox);
        }
        if moves || frame.more {
            anim::request_frame(window, cx);
        }
    }
}

impl OfficeView {
    /// The ray from the viewer's eyes to what is seen at the window point `at`.
    pub(crate) fn sight(&self, at: V2, area: Rect) -> Option<Ray> {
        let at = in_picture(at, area);
        Some(self.viewer.camera()?.ray(Vec2::new(at.x, -at.y), aspect(area)))
    }

    /// What a click at the window point `at` uses.
    pub(crate) fn thing_at(&self, at: V2, area: Rect) -> Option<Thing> {
        self.room.thing_at(self.sight(at, area)?)
    }

    fn cursor(&self, area: Rect) -> Option<CursorStyle> {
        if self.pointer.drags() {
            return Some(CursorStyle::ClosedHand);
        }
        let thing = self.thing_at(self.pointer.at()?, area)?;
        self.uses(thing).then_some(CursorStyle::PointingHand)
    }
}

/// How many times the picture is as wide as high.
pub(crate) fn aspect(area: Rect) -> f32 {
    area.width() / area.height()
}

/// Where the window point `at` lies in the picture: x to the right, y down, each from -1 to 1.
pub(crate) fn in_picture(at: V2, area: Rect) -> Vec2 {
    let from_middle = at - area.center();
    Vec2::new(from_middle.x / area.width(), from_middle.y / area.height()) * 2.0
}

pub(crate) fn gait(motion: Motion) -> Gait {
    if motion.transitions_off() { Gait::AtOnce } else { Gait::Smooth }
}
