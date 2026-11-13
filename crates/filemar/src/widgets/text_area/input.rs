//! The platform input handler of a [`TextArea`] ([`EntityInputHandler`]): typed text, the IME's composition and
//! where the IME window goes. The platform counts in UTF-16 units, the editor in bytes.

use super::TextArea;
use super::history::{Change, Edit};
use gpui::{Bounds, Context, EntityInputHandler, Pixels, UTF16Selection, Window, point};
use std::ops::Range;

/// UTF-16 units of `bytes` (valid UTF-8): one per character, two for those outside the basic plane – counted from
/// the leading bytes, so a large text is counted quickly.
fn utf16_len(bytes: &[u8]) -> usize {
    bytes.iter().filter(|&&b| b & 0xC0 != 0x80).map(|&b| if b >= 0xF0 { 2 } else { 1 }).sum()
}

impl TextArea {
    fn offset_to_utf16(&self, offset: usize) -> usize {
        utf16_len(&self.text.as_bytes()[..offset.min(self.text.len())])
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf16 = 0;
        for (i, ch) in self.text.char_indices() {
            if utf16 >= offset {
                return i;
            }
            utf16 += ch.len_utf16();
        }
        self.text.len()
    }

    fn range_to_utf16(&self, r: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(r.start)..self.offset_to_utf16(r.end)
    }

    fn range_from_utf16(&self, r: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(r.start)..self.offset_from_utf16(r.end)
    }
}

impl EntityInputHandler for TextArea {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range);
        actual.replace(self.range_to_utf16(&range));
        Some(self.text[range].to_owned())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: self.range_to_utf16(&self.selected), reversed: self.reversed })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|r| self.range_to_utf16(r))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        // The composition stays as it is: a change like typed text.
        if let (Some(marked), Some((removed, before))) = (self.marked.take(), self.composing.take()) {
            let inserted = self.text[marked.clone()].to_owned();
            let change = Change { at: marked.start, removed, inserted, before, after: marked.end..marked.end };
            self.history.record(Edit::Other, change);
            self.changed(cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only {
            return;
        }
        let range =
            range.as_ref().map(|r| self.range_from_utf16(r)).or(self.marked.clone()).unwrap_or(self.selected.clone());
        // Line breaks typed or committed by an IME are the editor's own (`\n`).
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        self.marked = None;
        match self.composing.take() {
            // A committed composition is one step: from the text before it began to the committed text.
            Some((removed, before)) => {
                let end = range.start + text.len();
                let change = Change { at: range.start, removed, inserted: text.clone(), before, after: end..end };
                self.history.record(Edit::Other, change);
                self.replace(range, &text, cx);
            }
            None => self.edit(Edit::Typing, range, &text, cx),
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        new_selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only {
            return;
        }
        let range =
            range.as_ref().map(|r| self.range_from_utf16(r)).or(self.marked.clone()).unwrap_or(self.selected.clone());
        // The composition becomes one step when it is committed; while composing it changes the text directly.
        if self.composing.is_none() {
            self.composing = Some((self.text[range.clone()].to_owned(), self.selected.clone()));
        }
        self.text.replace_range(range.clone(), text);
        self.lines.replaced(range.clone(), text, self.text.len());
        self.marked = (!text.is_empty()).then(|| range.start..range.start + text.len());
        let caret = new_selected
            .as_ref()
            .map(|r| crate::widgets::text_input::utf16_range_in(text, r))
            .map(|r| r.start + range.start..r.end + range.start)
            .unwrap_or_else(|| range.start + text.len()..range.start + text.len());
        (self.selected, self.reversed, self.reveal) = (caret, false, true);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range_from_utf16(&range);
        let layout = self.layout.as_ref()?;
        let line = self.lines.line_of(range.start);
        let origin = layout.line_origin(line, self.scroll);
        let height = layout.line_height;
        let (a, b) = (self.x_of(range.start, window), self.x_of(range.end.max(range.start), window));
        Some(Bounds::from_corners(point(origin.x + a, origin.y), point(origin.x + b, origin.y + height)))
    }

    fn character_index_for_point(
        &mut self,
        p: gpui::Point<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let index = self.index_at(p, window);
        Some(self.offset_to_utf16(index))
    }
}

#[cfg(test)]
mod tests {
    use super::utf16_len;

    #[test]
    fn utf16_units_are_counted_from_bytes() {
        for s in ["", "abc", "äöü", "日本", "a😀b", "x\ny"] {
            assert_eq!(utf16_len(s.as_bytes()), s.encode_utf16().count(), "{s}");
        }
    }
}
