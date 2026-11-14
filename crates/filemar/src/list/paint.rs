//! Drawing pieces shared by all views: item background with its states, item icons (thumbnail, own icon, colored
//! folder, type icon, drawn fallback while loading, link arrow) and the cloud status glyph.

use super::FileList;
use super::geom::{Rect, V2, v2};
use super::text::{Align, Painter, Size, faded};
use crate::icons::{Icon, Icons};
use crate::theme::{Palette, metrics as m, mix};
use filemar_core::listing::{ATTR_PINNED, FileItem};
use gpui::Rgba;

/// How strongly a selected row is tinted with the accent color (plugins' row tints use it too).
const SELECTED_TINT: f32 = 0.20;

/// Error text (Fluent's critical red; the palettes have no error color yet).
pub const ERROR: Rgba = Rgba { r: 0.77, g: 0.17, b: 0.11, a: 1.0 };

#[derive(Clone, Copy, Default)]
pub(super) struct ItemState {
    pub selected: bool,
    pub hovered: bool,
    pub pressed: bool,
    /// Keyboard focus ring (only after keyboard navigation).
    pub focused: bool,
    /// A drag is over this folder and would drop into it.
    pub drop_target: bool,
    /// A plugin's mark tints the row with this color (API 0.5, `MARK_TINT_ROW`).
    pub tint: Option<Rgba>,
}

impl FileList {
    pub(super) fn item_state(&self, item: u32, row: usize) -> ItemState {
        ItemState {
            selected: self.sel.is_selected(item),
            hovered: self.pointer.hovered == Some(row) && self.pointer.band.is_none(),
            pressed: self.pointer.pressed == Some(row),
            focused: self.keyboard_focus && self.sel.cursor == Some(item),
            drop_target: self.drop_row == Some(row),
            tint: self.plugin_row_tint(item),
        }
    }
}

/// Fill and focus ring of an item (Explorer: subtle hover, accent-tinted selection, darker while pressed; a plugin's
/// row tint as strong as the selection's); returns the color under the item (for fading its icon).
pub(super) fn background(painter: &mut Painter, rect: Rect, st: ItemState, p: &Palette) -> Rgba {
    let radius = m::RADIUS_CONTROL as f32;
    let base = st.tint.map(|c| mix(p.content, Rgba { a: 1.0, ..c }, SELECTED_TINT));
    let tint = match (st.selected || st.drop_target, st.hovered || st.pressed || st.drop_target) {
        (true, false) => Some(mix(p.content, p.accent, SELECTED_TINT)),
        (true, true) => Some(mix(p.content, p.accent, 0.28)),
        (false, true) => Some(mix(base.unwrap_or(p.content), p.text, 0.06)),
        (false, false) => base,
    };
    let tint = if st.pressed { tint.map(|c| mix(c, p.text, 0.05)) } else { tint };
    if let Some(fill) = tint {
        painter.rect(rect, radius, fill);
    }
    if st.focused || st.drop_target {
        painter.stroke(rect, radius, 1.0, p.accent);
    }
    tint.unwrap_or(p.content)
}

/// The width of an overlay as a share of its icon's.
const OVERLAY_SHARE: f32 = 0.45;

/// What [`icon`] needs besides the item.
pub(super) struct IconCtx<'a> {
    pub icons: &'a mut Icons,
    pub scale: f32,
    pub thumbnails: bool,
    /// Thumbnails also of plugins' nodes (a setting).
    pub node_thumbnails: bool,
    pub palette: &'static Palette,
}

/// Draws the icon of `item` centered in `rect` (`size` = icon size in points); `under` is the color below it
/// (faded items blend towards it).
pub(super) fn icon(
    list: &FileList,
    painter: &mut Painter,
    c: &mut IconCtx,
    rect: Rect,
    item: u32,
    size: f32,
    under: Rgba,
) {
    let i = item as usize;
    let it = list.listing.item(i);
    let px = (size * c.scale).round() as u32;
    let name = list.listing.os_name(i);
    let ext = list.listing.ext(i);
    let generation = list.icon_generation.0;
    let mut found: Option<Icon> = None;
    // Search results lie in subfolders (a path per visible item, only while results are shown).
    let folder = match list.search {
        Some(_) => std::borrow::Cow::Owned(list.item_folder(i)),
        None => std::borrow::Cow::Borrowed(list.folder.as_path()),
    };
    let dark = c.palette.dark;
    if !list.plugins.drive_icons.is_empty() {
        found = list.plugin_drive_icon(item).map(|set| set.pick(px, dark).clone());
    }
    let (plugin_icon, overlay) = list.plugin_icons(item);
    if found.is_none() {
        found = plugin_icon.or_else(|| list.entry_plugin_icon(i)).map(|set| set.pick(px, dark).clone());
    }
    // What a node's type draws over its icon: filemar's link arrow, or an icon of its plugin (a mark's comes
    // first).
    let type_overlay = list.entry_overlay(i);
    let link = it.is_link() || type_overlay == Some(filemar_plugin_api::abi::ICON_LINK);
    let overlay = overlay.or_else(|| type_overlay.and_then(|id| list.level_icon(id)));
    let overlay = overlay.map(|set| set.pick((OVERLAY_SHARE * px as f32).round() as u32, dark));
    // In a plugin's virtual folder an item's own icon and thumbnail come from its real file; an entry without one
    // has nothing on the disk to read.
    let real = list.real_path(i).and_then(|p| Some((p.parent()?, p.file_name()?)));
    let on_disk = match real {
        Some((dir, file)) => Some((std::borrow::Cow::Borrowed(dir), file)),
        None if list.in_plugin_folder() => None,
        None => Some((folder, name)),
    };
    if let Some((folder, name)) = &on_disk {
        if found.is_none() && c.thumbnails && !it.is_dir() && !it.is_cloud_only() {
            found = c.icons.thumbnail(folder, name, (it.modified, it.size), px, generation);
        }
        if found.is_none() && list.platform.needs_item_icon(ext, it.attrs) {
            found = c.icons.item_icon(folder, name, px, generation);
        }
    }
    // A plugin's node with contents: a plugin's thumbnail of it, else filemar's own from what it holds.
    if found.is_none() && on_disk.is_none() && c.thumbnails && c.node_thumbnails && !it.is_dir() {
        found = list.node_thumbnail(c.icons, i, ext, (it.modified, it.size), px);
    }
    let color = if it.is_dir() { list.folder_color(item) } else { None };
    if found.is_none()
        && let Some(col) = color
    {
        found = c.icons.folder_icon(col, px);
    }
    if found.is_none() {
        found = c.icons.type_icon(ext, it.is_dir(), px);
    }
    let opacity = list.fade(item, it);
    match found {
        Some(icon) => {
            let natural = v2(icon.width as f32 / c.scale, icon.height as f32 / c.scale);
            let scale = (rect.width() / natural.x).min(rect.height() / natural.y).min(1.0);
            let target = Rect::from_center_size(rect.center(), natural * scale);
            painter.image(target, &icon.image);
            if opacity < 1.0 {
                // GPUI images have no opacity of their own: blend towards what is below.
                painter.rect(target, 0.0, faded(under, 1.0 - opacity));
            }
            if list.is_unreachable(item) {
                super::unreachable::mark(painter, target);
            }
            if link {
                link_mark(painter, target, c.palette);
            }
            if let Some(overlay) = overlay {
                overlay_mark(painter, target, overlay);
            }
        }
        None => {
            let folder = color.map(|c| gpui::rgb(u32::from_be_bytes([0, c.0, c.1, c.2])));
            fallback(painter, rect, size, it.is_dir(), folder, c.palette.text_tertiary, opacity);
            let target = Rect::from_center_size(rect.center(), v2(size, size));
            if list.is_unreachable(item) {
                super::unreachable::mark(painter, target);
            }
            if link {
                link_mark(painter, target, c.palette);
            }
        }
    }
}

