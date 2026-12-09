//! The Dimensions and Duration columns: width × height of images and the playing time of audio and video, read
//! from the files' headers on a worker for the rows shown ([`Needs::MEDIA`]).

use super::{cell_info, sort_info};
use filemar_core::settings::{ColumnGroup, ColumnId};
use filemar_fs::listing::{ItemIx, SortDirection};
use filemar_fs::usage::format_duration;
use filemar_i18n::tr_mark;
use filemar_ui_base::text::Align;
use filemar_view::columns::{
    AutoWidth, CellCx, ColumnCell, ColumnSpec, MeasureCx, Needs, Placement, SortCx, SortValue, Widths,
};
use std::fmt::Write as _;
use std::time::Duration;

pub(crate) static DIMENSIONS: ColumnSpec = ColumnSpec {
    id: ColumnId::new("Dimensions"),
    label: tr_mark!("list.dimensions"),
    menu_label: None,
    group: ColumnGroup::Media,
    align: Align::Left,
    widths: Widths { default: 110.0, comfortable: 80.0 },
    auto: AutoWidth::Sample("8888 × 8888"),
    placement: Placement::LOOK,
    sort_start: SortDirection::Descending,
    needs: Needs::FACTS.and(Needs::MEDIA),
    cell: &DimensionsCell,
};

pub(crate) static DURATION: ColumnSpec = ColumnSpec {
    id: ColumnId::new("Duration"),
    label: tr_mark!("list.duration"),
    menu_label: None,
    group: ColumnGroup::Media,
    align: Align::Right,
    widths: Widths { default: 80.0, comfortable: 60.0 },
    auto: AutoWidth::Measure(longest),
    placement: Placement::LOOK,
    sort_start: SortDirection::Descending,
    needs: Needs::FACTS.and(Needs::MEDIA),
    cell: &DurationCell,
};

struct DimensionsCell;

impl ColumnCell for DimensionsCell {
    fn text(&self, cx: &mut CellCx<'_>, out: &mut String) {
        out.clear();
        if let Some(size) = cell_info(cx).and_then(|info| info.media(cx.item)?.dimensions) {
            let _ = write!(out, "{} × {}", size.width, size.height);
        }
    }

    /// By pixel count.
    fn sort_value<'s>(&self, cx: &SortCx<'s>, item: ItemIx) -> SortValue<'s> {
        match sort_info(cx).and_then(|(_, info)| info.media(item)?.dimensions) {
            Some(size) => SortValue::Number(u64::from(size.width) * u64::from(size.height)),
            None => SortValue::Missing,
        }
    }
}

struct DurationCell;

impl ColumnCell for DurationCell {
    fn text(&self, cx: &mut CellCx<'_>, out: &mut String) {
        out.clear();
        if let Some(duration) = cell_info(cx).and_then(|info| info.media(cx.item)?.duration) {
            format_duration(duration, out);
        }
    }

    fn sort_value<'s>(&self, cx: &SortCx<'s>, item: ItemIx) -> SortValue<'s> {
        match sort_info(cx).and_then(|(_, info)| info.media(item)?.duration) {
            Some(duration) => SortValue::Number(u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)),
            None => SortValue::Missing,
        }
    }
}

/// The width of the longest playing time shown (9:59:59).
fn longest(cx: &mut MeasureCx<'_>) -> f32 {
    format_duration(Duration::from_secs(35_999), cx.text);
    (cx.measure)(cx.text)
}
