//! Drawing pieces shared by all views: item background with its states, item icons (thumbnail, own icon, colored
//! folder, type icon, drawn fallback while loading, link arrow) and the cloud status glyph.

use super::FileList;
use super::geom::{Rect, V2, v2};
use super::text::{Align, Painter, Size, faded};
use super::view_cx::ViewRead;
use crate::icons::{Icon, Icons};
use crate::theme::{Palette, metrics as m, mix};
use filemar_fs::listing::ItemIx;
use filemar_fs::listing::{ATTR_PINNED, FileItem};
use gpui::Rgba;

/// Error text (Fluent's critical red; the palettes have no error color yet).
pub(crate) const ERROR: Rgba = Rgba { r: 0.77, g: 0.17, b: 0.11, a: 1.0 };

#[derive(Clone, Copy, Default)]
pub(super) struct ItemState {
    pub(crate) selected: bool,
    pub(crate) hovered: bool,
    pub(crate) pressed: bool,
    /// Keyboard focus ring (only after keyboard navigation).
    pub(crate) focused: bool,
    /// A drag is over this folder and would drop into it.
    pub(crate) drop_target: bool,
    /// The list is the unfocused half of a split view: a selection is gray.
    pub(crate) inactive: bool,
}

impl FileList {
    pub(super) fn item_state(&self, item: ItemIx, row: usize) -> ItemState {
        ItemState {
            selected: self.core.sel().is_selected(item),
            hovered: self.core.pointer().hovered == Some(row) && self.core.pointer().band.is_none(),
            pressed: self.core.pointer().pressed == Some(row),
            focused: self.core.viewport().keyboard_focus() && self.core.sel().cursor() == Some(item),
            drop_target: self.core.viewport().drop_row() == Some(row),
            inactive: self.core.viewport().inactive(),
        }
    }

    /// Marks the list as the unfocused half of the shown split view (its selection turns gray) or not.
    pub(crate) fn set_inactive(&mut self, inactive: bool, cx: &mut gpui::Context<Self>) {
        if self.core.viewport().inactive() != inactive {
            self.core.viewport_mut().set_inactive(inactive);
            cx.notify();
        }
    }
}

/// Fill of the shaded rows of the details view's alternating row colors: a trace of the text color, like the hover
/// fill but lighter.
pub(super) fn stripe(p: &Palette) -> Rgba {
    mix(p.content, p.text, 0.035)
}

/// Fill and focus ring of an item (Explorer: subtle hover, accent-tinted selection, darker while pressed); returns
/// the color under the item (for fading its icon).
pub(super) fn background(painter: &mut Painter, rect: Rect, st: ItemState, p: &Palette) -> Rgba {
    let radius = m::RADIUS_CONTROL as f32;
    // The selection of the unfocused half of a split view is gray, like Explorer's inactive selection.
    let base = if st.inactive && !st.drop_target { p.text } else { p.accent };
    let share = if st.inactive && !st.drop_target { 0.6 } else { 1.0 };
    let tint = match (st.selected || st.drop_target, st.hovered || st.pressed || st.drop_target) {
        (true, false) => Some(mix(p.content, base, 0.20 * share)),
        (true, true) => Some(mix(p.content, base, 0.28 * share)),
        (false, true) => Some(mix(p.content, p.text, 0.06)),
        (false, false) => None,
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

/// What [`icon`] needs besides the item.
pub(super) struct IconCtx<'a> {
    pub(crate) icons: &'a mut Icons,
    pub(crate) scale: f32,
    pub(crate) thumbnails: bool,
    pub(crate) palette: &'static Palette,
}

/// Draws the icon of `item` centered in `rect` (`size` = icon size in points); `under` is the color below it
/// (faded items blend towards it).
pub(super) fn icon(
    list: &ViewRead<'_>,
    painter: &mut Painter,
    c: &mut IconCtx,
    rect: Rect,
    item: ItemIx,
    size: f32,
    under: Rgba,
) {
    let i = item;
    let it = &list.core.listing()[i];
    let px = (size * c.scale).round() as u32;
    let ext = list.core.listing().ext(i);
    let generation = list.core.content().icon_id();
    let mut found: Option<Icon> = None;
    // Where the item lies on the disk: search results in subfolders, the items of the trash and of tag and compare
    // views elsewhere. Its path is built only when its icon or thumbnail is asked for.
    let at = list.item_at(i);
    // Items on a server or inside an archive are not files on this computer: their type's icon (no file is read).
    let local = list.local_item(i);
    if let Some(item) = local.filter(|_| c.thumbnails && !it.is_dir() && !it.is_cloud_only()) {
        found = c.icons.thumbnail(item, (it.modified, it.size), px, generation);
    }
    if let Some(item) =
        local.filter(|_| found.is_none() && filemar_platform::current().icons().needs_item_icon(ext, it.attrs))
    {
        found = c.icons.item_icon(item, px, generation);
    }
    let color = if it.is_dir() { list.folder_color(item) } else { None };
    // A drive or user folder: its own icon, unless a color the user chose paints a folder-shaped one.
    if found.is_none()
        && let Some(place) = list.place(item).filter(|p| !(p.is_folder() && color.is_some()))
    {
        found = c.icons.place_icon(place, at, px);
    }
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
                super::annotations::unreachable_mark(painter, target);
            }
            if it.is_link() {
                link_mark(painter, target, c.palette);
            }
            super::annotations::badge(
                painter,
                target,
                list.compare_marks().and_then(|m| m.get(item).copied()),
                c.palette,
            );
        }
        None => {
            let folder = color.map(|c| gpui::rgb(u32::from_be_bytes([0, c.0, c.1, c.2])));
            fallback(painter, rect, size, it.is_dir(), folder, c.palette.text_tertiary, opacity);
            let target = Rect::from_center_size(rect.center(), v2(size, size));
            if list.is_unreachable(item) {
                super::annotations::unreachable_mark(painter, target);
            }
            if it.is_link() {
                link_mark(painter, target, c.palette);
            }
            super::annotations::badge(
                painter,
                target,
                list.compare_marks().and_then(|m| m.get(item).copied()),
                c.palette,
            );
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