/// The link arrow at the lower left corner of the icon in `icon` (symbolic links and junctions, like Explorer's
/// shortcut overlay): a small light square with an arrow bending up to the right.
fn link_mark(painter: &mut Painter, icon: Rect, p: &Palette) {
    let s = (icon.width() * 0.38).clamp(8.0, 16.0);
    let r = Rect::from_min_size(V2 { x: icon.min.x, y: icon.max.y - s }, v2(s, s));
    painter.rect(r, 2.0, gpui::white().into());
    painter.stroke(r, 2.0, 1.0, mix(p.text_tertiary, gpui::white().into(), 0.3));
    let arrow = gpui::rgb(0x0F6CBD);
    let width = (s / 8.0).max(1.2);
    let (a, b) = (r.min + v2(s * 0.28, s * 0.78), r.min + v2(s * 0.72, s * 0.3));
    painter.polyline(&[a, r.min + v2(s * 0.28, s * 0.45), r.min + v2(s * 0.45, s * 0.3), b], width, arrow);
    painter.polyline(&[b - v2(s * 0.24, s * 0.16), b, b - v2(s * 0.12, -s * 0.24)], width, arrow);
}

/// A plugin's overlay at the lower right corner of the icon in `icon` (Git state, a tag).
fn overlay_mark(painter: &mut Painter, icon: Rect, overlay: &Icon) {
    let s = (icon.width() * OVERLAY_SHARE).clamp(8.0, 20.0);
    let r = Rect::from_min_size(V2 { x: icon.max.x - s, y: icon.max.y - s }, v2(s, s));
    painter.image(r, &overlay.image);
}

/// Simple vector icon while the real one loads: a folder or a page.
fn fallback(painter: &mut Painter, rect: Rect, size: f32, dir: bool, folder: Option<Rgba>, line: Rgba, a: f32) {
    let r = Rect::from_center_size(rect.center(), v2(size, size) * 0.85);
    if dir {
        let fill = faded(folder.unwrap_or(gpui::rgb(0xE8B84A)), a);
        let tab = Rect::from_min_size(r.min + v2(0.0, r.height() * 0.12), v2(r.width() * 0.45, r.height() * 0.2));
        painter.rect(tab, 1.0, fill);
        let body = Rect::from_min_max(r.min + v2(0.0, r.height() * 0.25), r.max - v2(0.0, r.height() * 0.08));
        painter.rect(body, 2.0, fill);
    } else {
        let page = Rect::from_center_size(r.center(), v2(r.width() * 0.72, r.height()));
        painter.stroke(page, 1.0, 1.0, faded(line, a));
    }
}

/// Cloud state glyph (status column): cloud = online only, check in a circle = on this device,
/// filled circle = always kept on this device.
pub(super) fn cloud_status(painter: &mut Painter, center: V2, item: &FileItem, p: &Palette) {
    let green = gpui::rgb(0x109C3C);
    if item.is_cloud_only() {
        painter.text(center, Align::Center, "☁", Size::Body, p.text_secondary);
        return;
    }
    let radius = 6.0;
    let pinned = item.attrs & ATTR_PINNED != 0;
    let check = if pinned {
        painter.circle_filled(center, radius, green);
        gpui::rgb(0xFFFFFF)
    } else {
        painter.circle_stroke(center, radius, 1.2, green);
        green
    };
    let points = [center + v2(-3.0, 0.2), center + v2(-1.0, 2.2), center + v2(3.0, -2.0)];
    painter.polyline(&points, 1.4, check);
}
