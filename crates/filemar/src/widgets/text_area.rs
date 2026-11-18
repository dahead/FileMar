//! The multi-line mode of [`TextInput`] ([`TextInput::multiline`]), for lists with one entry per line (exclude
//! patterns). Enter starts a new line and Ctrl+Enter submits; Up / Down / Page Up / Page Down move between lines and
//! keep the column; Home / End go to the ends of the line (with Ctrl to the ends of the text). Lines do not wrap: they
//! move sideways together to keep the caret in view, and the field scrolls vertically with the overlay scroll bar
//! ([`super::scroll`]). Keys and the pointer shape the one line they need, so no layout of an older frame is used.

use super::text_element::{CARET, scroll_for};
use super::text_history::Edit;
use super::text_input::{InputEvent, TextInput};
use crate::theme::Palette;
use gpui::{
    App, Bounds, ContentMask, Element, ElementId, ElementInputHandler, Entity, GlobalElementId, Hsla, KeyDownEvent,
    LayoutId, PaintQuad, Pixels, Point, ScrollHandle, ShapedLine, SharedString, Style, TextRun, UnderlineStyle, Window,
    fill, point, px, relative, size,
};
use std::ops::Range;

/// The state of a multi-line field.
pub struct Area {
    /// Lines shown without scrolling (the field's height).
    pub rows: usize,
    pub(super) scroll: ScrollHandle,
    /// Where Up / Down aim, from the line's start: kept over several moves in a row, like editors do.
    pub(super) goal_x: Option<Pixels>,
    /// Caret and text length last scrolled into view: only a moved caret or a changed text scrolls the field, so
    /// the mouse wheel is free to look elsewhere.
    revealed: (usize, usize),
}

/// Byte range of the line around `offset`, without its line break.
pub(super) fn line_at(text: &str, offset: usize) -> Range<usize> {
    let start = text[..offset].rfind('\n').map_or(0, |i| i + 1);
    let end = text[offset..].find('\n').map_or(text.len(), |i| offset + i);
    start..end
}

/// Number of the line that holds `offset`.
pub(super) fn row_of(text: &str, offset: usize) -> usize {
    text.as_bytes()[..offset].iter().filter(|&&b| b == b'\n').count()
}

/// Byte range of line `row`; past the end the last line.
pub(super) fn line_range(text: &str, row: usize) -> Range<usize> {
    let mut start = 0;
    for _ in 0..row {
        match text[start..].find('\n') {
            Some(i) => start += i + 1,
            None => break,
        }
    }
    line_at(text, start)
}

/// The runs of the line `range` of the text: underlined where it overlaps the IME's `marked` text.
fn runs_for(range: &Range<usize>, marked: Option<&Range<usize>>, run: TextRun) -> Vec<TextRun> {
    let Some(m) = marked.filter(|m| m.start < range.end && m.end > range.start) else {
        return vec![TextRun { len: range.len(), ..run }];
    };
    let (a, b) = (m.start.max(range.start), m.end.min(range.end));
    let underline = Some(UnderlineStyle { color: Some(run.color), thickness: px(1.0), wavy: false });
    [
        TextRun { len: a - range.start, ..run.clone() },
        TextRun { len: b - a, underline, ..run.clone() },
        TextRun { len: range.end - b, ..run },
    ]
    .into_iter()
    .filter(|r| r.len > 0)
    .collect()
}

/// `text` (one line) shaped in the window's text style.
fn shape(text: &str, runs: &[TextRun], window: &Window) -> ShapedLine {
    let size = window.text_style().font_size.to_pixels(window.rem_size());
    window.text_system().shape_line(SharedString::from(text.to_owned()), size, runs, None)
}

