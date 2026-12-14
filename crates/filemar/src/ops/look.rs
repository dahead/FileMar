//! The look shared by every card at the bottom of the file list (file operations and the window's small jobs such as
//! "Copy hash"): a slim rounded card in the popup color, line icons, compact buttons, text links, small accent tags
//! and the warning tone. Colors come from the palette only; the accent marks bars, the default button and tags.

use crate::widgets::focus::{self, Control, Kind};
use crate::widgets::pen::{self, Pen};
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    Div, ElementId, FontWeight, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Rgba,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, div, px,
};

/// An empty card: column layout, popup color, 8 px radius, a 1 px divider border and a shadow.
pub(crate) fn card(p: &Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .w(px(m::OPS_CARD_WIDTH))
        .max_w_full()
        .pl(px(14.0))
        .pr(px(10.0))
        .pt(px(10.0))
        .pb(px(12.0))
        .bg(p.popup)
        .rounded(px(m::RADIUS_OVERLAY as f32))
        .border_1()
        .border_color(p.divider)
        .shadow_md()
        .text_color(p.text)
        .text_size(px(m::FONT_BODY))
}

/// The header row of a card: icon, the title over one secondary line, then the buttons.
pub(crate) fn header(icon: impl IntoElement, title: impl IntoElement, sub: impl IntoElement) -> Div {
    let text = div().flex().flex_col().flex_1().min_w_0().child(title).child(sub);
    div().flex().items_center().gap(px(10.0)).child(icon).child(text)
}

/// The secondary line under a card's title.
pub(crate) fn sub(p: &Palette) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .min_w_0()
        .truncate()
        .text_size(px(m::FONT_SMALL))
        .text_color(p.text_secondary)
}

/// A line under the header, aligned with the title.
pub(crate) fn indented() -> Div {
    div().ml(px(m::OPS_CARD_INDENT)).min_w_0()
}

/// A compact push button (`primary`: the accent default button); the caller adds `on_click`.
pub(crate) fn button(id: impl Into<ElementId>, label: impl Into<SharedString>, primary: bool, p: &Palette) -> Control {
    let id = id.into();
    let base = div()
        .id(id.clone())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(m::OPS_CARD_BUTTON))
        .px(px(12.0))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .border_1()
        .text_size(px(m::FONT_SMALL + 1.0))
        .child(label.into());
    let inner = if primary {
        let (hover, pressed) = (mix(p.accent, p.text, 0.1), mix(p.accent, p.popup, 0.2));
        base.bg(p.accent)
            .border_color(p.accent)
            .text_color(p.on_accent())
            .font_weight(FontWeight::SEMIBOLD)
            .hover(move |s| s.bg(hover))
            .active(move |s| s.bg(pressed))
    } else {
        let (fill, hover, pressed) =
            (mix(p.popup, p.text, 0.05), mix(p.popup, p.text, 0.1), mix(p.popup, p.text, 0.03));
        base.bg(fill)
            .border_color(mix(p.divider, p.text, 0.1))
            .hover(move |s| s.bg(hover))
            .active(move |s| s.bg(pressed))
    };
    focus::control(id, inner, Kind::Button, p).passive()
}

/// A square flat button with a line icon; the caller adds a tooltip and `on_click`.
pub(crate) fn icon_button(id: impl Into<ElementId>, icon: Icon, p: &Palette) -> Stateful<Div> {
    let (hover, pressed) = (mix(p.popup, p.text, 0.08), mix(p.popup, p.text, 0.04));
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(m::OPS_CARD_BUTTON))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(pressed))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(icon.element(14.0, p.text_secondary))
}

/// A text link in the secondary line ("Show list", "Copy", "Compare contents").
pub(crate) fn link(id: impl Into<ElementId>, label: impl Into<SharedString>, p: &Palette) -> Stateful<Div> {
    let hover = mix(p.accent, p.text, 0.25);
    div()
        .id(id)
        .flex_none()
        .text_color(p.accent)
        .cursor_pointer()
        .hover(move |s| s.text_color(hover).underline())
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(label.into())
}

