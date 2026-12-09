//! The Folder column: where an item lies – a search hit's folder below the searched one, the original location in
//! the trash, the real folder in tag and compare views. Shown right after the name in those lists.

use super::{cell_info, sort_info};
use filemar_core::settings::{ColumnGroup, ColumnId};
use filemar_fs::listing::{ItemIx, SortDirection};
use filemar_i18n::tr_mark;
use filemar_ui_base::text::Align;
use filemar_view::columns::{AutoWidth, CellCx, ColumnCell, ColumnSpec, Needs, Placement, SortCx, SortValue, Widths};
use filemar_view::rows::{ListColumns, ListKind};
use std::borrow::Cow;

pub(crate) static FOLDER: ColumnSpec = ColumnSpec {
    id: ColumnId::new("Folder"),
    label: tr_mark!("list.folder"),
    menu_label: None,
    group: ColumnGroup::Item,
    align: Align::Left,
    widths: Widths { default: 260.0, comfortable: 120.0 },
    auto: AutoWidth::None,
    placement: Placement::Follows { after: ColumnId::NAME, when: items_elsewhere },
    sort_start: SortDirection::Ascending,
    needs: Needs::FACTS,
    cell: &FolderCell,
};

/// The list's items lie in many folders.
fn items_elsewhere(list: ListColumns) -> bool {
    match list.kind {
        ListKind::Search { .. } | ListKind::Trash | ListKind::Tagged | ListKind::Compare { .. } => true,
        ListKind::Folder => false,
    }
}

struct FolderCell;

impl ColumnCell for FolderCell {
    fn text(&self, cx: &mut CellCx<'_>, out: &mut String) {
        out.clear();
        if let Some(info) = cell_info(cx) {
            info.folder_label(cx.item, out);
        }
    }

    fn sort_value<'s>(&self, cx: &SortCx<'s>, item: ItemIx) -> SortValue<'s> {
        let Some((_, info)) = sort_info(cx) else { return SortValue::Missing };
        let mut folder = String::new();
        info.folder_label(item, &mut folder);
        SortValue::Text(Cow::Owned(folder))
    }
}
