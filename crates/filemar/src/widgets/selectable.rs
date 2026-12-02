//! Selectable read-only text (values in Properties, error texts): drag to select, double click selects all.
//! The text wraps like plain text. One [`Selectable`] entity per dialog or panel holds the selection; only one of
//! its labels has a selection at a time. The owner passes its key presses to [`handle_key`] (Ctrl+C / Ctrl+Insert
//! copy, Ctrl+A selects all of the label), so the keyboard focus stays where it is.

use filemar_ui_base::keys::Key;
use filemar_ui_base::theme::Palette;
use gpui::{
    App, ClipboardItem, Context, CursorStyle, Entity, HighlightStyle, InteractiveElement as _, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement as _, SharedString, Styled as _, StyledText, TextLayout,
    div,
};
use std::ops::Range;

/// The selection of a group of labels.
pub(crate) struct Selectable {
    /// The label with the selection, its text and the selected byte range.
    active: Option<(SharedString, SharedString, Range<usize>)>,
    /// Where the drag started (byte offset) while the button is down.
    anchor: Option<usize>,
}

impl Selectable {
    pub(crate) fn new(_: &mut Context<Self>) -> Self {
        Selectable { active: None, anchor: None }
    }

    /// Drops the selection.
    pub(crate) fn clear(&mut self, cx: &mut Context<Self>) {
        if self.active.take().is_some() {
            cx.notify();
        }
    }

    fn select(&mut self, id: &SharedString, text: &SharedString, range: Range<usize>, cx: &mut Context<Self>) {
        self.active = Some((id.clone(), text.clone(), range));
        cx.notify();
    }

    /// The selected text, if any.
    fn selected_text(&self) -> Option<String> {
        match &self.active {
            Some((_, text, range)) if !range.is_empty() => Some(text[range.clone()].to_owned()),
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

/// A selectable label showing `text`; `id` tells the labels of one [`Selectable`] apart (stable across frames).
pub(crate) fn label(
    selection: &Entity<Selectable>,
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    p: &Palette,
    cx: &App,
) -> gpui::Div {
    let (id, text): (SharedString, SharedString) = (id.into(), text.into());
    let state = selection.read(cx);
    let range = match &state.active {
        Some((active, shown, range)) if *active == id && *shown == text && !range.is_empty() => Some(range.clone()),
        _ => None,
    };
    let mut tint = p.accent;
    tint.a = 0.35;
    let highlight = HighlightStyle { background_color: Some(tint.into()), ..Default::default() };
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
                    s.anchor = None;
                    s.select(&down_id, &down_text, 0..down_text.len(), cx);
                } else {
                    s.anchor = Some(at);
                    s.select(&down_id, &down_text, at..at, cx);
                }
            });
        })
        .on_mouse_move(move |e: &MouseMoveEvent, _, cx: &mut App| {
            if e.pressed_button != Some(MouseButton::Left) {
                return;
            }
            let at = offset_at(&move_layout, &move_text, e.position);
            move_sel.update(cx, |s, cx| {
                let Some(anchor) = s.anchor else { return };
                if s.active.as_ref().is_some_and(|(active, ..)| *active == move_id) {
                    s.select(&move_id, &move_text, anchor.min(at)..anchor.max(at), cx);
                }
            });
        })
        .on_mouse_up(MouseButton::Left, move |_, _, cx: &mut App| up_sel.update(cx, |s, _| s.anchor = None))
}

/// Ctrl+C / Ctrl+Insert copies the selected text, Ctrl+A selects all of the label with the selection; returns
/// whether the key was used (the caller then stops its propagation).
pub(crate) fn handle_key(selection: &Entity<Selectable>, e: &KeyDownEvent, cx: &mut App) -> bool {
    let m = e.keystroke.modifiers;
    if !m.control || m.alt || m.shift {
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
        Some(Key::A) => selection.update(cx, |s, cx| match s.active.clone() {
            Some((id, text, _)) => {
                s.select(&id, &text, 0..text.len(), cx);
                true
            }
            None => false,
        }),
        _ => false,
    }
}
