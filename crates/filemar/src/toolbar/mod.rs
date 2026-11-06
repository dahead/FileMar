//! The command bar below the address row (like FileMan's): icon buttons with an optional label and drop-down arrow,
//! toggles that show their state, and thin dividers. This module only draws; `app::toolbar` decides what the
//! buttons do.

pub mod glyphs;

pub use glyphs::Glyph;

use crate::theme::{self, Palette, metrics as m};
use egui::{Align2, Rect, Sense, TextStyle, Ui, pos2, vec2};

/// What a button shows.
pub struct Item<'a> {
    pub id: &'a str,
    pub glyph: Option<Glyph>,
    /// An image instead of a glyph (custom commands show their program's icon).
    pub image: Option<egui::TextureId>,
    pub label: Option<&'a str>,
    pub dropdown: bool,
    pub enabled: bool,
    pub checked: bool,
}

impl<'a> Item<'a> {
    pub fn icon(id: &'a str, glyph: Glyph) -> Self {
        Self { id, glyph: Some(glyph), image: None, label: None, dropdown: false, enabled: true, checked: false }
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

    /// Width of the button in points.
    pub fn width(&self, ui: &Ui) -> f32 {
        let mut w = m::TOOL_PADDING * 2.0;
        if self.glyph.is_some() || self.image.is_some() {
            w += m::ICON_SMALL;
        }
        if let Some(label) = self.label {
            let font = TextStyle::Body.resolve(ui.style());
            let galley = ui.painter().layout_no_wrap(label.to_owned(), font, egui::Color32::WHITE);
            w += galley.size().x + if self.glyph.is_some() || self.image.is_some() { m::ICON_GAP } else { 0.0 };
        }
        if self.dropdown {
            w += m::TOOL_CHEVRON;
        }
        w.max(m::TOOL_BUTTON)
    }
}

/// Draws `item` into `rect`; the response senses clicks only while the item is enabled.
pub fn button(ui: &mut Ui, rect: Rect, item: &Item, p: &Palette) -> egui::Response {
    let sense = if item.enabled { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(rect, ui.scope_id().with(("toolbar", item.id)), sense);
    let fill = match (item.enabled, item.checked, resp.is_pointer_button_down_on(), resp.hovered()) {
        (true, _, true, _) => Some(theme::mix(p.layer, p.text, 0.05)),
        (true, true, _, true) => Some(theme::mix(p.layer, p.accent, 0.26)),
        (_, true, _, _) => Some(theme::mix(p.layer, p.accent, 0.18)),
        (true, false, false, true) => Some(theme::mix(p.layer, p.text, 0.09)),
        _ => None,
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, m::RADIUS_CONTROL, fill);
    }
    let color = if item.enabled { p.text } else { p.text_tertiary };
    let mut x = rect.left() + m::TOOL_PADDING;
    let cy = rect.center().y;
    let has_icon = item.glyph.is_some() || item.image.is_some();
    if item.label.is_none() && !item.dropdown {
        x = rect.center().x - m::ICON_SMALL / 2.0;
    }
    if let Some(glyph) = item.glyph {
        let accent = item.checked && item.enabled;
        glyphs::paint(
            ui.painter(),
            pos2(x + m::ICON_SMALL / 2.0, cy),
            glyph,
            if accent { p.accent } else { color },
            accent,
        );
        x += m::ICON_SMALL;
    } else if let Some(texture) = item.image {
        let r = Rect::from_min_size(pos2(x, cy - m::ICON_SMALL / 2.0), vec2(m::ICON_SMALL, m::ICON_SMALL));
        let tint = if item.enabled { egui::Color32::WHITE } else { egui::Color32::from_white_alpha(110) };
        ui.painter().image(texture, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
        x += m::ICON_SMALL;
    }
    if let Some(label) = item.label {
        if has_icon {
            x += m::ICON_GAP;
        }
        let font = TextStyle::Body.resolve(ui.style());
        ui.painter().text(pos2(x, cy), Align2::LEFT_CENTER, label, font, color);
    }
    if item.dropdown {
        let c = pos2(rect.right() - m::TOOL_PADDING - m::TOOL_CHEVRON / 2.0 + 3.0, cy + 0.5);
        glyphs::paint(ui.painter(), c, Glyph::Chevron, p.text_secondary, false);
    }
    resp
}

/// A thin vertical divider between button groups, centered at `x`.
pub fn divider(ui: &Ui, x: f32, cy: f32, p: &Palette) {
    ui.painter().vline(x, (cy - 10.0)..=(cy + 10.0), egui::Stroke::new(1.0, p.divider));
}

/// "Copy  Ctrl+C" from the command registry.
pub fn tooltip(label: &str, cmd: Option<crate::commands::Cmd>) -> String {
    match cmd.and_then(|c| crate::commands::Command::get(c).shortcut_label()) {
        Some(s) => format!("{label}  {s}"),
        None => label.to_owned(),
    }
}
