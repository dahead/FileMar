//! Typed text for a focused terminal through the platform's input handler: plain characters, dead keys and input
//! methods (the text being composed is shown at the cursor until it is committed). The terminal has no editable
//! text of its own, so ranges are always empty and the candidate window opens at the cursor.

use super::session::TermSession;
use filemar_term::CellPos;
use gpui::{Bounds, Context, EntityInputHandler, Pixels, UTF16Selection, Window, point, size};
use std::ops::Range;

impl EntityInputHandler for TermSession {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        actual.replace(0..0);
        Some(String::new())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: 0..0, reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.view().marked().map(|m| 0..m.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.view_mut().set_marked(None);
        cx.notify();
    }

    fn replace_text_in_range(&mut self, _: Option<Range<usize>>, text: &str, _: &mut Window, cx: &mut Context<Self>) {
        self.view_mut().set_marked(None);
        self.typed(text.as_bytes().to_vec());
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.view_mut().set_marked((!text.is_empty()).then(|| text.to_owned()));
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let CellPos { row, col } = self.shell().term().cursor().pos;
        let (origin, cell) = (self.view().origin(), self.view().cell());
        let at = point(origin.x + cell.width * col as f32, origin.y + cell.height * row as f32);
        Some(Bounds::new(at, size(cell.width, cell.height)))
    }

    fn character_index_for_point(
        &mut self,
        _: gpui::Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}
