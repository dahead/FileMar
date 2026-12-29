//! Modal dialogs inside a window (Fluent 2): a dimmed backdrop over the whole window with the dialog centered on
//! it ([`overlay`]), the dialog's surface ([`dialog_frame`]) and its button row ([`button_row`], primary button
//! last = rightmost, Fluent order). The backdrop takes every mouse event, so nothing behind the dialog reacts; the
//! owner keeps the keyboard focus inside the dialog (its window ignores shortcuts while a dialog is open); Tab moves
//! through the dialog's controls and text fields and never leaves it (`focus::dialog_keys`, with the host's
//! `FocusTrap`). Every dialog has a close button (X) in its top right corner that does what Esc does. The user moves
//! a dialog inside the window with the mouse ([`DialogPlace`]): pressed on its free ground or its title bar, not on
//! one of its controls.

use crate::glyphs::{Glyph, glyph};
use filemar_ui_base::theme::look::{
    Behind, ButtonOrder, CaptionMarks, CaptionPlace, Dress as _, DressControl as _, Part, Pinstripes, State, TitlePlace,
};
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, AnyView, App, Bounds, Div, HitboxBehavior, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, ParentElement as _, PathBuilder, Pixels, Point, Rgba, SharedString, Size,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, fill, point, prelude::FluentBuilder as _, px,
    rgb, size,
};
use gpui_focus::FocusTrap;
use gpui_popup::Layer;

/// Where a dialog lies: over the window and all its popups. Drop-downs, menus and text fields' context menus in a
/// dialog open on its [`Layer::popup`], the color dialog over a dialog on its [`Layer::dialog`].
pub(crate) fn layer() -> Layer {
    Layer::WINDOW.dialog()
}

gpui::actions!(
    dialog,
    [
        /// The pointer pressed the open dialog where it can be moved.
        Grab
    ]
);

/// Tells the open dialog that the pointer pressed it where it can be moved; the window that hosts it starts the
/// move. For a dialog's own handle (a title that also answers a double click).
pub(crate) fn grab(window: &mut Window, cx: &mut App) {
    window.dispatch_action(Box::new(Grab), cx);
}

/// A dialog's ground, behind all it shows: a press that no control took grabs the dialog.
fn ground() -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        |_, hitbox, window, _| {
            window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                if phase.bubble() && e.button == MouseButton::Left && hitbox.id.is_topmost(window) {
                    grab(window, cx);
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

/// Where a dialog lies in its window: how far the user moved it from the middle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct DialogPlace {
    from_middle: Point<Pixels>,
}

impl DialogPlace {
    /// How much of the window's half the dialog's middle keeps away from the window's edge, so the dialog can always
    /// be reached.
    const KEPT: f32 = 48.0;

    /// The distance from the middle it is shown at in a window of `viewport`: a window that got smaller keeps the
    /// dialog's middle inside itself.
    fn shown(self, viewport: Size<Pixels>) -> Point<Pixels> {
        let reach = |half: Pixels| (half / 2.0 - px(Self::KEPT)).max(px(0.0));
        let (x, y) = (reach(viewport.width), reach(viewport.height));
        point(self.from_middle.x.clamp(-x, x), self.from_middle.y.clamp(-y, y))
    }

    /// A move that starts with the pointer at `from` in a window of `viewport`.
    pub(crate) fn start_move(self, from: Point<Pixels>, viewport: Size<Pixels>) -> DialogMove {
        DialogMove { from, start: self.shown(viewport) }
    }
}

/// A move of a dialog with the pressed mouse: where the pointer was and where the dialog lay when it began.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DialogMove {
    from: Point<Pixels>,
    start: Point<Pixels>,
}

impl DialogMove {
    /// The dialog's place with the pointer at `at` in a window of `viewport`; a pointer outside the window counts
    /// as at its edge.
    pub(crate) fn to(self, at: Point<Pixels>, viewport: Size<Pixels>) -> DialogPlace {
        let inside = point(at.x.clamp(px(0.0), viewport.width), at.y.clamp(px(0.0), viewport.height));
        DialogPlace { from_middle: self.start + (inside - self.from) }
    }
}

/// The surface of a dialog: raised, `width` wide, Fluent padding, below its title bar in the looks that have one.
pub(crate) fn dialog_frame(width: f32, p: &Palette) -> Div {
    framed(DialogKind::Window, width, p)
}

/// The surface of a question, with the look's sign beside its `content` if the look has one.
pub(crate) fn question_frame(width: f32, content: Div, p: &Palette) -> Div {
    let Some(form) = p.look.sizes().dialog.alert else { return dialog_frame(width, p).child(content) };
    let Some(sign) = form.sign else { return framed(DialogKind::Question, width, p).child(content) };
    framed(DialogKind::Question, width + sign.side + sign.gap, p)
        .child(div().flex().gap(px(sign.gap)).child(caution(sign.side)).child(content.flex_1().min_w_0()))
}

/// What a dialog's frame tells about it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DialogKind {
    Window,
    Question,
}

