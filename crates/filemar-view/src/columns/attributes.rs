//! The Attributes column: the item's attribute letters ("RHSAL": read-only, hidden, system, archive, link).

use super::{AutoWidth, CellCx, ColumnCell, ColumnSpec, Needs, Placement, SortCx, SortValue, Widths};
use filemar_core::settings::{ColumnGroup, ColumnId};
use filemar_fs::listing::{ItemIx, SortDirection};
use filemar_i18n::tr_mark;
use filemar_ui_base::format;
use filemar_ui_base::text::Align;

pub static ATTRIBUTES: ColumnSpec = ColumnSpec {
    id: ColumnId::new("Attributes"),
    label: tr_mark!("common.attributes"),
    menu_label: None,
    group: ColumnGroup::Item,
    align: Align::Left,
    widths: Widths { default: 90.0, comfortable: 60.0 },
    auto: AutoWidth::Sample("RHSAL"),
    placement: Placement::LOOK,
    sort_start: SortDirection::Ascending,
    needs: Needs::NONE,
    cell: &AttributesCell,
};

struct AttributesCell;

impl ColumnCell for AttributesCell {
    fn text(&self, cx: &mut CellCx<'_>, out: &mut String) {
        format::attributes(cx.it, out);
    }

    /// The letters packed into a number from the first letter on, so the numbers sort like the texts (a handful of
    /// ASCII letters fit).
    fn sort_value<'s>(&self, cx: &SortCx<'s>, item: ItemIx) -> SortValue<'s> {
        let mut letters = String::new();
        format::attributes(&cx.listing[item], &mut letters);
        let packed = letters.bytes().take(8).enumerate().fold(0u64, |n, (i, b)| n | u64::from(b) << (56 - 8 * i));
        SortValue::Number(packed)
    }
}
