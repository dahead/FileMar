//! Shared controls in the Fluent 2 / Windows 11 look (`filemar-ui` skill): the frame of maynard's text field
//! (`gpui_text_input`) with filemar's part of every field (`field_host`) and the field of a name being renamed
//! ([`name_field`]), filemar's part of every popup menu of maynard's `gpui_popup_menu` (`menu_host`), buttons, check
//! box, tooltips; drop-downs ([`dropdown`]), sliders ([`slider`]), number fields ([`number_field`]),
//! toggles/radios/cards ([`controls`]), scroll areas ([`scroll`]), modal dialogs ([`modal`]) and the color dialog over
//! a dialog ([`color_pick`]).
//! Every size comes from `theme::metrics`, every color from the palette.

pub(crate) mod bounded;
pub(crate) mod color_pick;
pub(crate) mod context_press;
pub(crate) mod controls;
pub(crate) mod corner;
pub(crate) mod dialog_size;
pub(crate) mod drag;
pub(crate) mod dropdown;
mod field_host;
pub(crate) mod focus;
mod key_context;
mod menu_host;
pub(crate) mod modal;
pub(crate) mod name_field;
pub(crate) mod number_field;
pub(crate) use filemar_ui_base::pen;
pub(crate) mod scroll;
pub(crate) mod selectable;
pub(crate) mod slider;
pub(crate) mod wheel_zoom;

pub(crate) use field_host::AppFields;
pub(crate) use focus::{Control, Kind};
pub(crate) use gpui_text_input::{ForwardedKey, InputEvent, TextInput};
pub(crate) use key_context::KeyContext;
pub(crate) use menu_host::{AppMenus, glyph_icon, mode_icon};
pub(crate) use name_field::NameField;

use filemar_ui_base::theme::look::{Dress as _, DressControl as _, Part, State};
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyView, App, AppContext as _, Context, Div, ElementId, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Stateful, Styled as _, Window, div, px,
};

/// The frame of a text field: outlined box, accent line at the bottom while it has the focus.
pub(crate) fn text_field(input: &Entity<TextInput>, p: &Palette, window: &Window, cx: &App) -> Div {
    let focused = input.read(cx).is_focused(window);
    div()
        .flex()
        .items_center()
        .h(px(p.look.sizes().field))
        .px(px(10.0))
        .rounded(px(p.control_radius()))
        .border_1()
        .dress(&p.surface(Part::Field, if focused { State::Focused } else { State::Rest }))
        .when(focused, |d| d.border_b(px(p.look.sizes().focused_foot)))
        .when_some(p.look.sizes().field_line, |d, line| d.line_height(px(line)))
        .child(input.clone())
}

/// The frame of a multi-line text field ([`TextInput::multiline`]): [`text_field`] as tall as its rows.
pub(crate) fn text_area_field(input: &Entity<TextInput>, p: &Palette, window: &Window, cx: &App) -> Div {
    let rows = input.read(cx).rows() as f32;
    text_field(input, p, window, cx)
        .items_start()
        .h(window.line_height() * rows + px(2.0 * m::TEXT_AREA_PADDING))
        .py(px(m::TEXT_AREA_PADDING))
        .pr(px(2.0))
}

/// A standard push button (secondary); a Tab stop that Enter and Space click.
pub(crate) fn button(id: impl Into<ElementId>, label: impl Into<SharedString>, p: &Palette) -> Control {
    let id = id.into();
    let inner = button_base(id.clone(), label, p).dress_as(Part::Button, State::Rest, p);
    focus::rounded_control(id, inner, Kind::Button, push_radius(Part::Button, p), p)
}

/// The button of a page's main action: as prominent as the default button in most looks, but Enter does not click it.
pub(crate) fn action_button(id: impl Into<ElementId>, label: impl Into<SharedString>, p: &Palette) -> Control {
    prominent(Part::ActionButton, id.into(), label.into(), p)
}

/// The dialog's default button (accent fill).
pub(crate) fn primary_button(id: impl Into<ElementId>, label: impl Into<SharedString>, p: &Palette) -> Control {
    prominent(Part::PrimaryButton, id.into(), label.into(), p)
}

fn prominent(part: Part, id: ElementId, label: SharedString, p: &Palette) -> Control {
    let weight = p.look.sizes().titles.default_button;
    let inner = button_base(id.clone(), label, p).font_weight(weight).dress_as(part, State::Rest, p);
    focus::rounded_control(id, inner, Kind::Button, push_radius(part, p), p)
}

/// The corners of the push button `part`.
fn push_radius(part: Part, p: &Palette) -> f32 {
    p.surface(part, State::Rest).radius_in(p.look.sizes().push_button, p.control_radius())
}

