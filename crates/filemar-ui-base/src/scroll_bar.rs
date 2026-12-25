//! A scroll bar with a channel and an arrow at each end ([`ChannelBar`]), as the looks with
//! [`ScrollForm::Channel`](crate::theme::look::ScrollForm) draw it: the drawn views and the dialogs' scroll areas paint
//! the same one.

use crate::axis::Axis;
use crate::geom::{Rect, V2, v2};
use crate::theme::Palette;
use crate::theme::look::{Bevel, Part, State};
use gpui::{App, Rgba, Window, fill};

/// An end of a scroll bar, and the arrow there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarEnd {
    /// The upper or left one.
    Start,
    /// The lower or right one.
    End,
}

/// Where the parts of a bar lie, in window coordinates.
#[derive(Clone, Copy, Debug)]
pub struct ChannelBar {
    pub axis: Axis,
    pub start_arrow: Rect,
    pub end_arrow: Rect,
    /// Between the arrows.
    pub track: Rect,
    /// `None`: nothing scrolls.
    pub thumb: Option<Rect>,
    /// The arrow held down.
    pub held: Option<BarEnd>,
}

/// Width of the line around every part, which neighbors share.
const LINE: f32 = 1.0;
/// The grip in the middle of the thumb: its lines, how long they are, and how far apart.
const GRIP_LINES: u8 = 4;
const GRIP_LENGTH: f32 = 7.0;
const GRIP_STEP: f32 = 2.0;
/// The arrow: so many lines of pixels, each two pixels longer than the one before.
const ARROW_LINES: u8 = 4;

impl ChannelBar {
    pub fn paint(&self, p: &Palette, window: &mut Window, cx: &mut App) {
        let state = if self.thumb.is_some() { State::Rest } else { State::Disabled };
        // Each part shares its line with the next one.
        let joined = |r: Rect| match self.axis {
            Axis::Vertical => Rect::from_min_max(r.min - v2(0.0, LINE), r.max + v2(0.0, LINE)),
            Axis::Horizontal => Rect::from_min_max(r.min - v2(LINE, 0.0), r.max + v2(LINE, 0.0)),
        };
        let track = p.surface(Part::ScrollTrack, state);
        // Behind another window the arrows do not show: one empty channel from end to end.
        if p.surface(Part::ScrollArrow, state).ink.is_some_and(|ink| ink.a == 0.0) {
            let whole = Rect::from_min_max(self.start_arrow.min, self.end_arrow.max);
            track.paint(whole.bounds(), 0.0, LINE, window, cx);
            return;
        }
        track.paint(joined(self.track).bounds(), 0.0, LINE, window, cx);
        for (end, at) in [(BarEnd::Start, self.start_arrow), (BarEnd::End, self.end_arrow)] {
            if !at.is_positive() {
                continue;
            }
            let state = if self.held == Some(end) { State::Pressed } else { state };
            let skin = p.surface(Part::ScrollArrow, state);
            skin.paint(at.bounds(), 0.0, LINE, window, cx);
            self.paint_arrow(at.center(), end, skin.ink_or(p.text), window);
        }
        if let Some(thumb) = self.thumb {
            let skin = p.surface(Part::ScrollBox, State::Rest);
            skin.paint(joined(thumb).bounds(), 0.0, LINE, window, cx);
            if let Some(bevel) = skin.bevel {
                self.paint_grip(thumb, bevel, window);
            }
        }
    }

    /// A point given along and across the bar.
    fn turned(&self, along: f32, across: f32) -> V2 {
        match self.axis {
            Axis::Vertical => v2(across, along),
            Axis::Horizontal => v2(along, across),
        }
    }

    fn paint_arrow(&self, center: V2, end: BarEnd, ink: Rgba, window: &mut Window) {
        let lines = f32::from(ARROW_LINES);
        let middle = v2(center.x.floor(), center.y.floor());
        for line in 0..ARROW_LINES {
            let line = f32::from(line);
            let half = match end {
                BarEnd::Start => line + 1.0,
                BarEnd::End => lines - line,
            };
            let from = middle + self.turned(line - lines / 2.0, -half);
            window.paint_quad(fill(Rect::from_min_size(from, self.turned(1.0, 2.0 * half)).bounds(), ink));
        }
    }

    fn paint_grip(&self, thumb: Rect, bevel: Bevel, window: &mut Window) {
        let center = thumb.center();
        let middle = v2(center.x.floor(), center.y.floor());
        let start = -f32::from(GRIP_LINES) * GRIP_STEP / 2.0;
        for line in 0..GRIP_LINES {
            let along = start + f32::from(line) * GRIP_STEP;
            // The shade lies one pixel further along and across than its light.
            for (color, off) in [(bevel.light, 0.0), (bevel.shade, 1.0)] {
                let from = middle + self.turned(along + off, off - (GRIP_LENGTH + 1.0) / 2.0);
                window.paint_quad(fill(Rect::from_min_size(from, self.turned(1.0, GRIP_LENGTH)).bounds(), color));
            }
        }
    }
}
