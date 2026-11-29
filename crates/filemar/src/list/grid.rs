//! Items of the list, tiles and icon views (one cell per item, see [`super::layout::Layout`]).

use super::canvas::Frame;
use super::geom::{Rect, v2};
use super::paint::{self, IconCtx, ItemState};
use super::text::{Align, Painter, Size, faded};
use super::{FileList, annotations, details};
use crate::format;
use crate::theme::metrics as m;
use filemar_core::settings::ViewMode;
use gpui::{Rgba, px};

pub(super) fn paint(list: &mut FileList, painter: &mut Painter, frame: &Frame, ic: &mut IconCtx, icon_size: f32) {
    let p = ic.palette;
    let mode = list.core.mode();
    for row in frame.layout.visible(frame.viewport, list.core.shown().view().len()) {
        let item = list.core.shown().view()[row];
        let rect = frame.screen_rect(frame.layout.item_rect(row));
        if !rect.intersects(frame.clip) {
            continue;
        }
        let st: ItemState = list.item_state(item, row);
        let under = paint::background(painter, rect, st, p);
        super::annotations::bar(
            painter,
            rect,
            list.annotations.compare().mark(list.core.content().index_stamp(), item),
            p,
        );
        let it = *list.core.listing().item(item);
        let fade = list.fade(item, &it);
        let text = faded(p.text, fade);
        let cy = rect.center().y;
        match mode {
            ViewMode::List | ViewMode::Details => {
                let icon = Rect::from_center_size(
                    v2(rect.left() + m::CELL_PAD + icon_size / 2.0, cy),
                    v2(icon_size, icon_size),
                );
                paint::icon(&list.view_read(), painter, ic, icon, item, icon_size, under);
                let x0 = icon.right() + m::ICON_GAP;
                let mask = list.tag_mask(item);
                let dots = if mask == 0 { 0.0 } else { annotations::dots_width(mask) + m::TAG_GAP };
                let name = list.display_name(item);
                let max = (rect.right() - m::CELL_PAD - x0 - dots).max(0.0);
                let (line, short) = painter.name_line(name, text, max);
                if short && st.hovered {
                    list.core.pointer_mut().tip = Some((rect, list.core.content().item_ref(item)));
                }
                painter.line(&line, x0, cy, Size::Body);
                if mask != 0 {
                    let left = x0 + f32::from(line.width()) + m::TAG_GAP;
                    annotations::paint_dots(painter, left, cy, mask, list.tag_colors(), under);
                }
            }
            ViewMode::Tiles => {
                let icon = Rect::from_center_size(
                    v2(rect.left() + m::CELL_PAD + icon_size / 2.0, cy),
                    v2(icon_size, icon_size),
                );
                paint::icon(&list.view_read(), painter, ic, icon, item, icon_size, under);
                let x0 = icon.right() + m::ICON_GAP + 2.0;
                let mask = list.tag_mask(item);
                let dots = if mask == 0 { 0.0 } else { annotations::dots_width(mask) + m::TAG_GAP };
                let max = (rect.right() - m::CELL_PAD - x0 - dots).max(0.0);
                let name = list.display_name(item);
                let (line, short) = painter.name_line(name, text, max);
                if short && st.hovered {
                    list.core.pointer_mut().tip = Some((rect, list.core.content().item_ref(item)));
                }
                let lh = painter.line_height(Size::Body);
                let small = painter.line_height(Size::Small);
                let mut y = cy - lh * 1.5 + 2.0 + lh / 2.0;
                painter.line(&line, x0, y, Size::Body);
                if mask != 0 {
                    let left = x0 + f32::from(line.width()) + m::TAG_GAP;
                    annotations::paint_dots(painter, left, y, mask, list.tag_colors(), under);
                }
                y += lh / 2.0 + small / 2.0 + 2.0;
                list.buf.clear();
                let ext = list.core.listing().ext(item);
                match ic.icons.type_name(ext, it.is_dir()) {
                    Some(t) => list.buf.push_str(t),
                    None => details::type_fallback(ext, it.is_dir(), &mut list.buf),
                }
                let secondary = faded(p.text_secondary, fade);
                let clip = rect.intersect(frame.clip);
                let buf = std::mem::take(&mut list.buf);
                painter.clipped(clip, |pt| pt.text(v2(x0, y), Align::Left, &buf, Size::Small, secondary));
                list.buf = buf;
                if !it.is_dir() {
                    format::size_human(it.size, &mut list.buf);
                    let buf = std::mem::take(&mut list.buf);
                    let y = y + small + 2.0;
                    painter.clipped(clip, |pt| pt.text(v2(x0, y), Align::Left, &buf, Size::Small, secondary));
                    list.buf = buf;
                }
            }
            ViewMode::MediumIcons
            | ViewMode::LargeIcons
            | ViewMode::Landscape
            | ViewMode::Timeline
            | ViewMode::Fsn
            | ViewMode::Metro
            | ViewMode::Fps
            | ViewMode::Platformer
            | ViewMode::Icicle
            | ViewMode::Treemap
            | ViewMode::Sunburst
            | ViewMode::Calendar
            | ViewMode::Library => {
                let icon = Rect::from_min_size(
                    v2(rect.center().x - icon_size / 2.0, rect.top() + 6.0),
                    v2(icon_size, icon_size),
                );
                paint::icon(&list.view_read(), painter, ic, icon, item, icon_size, under);
                let mask = list.tag_mask(item);
                if mask != 0 {
                    // Like a badge at the icon's top right corner: the names below keep their place.
                    let w = annotations::dots_width(mask);
                    let left = (icon.right() - w + m::TAG_DOT / 2.0).min(rect.right() - w - 2.0);
                    let top = icon.top() + m::TAG_DOT / 2.0;
                    annotations::paint_dots(painter, left, top, mask, list.tag_colors(), under);
                }
                let name = list.display_name(item);
                let elided = two_lines(painter, name, text, rect.width() - 8.0, rect.center().x, icon.bottom() + 4.0);
                if elided && st.hovered {
                    list.core.pointer_mut().tip = Some((rect, list.core.content().item_ref(item)));
                }
            }
        }
    }
}

