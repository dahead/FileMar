//! The Compare column: the mark of "Compare the two lists" (only here, newer, older, different, same), right after
//! the name while the list is compared; sorted with what to copy first.

use super::{AutoWidth, CellCx, ColumnCell, ColumnSpec, Needs, Placement, SortCx, SortValue, Widths};
use crate::marks;
use crate::rows::ListColumns;
use filemar_core::settings::{ColumnGroup, ColumnId};
use filemar_fs::listing::{ItemIx, SortDirection};
use filemar_i18n::tr_mark;
use filemar_ui_base::text::Align;

pub static COMPARE: ColumnSpec = ColumnSpec {
    id: ColumnId::new("Compare"),
    label: tr_mark!("list.compare_column"),
    menu_label: None,
    group: ColumnGroup::Item,
    align: Align::Left,
    widths: Widths { default: 120.0, comfortable: 90.0 },
    auto: AutoWidth::None,
    placement: Placement::Follows { after: ColumnId::NAME, when: comparing },
    sort_start: SortDirection::Ascending,
    needs: Needs::FACTS.and(Needs::COMPARE_MARKS),
    cell: &CompareCell,
};

fn comparing(list: ListColumns) -> bool {
    list.comparing
}

struct CompareCell;

impl ColumnCell for CompareCell {
    fn text(&self, cx: &mut CellCx<'_>, out: &mut String) {
        out.clear();
        out.extend(cx.view.compare_marks().and_then(|m| m.get(cx.item).copied()).map(marks::mark_text));
    }

    fn sort_value<'s>(&self, cx: &SortCx<'s>, item: ItemIx) -> SortValue<'s> {
        match cx.list.and_then(|(view, _)| view.compare_marks()?.get(item).copied()) {
            Some(mark) => SortValue::Number(u64::from(mark.rank())),
            None => SortValue::Missing,
        }
    }
}