/// `text` shaped for measuring (keys, pointer, IME).
fn measure(text: &str, window: &Window) -> ShapedLine {
    let style = window.text_style();
    let run = TextRun {
        len: text.len(),
        font: style.font(),
        color: style.color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    shape(text, &[run], window)
}

impl TextInput {
    /// A field of several lines, `rows` of them visible.
    pub fn multiline(mut self, rows: usize) -> Self {
        let scroll = ScrollHandle::new();
        self.area = Some(Area { rows: rows.max(1), scroll, goal_x: None, revealed: (usize::MAX, 0) });
        self
    }

    /// Lines visible without scrolling (1 for a one-line field).
    pub fn rows(&self) -> usize {
        self.area.as_ref().map_or(1, |a| a.rows)
    }

    /// The keys of a multi-line field; `true` when the key was handled here.
    pub(super) fn area_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut gpui::Context<Self>) -> bool {
        let Some(rows) = self.area.as_ref().map(|a| a.rows as isize) else { return false };
        let m = e.keystroke.modifiers;
        let key = e.keystroke.key.as_str();
        if m.alt || m.platform {
            return false;
        }
        match key {
            "enter" if m.control => cx.emit(InputEvent::Submit),
            "enter" => self.edit(Edit::Typing, self.selected.clone(), "\n", cx),
            "home" | "end" if !m.control => {
                let line = line_at(&self.content, self.cursor());
                let to = if key == "home" { line.start } else { line.end };
                if m.shift { self.select_to(to, cx) } else { self.move_to(to, cx) }
            }
            "up" if !m.control => self.move_lines(-1, m.shift, window, cx),
            "down" if !m.control => self.move_lines(1, m.shift, window, cx),
            "pageup" if !m.control => self.move_lines(-rows, m.shift, window, cx),
            "pagedown" if !m.control => self.move_lines(rows, m.shift, window, cx),
            _ => return false,
        }
        true
    }

    /// Moves the caret `by` lines (selecting with `shift`), aiming at the column it had before the first move.
    fn move_lines(&mut self, by: isize, shift: bool, window: &Window, cx: &mut gpui::Context<Self>) {
        let c = self.cursor();
        let row = row_of(&self.content, c);
        let last = row_of(&self.content, self.content.len());
        let goal = match self.area.as_ref().and_then(|a| a.goal_x) {
            Some(x) => x,
            None => {
                let line = line_at(&self.content, c);
                measure(&self.content[line.clone()], window).x_for_index(c - line.start)
            }
        };
        let to = if by < 0 && row == 0 {
            0
        } else if by > 0 && row == last {
            self.content.len()
        } else {
            let range = line_range(&self.content, row.saturating_add_signed(by).min(last));
            let line = measure(&self.content[range.clone()], window);
            self.char_floor(range.start + line.closest_index_for_x(goal))
        };
        if shift {
            self.select_to(to, cx)
        } else {
            self.move_to(to, cx)
        }
        if let Some(area) = self.area.as_mut() {
            area.goal_x = Some(goal);
        }
    }

    /// The text offset under the pointer in a multi-line field.
    pub(super) fn area_index_at(&self, position: Point<Pixels>, window: &Window) -> usize {
        let Some(bounds) = self.last_bounds else { return 0 };
        let row = (f32::from(position.y - bounds.top()) / f32::from(window.line_height())).floor().max(0.0);
        let range = line_range(&self.content, row as usize);
        let line = measure(&self.content[range.clone()], window);
        self.char_floor(range.start + line.closest_index_for_x(position.x - bounds.left() + self.scroll_x))
    }

    /// Where `range` (bytes) is drawn, for the IME's candidate window: its part on the first line it touches.
    pub(super) fn area_bounds_for(&self, range: Range<usize>, window: &Window) -> Option<Bounds<Pixels>> {
        let bounds = self.last_bounds?;
        let lh = window.line_height();
        let line = line_at(&self.content, range.start);
        let shaped = measure(&self.content[line.clone()], window);
        let left = bounds.left() - self.scroll_x;
        let top = bounds.top() + lh * row_of(&self.content, range.start) as f32;
        let end = range.end.min(line.end);
        Some(Bounds::from_corners(
            point(left + shaped.x_for_index(range.start - line.start), top),
            point(left + shaped.x_for_index(end - line.start), top + lh),
        ))
    }
}

/// The lines of a multi-line field; the owner puts it in a scroll container tracked by the field's handle.
pub struct AreaElement {
    pub input: Entity<TextInput>,
    pub palette: &'static Palette,
}

pub struct AreaPrepaint {
    /// Where the first line starts: the element's corner, moved sideways by the scroll offset.
    origin: Point<Pixels>,
    lines: Vec<ShapedLine>,
    selection: Vec<PaintQuad>,
    cursor: Option<PaintQuad>,
}