/// A small accent tag ("newer", "larger").
pub(crate) fn tag(text: &str, p: &Palette) -> Div {
    div()
        .flex_none()
        .ml(px(6.0))
        .px(px(7.0))
        .rounded(px(8.0))
        .text_size(px(m::FONT_SMALL - 1.0))
        .text_color(p.accent)
        .bg(mix(p.popup, p.accent, 0.18))
        .child(text.to_owned())
}

/// A small round dot (the only signal of a waiting decision).
pub(crate) fn dot(color: Rgba) -> Div {
    div().flex_none().size(px(6.0)).rounded(px(3.0)).bg(color)
}

/// The line icons of the cards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Icon {
    Copy,
    Move,
    /// Delete permanently: a bin with a cross.
    Delete,
    /// Move to the trash: a bin.
    Trash,
    /// Pack into an archive: an arrow down into a box.
    Pack,
    /// Unpack archives: an arrow up out of a box.
    Unpack,
    /// Links and the window's small jobs: a sheet.
    Other,
    /// An rsync run: two arrows chasing each other.
    Sync,
    /// Compare files: two sheets side by side.
    Compare,
    /// The jobs view: a list of bars of different lengths, like jobs at different progress.
    Jobs,
    /// A saved search: a magnifier.
    Search,
    Done,
    Warning,
    Pause,
    Close,
    More,
    /// The summary card's chevron: up while the single cards are folded in (they fold out above it).
    FoldOut,
    FoldIn,
}

impl Icon {
    /// The line icon of a job of `kind`.
    pub(crate) fn of_job(kind: filemar_fs::transfer::JobKind) -> Icon {
        use filemar_fs::transfer::{JobKind, OpKind};
        match kind {
            JobKind::Op(OpKind::Copy) => Icon::Copy,
            JobKind::Op(OpKind::Move) => Icon::Move,
            JobKind::Op(OpKind::Delete) => Icon::Delete,
            JobKind::Op(OpKind::Trash) | JobKind::Restore | JobKind::EmptyTrash => Icon::Trash,
            JobKind::Pack => Icon::Pack,
            JobKind::Unpack => Icon::Unpack,
            JobKind::Sync => Icon::Sync,
            JobKind::Compare | JobKind::HardLinks => Icon::Compare,
            JobKind::Links => Icon::Other,
            JobKind::Scan | JobKind::Search => Icon::Search,
        }
    }

    /// The line icon a place shows instead of a folder icon (tabs, the address bar): the jobs view, a saved search,
    /// a compare result; every other place has the system's icon.
    pub(crate) fn of_place(place: &filemar_fs::path::Place) -> Option<Icon> {
        use filemar_fs::path::Place;
        match place {
            Place::Jobs => Some(Icon::Jobs),
            Place::SavedSearch(_) => Some(Icon::Search),
            Place::Compare(_) => Some(Icon::Compare),
            Place::Folder(_)
            | Place::Archive(_)
            | Place::Remote(_)
            | Place::ThisPc
            | Place::Trash
            | Place::Shares(_)
            | Place::Tag(_) => None,
        }
    }

    /// The icon in `color`, `size` points square (drawn on a 16-point grid).
    pub(crate) fn element(self, size: f32, color: Rgba) -> impl IntoElement {
        pen::icon(size, color, move |pen| self.draw(pen))
    }

