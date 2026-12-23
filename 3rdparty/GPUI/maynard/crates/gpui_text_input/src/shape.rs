//! The shape of a field: one line, several ([`super::TextInput::multiline`]) or one paragraph
//! that wraps ([`super::TextInput::paragraph`]). What differs between them –
//! where the pointer points, where a range is drawn, what pasted line breaks become – is asked of the shape.

use super::area::Area;
use super::buffer::EditBuffer;
use super::painted::{Painted, PaintedLine};
use super::paragraph::Paragraph;
use gpui::{Bounds, Pixels, Point, Window};
use std::ops::Range;

pub(super) enum Shape {
    Line(PaintedLine),
    Area(Area),
    Paragraph(Paragraph),
}

impl Shape {
    /// The wrapped text, if the field is a paragraph.
    pub(super) fn paragraph(&self) -> Option<&Paragraph> {
        match self {
            Shape::Line(_) | Shape::Area(_) => None,
            Shape::Paragraph(paragraph) => Some(paragraph),
        }
    }

    pub(super) fn paragraph_mut(&mut self) -> Option<&mut Paragraph> {
        match self {
            Shape::Line(_) | Shape::Area(_) => None,
            Shape::Paragraph(paragraph) => Some(paragraph),
        }
    }

    /// Lines visible without scrolling.
    pub(super) fn rows(&self) -> usize {
        match self {
            Shape::Line(_) | Shape::Paragraph(_) => 1,
            Shape::Area(area) => area.rows(),
        }
    }

    /// The multi-line state, if the field has several lines.
    pub(super) fn area(&self) -> Option<&Area> {
        match self {
            Shape::Line(_) | Shape::Paragraph(_) => None,
            Shape::Area(area) => Some(area),
        }
    }

    pub(super) fn area_mut(&mut self) -> Option<&mut Area> {
        match self {
            Shape::Line(_) | Shape::Paragraph(_) => None,
            Shape::Area(area) => Some(area),
        }
    }

    /// The painted line of a one-line field.
    pub(super) fn line_mut(&mut self) -> Option<&mut PaintedLine> {
        match self {
            Shape::Line(line) => Some(line),
            Shape::Area(_) | Shape::Paragraph(_) => None,
        }
    }

    /// The caret moved or the text changed: Up / Down aim at the new column.
    pub(super) fn forget_goal(&mut self) {
        match self {
            Shape::Line(_) => {}
            Shape::Area(area) => area.forget_goal(),
            Shape::Paragraph(paragraph) => paragraph.forget_goal(),
        }
    }

    /// `text` from the clipboard as it goes into the field: one kind of line break in several lines, none in one
    /// line or paragraph.
    pub(super) fn clean_paste(&self, text: &str) -> String {
        match self {
            Shape::Line(_) | Shape::Paragraph(_) => text.replace(['\r', '\n'], " "),
            Shape::Area(_) => text.replace("\r\n", "\n").replace('\r', "\n"),
        }
    }

    /// The text offset under the pointer.
    pub(super) fn index_at(
        &self,
        buffer: &EditBuffer,
        painted: &Painted,
        position: Point<Pixels>,
        window: &Window,
    ) -> usize {
        match self {
            Shape::Line(line) => line.index_at(buffer, painted, position),
            Shape::Area(area) => area.index_at(buffer, painted, position, window),
            Shape::Paragraph(paragraph) => paragraph.index_at(buffer, painted, position),
        }
    }

    /// Where the bytes `range` are drawn in the field at `bounds` (for the input method's candidate window).
    pub(super) fn bounds_for(
        &self,
        buffer: &EditBuffer,
        painted: &Painted,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &Window,
    ) -> Option<Bounds<Pixels>> {
        match self {
            Shape::Line(line) => line.bounds_for(painted, range, bounds),
            Shape::Area(area) => area.bounds_for(buffer, painted, range, window),
            Shape::Paragraph(paragraph) => paragraph.bounds_for(painted, range),
        }
    }

    /// The text offset of the character at window point `p`, if `p` is on the field.
    pub(super) fn character_at(
        &self,
        buffer: &EditBuffer,
        painted: &Painted,
        p: Point<Pixels>,
        window: &Window,
    ) -> Option<usize> {
        match self {
            Shape::Line(line) => line.character_at(buffer, painted, p),
            Shape::Area(area) => {
                painted.bounds()?.localize(&p)?;
                Some(area.index_at(buffer, painted, p, window))
            }
            Shape::Paragraph(paragraph) => {
                painted.bounds()?.localize(&p)?;
                Some(paragraph.index_at(buffer, painted, p))
            }
        }
    }
}
