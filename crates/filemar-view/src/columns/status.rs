//! The Status column: the cloud sync state of the item as an icon (on this device, kept on it, online only); shown
//! only in cloud folders.

use super::{AutoWidth, CellCx, ColumnCell, ColumnSpec, Needs, PaintCx, Placement, SortCx, SortValue, Widths};
use crate::paint::{self, IconCtx};
use crate::rows::ListColumns;
use filemar_core::settings::{ColumnGroup, ColumnId};
use filemar_fs::listing::{CloudState, ItemIx, SortDirection};
use filemar_i18n::tr_mark;
use filemar_ui_base::text::{Align, Painter};
use filemar_ui_base::theme::metrics as m;

/// Width of the cloud status icon cell.
const STATUS_WIDTH: f32 = 44.0;

pub static STATUS: ColumnSpec = ColumnSpec {
    id: ColumnId::new("Status"),
    label: tr_mark!("list.status"),
    menu_label: Some(tr_mark!("list.status_cloud_folders")),
    group: ColumnGroup::Cloud,
    align: Align::Center,
    widths: Widths { default: 64.0, comfortable: STATUS_WIDTH },
    auto: AutoWidth::Content(STATUS_WIDTH - 2.0 * m::CELL_PAD),
    placement: Placement::Look { when: in_cloud },
    sort_start: SortDirection::Ascending,
    needs: Needs::NONE,
    cell: &StatusCell,
};

fn in_cloud(list: ListColumns) -> bool {
    list.cloud
}

struct StatusCell;

impl ColumnCell for StatusCell {
    /// An icon only.
    fn text(&self, _cx: &mut CellCx<'_>, out: &mut String) {
        out.clear();
    }

    fn paint(&self, cx: &mut PaintCx<'_, '_>, painter: &mut Painter, ic: &mut IconCtx) -> bool {
        let (center, it, p) = (cx.cell.center(), cx.it, ic.palette);
        painter.clipped(cx.clip, |pt| paint::cloud_status(pt, center, it, p));
        true
    }

    /// On this device first, online only last.
    fn sort_value<'s>(&self, cx: &SortCx<'s>, item: ItemIx) -> SortValue<'s> {
        let rank = match cx.listing[item].attrs().cloud_state() {
            CloudState::Local => 0,
            CloudState::Pinned => 1,
            CloudState::RecallOnOpen => 2,
            CloudState::OnlineOnly => 3,
        };
        SortValue::Number(rank)
    }
}
