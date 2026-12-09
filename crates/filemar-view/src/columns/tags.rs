//! The Tags column: the item's tags as color dots and names, sorted in tag list order (items carrying the first tag
//! of the list first, items without tags last).

use super::{AutoWidth, CellCx, ColumnCell, ColumnSpec, Needs, PaintCx, Placement, SortCx, SortValue, Widths};
use crate::marks;
use crate::paint::IconCtx;
use filemar_core::settings::{ColumnGroup, ColumnId};
use filemar_fs::listing::{ItemIx, SortDirection};
use filemar_i18n::tr_mark;
use filemar_ui_base::geom::v2;
use filemar_ui_base::text::{Align, Painter, Size, faded};
use filemar_ui_base::theme::metrics as m;

pub static TAGS: ColumnSpec = ColumnSpec {
    id: ColumnId::new("Tags"),
    label: tr_mark!("common.tags"),
    menu_label: None,
    group: ColumnGroup::Item,
    align: Align::Left,
    widths: Widths { default: 140.0, comfortable: 90.0 },
    auto: AutoWidth::None,
    placement: Placement::LOOK,
    sort_start: SortDirection::Ascending,
    needs: Needs::FACTS.and(Needs::TAGS),
    cell: &TagsCell,
};

struct TagsCell;

impl ColumnCell for TagsCell {
    fn text(&self, cx: &mut CellCx<'_>, out: &mut String) {
        out.clear();
        cx.facts.tag_names_into(cx.view.tag_set(cx.item), out);
    }

    fn paint(&self, cx: &mut PaintCx<'_, '_>, painter: &mut Painter, ic: &mut IconCtx) -> bool {
        let tags = cx.vcx.tag_set(cx.item);
        if tags.is_empty() {
            return true;
        }
        let (clip, cy, under) = (cx.clip, cx.cell.center().y, cx.under);
        let left = cx.cell.left() + m::CELL_PAD;
        let colors = cx.vcx.status().tag_colors;
        let w = painter.clipped(clip, |pt| marks::paint_dots(pt, left, cy, tags, colors, under));
        let mut text = cx.vcx.core.viewport_mut().take_scratch();
        cx.facts.tag_names_into(tags, &mut text);
        let color = faded(ic.palette.text_secondary, cx.fade);
        let pos = v2(left + w + m::TAG_GAP, cy);
        painter.clipped(clip, |pt| pt.text(pos, Align::Left, &text, Size::Body, color));
        cx.vcx.core.viewport_mut().put_scratch(text);
        true
    }

    fn sort_value<'s>(&self, cx: &SortCx<'s>, item: ItemIx) -> SortValue<'s> {
        match cx.list.map(|(view, _)| view.tag_set(item)) {
            Some(tags) if !tags.is_empty() => SortValue::Number(tags.rank()),
            _ => SortValue::Missing,
        }
    }
}
