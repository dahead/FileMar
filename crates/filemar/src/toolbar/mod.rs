//! The command bar below the address row: icon buttons with an optional label and drop-down arrow,
//! toggles that show their state, menu buttons that stand out while their choice is not the usual one, and thin
//! dividers. This module only draws; `app::toolbar` decides what the
//! buttons do.

pub(crate) mod glyphs;

pub(crate) use glyphs::Glyph;

use crate::widgets::Tooltip;
use filemar_core::toolbar::GroupFold;
use filemar_ui_base::pen;
use filemar_ui_base::theme::look::{Dress as _, DressControl as _, EffectMark, Part, Seat, State, Surface};
use filemar_ui_base::theme::{Palette, metrics as m};
use filemar_view::registry::ModeIcon;
use gpui::{
    AnyElement, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Rgba,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, px,
};

/// A button's icon.
pub(crate) enum ToolIcon {
    Glyph(Glyph),
    /// A view mode's own icon (the View button shows the list's mode).
    Mode(ModeIcon),
    /// An image (custom commands show their program's icon).
    Image(AnyElement),
}

/// What a button shows.
pub(crate) struct Item {
    pub(crate) id: ElementId,
    /// `None`: a button of its label or its drop-down arrow alone.
    pub(crate) icon: Option<ToolIcon>,
    pub(crate) label: Option<SharedString>,
    pub(crate) dropdown: bool,
    pub(crate) enabled: bool,
    pub(crate) checked: bool,
    /// The button's choice is in effect (the list is grouped, or sorted another way than usual): icon and label
    /// in the accent color, the label bold. Unlike `checked` without a fill, which is the toggles' own.
    pub(crate) active: bool,
    pub(crate) tooltip: Option<SharedString>,
    /// Where it sits in its [`row`].
    pub(crate) seat: Seat,
}

impl Item {
    pub(crate) fn icon(id: impl Into<ElementId>, glyph: Glyph) -> Self {
        Item { icon: Some(ToolIcon::Glyph(glyph)), ..Item::plain(id) }
    }

    /// A button without an icon.
    pub(crate) fn plain(id: impl Into<ElementId>) -> Self {
        Item {
            id: id.into(),
            icon: None,
            label: None,
            dropdown: false,
            enabled: true,
            checked: false,
            active: false,
            tooltip: None,
            seat: Seat::Alone,
        }
    }

    pub(crate) fn dropdown(mut self) -> Self {
        self.dropdown = true;
        self
    }

    pub(crate) fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub(crate) fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub(crate) fn seat(mut self, seat: Seat) -> Self {
        self.seat = seat;
        self
    }

    pub(crate) fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Shows the view mode's `icon`.
    pub(crate) fn mode_icon(mut self, icon: ModeIcon) -> Self {
        self.icon = Some(ToolIcon::Mode(icon));
        self
    }

    pub(crate) fn label(mut self, label: Option<&'static str>) -> Self {
        self.label = label.map(SharedString::new_static);
        self
    }

    /// Shows `image` as the icon.
    pub(crate) fn image(mut self, image: AnyElement) -> Self {
        self.icon = Some(ToolIcon::Image(image));
        self
    }

    /// Shows `name` as the label.
    pub(crate) fn named(mut self, name: impl Into<SharedString>) -> Self {
        self.label = Some(name.into());
        self
    }

    pub(crate) fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }
}

/// The row the buttons of one group lie on, joined where the look joins them.
pub(crate) fn row(p: &Palette, buttons: impl IntoIterator<Item = AnyElement>) -> Div {
    let sizes = p.look.sizes();
    div()
        .flex()
        .flex_none()
        .items_center()
        .p(px(sizes.tool_rim))
        .gap(px(sizes.tool_gap))
        .dress(&p.surface(Part::ToolRow, State::Rest))
        .children(buttons)
}

/// Height of a button inside its [`row`].
pub(crate) fn button_height(p: &Palette) -> f32 {
    let sizes = p.look.sizes();
    sizes.tool_button - 2.0 * sizes.tool_rim
}

/// `face` in the color it gets, engraved like the text of `skin`: with its line of light or shade below.
pub(crate) fn engraved<E: IntoElement>(skin: &Surface, color: Rgba, face: impl Fn(Rgba) -> E) -> Div {
    let below = skin.engraving.filter(|line| line.a > 0.0);
    div()
        .relative()
        .flex_none()
        .children(below.map(|line| div().absolute().left_0().top(px(1.0)).child(face(line))))
        .child(face(color))
}

/// The button for `item`; the caller adds `on_click` (only fire it while `item.enabled`).
pub(crate) fn button(item: Item, p: &Palette) -> Stateful<Div> {
    // What is in effect is told by the accent color, or by a button that stays pressed.
    let pressed = item.active && p.look.sizes().in_effect == EffectMark::Form;
    let state = State::toggle(item.checked || pressed, item.enabled);
    let skin = p.surface(Part::ToolButton(item.seat), state);
    let mark = skin.mark_or(p.text);
    let accent = item.checked && item.enabled;
    let active = item.active && item.enabled && !pressed;
    let mut el = div()
        .id(item.id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(m::ICON_GAP))
        .h(px(button_height(p)))
        .min_w(px(m::TOOL_BUTTON))
        .px(px(m::TOOL_PADDING))
        .rounded(px(p.control_radius()))
        .dress_as(Part::ToolButton(item.seat), state, p)
        .when(active, |d| d.text_color(p.accent).font_weight(FontWeight::BOLD));
    match item.icon {
        Some(ToolIcon::Glyph(glyph)) => {
            let color = if active && !accent { p.accent } else { mark };
            el = el.child(engraved(&skin, color, move |color| glyphs::icon(glyph, color, accent)));
        }
        Some(ToolIcon::Mode(icon)) => {
            el = el.child(engraved(&skin, mark, move |color| pen::icon(16.0, color, move |p| icon.paint(p))));
        }
        Some(ToolIcon::Image(image)) => el = el.child(image),
        None => {}
    }
    if let Some(label) = item.label {
        el = el.child(label);
    }
    if item.dropdown {
        el = el.child(
            engraved(&skin, p.text_secondary, |color| glyphs::icon(p.look.sizes().arrows.into(), color, false))
                .ml(px(-3.0))
                .mr(px(-4.0)),
        );
    }
    if let Some(tip) = item.tooltip {
        el = el.tooltip(Tooltip::text(tip));
    }
    el
}

/// A thin vertical divider between button groups.
pub(crate) fn divider(p: &Palette) -> impl IntoElement {
    div().w(px(1.0)).h(px(20.0)).mx(px(6.0)).dress(&p.surface(Part::ToolDivider, State::Rest)).flex_none()
}

/// The small arrow on a group's grip that says what a click does (10 × 10): pointing left to collapse the group,
/// right to expand it.
pub(crate) fn fold_arrow(fold: GroupFold, color: impl Into<gpui::Hsla>) -> impl IntoElement {
    let x = match fold {
        GroupFold::Collapsed => 1.5,
        GroupFold::Expanded => -1.5,
    };
    pen::icon(10.0, color, move |p| p.polyline(&[(x, -3.0), (-x, 0.0), (x, 3.0)]))
}
