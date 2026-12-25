//! Items of the list, tiles and icon views (one cell per item, see [`super::layout::Layout`]).

use super::{Frame, RowsCx};
use crate::marks;
use crate::paint::{self, IconCtx, ItemPlace, ItemState};
use filemar_core::settings::ClassicMode;
use filemar_fs::listing::Rows;
use filemar_ui_base::format;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Align, Painter, Size, faded};
use filemar_ui_base::theme::metrics as m;
use gpui::{Rgba, ShapedLine, px};

/// Paints the visible cells; returns their rows.
pub(super) fn paint(
    rcx: &mut RowsCx<'_, '_>,
    painter: &mut Painter,
    frame: &Frame,
    ic: &mut IconCtx,
    icon_size: f32,
) -> Rows {
    let list = &mut *rcx.vcx;
    let p = ic.palette;
    // The list paints this for the classic views only; a mode no view shows is the details view's.
    let mode = list.core.mode().classic().unwrap_or_default();
    let rows = frame.layout.visible(frame.viewport, list.core.shown().view().len());
    for row in rows {
        let item = list.core.shown().view()[row];
        let rect = frame.screen_rect(frame.layout.item_rect(row));
        if !rect.intersects(frame.clip) {
            continue;
        }
        let st = ItemState::of(&*list.core, item, row);
        let place = match mode {
            ClassicMode::MediumIcons | ClassicMode::LargeIcons => {
                ItemPlace::Cell { cell: rect, icon: cell_icon(rect, icon_size) }
            }
            ClassicMode::List | ClassicMode::Details | ClassicMode::Tiles => ItemPlace::Row(rect),
        };
        let skin = paint::background(painter, place, st, p);
        let under = skin.under;
        marks::bar(painter, rect, list.compare_marks().and_then(|m| m.get(item).copied()), p);
        let it = *list.core.listing().item(item);
        let fade = list.fade(item, &it);
        let text = faded(skin.ink, fade);
        let cy = rect.center().y;
        match mode {
            ClassicMode::List | ClassicMode::Details => {
                let icon = Rect::from_center_size(
                    v2(rect.left() + m::CELL_PAD + icon_size / 2.0, cy),
                    v2(icon_size, icon_size),
                );
                paint::icon(&list.read(), painter, ic, icon, item, icon_size, under);
                let x0 = icon.right() + m::ICON_GAP;
                let tags = list.tag_set(item);
                let dots = if tags.is_empty() { 0.0 } else { marks::dots_width(tags) + m::TAG_GAP };
                let name = list.display_name(item);
                let max = (rect.right() - m::CELL_PAD - x0 - dots).max(0.0);
                let (line, short) = painter.name_line(name, text, max);
                if short && st.hovered {
                    let at = list.core.content().item_ref(item);
                    list.core.pointer_mut().tip = Some((rect, at));
                }
                painter.line(&line, x0, cy, Size::Body);
                if !tags.is_empty() {
                    let left = x0 + f32::from(line.width()) + m::TAG_GAP;
                    marks::paint_dots(painter, left, cy, tags, list.status().tag_colors, under);
                }
            }
            ClassicMode::Tiles => {
                let icon = Rect::from_center_size(
                    v2(rect.left() + m::CELL_PAD + icon_size / 2.0, cy),
                    v2(icon_size, icon_size),
                );
                paint::icon(&list.read(), painter, ic, icon, item, icon_size, under);
                let x0 = icon.right() + m::ICON_GAP + 2.0;
                let tags = list.tag_set(item);
                let dots = if tags.is_empty() { 0.0 } else { marks::dots_width(tags) + m::TAG_GAP };
                let max = (rect.right() - m::CELL_PAD - x0 - dots).max(0.0);
                let name = list.display_name(item);
                let (line, short) = painter.name_line(name, text, max);
                if short && st.hovered {
                    let at = list.core.content().item_ref(item);
                    list.core.pointer_mut().tip = Some((rect, at));
                }
                let lh = painter.line_height(Size::Body);
                let small = painter.line_height(Size::Small);
                let mut y = tile_name_y(cy, !it.is_dir());
                painter.line(&line, x0, y, Size::Body);
                if !tags.is_empty() {
                    let left = x0 + f32::from(line.width()) + m::TAG_GAP;
                    marks::paint_dots(painter, left, y, tags, list.status().tag_colors, under);
                }
                y += lh / 2.0 + small / 2.0 + m::TILE_LINE_GAP;
                let mut buf = list.core.viewport_mut().take_scratch();
                buf.clear();
                let ty = list.core.listing().file_type(item);
                match ic.icons.type_name(&ty) {
                    Some(t) => buf.push_str(t),
                    None => crate::columns::type_fallback(&ty, &mut buf),
                }
                let secondary = faded(skin.quiet_ink, fade);
                let clip = rect.intersect(frame.clip);
                painter.clipped(clip, |pt| pt.text(v2(x0, y), Align::Left, &buf, Size::Small, secondary));
                if !it.is_dir() {
                    format::size_human(it.size, &mut buf);
                    let y = y + small + m::TILE_LINE_GAP;
                    painter.clipped(clip, |pt| pt.text(v2(x0, y), Align::Left, &buf, Size::Small, secondary));
                }
                list.core.viewport_mut().put_scratch(buf);
            }
            ClassicMode::MediumIcons | ClassicMode::LargeIcons => {
                let icon = cell_icon(rect, icon_size);
                paint::icon(&list.read(), painter, ic, icon, item, icon_size, under);
                let tags = list.tag_set(item);
                if !tags.is_empty() {
                    // Like a badge at the icon's top right corner: the names below keep their place.
                    let w = marks::dots_width(tags);
                    let left = (icon.right() - w + m::TAG_DOT / 2.0).min(rect.right() - w - 2.0);
                    let top = icon.top() + m::TAG_DOT / 2.0;
                    marks::paint_dots(painter, left, top, tags, list.status().tag_colors, under);
                }
                let name = list.display_name(item);
                let look = NameLook { color: text, plate: skin.plate };
                let elided = two_lines(painter, name, look, rect.width() - 8.0, rect.center().x, icon.bottom() + 4.0);
                if elided && st.hovered {
                    let at = list.core.content().item_ref(item);
                    list.core.pointer_mut().tip = Some((rect, at));
                }
            }
        }
    }
    rows
}

