//! The Origin column of the trash: the folder an item was deleted from, right after its name.

use super::{cell_info, sort_info};
use filemar_core::settings::{ColumnGroup, ColumnId};
use filemar_fs::listing::{ItemIx, SortDirection};
use filemar_i18n::tr_mark;
use filemar_ui_base::text::Align;
use filemar_view::columns::{AutoWidth, CellCx, ColumnCell, ColumnSpec, Needs, Placement, SortCx, SortValue, Widths};
use filemar_view::rows::{ListColumns, ListKind};
use std::path::Path;

pub(crate) static ORIGIN: ColumnSpec = ColumnSpec {
    id: ColumnId::new("Origin"),
    label: tr_mark!("list.original_location"),
    menu_label: None,
    group: ColumnGroup::Item,
    align: Align::Left,
    widths: Widths { default: 260.0, comfortable: 120.0 },
    auto: AutoWidth::None,
    placement: Placement::Follows { after: ColumnId::NAME, when: in_trash },
    sort_start: SortDirection::Ascending,
    needs: Needs::FACTS,
    cell: &OriginCell,
};

fn in_trash(list: ListColumns) -> bool {
    list.kind == ListKind::Trash
}

struct OriginCell;

impl ColumnCell for OriginCell {
    fn text(&self, cx: &mut CellCx<'_>, out: &mut String) {
        out.clear();
        if let Some(folder) = cell_info(cx).and_then(|info| info.trash_entry(cx.item)?.original.as_deref()?.parent()) {
            out.push_str(&folder.to_string_lossy());
        }
    }

    fn sort_value<'s>(&self, cx: &SortCx<'s>, item: ItemIx) -> SortValue<'s> {
        match sort_info(cx).and_then(|(_, info)| info.trash_entry(item)?.original.as_deref()?.parent()) {
            Some(folder) => SortValue::Text(Path::to_string_lossy(folder)),
            None => SortValue::Missing,
        }
    }
}
