//! Dialogs the user can make larger or smaller ([`DialogSize`]): dragged at the grip in the bottom right corner
//! ([`grip`]), or maximized to the window and back with the button left of the X ([`maximize_button`]) or a double
//! click on the title. The dialog stays centered, so it grows by twice the way of the pointer and the corner stays
//! under it. A larger dialog gives its fields more room, also for languages with longer texts. The owner keeps the
//! size while it runs, so the dialog opens again as large as it was.

use super::Tooltip;
use super::modal::{self, BACKDROP_PADDING};
use crate::glyphs::{Glyph, glyph};
use filemar_i18n::t;
use filemar_ui_base::theme::look::{CaptionMarks, CaptionPlace, DressControl as _, Part, State};
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    Context, CursorStyle, Div, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _,
    Pixels, Point, Size, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
    size,
};

/// Which sides of a dialog follow the grip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Resizes {
    /// Width and height (a dialog with a list or table that takes the room).
    Both,
    /// Only the width; the height follows the content (a form).
    Width,
}

/// How large a dialog is: as last dragged (shown smaller when the window is smaller), or the whole window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DialogSize {
    size: Size<f32>,
    /// The smallest size the grip leaves (the window may still be smaller).
    min: Size<f32>,
    resizes: Resizes,
    maximized: bool,
}

impl DialogSize {
    /// A dialog whose width and height follow the grip, starting at `size`.
    pub(crate) fn both(size: Size<f32>, min: Size<f32>) -> Self {
        DialogSize { size, min, resizes: Resizes::Both, maximized: false }
    }

    /// A dialog whose width follows the grip, starting at `width`; its height follows the content.
    pub(crate) fn width(width: f32, min: f32) -> Self {
        DialogSize { size: size(width, 0.0), min: size(min, 0.0), resizes: Resizes::Width, maximized: false }
    }

    /// The size the dialog has in a window of `viewport` (the height only counts for [`Resizes::Both`]).
    pub(crate) fn shown(self, viewport: Size<Pixels>, p: &Palette) -> Size<f32> {
        let room = size(
            (f32::from(viewport.width) - 2.0 * BACKDROP_PADDING).max(0.0),
            (f32::from(viewport.height) - 2.0 * BACKDROP_PADDING - p.look.sizes().dialog.title_bar).max(0.0),
        );
        if self.maximized { room } else { size(self.size.width.min(room.width), self.size.height.min(room.height)) }
    }

    /// The dialog's surface in a window of `viewport`: as wide (and for [`Resizes::Both`] as high) as shown, room
    /// for the grip and the maximize button.
    pub(crate) fn frame(self, viewport: Size<Pixels>, p: &Palette) -> Div {
        let shown = self.shown(viewport, p);
        let frame = modal::dialog_frame(shown.width, p).relative();
        match self.resizes {
            Resizes::Both => frame.h(px(shown.height)),
            Resizes::Width => frame,
        }
    }

    pub(crate) fn maximized(self) -> bool {
        self.maximized
    }

    pub(crate) fn toggle_maximized(&mut self) {
        self.maximized = !self.maximized;
    }

    /// A drag at the grip that starts at `from` in a window of `viewport`.
    pub(crate) fn start_resize(self, from: Point<Pixels>, viewport: Size<Pixels>, p: &Palette) -> Resize {
        Resize { from, start: self.shown(viewport, p) }
    }

    /// Follows `resize` with the pointer at `at`.
    pub(crate) fn resize_to(&mut self, resize: Resize, at: Point<Pixels>) {
        let dx = f32::from(at.x - resize.from.x);
        let dy = f32::from(at.y - resize.from.y);
        let width = (resize.start.width + 2.0 * dx).max(self.min.width);
        self.size = match self.resizes {
            Resizes::Both => size(width, (resize.start.height + 2.0 * dy).max(self.min.height)),
            Resizes::Width => size(width, 0.0),
        };
    }

    /// The grip's mouse pointer.
    fn cursor(self) -> CursorStyle {
        match self.resizes {
            Resizes::Both => CursorStyle::ResizeUpLeftDownRight,
            Resizes::Width => CursorStyle::ResizeLeftRight,
        }
    }
}

/// A drag at the grip: where it began and the size shown then.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Resize {
    from: Point<Pixels>,
    start: Size<f32>,
}

/// Space between the button that closes a dialog and the one beside it.
const BESIDE_CLOSE: f32 = 4.0;

/// The button left of the X: maximizes the dialog to the window, or gives it its own size back; `toggle` does it.
pub(crate) fn maximize_button<V: 'static>(
    id: &'static str,
    dialog: DialogSize,
    p: &Palette,
    cx: &mut Context<V>,
    toggle: fn(&mut V, &mut Context<V>),
) -> impl IntoElement {
    let corner = p.look.sizes().dialog;
    let side = corner.close.y;
    let ink = p.surface(Part::DialogMaximize, State::Rest).ink_or(p.text_secondary);
    let tip = if dialog.maximized() { t("window.restore_down") } else { t("window.maximize") };
    let g = match p.look.sizes().caption.marks {
        CaptionMarks::Boxes => Glyph::ZoomBox,
        CaptionMarks::Symbols if dialog.maximized() => Glyph::Restore,
        CaptionMarks::Symbols => Glyph::Maximize,
    };
    div()
        .id(id)
        .absolute()
        .top(px(corner.inset.y))
        .map(|d| match corner.place {
            CaptionPlace::AtEnd => d.right(px(corner.inset.x + corner.close.x + BESIDE_CLOSE)),
            CaptionPlace::CloseFirst => d.right(px(corner.inset.x)),
            CaptionPlace::AtStart => d.left(px(corner.inset.x + corner.close.x + BESIDE_CLOSE)),
        })
        .size(px(side))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(p.control_radius()))
        .dress_as(Part::DialogMaximize, State::Rest, p)
        .child(glyph(g, side, ink))
        .tooltip(Tooltip::text(tip))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, _, cx| toggle(this, cx)))
}

/// The grip in the bottom right corner; a press on it calls `start` with the pointer's position (the owner then
/// follows the drag with a `drag::tracker` and [`DialogSize::resize_to`]).
pub(crate) fn grip<V: 'static>(
    id: &'static str,
    dialog: DialogSize,
    p: &Palette,
    cx: &mut Context<V>,
    start: fn(&mut V, Point<Pixels>, &mut Window, &mut Context<V>),
) -> impl IntoElement {
    div()
        .id(id)
        .absolute()
        .right(px(2.0))
        .bottom(px(2.0))
        .size(px(m::RESIZE_GRIP))
        .cursor(dialog.cursor())
        .tooltip(Tooltip::text(t("common.resize_dialog")))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                start(this, e.position, window, cx);
                cx.notify();
            }),
        )
        .child(crate::glyphs::grip(m::RESIZE_GRIP, p))
}
