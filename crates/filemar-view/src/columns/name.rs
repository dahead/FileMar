//! The Name column: the item's icon, its name (with a tooltip when shortened) and its tags' color dots; icon and
//! name are the row's grip, where a press takes the item instead of drawing the rubber band. It is the
//! master column: never hidden, it takes the width the others leave, and as every order's tie-breaker it sorts by
//! nothing of its own.

use super::{AutoWidth, CellCx, ColumnCell, ColumnSpec, Needs, PaintCx, Placement, SortCx, SortValue, Widths};
use crate::marks;
use crate::paint::{self, IconCtx};
use filemar_core::settings::{ColumnGroup, ColumnId};
use filemar_fs::listing::{ItemIx, SortDirection};
use filemar_i18n::tr_mark;
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::text::{Align, Painter, Size, faded};
use filemar_ui_base::theme::metrics as m;

pub static NAME: ColumnSpec = ColumnSpec {
    id: ColumnId::NAME,
    label: tr_mark!("common.name"),
    menu_label: None,
    group: ColumnGroup::Item,
    align: Align::Left,
    widths: Widths { default: 320.0, comfortable: 160.0 },
    auto: AutoWidth::None,
    placement: Placement::LOOK,
    sort_start: SortDirection::Ascending,
    needs: Needs::NONE,
    cell: &NameCell,
};

struct NameCell;

impl ColumnCell for NameCell {
    fn text(&self, cx: &mut CellCx<'_>, out: &mut String) {
        out.clear();
        out.push_str(cx.view.display_name(cx.item));
    }

    fn paint(&self, cx: &mut PaintCx<'_, '_>, painter: &mut Painter, ic: &mut IconCtx) -> bool {
        let (cell, clip, size, item, under) = (cx.cell, cx.clip, cx.icon_size, cx.item, cx.under);
        let cy = cell.center().y;
        let icon = Rect::from_center_size(v2(cell.left() + m::CELL_PAD + size / 2.0, cy), v2(size, size));
        let vcx = &mut *cx.vcx;
        painter.clipped(clip, |pt| paint::icon(&vcx.read(), pt, ic, icon, item, size, under));
        let x0 = icon.right() + m::ICON_GAP;
        let max = cell.right() - m::CELL_PAD - x0;
        let tags = vcx.tag_set(item);
        let dots = if tags.is_empty() { 0.0 } else { marks::dots_width(tags) + m::TAG_GAP };
        let name = vcx.display_name(item);
        let (line, short) = painter.name_line(name, faded(cx.ink, cx.fade), (max - dots).max(0.0));
        if short && cx.state.hovered {
            let tip = Rect::from_min_size(v2(x0, cx.row.top()), v2(f32::from(line.width()), cx.row.height()));
            let at = vcx.core.content().item_ref(item);
            vcx.core.pointer_mut().tip = Some((tip, at));
        }
        // Icon and name hold the item; the rest of the row is free for the rubber band.
        let name_end = x0 + f32::from(line.width());
        vcx.core.pointer_mut().grips.paint(item, cell.left(), (name_end + m::CELL_PAD).min(cell.right()));
        painter.clipped(clip, |pt| pt.line(&line, x0, cy, Size::Body));
        if !tags.is_empty() {
            let left = x0 + f32::from(line.width()) + m::TAG_GAP;
            let colors = vcx.status().tag_colors;
            painter.clipped(clip, |pt| marks::paint_dots(pt, left, cy, tags, colors, under));
        }
        true
    }

    /// Every item alike: the tie-breaker (the natural name order) decides.
    fn sort_value<'s>(&self, _cx: &SortCx<'s>, _item: ItemIx) -> SortValue<'s> {
        SortValue::Number(0)
    }
}