/// The center of a tile's name when the tile's is `center`: name, type and, where the item has one (`sized`), its
/// size stand as one block beside the icon.
pub fn tile_name_y(center: f32, sized: bool) -> f32 {
    let lines_below = if sized { 2.0 } else { 1.0 };
    center - lines_below * (m::FONT_SMALL * m::LINE_LIST + m::TILE_LINE_GAP) / 2.0
}

/// Where the icon of the icon views lies in its cell.
fn cell_icon(cell: Rect, size: f32) -> Rect {
    Rect::from_min_size(v2(cell.center().x - size / 2.0, cell.top() + 6.0), v2(size, size))
}

/// The colors of a name under an icon.
#[derive(Clone, Copy)]
struct NameLook {
    color: Rgba,
    /// Behind each line.
    plate: Option<Rgba>,
}

impl NameLook {
    /// How far the plate reaches beyond the text at each side.
    const PLATE_PAD: f32 = 6.0;

    /// Paints `line`, centered on `center`, with its plate.
    fn line(self, painter: &mut Painter, line: &ShapedLine, center: V2) {
        let width = f32::from(line.width());
        if let Some(plate) = self.plate {
            let height = painter.line_height(Size::Body);
            let around = Rect::from_center_size(center, v2(width + 2.0 * Self::PLATE_PAD, height));
            painter.rect(around, height / 2.0, plate);
        }
        painter.line(line, center.x - width / 2.0, center.y, Size::Body);
    }
}

/// Paints `name` centered under an icon in at most two lines (broken between its words, the rest elided in the middle, so the ending stays);
/// returns whether it was shortened.
fn two_lines(painter: &mut Painter, name: &str, look: NameLook, max: f32, center: f32, top: f32) -> bool {
    let color = look.color;
    let lh = painter.line_height(Size::Body);
    let full = painter.shape(name, Size::Body, color);
    let width = f32::from(full.width());
    if width <= max {
        look.line(painter, &full, v2(center, top + lh / 2.0));
        return false;
    }
    let split = full.index_for_x(px(max)).filter(|&i| i > 0).unwrap_or(name.len().min(1));
    let split = (0..=split).rev().find(|&i| name.is_char_boundary(i)).unwrap_or(0).max(first_char_len(name));
    let (first, rest) = name.split_at(word_break(name, split.min(name.len())));
    let rest = rest.trim_start();
    let line = painter.shape(first.trim_end(), Size::Body, color);
    look.line(painter, &line, v2(center, top + lh / 2.0));
    let (second, elided) = painter.name_line(rest, color, max);
    look.line(painter, &second, v2(center, top + lh * 1.5));
    elided
}

/// Where the first line of `name` ends when `fits` bytes have room: after the last space, hyphen or underscore there,
/// unless that leaves the line less than a third full (one long word breaks where it must).
fn word_break(name: &str, fits: usize) -> usize {
    if name[fits..].starts_with(' ') {
        return fits;
    }
    // Each of the three is one byte long.
    name[..fits].rfind([' ', '-', '_']).map(|at| at + 1).filter(|&end| end * 3 >= fits).unwrap_or(fits)
}

fn first_char_len(s: &str) -> usize {
    s.chars().next().map_or(0, char::len_utf8)
}