/// Paints `name` centered under an icon in at most two lines (broken anywhere, the rest elided with "…");
/// returns whether it was shortened.
fn two_lines(painter: &mut Painter, name: &str, color: Rgba, max: f32, center: f32, top: f32) -> bool {
    let lh = painter.line_height(Size::Body);
    let full = painter.shape(name, Size::Body, color);
    let width = f32::from(full.width());
    if width <= max {
        painter.line(&full, center - width / 2.0, top + lh / 2.0, Size::Body);
        return false;
    }
    let split = full.index_for_x(px(max)).filter(|&i| i > 0).unwrap_or(name.len().min(1));
    let split = (0..=split).rev().find(|&i| name.is_char_boundary(i)).unwrap_or(0).max(first_char_len(name));
    let (first, rest) = name.split_at(split.min(name.len()));
    let line = painter.shape(first, Size::Body, color);
    let w = f32::from(line.width());
    painter.line(&line, center - w / 2.0, top + lh / 2.0, Size::Body);
    let second = painter.shape(rest, Size::Body, color);
    let w2 = f32::from(second.width());
    if w2 <= max {
        painter.line(&second, center - w2 / 2.0, top + lh * 1.5, Size::Body);
        return false;
    }
    let ellipsis = painter.glyph_width('…', Size::Body);
    let cut = second.index_for_x(px((max - ellipsis).max(0.0))).unwrap_or(0);
    let cut = (0..=cut).rev().find(|&i| rest.is_char_boundary(i)).unwrap_or(0);
    let line = painter.shape_with_ellipsis(&rest[..cut], Size::Body, color);
    let w3 = f32::from(line.width());
    painter.line(&line, center - w3 / 2.0, top + lh * 1.5, Size::Body);
    true
}

fn first_char_len(s: &str) -> usize {
    s.chars().next().map_or(0, char::len_utf8)
}