impl gpui::IntoElement for AreaElement {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for AreaElement {
    type RequestLayoutState = ();
    type PrepaintState = AreaPrepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let input = self.input.read(cx);
        let text = if input.content.is_empty() { input.placeholder.as_ref() } else { input.content.as_str() };
        let lines = text.bytes().filter(|&b| b == b'\n').count() + 1;
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = (window.line_height() * lines as f32).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> AreaPrepaint {
        let input = self.input.read(cx);
        let p = self.palette;
        let style = window.text_style();
        let lh = window.line_height();
        let empty = input.content.is_empty();
        let (text, color): (&str, Hsla) =
            if empty { (input.placeholder.as_ref(), p.text_tertiary.into()) } else { (&input.content, style.color) };
        let run =
            TextRun { len: 0, font: style.font(), color, background_color: None, underline: None, strikethrough: None };
        let marked = input.marked.as_ref().filter(|_| !empty);
        let mut lines = Vec::new();
        let mut ranges = Vec::new();
        let mut widest = px(0.);
        let mut start = 0;
        for part in text.split('\n') {
            let range = start..start + part.len();
            let line = shape(part, &runs_for(&range, marked, run.clone()), window);
            widest = widest.max(line.width);
            start = range.end + 1;
            lines.push(line);
            ranges.push(range);
        }
        let c = if empty { 0 } else { input.cursor() };
        let row = if empty { 0 } else { row_of(&input.content, c) };
        let caret_x = lines[row].x_for_index(c - ranges[row].start);
        let focused = input.focus.is_focused(window);
        let scroll = if empty || !focused {
            px(0.)
        } else {
            px(scroll_for(
                f32::from(input.scroll_x),
                f32::from(caret_x),
                f32::from(widest),
                f32::from(bounds.size.width),
            ))
        };
        let left = bounds.left() - scroll;
        let top = |i: usize| bounds.top() + lh * i as f32;
        let sel = &input.selected;
        let mut selection = Vec::new();
        if !empty && !sel.is_empty() {
            let mut tint = p.accent;
            tint.a = 0.35;
            // A selected line break shows as a narrow block after the line's end.
            let line_break = lh * 0.3;
            for (i, (range, line)) in ranges.iter().zip(&lines).enumerate() {
                if sel.start > range.end || sel.end <= range.start {
                    continue;
                }
                let a = line.x_for_index(sel.start.max(range.start) - range.start);
                let b = line.x_for_index(sel.end.min(range.end) - range.start)
                    + if sel.end > range.end { line_break } else { px(0.) };
                selection.push(fill(Bounds::from_corners(point(left + a, top(i)), point(left + b, top(i + 1))), tint));
            }
        }
        let cursor = (empty || sel.is_empty())
            .then(|| fill(Bounds::new(point(left + caret_x, top(row)), size(px(CARET), lh)), p.text));
        let area = input.area.as_ref().expect("a multi-line field");
        let view = area.scroll.bounds();
        let wanted = (c, input.content.len());
        let reveal = focused && area.revealed != wanted && view.size.height > px(0.);
        let mut scrolled = false;
        if reveal {
            let offset = area.scroll.offset();
            let y = super::focus::scrolled_into_view(
                f32::from(offset.y),
                f32::from(top(row) - view.top()),
                f32::from(lh),
                f32::from(view.size.height),
                f32::from(area.scroll.max_offset().y),
            );
            if y != f32::from(offset.y) {
                area.scroll.set_offset(point(offset.x, px(y)));
                scrolled = true;
            }
        }
        if input.scroll_x != scroll || input.was_focused != focused || reveal {
            // The whole field, not its long content, is what a dialog scrolls into view.
            let target = if view.size.height > px(0.) { view } else { bounds };
            self.input.update(cx, |input, _| {
                input.scroll_x = scroll;
                super::focus::reveal_on_focus(focused, &mut input.was_focused, target, window);
                if reveal && let Some(area) = input.area.as_mut() {
                    area.revealed = wanted;
                }
            });
        }
        if scrolled {
            crate::anim::request_frame(window, cx);
        }
        AreaPrepaint { origin: point(left, bounds.top()), lines, selection, cursor }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        pre: &mut AreaPrepaint,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.input.read(cx).focus.clone();
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.input.clone()), cx);
        let lh = window.line_height();
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for quad in pre.selection.drain(..) {
                window.paint_quad(quad);
            }
            for (i, line) in pre.lines.iter().enumerate() {
                let at = point(pre.origin.x, pre.origin.y + lh * i as f32);
                let _ = line.paint(at, lh, gpui::TextAlign::Left, None, window, cx);
            }
            if focus.is_focused(window)
                && let Some(cursor) = pre.cursor.take()
            {
                window.paint_quad(cursor);
            }
        });
        self.input.update(cx, |input, _| input.last_bounds = Some(bounds));
    }
}

#[cfg(test)]
mod tests {
    use super::{line_at, line_range, row_of};

    #[test]
    fn lines_are_found_by_offset_and_by_number() {
        let text = "a\n\nbc\nd";
        assert_eq!(line_at(text, 0), 0..1);
        assert_eq!(line_at(text, 1), 0..1);
        assert_eq!(line_at(text, 2), 2..2);
        assert_eq!(line_at(text, 4), 3..5);
        assert_eq!(line_at(text, text.len()), 6..7);
        assert_eq!([0, 2, 3, 6].map(|o| row_of(text, o)), [0, 1, 2, 3]);
        assert_eq!(line_range(text, 1), 2..2);
        assert_eq!(line_range(text, 3), 6..7);
        // Past the last line: the last line.
        assert_eq!(line_range(text, 9), 6..7);
        assert_eq!(line_range("", 2), 0..0);
        // A trailing line break starts an empty last line.
        assert_eq!(line_range("x\n", 1), 2..2);
    }
}
