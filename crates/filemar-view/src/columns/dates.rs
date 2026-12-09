//! The four date columns (modified, created, accessed, changed): the date in the user's format, sorted by time,
//! newest first when chosen.

use super::{AutoWidth, CellCx, ColumnCell, ColumnSpec, Needs, Placement, SortCx, SortValue, Widths};
use filemar_core::settings::{ColumnGroup, ColumnId};
use filemar_fs::listing::{ItemIx, Listing, SortDirection};
use filemar_fs::time::Timestamp;
use filemar_i18n::tr_mark;
use filemar_ui_base::format;
use filemar_ui_base::text::Align;

pub static MODIFIED: ColumnSpec =
    date_column(ColumnId::MODIFIED, tr_mark!("common.date_modified"), &DateCell(modified));
pub static CREATED: ColumnSpec = date_column(ColumnId::CREATED, tr_mark!("common.date_created"), &DateCell(created));
pub static ACCESSED: ColumnSpec =
    date_column(ColumnId::ACCESSED, tr_mark!("common.date_accessed"), &DateCell(Listing::accessed));
pub static CHANGED: ColumnSpec =
    date_column(ColumnId::CHANGED, tr_mark!("common.date_changed"), &DateCell(Listing::changed));

const fn date_column(id: ColumnId, label: &'static str, cell: &'static DateCell) -> ColumnSpec {
    ColumnSpec {
        id,
        label,
        menu_label: None,
        group: ColumnGroup::Dates,
        align: Align::Left,
        widths: Widths { default: 150.0, comfortable: 110.0 },
        auto: AutoWidth::Dates,
        placement: Placement::LOOK,
        sort_start: SortDirection::Descending,
        needs: Needs::NONE,
        cell,
    }
}

fn modified(listing: &Listing, item: ItemIx) -> Option<Timestamp> {
    listing[item].modified
}

fn created(listing: &Listing, item: ItemIx) -> Option<Timestamp> {
    listing[item].created
}

/// A date column's cell: the date it shows of an item.
struct DateCell(fn(&Listing, ItemIx) -> Option<Timestamp>);

impl ColumnCell for DateCell {
    fn text(&self, cx: &mut CellCx<'_>, out: &mut String) {
        format::date((self.0)(cx.view.core.listing(), cx.item), out);
    }

    fn sort_value<'s>(&self, cx: &SortCx<'s>, item: ItemIx) -> SortValue<'s> {
        SortValue::Number(Timestamp::order_key((self.0)(cx.listing, item)))
    }
}
