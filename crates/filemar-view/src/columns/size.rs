//! The Size column: files' sizes, and folders' once calculated; largest first when chosen. Calculated folder sizes
//! are stored in the items, so the order follows them as they arrive.

use super::{AutoWidth, CellCx, ColumnCell, ColumnSpec, MeasureCx, Needs, Placement, SortCx, SortValue, Widths};
use filemar_core::settings::{ColumnGroup, ColumnId};
use filemar_fs::listing::{ItemIx, SortDirection};
use filemar_i18n::tr_mark;
use filemar_ui_base::format;
use filemar_ui_base::text::Align;

pub static SIZE: ColumnSpec = ColumnSpec {
    id: ColumnId::SIZE,
    label: tr_mark!("common.size"),
    menu_label: None,
    group: ColumnGroup::Item,
    align: Align::Right,
    widths: Widths { default: 100.0, comfortable: 60.0 },
    auto: AutoWidth::Measure(largest),
    placement: Placement::LOOK,
    sort_start: SortDirection::Descending,
    needs: Needs::FOLDER_SIZES,
    cell: &SizeCell,
};

struct SizeCell;

impl ColumnCell for SizeCell {
    fn text(&self, cx: &mut CellCx<'_>, out: &mut String) {
        if cx.it.is_dir() && !cx.view.folder_size_known(cx.item) {
            out.clear();
        } else {
            format::size_kb(cx.it.size, out);
        }
    }

    fn sort_value<'s>(&self, cx: &SortCx<'s>, item: ItemIx) -> SortValue<'s> {
        SortValue::Number(cx.listing[item].size)
    }
}

/// The width of the largest size the column shows: files, and folders whose size was calculated.
fn largest(cx: &mut MeasureCx<'_>) -> f32 {
    let listing = cx.view.core.listing();
    let largest = listing
        .ixs()
        .filter_map(|i| {
            let it = listing.item(i);
            (!it.is_dir() || cx.view.folder_size_known(i)).then_some(it.size)
        })
        .max()
        .unwrap_or(0);
    format::size_kb(largest, cx.text);
    (cx.measure)(cx.text)
}
