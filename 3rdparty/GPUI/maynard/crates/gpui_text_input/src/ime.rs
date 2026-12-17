//! The platform input handler of a [`TextInput`] ([`EntityInputHandler`]), through which typed text and input
//! method compositions arrive; it counts in UTF-16 units, the field in bytes.

use super::history::Edit;
use super::input::TextInput;
use super::utf16::{self, Utf16Offset};
use gpui::{Bounds, Context, EntityInputHandler, Pixels, UTF16Selection, Window};
use std::ops::Range;

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let text = self.parts().buffer.text();
        let range = utf16::bytes_in(text, &utf16::range_from_platform(&range));
        actual.replace(utf16::range_to_platform(&utf16::range_of_bytes(
            text, &range,
        )));
        Some(text[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let buffer = self.parts().buffer;
        let range =
            utf16::range_to_platform(&utf16::range_of_bytes(buffer.text(), &buffer.selected()));
        Some(UTF16Selection {
            range,
            reversed: buffer.reversed(),
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let buffer = self.parts().buffer;
        buffer
            .marked()
            .map(|r| utf16::range_to_platform(&utf16::range_of_bytes(buffer.text(), r)))
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.parts_mut().0.unmark();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let buffer = self.parts_mut().0;
        let range = range
            .as_ref()
            .map(|r| utf16::bytes_in(buffer.text(), &utf16::range_from_platform(r)))
            .or(buffer.marked().cloned())
            .unwrap_or(buffer.selected());
        // A composition was a step since it began.
        if buffer.marked().is_some() {
            buffer.replace(range, text);
        } else {
            buffer.edit(Edit::Typing, range, text);
        }
        self.edited(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        new_selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let buffer = self.parts_mut().0;
        let range = range
            .as_ref()
            .map(|r| utf16::bytes_in(buffer.text(), &utf16::range_from_platform(r)))
            .or(buffer.marked().cloned())
            .unwrap_or(buffer.selected());
        // The input method's caret counts in the composition (`text`), not in the whole field.
        let caret = new_selected
            .as_ref()
            .map(|r| utf16::bytes_in(text, &utf16::range_from_platform(r)));
        buffer.compose(range, text, caret);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let parts = self.parts();
        let range = utf16::bytes_in(parts.buffer.text(), &utf16::range_from_platform(&range));
        parts
            .shape
            .bounds_for(parts.buffer, parts.painted, range, bounds, window)
    }

    fn character_index_for_point(
        &mut self,
        p: gpui::Point<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let parts = self.parts();
        let index = parts
            .shape
            .character_at(parts.buffer, parts.painted, p, window)?;
        Some(Utf16Offset::of_byte(parts.buffer.text(), index).to_platform())
    }
}