    fn draw(self, pen: &mut Pen) {
        match self {
            Icon::Copy => {
                pen.outline(&[(-2.75, -2.75), (5.5, -2.75), (5.5, 5.5), (-2.75, 5.5)]);
                pen.polyline(&[(-5.0, 2.5), (-5.0, -5.0), (2.5, -5.0)]);
            }
            Icon::Move => {
                pen.line((-5.5, 0.0), (4.0, 0.0));
                pen.polyline(&[(0.5, -3.5), (4.0, 0.0), (0.5, 3.5)]);
            }
            Icon::Delete | Icon::Trash => {
                pen.line((-5.5, -3.5), (5.5, -3.5));
                pen.polyline(&[(-2.0, -3.5), (-2.0, -5.5), (2.0, -5.5), (2.0, -3.5)]);
                pen.polyline(&[(-4.0, -3.5), (-3.3, 6.0), (3.3, 6.0), (4.0, -3.5)]);
                if self == Icon::Delete {
                    pen.line((-1.6, -0.5), (1.6, 3.2));
                    pen.line((1.6, -0.5), (-1.6, 3.2));
                } else {
                    pen.line((-1.2, -1.0), (-1.2, 3.5));
                    pen.line((1.2, -1.0), (1.2, 3.5));
                }
            }
            Icon::Pack | Icon::Unpack => {
                pen.polyline(&[(-2.5, -1.0), (-5.0, -1.0), (-5.0, 6.0), (5.0, 6.0), (5.0, -1.0), (2.5, -1.0)]);
                pen.line((0.0, -6.5), (0.0, 3.0));
                if self == Icon::Pack {
                    pen.polyline(&[(-2.5, 0.5), (0.0, 3.0), (2.5, 0.5)]);
                } else {
                    pen.polyline(&[(-2.5, -4.0), (0.0, -6.5), (2.5, -4.0)]);
                }
            }
            Icon::Other => {
                pen.outline(&[(-4.0, -6.0), (1.5, -6.0), (4.5, -3.0), (4.5, 6.0), (-4.0, 6.0)]);
                pen.polyline(&[(1.5, -6.0), (1.5, -3.0), (4.5, -3.0)]);
            }
            Icon::Sync => {
                pen.polyline(&[(-5.5, -1.0), (-4.0, -5.0), (4.0, -5.0)]);
                pen.polyline(&[(2.0, -7.0), (4.5, -5.0), (2.0, -3.0)]);
                pen.polyline(&[(5.5, 1.0), (4.0, 5.0), (-4.0, 5.0)]);
                pen.polyline(&[(-2.0, 7.0), (-4.5, 5.0), (-2.0, 3.0)]);
            }
            Icon::Compare => {
                pen.outline(&[(-6.5, -5.5), (-1.5, -5.5), (-1.5, 5.5), (-6.5, 5.5)]);
                pen.outline(&[(1.5, -5.5), (6.5, -5.5), (6.5, 5.5), (1.5, 5.5)]);
                pen.line((-5.0, -2.0), (-3.0, -2.0));
                pen.line((3.0, -2.0), (5.0, -2.0));
                pen.line((-5.0, 1.5), (-3.0, 1.5));
                pen.line((3.0, 1.5), (5.0, 1.5));
            }
            Icon::Jobs => {
                pen.line((-5.5, -4.0), (5.5, -4.0));
                pen.line((-5.5, 0.0), (2.0, 0.0));
                pen.line((-5.5, 4.0), (-1.0, 4.0));
            }
            Icon::Search => {
                pen.circle(-1.5, -1.5, 4.5);
                pen.line((1.8, 1.8), (5.5, 5.5));
            }
            Icon::Done => pen.polyline(&[(-5.0, 0.5), (-1.8, 3.5), (5.0, -3.5)]),
            Icon::Warning => {
                pen.outline(&[(0.0, -5.5), (6.0, 5.5), (-6.0, 5.5)]);
                pen.line((0.0, -1.5), (0.0, 1.7));
                pen.fill_circle(0.0, 3.6, 0.75);
            }
            Icon::Pause => {
                pen.line((-2.0, -4.0), (-2.0, 4.0));
                pen.line((2.0, -4.0), (2.0, 4.0));
            }
            Icon::Close => {
                pen.line((-3.5, -3.5), (3.5, 3.5));
                pen.line((-3.5, 3.5), (3.5, -3.5));
            }
            Icon::More => {
                for x in [-4.0, 0.0, 4.0] {
                    pen.fill_circle(x, 0.0, 1.1);
                }
            }
            Icon::FoldOut => pen.polyline(&[(-4.0, 2.0), (0.0, -2.0), (4.0, 2.0)]),
            Icon::FoldIn => pen.polyline(&[(-4.0, -2.0), (0.0, 2.0), (4.0, -2.0)]),
        }
    }
}

/// A card's icon in its column (the header's first cell).
pub(crate) fn icon_cell(icon: Icon, color: Rgba) -> Div {
    div().flex().flex_none().items_center().justify_center().size(px(16.0)).child(icon.element(16.0, color))
}
