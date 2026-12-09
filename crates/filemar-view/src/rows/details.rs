//! Rows of the details view: icon and name, then one cell per shown column.

use super::{Frame, RowsCx, RowsStyle, ShownColumn};
use crate::columns::CellCx;
use crate::marks;
use crate::paint::{self, IconCtx, ItemState};
use filemar_core::settings::Column;
use filemar_fs::listing::{Row, Rows};
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::text::{Align, Painter, Size, faded};
use filemar_ui_base::theme::metrics as m;

/// Smallest zoomed icon of the details and list views that shows thumbnails.
pub const THUMBNAIL_MIN: f32 = 32.0;

/// Paints the visible rows in the header's columns; returns them.
pub(super) fn paint(
    rcx: &mut RowsCx<'_, '_>,
    painter: &mut Painter,
    frame: &Frame,
    ic: &mut IconCtx,
    style: RowsStyle,
) -> Rows {
    let RowsCx { vcx, facts, header, groups } = rcx;
    let (p, icon_size) = (ic.palette, style.icon);
    let stripe = paint::stripe(p);
    let rows = frame.layout.visible(frame.viewport, vcx.core.shown().view().len());
    for row in rows {
        let item = vcx.core.shown().view()[row];
        let rect = frame.screen_rect(frame.layout.item_rect(row));
        let st = ItemState::of(&*vcx.core, item, row);
        // Counted from the row's group, so every group starts with a plain row.
        let start = groups.map_or(Row::FIRST, |g| g.group_start(row));
        let striped = style.stripes && row.since(start) % 2 == 1;
        if striped {
            painter.rect(rect, 0.0, stripe);
        }
        let under = paint::background(painter, rect.shrink2(v2(0.0, 1.0)), st, p);
        let under = if striped && under == p.content { stripe } else { under };
        marks::bar(painter, rect, vcx.compare_marks().and_then(|m| m.get(item).copied()), p);
        let it = *vcx.core.listing().item(item);
        let fade = vcx.fade(item, &it);
        for &ShownColumn { column: c, x, width: w } in &header.cols {
            let cell = Rect::from_min_size(v2(rect.left() + x, rect.top()), v2(w, rect.height()));
            let clip = cell.shrink2(v2(1.0, 0.0)).intersect(frame.clip);
            if !clip.is_positive() {
                continue;
            }
            let cy = cell.center().y;
            match c {
                Column::Name => {
                    let icon = Rect::from_center_size(
                        v2(cell.left() + m::CELL_PAD + icon_size / 2.0, cy),
                        v2(icon_size, icon_size),
                    );
                    painter.clipped(clip, |pt| paint::icon(&vcx.read(), pt, ic, icon, item, icon_size, under));
                    let x0 = icon.right() + m::ICON_GAP;
                    let max = cell.right() - m::CELL_PAD - x0;
                    let tags = vcx.tag_set(item);
                    let dots = if tags.is_empty() { 0.0 } else { marks::dots_width(tags) + m::TAG_GAP };
                    let name = vcx.display_name(item);
                    let (line, short) = painter.name_line(name, faded(p.text, fade), (max - dots).max(0.0));
                    if short && st.hovered {
                        let size = v2(f32::from(line.width()), rect.height());
                        let tip = Rect::from_min_size(v2(x0, rect.top()), size);
                        let at = vcx.core.content().item_ref(item);
                        vcx.core.pointer_mut().tip = Some((tip, at));
                    }
                    painter.clipped(clip, |pt| pt.line(&line, x0, cy, Size::Body));
                    if !tags.is_empty() {
                        let left = x0 + f32::from(line.width()) + m::TAG_GAP;
                        let colors = vcx.tag_colors();
                        painter.clipped(clip, |pt| marks::paint_dots(pt, left, cy, tags, colors, under));
                    }
                }
                Column::Tags => {
                    let tags = vcx.tag_set(item);
                    if !tags.is_empty() {
                        let left = cell.left() + m::CELL_PAD;
                        let colors = vcx.tag_colors();
                        let w = painter.clipped(clip, |pt| marks::paint_dots(pt, left, cy, tags, colors, under));
                        let mut text = vcx.core.viewport_mut().take_scratch();
                        facts.tag_names_into(tags, &mut text);
                        let color = faded(p.text_secondary, fade);
                        let pos = v2(left + w + m::TAG_GAP, cy);
                        painter.clipped(clip, |pt| pt.text(pos, Align::Left, &text, Size::Body, color));
                        vcx.core.viewport_mut().put_scratch(text);
                    }
                }
                Column::Status => painter.clipped(clip, |pt| paint::cloud_status(pt, cell.center(), &it, p)),
                _ => {
                    let Some(spec) = vcx.host().columns().get(c.id()) else { continue };
                    let mut text = vcx.core.viewport_mut().take_scratch();
                    {
                        let view = vcx.read();
                        let mut ccx = CellCx { view: &view, facts: *facts, icons: &mut *ic.icons, item, it: &it };
                        spec.cell.text(&mut ccx, &mut text);
                    }
                    if text.is_empty() {
                        vcx.core.viewport_mut().put_scratch(text);
                        continue;
                    }
                    let color = faded(p.text_secondary, fade);
                    let x = match spec.align {
                        Align::Left => cell.left() + m::CELL_PAD,
                        Align::Center => cell.center().x,
                        Align::Right => cell.right() - m::CELL_PAD,
                    };
                    painter.clipped(clip, |pt| pt.text(v2(x, cy), spec.align, &text, Size::Body, color));
                    vcx.core.viewport_mut().put_scratch(text);
                }
            }
        }
    }
    rows
}
