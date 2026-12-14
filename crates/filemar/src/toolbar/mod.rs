//! The command bar below the address row: icon buttons with an optional label and drop-down arrow,
//! toggles that show their state, menu buttons that stand out while their choice is not the usual one, and thin
//! dividers. This module only draws; `app::toolbar` decides what the
//! buttons do.

pub(crate) mod glyphs;

pub(crate) use glyphs::Glyph;

use crate::widgets::Tooltip;
use filemar_core::toolbar::GroupFold;
use filemar_ui_base::pen;
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use filemar_view::registry::ModeIcon;
use gpui::{
    AnyElement, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, px,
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

/// The button for `item`; the caller adds `on_click` (only fire it while `item.enabled`).
pub(crate) fn button(item: Item, p: &Palette) -> Stateful<Div> {
    let color = if item.enabled { p.text } else { p.text_tertiary };
    let accent = item.checked && item.enabled;
    let active = item.active && item.enabled;
    let base = if item.checked { Some(mix(p.layer, p.accent, 0.18)) } else { None };
    let hover = if item.checked { mix(p.layer, p.accent, 0.26) } else { mix(p.layer, p.text, 0.09) };
    let mut el = div()
        .id(item.id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(m::ICON_GAP))
        .h(px(m::TOOL_BUTTON))
        .min_w(px(m::TOOL_BUTTON))
        .px(px(m::TOOL_PADDING))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .text_color(if active { p.accent } else { color })
        .when(active, |d| d.font_weight(FontWeight::BOLD))
        .when_some(base, |d, fill| d.bg(fill))
        .when(item.enabled, |d| d.hover(move |s| s.bg(hover)).active(|s| s.bg(mix(p.layer, p.text, 0.05))));
    match item.icon {
        Some(ToolIcon::Glyph(glyph)) => {
            el = el.child(glyphs::icon(glyph, if accent || active { p.accent } else { color }, accent));
        }
        Some(ToolIcon::Mode(icon)) => el = el.child(pen::icon(16.0, color, move |p| icon.paint(p))),
        Some(ToolIcon::Image(image)) => el = el.child(image),
        None => {}
    }
    if let Some(label) = item.label {
        el = el.child(label);
    }
    if item.dropdown {
        el = el.child(div().ml(px(-2.0)).child(glyphs::icon(Glyph::Chevron, p.text_secondary, false)));
    }
    if let Some(tip) = item.tooltip {
        el = el.tooltip(Tooltip::text(tip));
    }
    el
}

/// A thin vertical divider between button groups.
pub(crate) fn divider(p: &Palette) -> impl IntoElement {
    div().w(px(1.0)).h(px(20.0)).mx(px(6.0)).bg(p.divider).flex_none()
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
