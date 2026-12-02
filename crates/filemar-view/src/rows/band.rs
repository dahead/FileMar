//! The rubber band over rows: its paint, and how it follows the pointer (selecting what it covers, scrolling while
//! the pointer is outside the body).

use super::{Frame, RowsCx};
use crate::core::ListCore;
use filemar_ui_base::geom::{Rect, V2};
use filemar_ui_base::text::Painter;
use filemar_ui_base::theme::metrics as m;
use std::time::Instant;

/// A rubber band being dragged.
pub struct Band {
    /// Content coordinates, so the band stays anchored while the list scrolls.
    start: V2,
    current: V2,
    /// Ctrl was held: the band toggles what it covers.
    toggle: bool,
}

impl Band {
    /// A band from content point `start` (`toggle`: Ctrl was held).
    pub fn new(start: V2, toggle: bool) -> Self {
        Band { start, current: start, toggle }
    }

    pub fn rect(&self) -> Rect {
        Rect::from_two_pos(self.start, self.current)
    }
}

impl RowsCx<'_, '_> {
    /// Paints the rubber band.
    pub fn paint_band(&self, painter: &mut Painter, frame: &Frame) {
        let core = &*self.vcx.core;
        let Some(band) = &core.pointer().band else { return };
        let rect = frame.screen_rect(band.rect());
        if rect.width() < 1.0 && rect.height() < 1.0 {
            return;
        }
        let p = core.palette();
        painter.clipped(frame.clip, |pt| {
            pt.rect(rect, 0.0, filemar_ui_base::text::faded(p.accent, 0.15));
            pt.stroke(rect, 0.0, 1.0, p.accent);
        });
    }
}

impl ListCore {
    /// The band follows the pointer `p` (window coordinates); the selection becomes the band start state plus the
    /// items inside.
    pub fn update_band(&mut self, p: V2) {
        // Keep the band inside the content (the pointer may be far outside the window).
        let content = self.viewport().to_content(p);
        let size =
            self.viewport().layout().content_size(self.shown().view().len(), self.viewport().scroll().viewport());
        let current = V2 { x: content.x.clamp(0.0, size.x), y: content.y.clamp(0.0, size.y) };
        let Some(band) = &mut self.pointer_mut().band else { return };
        band.current = current;
        let (rect, toggle) = (band.rect(), band.toggle);
        let mut rows = std::mem::take(&mut self.pointer_mut().rows);
        rows.clear();
        self.viewport().layout().rows_in(rect, self.shown().view().len(), |row| rows.push(self.shown().view()[row]));
        self.sel_mut().apply_band(rows.iter().copied(), toggle);
        self.pointer_mut().rows = rows;
    }

    /// Scrolls while the band's pointer is outside the body, faster the farther out it is; returns whether it
    /// scrolled (the paint asks for another frame then).
    pub fn band_autoscroll(&mut self) -> bool {
        if self.pointer().band.is_none() {
            return false;
        }
        let now = Instant::now();
        let dt = self.pointer().band_tick.map_or(0.0, |t| now.duration_since(t).as_secs_f32()).min(0.05);
        self.pointer_mut().band_tick = Some(now);
        let (p, clip) = (self.pointer().pos, self.viewport().body());
        let edge = |outside: f32| (outside / 48.0).clamp(0.2, 1.0) * m::AUTOSCROLL_SPEED * dt;
        let mut delta = V2::ZERO;
        if p.y < clip.top() {
            delta.y = edge(clip.top() - p.y);
        } else if p.y > clip.bottom() {
            delta.y = -edge(p.y - clip.bottom());
        }
        if p.x < clip.left() {
            delta.x = edge(clip.left() - p.x);
        } else if p.x > clip.right() {
            delta.x = -edge(p.x - clip.right());
        }
        let outside = delta != V2::ZERO || !clip.contains(p);
        if delta != V2::ZERO {
            let before = self.viewport().scroll().offset;
            self.viewport_mut().scroll_mut().by(delta);
            let origin = self.viewport().origin() - (self.viewport().scroll().offset - before);
            self.viewport_mut().set_origin(origin);
            self.update_band(p);
        }
        outside
    }
}
