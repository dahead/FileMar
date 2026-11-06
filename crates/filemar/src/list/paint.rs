//! Drawing pieces shared by all views: row/cell background with its states, item icons (thumbnail, own icon,
//! colored folder, type icon, drawn fallback while loading), names shortened in the middle, cloud status.

use super::FileList;
use crate::icons::{Icon, Icons};
use crate::theme::{Palette, metrics as m, mix};
use egui::{Color32, CornerRadius, FontId, Galley, Painter, Pos2, Rect, Stroke, StrokeKind, Ui, pos2, vec2};
use filemar_core::listing::{ATTR_PINNED, FileItem};
use std::sync::Arc;

#[derive(Clone, Copy, Default)]
pub(super) struct ItemState {
    pub selected: bool,
    pub hovered: bool,
    pub pressed: bool,
    /// Keyboard focus ring (only after keyboard navigation).
    pub focused: bool,
    /// A drag is over this folder and would drop into it.
    pub drop_target: bool,
}

impl FileList {
    pub(super) fn item_state(&self, item: u32, row: usize) -> ItemState {
        ItemState {
            selected: self.sel.is_selected(item),
            hovered: self.pointer.hovered == Some(row) && self.pointer.band.is_none(),
            pressed: self.pointer.pressed == Some(row),
            focused: self.keyboard_focus && self.sel.cursor == Some(item),
            drop_target: self.drop_row == Some(row),
        }
    }
}

/// Fill and focus ring of an item (Explorer: subtle hover, accent-tinted selection, darker while pressed).
pub(super) fn background(painter: &Painter, rect: Rect, st: ItemState, p: &Palette) {
    let radius = CornerRadius::same(m::RADIUS_CONTROL);
    let tint = match (st.selected || st.drop_target, st.hovered || st.pressed || st.drop_target) {
        (true, false) => Some(mix(p.content, p.accent, 0.20)),
        (true, true) => Some(mix(p.content, p.accent, 0.28)),
        (false, true) => Some(mix(p.content, p.text, 0.06)),
        (false, false) => None,
    };
    let tint = if st.pressed { tint.map(|c| mix(c, p.text, 0.05)) } else { tint };
    if let Some(fill) = tint {
        painter.rect_filled(rect, radius, fill);
    }
    if st.focused || st.drop_target {
        painter.rect_stroke(rect, radius, Stroke::new(1.0, p.accent), StrokeKind::Inside);
    }
}

/// Draws the icon of `item` centered in `rect` (`size` = icon size in points). `thumbnails`: use a preview image
/// where the system has one.
pub(super) fn icon(list: &FileList, icons: &mut Icons, ui: &Ui, rect: Rect, item: u32, size: f32, thumbnails: bool) {
    let i = item as usize;
    let it = list.listing.item(i);
    let px = (size * ui.ctx().pixels_per_point()).round() as u32;
    let name = list.listing.os_name(i);
    let ext = list.listing.ext(i);
    let mut icon = None;
    // Search results lie in subfolders (a path per visible item, only while results are shown).
    let folder = match list.search {
        Some(_) => std::borrow::Cow::Owned(list.item_folder(i)),
        None => std::borrow::Cow::Borrowed(list.folder.as_path()),
    };
    if thumbnails && !it.is_dir() && !it.is_cloud_only() {
        icon = icons.thumbnail(&folder, name, px);
    }
    if icon.is_none() && list.platform.needs_item_icon(ext, it.attrs) {
        icon = icons.item_icon(&folder, name, px);
    }
    let color = if it.is_dir() { list.folder_color(item) } else { None };
    if icon.is_none()
        && let Some(c) = color
    {
        icon = icons.folder_icon(c, px);
    }
    if icon.is_none() {
        icon = icons.type_icon(ext, it.is_dir(), px);
    }
    let opacity = list.fade(item, it);
    match icon {
        Some(icon) => draw_image(ui.painter(), rect, icon, ui.ctx().pixels_per_point(), opacity),
        None => {
            let folder = color.map(|c| Color32::from_rgb(c.0, c.1, c.2));
            fallback(ui.painter(), rect, size, it.is_dir(), folder, list_palette_text(ui), opacity);
        }
    }
}

fn list_palette_text(ui: &Ui) -> Color32 {
    ui.visuals().weak_text_color()
}

fn draw_image(painter: &Painter, rect: Rect, icon: Icon, ppp: f32, opacity: f32) {
    let natural = icon.size / ppp;
    let scale = (rect.width() / natural.x).min(rect.height() / natural.y).min(1.0);
    let target = Rect::from_center_size(rect.center(), natural * scale);
    let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
    painter.image(icon.id, target, uv, Color32::WHITE.gamma_multiply(opacity));
}

/// Simple vector icon while the real one loads: a folder or a page.
fn fallback(painter: &Painter, rect: Rect, size: f32, dir: bool, folder: Option<Color32>, line: Color32, a: f32) {
    let r = Rect::from_center_size(rect.center(), vec2(size, size) * 0.85);
    if dir {
        let fill = folder.unwrap_or(Color32::from_rgb(0xE8, 0xB8, 0x4A)).gamma_multiply(a);
        let tab = Rect::from_min_size(r.min + vec2(0.0, r.height() * 0.12), vec2(r.width() * 0.45, r.height() * 0.2));
        painter.rect_filled(tab, CornerRadius::same(1), fill);
        let body = Rect::from_min_max(r.min + vec2(0.0, r.height() * 0.25), r.max - vec2(0.0, r.height() * 0.08));
        painter.rect_filled(body, CornerRadius::same(2), fill);
    } else {
        let page = Rect::from_center_size(r.center(), vec2(r.width() * 0.72, r.height()));
        painter.rect_stroke(page, CornerRadius::same(1), Stroke::new(1.0, line.gamma_multiply(a)), StrokeKind::Inside);
    }
}

/// The name laid out for `max_width`, shortened in the middle if needed; the flag says whether it was shortened.
pub(super) fn name_galley(ui: &Ui, name: &str, font: &FontId, color: Color32, max_width: f32) -> (Arc<Galley>, bool) {
    ui.ctx().fonts_mut(|f| {
        let full = f.layout_no_wrap(name.to_owned(), font.clone(), color);
        if full.size().x <= max_width {
            return (full, false);
        }
        match super::format::elide_middle(name, max_width, |c| f.glyph_width(font, c)) {
            Some(short) => (f.layout_no_wrap(short, font.clone(), color), true),
            None => (full, false),
        }
    })
}

/// Cloud state glyph (status column): cloud = online only, check in a circle = on this device,
/// filled circle = always kept on this device.
pub(super) fn cloud_status(painter: &Painter, center: Pos2, item: &FileItem, p: &Palette, font: &FontId) {
    let green = Color32::from_rgb(0x10, 0x9C, 0x3C);
    if item.is_cloud_only() {
        painter.text(center, egui::Align2::CENTER_CENTER, "☁", font.clone(), p.text_secondary);
        return;
    }
    let radius = 6.0;
    let pinned = item.attrs & ATTR_PINNED != 0;
    let check = if pinned {
        painter.circle_filled(center, radius, green);
        Color32::WHITE
    } else {
        painter.circle_stroke(center, radius, Stroke::new(1.2, green));
        green
    };
    let stroke = Stroke::new(1.4, check);
    let a = center + vec2(-3.0, 0.2);
    let b = center + vec2(-1.0, 2.2);
    let c = center + vec2(3.0, -2.0);
    painter.line_segment([a, b], stroke);
    painter.line_segment([b, c], stroke);
}