impl DialogKind {
    fn parts(self) -> (Part, Part) {
        match self {
            DialogKind::Window => (Part::Dialog, Part::DialogTitle),
            DialogKind::Question => (Part::Alert, Part::AlertTitle),
        }
    }
}

/// The caution sign, `side` wide and high: a yellow triangle in a black line, with a hard light and a hard shade.
fn caution(side: f32) -> impl IntoElement {
    const YELLOW: u32 = 0xFFFF00;
    const SHADE: u32 = 0xC8B400;
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let unit = side / 32.0;
            let at = |x: f32, y: f32| bounds.origin + point(px(x * unit), px(y * unit));
            let mut shape = |points: &[(f32, f32)], color: Rgba| {
                let mut path = PathBuilder::fill();
                let points: Vec<_> = points.iter().map(|&(x, y)| at(x, y)).collect();
                path.add_polygon(&points, true);
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            };
            shape(&[(14.5, 0.5), (17.5, 0.5), (31.5, 29.0), (31.5, 31.5), (0.5, 31.5), (0.5, 29.0)], rgb(0x000000));
            shape(&[(16.0, 2.5), (29.5, 30.0), (2.5, 30.0)], rgb(SHADE));
            shape(&[(16.0, 3.0), (27.8, 28.5), (3.2, 28.5)], rgb(YELLOW));
            shape(&[(14.0, 11.0), (18.0, 11.0), (17.0, 21.0), (15.0, 21.0)], rgb(0x000000));
            shape(&[(14.2, 23.0), (17.8, 23.0), (17.8, 26.5), (14.2, 26.5)], rgb(0x000000));
        },
    )
    .size(px(side))
    .flex_none()
}

fn framed(kind: DialogKind, width: f32, p: &Palette) -> Div {
    let (body, title) = kind.parts();
    div()
        .relative()
        .flex()
        .flex_col()
        .w(px(width))
        .max_w_full()
        .p(px(m::DIALOG_PADDING as f32))
        .rounded(px(p.overlay_radius()))
        .border_1()
        .dress(&p.surface(body, State::Rest))
        .text_color(p.text)
        .text_size(px(m::FONT_BODY))
        .child(ground())
        .children((p.look.sizes().dialog.title_bar > 0.0).then(|| title_bar(title, p)))
}

/// The buttons at the bottom of a dialog, right-aligned, `gap` between them. Pass them in reading order: the
/// default (primary) button first like Windows 11 dialogs (`primary, secondary, cancel`).
pub(crate) fn button_row(buttons: impl IntoIterator<Item = AnyElement>, p: &Palette) -> Div {
    let form = p.look.sizes().dialog.buttons;
    let mut buttons: Vec<_> = buttons.into_iter().collect();
    match form.order {
        ButtonOrder::ActionFirst => {}
        ButtonOrder::ActionLast => buttons.reverse(),
    }
    div().flex().flex_row().justify_end().items_center().gap(px(form.gap)).mt(px(20.0)).children(buttons)
}

/// Space between the window's edge and the largest dialog.
pub(crate) const BACKDROP_PADDING: f32 = 24.0;

/// Backdrop color: the window dimmed (darker in dark themes).
pub(crate) fn backdrop(p: &Palette) -> Rgba {
    veil(p.brightness.dark_or(0.45, 0.3), p)
}

/// Black as strong as `strength` over the window behind a dialog, nothing in the looks that do not dim it.
pub(crate) fn veil(strength: f32, p: &Palette) -> Rgba {
    let a = match p.look.sizes().dialog.behind {
        Behind::Dimmed => strength,
        Behind::Inactive => 0.0,
    };
    Rgba { r: 0.0, g: 0.0, b: 0.0, a }
}

/// The dialog `view` at `place` over a dimmed backdrop that covers the window, inside the host's `trap`. `on_outside`
/// runs for a click on the backdrop (close the dialog when that is safe), `on_close` for the close button (the
/// dialog's Esc; `None`: the dialog draws its own), `on_grab` for a press where the dialog can be moved, with the
/// pointer's position. `following` is what the host adds while it follows the pointer.
#[expect(clippy::too_many_arguments, reason = "the one place every dialog is laid over the window")]
pub(crate) fn overlay(
    view: AnyView,
    trap: &FocusTrap,
    place: DialogPlace,
    p: &Palette,
    window: &Window,
    on_outside: impl Fn(&mut Window, &mut App) + 'static,
    on_close: Option<impl Fn(&mut Window, &mut App) + 'static>,
    on_grab: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static,
    following: Option<AnyElement>,
) -> impl IntoElement {
    let form = p.look.sizes().dialog;
    let moved = place.shown(window.viewport_size());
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
            .pt(px(BACKDROP_PADDING + form.title_bar))
            .bg(backdrop(p))
            .occlude()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| on_outside(window, cx))
            .child(
                super::focus::dialog_keys(trap, div().id("modal-dialog"))
                    .relative()
                    .left(moved.x)
                    .top(moved.y)
                    .on_action(move |_: &Grab, window, cx| on_grab(window.mouse_position(), window, cx))
                    .occlude()
                    .max_h_full()
                    .flex()
                    .child(view)
                    .children(on_close.map(|on_close| close_button(p, on_close))),
            )
            .children(following),
    )
}

