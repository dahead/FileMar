//! The Match column: the first matching line of a full-text search hit ("12: the line"), right after the name in
//! such results.

use super::{cell_info, sort_info};
use filemar_core::settings::{ColumnGroup, ColumnId};
use filemar_fs::listing::{ItemIx, SortDirection};
use filemar_i18n::tr_mark;
use filemar_ui_base::text::Align;
use filemar_view::columns::{AutoWidth, CellCx, ColumnCell, ColumnSpec, Needs, Placement, SortCx, SortValue, Widths};
use filemar_view::rows::{ListColumns, ListKind};
use std::borrow::Cow;
use std::fmt::Write as _;

pub(crate) static MATCH: ColumnSpec = ColumnSpec {
    id: ColumnId::new("Match"),
    label: tr_mark!("list.match"),
    menu_label: None,
    group: ColumnGroup::Item,
    align: Align::Left,
    widths: Widths { default: 360.0, comfortable: 120.0 },
    auto: AutoWidth::None,
    placement: Placement::Follows { after: ColumnId::NAME, when: by_contents },
    sort_start: SortDirection::Ascending,
    needs: Needs::FACTS,
    cell: &MatchCell,
};

fn by_contents(list: ListColumns) -> bool {
    list.kind == ListKind::Search { full_text: true }
}

struct MatchCell;

impl ColumnCell for MatchCell {
    fn text(&self, cx: &mut CellCx<'_>, out: &mut String) {
        out.clear();
        if let Some(found) = cell_info(cx).and_then(|info| info.search_match(cx.item)) {
            let _ = write!(out, "{found}");
        }
    }

    fn sort_value<'s>(&self, cx: &SortCx<'s>, item: ItemIx) -> SortValue<'s> {
        match sort_info(cx).and_then(|(_, info)| info.search_match(item)) {
            Some(found) => SortValue::Text(Cow::Borrowed(&found.snippet)),
            None => SortValue::Missing,
        }
    }
}