/// Shape and frame shared by the push buttons (GPUI allows one hover and one active style per element).
fn button_base(id: impl Into<ElementId>, label: impl Into<SharedString>, p: &Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(p.look.sizes().push_button))
        .min_w(px(96.0))
        .px(px(12.0))
        .rounded(px(p.control_radius()))
        .border_1()
        .child(label.into())
}

/// What a check box shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CheckState {
    Off,
    On,
    /// True for some of the things it stands for (a dash).
    Partial,
}

/// The box of a check box alone, no Tab stop: for rows of a list whose keys the list handles itself.
pub(crate) fn check_box(state: CheckState, p: &Palette) -> Div {
    /// Side of the field the usual mark is drawn in.
    const MARK: f32 = 12.0;
    let form = p.look.sizes().tick;
    let mark: Option<&'static [(f32, f32)]> = match state {
        CheckState::Off => None,
        CheckState::On => Some(&[(-4.0, 0.2), (-1.2, 3.0), (4.0, -3.4)]),
        CheckState::Partial => Some(&[(-3.5, 0.0), (3.5, 0.0)]),
    };
    let skin = p.surface(Part::CheckMark, State::toggle(mark.is_some(), true));
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(p.look.sizes().check))
        .rounded(px(p.control_radius()))
        .border_1()
        .dress(&skin)
        .when_some(mark, |d, mark| {
            d.child(pen::icon_with(MARK * form.scale, skin.mark_or(p.text), form.line, move |pen| {
                let points: Vec<_> = mark.iter().map(|&(x, y)| (x * form.scale, y * form.scale)).collect();
                pen.polyline(&points)
            }))
        })
}

/// A check box with its label; the caller adds `on_click`. A Tab stop that Space toggles.
pub(crate) fn checkbox(
    id: impl Into<ElementId>,
    checked: bool,
    label: impl Into<SharedString>,
    p: &Palette,
) -> Control {
    let boxed = check_box(if checked { CheckState::On } else { CheckState::Off }, p);
    let id = id.into();
    let label = label.into();
    let inner = div()
        .id(id.clone())
        .flex()
        .items_center()
        .gap(px(8.0))
        .min_h(px(m::CONTROL_HEIGHT))
        .child(boxed)
        // A box without a label (its row names it) ends at its own edge.
        .when(!label.is_empty(), |d| d.child(label));
    focus::control(id, inner, Kind::Toggle, p)
}

/// A tooltip: short text (name and shortcut), shown by GPUI after hovering.
pub(crate) struct Tooltip {
    text: SharedString,
    /// Draws nothing (a label whose text fits needs no tooltip).
    hidden: bool,
}

impl Tooltip {
    /// For `.tooltip(widgets::Tooltip::text("New tab  Ctrl+T"))`.
    pub(crate) fn text(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let text = text.into();
        move |_, cx| cx.new(|_| Tooltip { text: text.clone(), hidden: false }).into()
    }

    /// The full text of a label cut off with "…": shown only when `text` at `size` px is wider than `width`
    /// (measured when the tooltip is about to appear, so drawing the label costs nothing).
    pub(crate) fn if_truncated(
        text: impl Into<SharedString>,
        width: f32,
        size: f32,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let text = text.into();
        move |window, cx| {
            let hidden = text_width(window, &text, size) <= width;
            cx.new(|_| Tooltip { text: text.clone(), hidden }).into()
        }
    }
}

/// Width of `text` at `size` px in the UI font.
pub(crate) fn text_width(window: &Window, text: &str, size: f32) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let mut font = window.text_style().font();
    if let Some(family) = filemar_ui_base::theme::ui_font() {
        font.family = family;
    }
    let run = gpui::TextRun {
        len: text.len(),
        font,
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    f32::from(window.text_system().shape_line(text.to_owned().into(), px(size), &[run], None).width)
}

impl Render for Tooltip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.hidden {
            return div();
        }
        let theme = filemar_ui_base::theme::chosen(cx);
        let p = filemar_ui_base::theme::palette(theme, window, cx);
        div()
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(p.control_radius()))
            .border_1()
            .dress(&p.surface(Part::Tooltip, State::Rest))
            .text_color(p.text)
            .text_size(px(m::FONT_SMALL))
            .when_some(filemar_ui_base::theme::ui_font(), |d, font| d.font_family(font))
            .child(self.text.clone())
    }
}

/// `when` for every element, so call sites read like GPUI's own `prelude::FluentBuilder`.
pub(crate) use gpui::prelude::FluentBuilder;
