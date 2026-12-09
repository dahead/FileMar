//! The Deleted column of the trash: when an item was deleted, right after the date it was modified; newest first
//! when chosen.

use super::{cell_info, sort_info};
use filemar_core::settings::{ColumnGroup, ColumnId};
use filemar_fs::listing::{ItemIx, SortDirection};
use filemar_fs::time::Timestamp;
use filemar_i18n::tr_mark;
use filemar_ui_base::format;
use filemar_ui_base::text::Align;
use filemar_view::columns::{AutoWidth, CellCx, ColumnCell, ColumnSpec, Needs, Placement, SortCx, SortValue, Widths};
use filemar_view::rows::{ListColumns, ListKind};

pub(crate) static DELETED: ColumnSpec = ColumnSpec {
    id: ColumnId::new("Deleted"),
    label: tr_mark!("list.date_deleted"),
    menu_label: None,
    group: ColumnGroup::Dates,
    align: Align::Left,
    widths: Widths { default: 150.0, comfortable: 110.0 },
    auto: AutoWidth::Dates,
    placement: Placement::Follows { after: ColumnId::MODIFIED, when: in_trash },
    sort_start: SortDirection::Descending,
    needs: Needs::FACTS,
    cell: &DeletedCell,
};

fn in_trash(list: ListColumns) -> bool {
    list.kind == ListKind::Trash
}

struct DeletedCell;

impl ColumnCell for DeletedCell {
    fn text(&self, cx: &mut CellCx<'_>, out: &mut String) {
        out.clear();
        if let Some(deleted) = cell_info(cx).and_then(|info| info.trash_entry(cx.item)?.deleted) {
            format::date(Some(deleted), out);
        }
    }

    fn sort_value<'s>(&self, cx: &SortCx<'s>, item: ItemIx) -> SortValue<'s> {
        match sort_info(cx).and_then(|(_, info)| info.trash_entry(item)?.deleted) {
            Some(deleted) => SortValue::Number(Timestamp::order_key(Some(deleted))),
            None => SortValue::Missing,
        }
    }
}