/// The title bar above a dialog in the looks that have one, as wide as the frame around it. It names the program: the
/// dialog's own title stands in its content.
fn title_bar(part: Part, p: &Palette) -> impl IntoElement {
    /// The dialog's own border, inside which its children are placed.
    const BORDER: f32 = 1.0;
    /// Space between the lines and the close box, and the title bar's end.
    const STRIPE_GAP: f32 = 4.0;
    /// Space before a title at the start.
    const START: f32 = 12.0;
    let form = p.look.sizes().dialog;
    let height = form.title_bar;
    // A question has a frame of its own and no close box.
    let (frame, corner) = match form.alert.filter(|_| part == Part::AlertTitle) {
        Some(alert) => (alert.frame, 0.0),
        None => (form.frame, form.frame + form.inset.x + form.close.x),
    };
    let skin = p.surface(part, State::Rest);
    div()
        .absolute()
        .top(px(-height - BORDER))
        .left(px(-frame - BORDER))
        .right(px(-frame - BORDER))
        .h(px(height))
        .flex()
        .items_center()
        .map(|d| match form.title {
            TitlePlace::Middle => d.justify_center().text_size(px(m::FONT_BODY)),
            TitlePlace::Start => d.justify_start().pl(px(START)).text_size(px(m::FONT_SMALL)),
        })
        .border_t_1()
        .border_l_1()
        .border_r_1()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, window, cx| grab(window, cx))
        .text_color(skin.ink_or(p.text))
        .dress(&skin)
        .map(|d| match p.look.pinstripes(part, p) {
            // The lines leave the corners to the buttons.
            Some(_) => {
                d.pl(px(corner + STRIPE_GAP)).pr(px(STRIPE_GAP)).child(titled(filemar_core::APP_NAME, part, -corner, p))
            }
            None => d.child(filemar_core::APP_NAME),
        })
}

/// The middle of the title bar `part`: `title` between the look's pinstripes, if it has some. `lean`: how much more
/// room the bar's end takes than its start (negative: less); the title stands in the middle of the whole bar.
pub(crate) fn titled(title: impl Into<SharedString>, part: Part, lean: f32, p: &Palette) -> impl IntoElement {
    /// Space between the title and the lines beside it.
    const GAP: f32 = 7.0;
    let lines = p.look.pinstripes(part, p);
    let side = |more: f32| {
        div()
            .flex_grow(1.0)
            .flex_shrink(1.0)
            .flex_basis(px(more.max(0.0)))
            .min_w(px(GAP))
            .children(lines.map(pinstripes))
    };
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap(px(GAP))
        .child(side(lean))
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .font_weight(p.look.sizes().titles.weight)
                .child(title.into()),
        )
        .child(side(-lean))
}

/// `lines` as wide as there is room.
fn pinstripes(lines: Pinstripes) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            // The dark line of a pair ends one pixel further right than the light one.
            let long = size(bounds.size.width - px(1.0), px(1.0));
            for pair in 0..lines.pairs {
                let y = px(2.0 * f32::from(pair));
                window.paint_quad(fill(Bounds::new(bounds.origin + point(px(0.0), y), long), lines.light));
                window.paint_quad(fill(Bounds::new(bounds.origin + point(px(1.0), y + px(1.0)), long), lines.shade));
            }
        },
    )
    .h(px(lines.height()))
    .w_full()
}

/// The X in the dialog's top corner, in its title bar or wholly inside the frame's padding: clear of the title, the content and a
/// scroll bar at the content's right edge.
fn close_button(p: &Palette, on_close: impl Fn(&mut Window, &mut App) + 'static) -> impl IntoElement {
    let form = p.look.sizes().dialog;
    let ink = p.surface(Part::DialogClose, State::Rest).ink_or(p.text_secondary);
    div()
        .id("modal-close")
        .absolute()
        .top(px(form.inset.y))
        .map(|d| match form.place {
            CaptionPlace::AtEnd => d.right(px(form.inset.x)),
            CaptionPlace::CloseFirst | CaptionPlace::AtStart => d.left(px(form.inset.x)),
        })
        .w(px(form.close.x))
        .h(px(form.close.y))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(p.control_radius()))
        .dress_as(Part::DialogClose, State::Rest, p)
        .children(match p.look.sizes().caption.marks {
            CaptionMarks::Symbols => Some(glyph(Glyph::Close, form.close.y, ink)),
            CaptionMarks::Boxes => None,
        })
        .tooltip(super::Tooltip::text(format!(
            "{}  {}",
            filemar_i18n::t("common.close"),
            filemar_core::keys::Key::Escape.label()
        )))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, cx| on_close(window, cx))
}
