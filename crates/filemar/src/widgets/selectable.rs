//! Selectable read-only text (values in Properties, error texts): drag to select, double click selects all.
//! The text wraps like plain text. One [`Selectable`] entity per dialog or panel holds the selection; only one of
//! its labels has a selection at a time, and the owner tells its labels apart by a key type of its own. The owner
//! passes its key presses to [`handle_key`] (Ctrl+C / Ctrl+Insert copy, Ctrl+A selects all of the label), so the
//! keyboard focus stays where it is.

use filemar_core::keys::Key;
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::Palette;
use gpui::{
    App, ClipboardItem, Context, CursorStyle, Entity, HighlightStyle, InteractiveElement as _, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement as _, SharedString, Styled as _, StyledText, TextLayout,
    div,
};
use std::ops::Range;

/// The selection in one label of `K`.
struct Selection<K> {
    label: K,
    /// The label's text when the selection was made (a changed text drops the selection).
    text: SharedString,
    /// The selected bytes.
    range: Range<usize>,
    /// Where the drag started (byte offset) while the button is down.
    anchor: Option<usize>,
}

/// The selection of a group of labels, told apart by keys of type `K`.
pub(crate) struct Selectable<K> {
    selection: Option<Selection<K>>,
}

impl<K: Clone + PartialEq + 'static> Selectable<K> {
    pub(crate) fn new(_: &mut Context<Self>) -> Self {
        Selectable { selection: None }
    }

    /// Drops the selection.
    pub(crate) fn clear(&mut self, cx: &mut Context<Self>) {
        if self.selection.take().is_some() {
            cx.notify();
        }
    }

    fn select(
        &mut self,
        label: &K,
        text: &SharedString,
        range: Range<usize>,
        anchor: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        self.selection = Some(Selection { label: label.clone(), text: text.clone(), range, anchor });
        cx.notify();
    }

    /// The selected text, if any.
    fn selected_text(&self) -> Option<String> {
        match &self.selection {
            Some(s) if !s.range.is_empty() => Some(s.text[s.range.clone()].to_owned()),
            _ => None,
        }
    }
}

/// The byte offset in `layout` nearest to the pointer, on a character boundary of `text`.
fn offset_at(layout: &TextLayout, text: &str, position: gpui::Point<gpui::Pixels>) -> usize {
    let mut i = layout.index_for_position(position).unwrap_or_else(|closest| closest).min(text.len());
    while !text.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// A selectable label showing `text`; `id` tells the labels of one [`Selectable`] apart.
pub(crate) fn label<K: Clone + PartialEq + 'static>(
    selection: &Entity<Selectable<K>>,
    id: K,
    text: impl Into<SharedString>,
    p: &Palette,
    cx: &App,
) -> gpui::Div {
    let text: SharedString = text.into();
    let state = selection.read(cx);
    let range = match &state.selection {
        Some(s) if s.label == id && s.text == text && !s.range.is_empty() => Some(s.range.clone()),
        _ => None,
    };
    let highlight = HighlightStyle { background_color: Some(p.selection_tint().into()), ..Default::default() };
    let styled = StyledText::new(text.clone()).with_highlights(range.clone().map(|r| (r, highlight)));
    let layout = styled.layout().clone();
    let (down_sel, down_layout, down_text, down_id) = (selection.clone(), layout.clone(), text.clone(), id.clone());
    let (move_sel, move_layout, move_text, move_id) = (selection.clone(), layout, text.clone(), id.clone());
    let up_sel = selection.clone();
    div()
        .cursor(CursorStyle::IBeam)
        .child(styled)
        .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, _, cx: &mut App| {
            let at = offset_at(&down_layout, &down_text, e.position);
            down_sel.update(cx, |s, cx| {
                if e.click_count >= 2 {
                    s.select(&down_id, &down_text, 0..down_text.len(), None, cx);
                } else {
                    s.select(&down_id, &down_text, at..at, Some(at), cx);
                }
            });
        })
        .on_mouse_move(move |e: &MouseMoveEvent, _, cx: &mut App| {
            if e.pressed_button != Some(MouseButton::Left) {
                return;
            }
            let at = offset_at(&move_layout, &move_text, e.position);
            move_sel.update(cx, |s, cx| {
                let Some(anchor) = s.selection.as_ref().filter(|s| s.label == move_id).and_then(|s| s.anchor) else {
                    return;
                };
                s.select(&move_id, &move_text, anchor.min(at)..anchor.max(at), Some(anchor), cx);
            });
        })
        .on_mouse_up(MouseButton::Left, move |_, _, cx: &mut App| {
            up_sel.update(cx, |s, _| {
                if let Some(s) = &mut s.selection {
                    s.anchor = None;
                }
            })
        })
}

/// Ctrl+C / Ctrl+Insert (Cmd on a Mac) copies the selected text, Ctrl+A selects all of the label with the selection; returns
/// whether the key was used (the caller then stops its propagation).
pub(crate) fn handle_key<K: Clone + PartialEq + 'static>(
    selection: &Entity<Selectable<K>>,
    e: &KeyDownEvent,
    cx: &mut App,
) -> bool {
    let m = e.keystroke.modifiers;
    if !m.secondary(cx) || m.alt || m.shift {
        return false;
    }
    match Key::of(&e.keystroke) {
        Some(Key::C | Key::Insert) => match selection.read(cx).selected_text() {
            Some(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                true
            }
            None => false,
        },
        Some(Key::A) => selection.update(cx, |s, cx| match s.selection.take() {
            Some(Selection { label, text, .. }) => {
                s.select(&label, &text, 0..text.len(), None, cx);
                true
            }
            None => false,
        }),
        _ => false,
    }
}
