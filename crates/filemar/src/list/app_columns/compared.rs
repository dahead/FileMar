//! The Hash and Checksum columns of a compare result: the start of a file's BLAKE3 hash (the group head names it
//! whole), and the checksum computed on demand right after it.

use super::{cell_info, sort_info};
use filemar_core::settings::{ColumnGroup, ColumnId};
use filemar_fs::listing::{ItemIx, SortDirection};
use filemar_i18n::tr_mark;
use filemar_ui_base::text::Align;
use filemar_view::columns::{AutoWidth, CellCx, ColumnCell, ColumnSpec, Needs, Placement, SortCx, SortValue, Widths};
use filemar_view::core::ListCore;
use filemar_view::rows::{ListColumns, ListKind};
use std::borrow::Cow;
use std::fmt::Write as _;

pub(crate) static HASH: ColumnSpec = ColumnSpec {
    id: ColumnId::new("Hash"),
    label: tr_mark!("compare.hash_column"),
    menu_label: None,
    group: ColumnGroup::Item,
    align: Align::Left,
    widths: Widths { default: 150.0, comfortable: 90.0 },
    auto: AutoWidth::None,
    placement: Placement::Look { when: compare_result },
    sort_start: SortDirection::Ascending,
    needs: Needs::FACTS,
    cell: &HashCell,
};

pub(crate) static CHECKSUM: ColumnSpec = ColumnSpec {
    id: ColumnId::new("Checksum"),
    label: tr_mark!("compare.checksum_column"),
    menu_label: None,
    group: ColumnGroup::Item,
    align: Align::Left,
    widths: Widths { default: 300.0, comfortable: 120.0 },
    auto: AutoWidth::None,
    placement: Placement::Follows { after: ColumnId::new("Hash"), when: with_checksums },
    sort_start: SortDirection::Ascending,
    needs: Needs::FACTS.and(Needs::CHECKSUMS),
    cell: &ChecksumCell,
};

fn compare_result(list: ListColumns) -> bool {
    matches!(list.kind, ListKind::Compare { .. })
}

fn with_checksums(list: ListColumns) -> bool {
    list.kind == ListKind::Compare { checksums: true }
}

struct HashCell;

impl ColumnCell for HashCell {
    fn text(&self, cx: &mut CellCx<'_>, out: &mut String) {
        out.clear();
        let core: &ListCore = cx.view.core;
        let hash = cell_info(cx).and_then(|info| info.compare_result(core)?.files.get(cx.item.as_usize())?.hash);
        if let Some(hash) = hash {
            out.push_str(&hash.short_hex(8));
            out.push('…');
        }
    }

    fn sort_value<'s>(&self, cx: &SortCx<'s>, item: ItemIx) -> SortValue<'s> {
        let hash =
            sort_info(cx).and_then(|(view, info)| info.compare_result(view.core)?.files.get(item.as_usize())?.hash);
        match hash {
            Some(hash) => SortValue::Number(hash.order_key()),
            None => SortValue::Missing,
        }
    }
}

struct ChecksumCell;

impl ColumnCell for ChecksumCell {
    fn text(&self, cx: &mut CellCx<'_>, out: &mut String) {
        out.clear();
        if let Some(value) = cell_info(cx).and_then(|info| info.checksum(cx.item)) {
            let _ = write!(out, "{value}");
        }
    }

    fn sort_value<'s>(&self, cx: &SortCx<'s>, item: ItemIx) -> SortValue<'s> {
        match sort_info(cx).and_then(|(_, info)| info.checksum(item)) {
            Some(value) => SortValue::Text(Cow::Owned(value.to_string())),
            None => SortValue::Missing,
        }
    }
}
