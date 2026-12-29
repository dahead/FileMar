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
    let ground = style.sheet.map_or(p.content, |sheet| sheet.ground);
    if let Some(sheet) = style.sheet {
        painter.rect(frame.clip, 0.0, sheet.ground);
        if let Some(column) = header.column(vcx.core.shown().sort().key) {
            // The first column begins with the list.
            let start = header.left + column.x;
            let left = if column.x == 0.0 { frame.clip.left() } else { start };
            let right = start + column.width;
            let sorted = Rect::from_min_max(v2(left, frame.clip.top()), v2(right, frame.clip.bottom()));
            painter.rect(sorted, 0.0, sheet.sorted);
        }
    }
    for row in rows {
        let item = vcx.core.shown().view()[row];
        let rect = frame.screen_rect(frame.layout.item_rect(row));
        // Counted from the row's group, so every group starts with a plain row.
        let start = frame.layout.groups().start_of(row);
        let st = ItemState::of(&*vcx.core, item, row)
            .in_run(&*vcx.core, row, |other| frame.layout.groups().start_of(other) == start);
        let striped = style.stripes && row.since(start) % 2 == 1;
        if striped {
            painter.rect(rect, 0.0, stripe);
        }
        if let Some(sheet) = style.sheet {
            let line =
                Rect::from_min_max(v2(frame.clip.left(), rect.bottom() - 1.0), v2(frame.clip.right(), rect.bottom()));
            painter.rect(line, 0.0, sheet.line);
        }
        // On a ruled sheet a selection goes from edge to edge.
        let marked = match style.sheet {
            Some(_) => Rect::from_min_max(v2(frame.clip.left(), rect.top()), v2(frame.clip.right(), rect.bottom())),
            None => rect,
        };
        // Where the look merges selected rows, a row reaches to the one it goes on with.
        let rows = p.look.sizes().rows;
        let inset = |joined: bool| if joined && rows.merged { 0.0 } else { rows.list_inset };
        let marked = Rect::from_min_max(
            v2(marked.left(), marked.top() + inset(st.run.follows())),
            v2(marked.right(), marked.bottom() - inset(st.run.goes_on())),
        );
        let skin = paint::background(painter, ItemPlace::Row(marked), st, p);
        let under = match skin.ground {
            Some(_) => skin.under,
            None if striped => stripe,
            None => ground,
        };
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
