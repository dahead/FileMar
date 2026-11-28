//! The command bar below the address row: icon buttons with an optional label and drop-down arrow,
//! toggles that show their state, and thin dividers. This module only draws; `app::toolbar` decides what the
//! buttons do.

pub mod glyphs;

pub use glyphs::Glyph;

use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::Tooltip;
use gpui::{
    AnyElement, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, px,
};

/// What a button shows.
pub struct Item {
    pub id: ElementId,
    pub glyph: Option<Glyph>,
    /// An image instead of a glyph (custom commands show their program's icon).
    pub image: Option<AnyElement>,
    pub label: Option<SharedString>,
    pub dropdown: bool,
    pub enabled: bool,
    pub checked: bool,
    pub tooltip: Option<SharedString>,
}

impl Item {
    pub fn icon(id: impl Into<ElementId>, glyph: Glyph) -> Self {
        Item {
            id: id.into(),
            glyph: Some(glyph),
            image: None,
            label: None,
            dropdown: false,
            enabled: true,
            checked: false,
            tooltip: None,
        }
    }

    pub fn dropdown(mut self) -> Self {
        self.dropdown = true;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn label(mut self, label: Option<&'static str>) -> Self {
        self.label = label.map(SharedString::new_static);
        self
    }

    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }
}

/// The button for `item`; the caller adds `on_click` (only fire it while `item.enabled`).
pub fn button(item: Item, p: &Palette) -> Stateful<Div> {
    let color = if item.enabled { p.text } else { p.text_tertiary };
    let accent = item.checked && item.enabled;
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
        .text_color(color)
        .when_some(base, |d, fill| d.bg(fill))
        .when(item.enabled, |d| d.hover(move |s| s.bg(hover)).active(|s| s.bg(mix(p.layer, p.text, 0.05))));
    if let Some(glyph) = item.glyph {
        el = el.child(glyphs::icon(glyph, if accent { p.accent } else { color }, accent));
    } else if let Some(image) = item.image {
        el = el.child(image);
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
pub fn divider(p: &Palette) -> impl IntoElement {
    div().w(px(1.0)).h(px(20.0)).mx(px(6.0)).bg(p.divider).flex_none()
}

/// "Copy  Ctrl+C" from the command registry.
pub fn tooltip(label: &str, cmd: Option<crate::commands::Cmd>, cx: &gpui::App) -> String {
    match cmd.and_then(|c| crate::commands::Command::get(c).shortcut_label(cx)) {
        Some(s) => format!("{label}  {s}"),
        None => label.to_owned(),
    }
}
