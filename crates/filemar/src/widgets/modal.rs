//! Modal dialogs inside a window (Fluent 2): a dimmed backdrop over the whole window with the dialog centered on
//! it ([`overlay`]), the dialog's surface ([`dialog_frame`]) and its button row ([`button_row`], primary button
//! last = rightmost, Fluent order). The backdrop takes every mouse event, so nothing behind the dialog reacts; the
//! owner keeps the keyboard focus inside the dialog (its window ignores shortcuts while a dialog is open); Tab moves
//! through the dialog's controls and text fields and never leaves it (`focus::dialog_keys`, with the host's
//! `FocusTrap`). Every dialog has a close button (X) in its top right corner that does what Esc does.

use crate::glyphs::{Glyph, glyph};
use filemar_ui_base::theme::look::{Dress as _, Part, State};
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, AnyView, App, Div, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Rgba,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use gpui_focus::FocusTrap;
use gpui_popup::Layer;

/// Where a dialog lies: over the window and all its popups. Drop-downs, menus and text fields' context menus in a
/// dialog open on its [`Layer::popup`], the color dialog over a dialog on its [`Layer::dialog`].
pub(crate) fn layer() -> Layer {
    Layer::WINDOW.dialog()
}

/// The surface of a dialog: rounded, raised, `width` wide, Fluent padding.
pub(crate) fn dialog_frame(width: f32, p: &Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .w(px(width))
        .max_w_full()
        .p(px(m::DIALOG_PADDING as f32))
        .rounded(px(m::RADIUS_OVERLAY as f32))
        .border_1()
        .dress(&p.surface(Part::Dialog, State::Rest))
        .text_color(p.text)
        .text_size(px(m::FONT_BODY))
}

/// The buttons at the bottom of a dialog, right-aligned, `gap` between them. Pass them in reading order: the
/// default (primary) button first like Windows 11 dialogs (`primary, secondary, cancel`).
pub(crate) fn button_row(buttons: impl IntoIterator<Item = AnyElement>) -> Div {
    div().flex().flex_row().justify_end().items_center().gap(px(8.0)).mt(px(20.0)).children(buttons)
}

/// Space between the window's edge and the largest dialog.
pub(crate) const BACKDROP_PADDING: f32 = 24.0;

/// Backdrop color: the window dimmed (darker in dark themes).
pub(crate) fn backdrop(p: &Palette) -> Rgba {
    Rgba { r: 0.0, g: 0.0, b: 0.0, a: p.brightness.dark_or(0.45, 0.3) }
}

/// The dialog `view` centered over a dimmed backdrop that covers the window, inside the host's `trap`. `on_outside`
/// runs for a click on the backdrop (close the dialog when that is safe), `on_close` for the close button (the
/// dialog's Esc; `None`: the dialog draws its own).
pub(crate) fn overlay(
    view: AnyView,
    trap: &FocusTrap,
    p: &Palette,
    on_outside: impl Fn(&mut Window, &mut App) + 'static,
    on_close: Option<impl Fn(&mut Window, &mut App) + 'static>,
) -> impl IntoElement {
    layer().deferred(
        div()
            .id("modal-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p(px(BACKDROP_PADDING))
            .bg(backdrop(p))
            .occlude()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| on_outside(window, cx))
            .child(
                super::focus::dialog_keys(trap, div().id("modal-dialog"))
                    .relative()
                    .occlude()
                    .max_h_full()
                    .flex()
                    .child(view)
                    .children(on_close.map(|on_close| close_button(p, on_close))),
            ),
    )
}

/// The X in the dialog's top right corner, wholly inside the frame's padding: clear of the title, the content and a
/// scroll bar at the content's right edge.
fn close_button(p: &Palette, on_close: impl Fn(&mut Window, &mut App) + 'static) -> impl IntoElement {
    let size = m::DIALOG_CLOSE_BUTTON;
    let hover = mix(p.popup, p.text, 0.08);
    let pressed = mix(p.popup, p.text, 0.14);
    div()
        .id("modal-close")
        .absolute()
        .top(px(m::DIALOG_CLOSE_INSET))
        .right(px(m::DIALOG_CLOSE_INSET))
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(m::RADIUS_CONTROL as f32))
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(pressed))
        .child(glyph(Glyph::Close, size, p.text_secondary))
        .tooltip(super::Tooltip::text(format!(
            "{}  {}",
            filemar_i18n::t("common.close"),
            filemar_core::keys::Key::Escape.label()
        )))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, cx| on_close(window, cx))
}
