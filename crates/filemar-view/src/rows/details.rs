//! Rows of the details view: one cell per shown column, painted by the column's description (its own painting, or
//! its text in its alignment).

use super::{Frame, RowsCx, RowsStyle, ShownColumn};
use crate::columns::{CellCx, PaintCx};
use crate::marks;
use crate::paint::{self, IconCtx, ItemPlace, ItemState};
use filemar_fs::listing::Rows;
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::text::{Align, Painter, Size, faded};
use filemar_ui_base::theme::metrics as m;

/// Paints the visible rows in the header's columns; returns them.
pub(super) fn paint(
    rcx: &mut RowsCx<'_, '_>,
    painter: &mut Painter,
    frame: &Frame,
    ic: &mut IconCtx,
    style: RowsStyle,
) -> Rows {
    let RowsCx { vcx, facts, header, .. } = rcx;
    let (p, icon_size) = (ic.palette, style.icon);
    let stripe = paint::stripe(p);
    let rows = frame.layout.visible(frame.viewport, vcx.core.shown().view().len());
    for row in rows {
        let item = vcx.core.shown().view()[row];
        let rect = frame.screen_rect(frame.layout.item_rect(row));
        let st = ItemState::of(&*vcx.core, item, row);
        // Counted from the row's group, so every group starts with a plain row.
        let start = frame.layout.groups().start_of(row);
        let striped = style.stripes && row.since(start) % 2 == 1;
        if striped {
            painter.rect(rect, 0.0, stripe);
        }
        let skin =
            paint::background(painter, ItemPlace::Row(rect.shrink2(v2(0.0, p.look.sizes().rows.list_inset))), st, p);
        let under = if striped && skin.ground.is_none() { stripe } else { skin.under };
        let (ink, quiet_ink) = (skin.ink, skin.quiet_ink);
        marks::bar(painter, rect, vcx.compare_marks().and_then(|m| m.get(item).copied()), p);
        let it = *vcx.core.listing().item(item);
        let fade = vcx.fade(item, &it);
        for &ShownColumn { spec, x, width: w, .. } in &header.cols {
            let cell = Rect::from_min_size(v2(rect.left() + x, rect.top()), v2(w, rect.height()));
            let clip = cell.shrink2(v2(1.0, 0.0)).intersect(frame.clip);
            if !clip.is_positive() {
                continue;
            }
            let mut pcx = PaintCx {
                vcx,
                facts: *facts,
                item,
                it: &it,
                row: rect,
                cell,
                clip,
                under,
                ink,
                quiet_ink,
                fade,
                state: st,
                icon_size,
            };
            if spec.cell.paint(&mut pcx, painter, ic) {
                continue;
            }
            let mut text = vcx.core.viewport_mut().take_scratch();
            {
                let view = vcx.read();
                let mut ccx = CellCx { view: &view, facts: *facts, icons: &mut *ic.icons, item, it: &it };
                spec.cell.text(&mut ccx, &mut text);
            }
            if !text.is_empty() {
                let x = match spec.align {
                    Align::Left => cell.left() + m::CELL_PAD,
                    Align::Center => cell.center().x,
                    Align::Right => cell.right() - m::CELL_PAD,
                };
                let color = faded(quiet_ink, fade);
                let at = v2(x, cell.center().y);
                painter.clipped(clip, |pt| match spec.align {
                    Align::Left => pt.text_up_to(at, cell.right() - 1.0, &text, Size::Body, color),
                    Align::Center | Align::Right => {
                        pt.text(at, spec.align, &text, Size::Body, color);
                    }
                });
            }
            vcx.core.viewport_mut().put_scratch(text);
        }
    }
    rows
}
