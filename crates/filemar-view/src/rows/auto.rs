//! Auto widths of the details view's columns: the smallest width that keeps a column's header and text readable,
//! used while the user has not sized the column (and again after a double click on its border). Dates are measured
//! from samples in the user's date format, the size from the largest item, the type from the folder's file types
//! (their names as the system gives them), the other columns from samples. Measured again only when the folder, its
//! types, the date format or the language changed, and while type names are still on their way.

use super::RowsCx;
use super::details;
use super::header::{header_label, sort_key};
use crate::view_host::ItemIcons;
use filemar_core::settings::Column;
use filemar_fs::listing::FileType;
use filemar_fs::time::Timestamp;
use filemar_ui_base::format;
use filemar_ui_base::text::{Painter, Size};
use filemar_ui_base::theme::metrics as m;
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

/// The columns that get an auto width (the name fills the rest; search columns keep their default).
const AUTO: [Column; 10] = [
    Column::Modified,
    Column::Created,
    Column::Accessed,
    Column::Changed,
    Column::Type,
    Column::Size,
    Column::Attributes,
    Column::Dimensions,
    Column::Duration,
    Column::Status,
];

/// File types measured at most (a folder with more types gets the widest of these).
const MAX_TYPES: usize = 512;

/// How often the widths are measured again while type names are still missing.
const PENDING_RETRY: Duration = Duration::from_millis(250);

/// Width of the cloud status icon cell.
const STATUS_WIDTH: f32 = 44.0;

#[derive(Default)]
pub struct AutoWidths {
    widths: Vec<(Column, f32)>,
    key: u64,
    /// Some type names were not known yet when measured, and when.
    pending: Option<Instant>,
}

impl AutoWidths {
    /// The auto width of `c` (`None`: not measured, or a column without one).
    pub fn width(&self, c: Column) -> Option<f32> {
        self.widths.iter().find(|e| e.0 == c).map(|e| e.1)
    }
}

impl RowsCx<'_, '_> {
    /// Whether the auto widths must be measured again (cheap: no walk over the items).
    pub fn auto_widths_stale(&self) -> bool {
        let auto = &self.header.auto;
        auto.key != self.auto_widths_key() || auto.pending.is_some_and(|at| at.elapsed() >= PENDING_RETRY)
    }

    fn auto_widths_key(&self) -> u64 {
        let core = &*self.vcx.core;
        let mut h = std::hash::DefaultHasher::new();
        (
            core.content().load_generation(),
            core.listing().len(),
            core.listing().extensions().len(),
            self.vcx.sized_count(),
        )
            .hash(&mut h);
        let trash = self.in_trash();
        trash.hash(&mut h);
        // The date format and the language (a sample date and the headers in the current one).
        let mut sample = String::new();
        format::date(Some(Timestamp::now()), &mut sample);
        sample.hash(&mut h);
        for c in AUTO {
            header_label(c, trash).hash(&mut h);
        }
        h.finish()
    }

    /// Measures the auto widths of every column that has one.
    pub fn measure_auto_widths(&mut self, painter: &mut Painter, icons: &mut dyn ItemIcons) {
        let key = self.auto_widths_key();
        let trash = self.in_trash();
        let color = self.vcx.core.palette().text;
        let mut text = String::new();
        let mut measure = |s: &str| f32::from(painter.shape(s, Size::Body, color).width());
        let mut pending = false;
        let mut widths = Vec::with_capacity(AUTO.len());
        let dates = {
            let now = Timestamp::now();
            let day = Duration::from_secs(86_400);
            let mut widest: f32 = 0.0;
            // Today, yesterday, this week (relative dates) and a day in every month (month names).
            for back in [0, 1, 3].into_iter().chain((1..=13).map(|k| k * 31)) {
                format::date(now.checked_sub(back * day), &mut text);
                widest = widest.max(measure(&text));
            }
            widest
        };
        for c in AUTO {
            let content = match c {
                Column::Modified | Column::Created | Column::Accessed | Column::Changed => dates,
                Column::Size => {
                    format::size_kb(self.largest_size(), &mut text);
                    measure(&text)
                }
                Column::Type => {
                    let (widest, missing) = self.widest_type(icons, &mut measure, &mut text);
                    pending |= missing;
                    widest
                }
                Column::Attributes => measure("RHSAL"),
                Column::Dimensions => measure("8888 × 8888"),
                Column::Duration => {
                    filemar_fs::usage::format_duration(std::time::Duration::from_secs(35_999), &mut text);
                    measure(&text)
                }
                _ => STATUS_WIDTH - 2.0 * m::CELL_PAD,
            };
            // Sortable columns keep room for the sort chevron at the right edge, whichever column is sorted.
            let arrow = if sort_key(c).is_some() { 2.0 * m::SORT_ARROW_HALF + m::SORT_ARROW_GAP } else { 0.0 };
            let header = measure(header_label(c, trash)) + arrow;
            let width = (content.max(header) + 2.0 * m::CELL_PAD + 2.0).ceil().max(m::COLUMN_MIN_WIDTH);
            widths.push((c, width));
        }
        let auto = &mut self.header.auto;
        auto.widths = widths;
        auto.key = key;
        auto.pending = pending.then(Instant::now);
    }

    /// The largest size the Size column shows: files, and folders whose size was calculated.
    fn largest_size(&self) -> u64 {
        let listing = self.vcx.core.listing();
        listing
            .ixs()
            .filter_map(|i| {
                let it = listing.item(i);
                (!it.is_dir() || self.vcx.folder_size_known(i)).then_some(it.size)
            })
            .max()
            .unwrap_or(0)
    }

    /// The widest type name of the folder's file types and folders; the flag says some names are still missing
    /// (they are asked for, like when the rows show them).
    fn widest_type(
        &self,
        icons: &mut dyn ItemIcons,
        measure: &mut impl FnMut(&str) -> f32,
        text: &mut String,
    ) -> (f32, bool) {
        let exts = self.vcx.core.listing().extensions();
        let mut missing = false;
        let mut widest: f32 = 0.0;
        let files = std::iter::once(None).chain(exts.iter().map(|(_, ext)| Some(ext.clone())));
        for ty in std::iter::once(FileType::Folder).chain(files.take(MAX_TYPES).map(FileType::File)) {
            text.clear();
            match icons.type_name(&ty) {
                Some(n) => text.push_str(n),
                None => {
                    missing = true;
                    details::type_fallback(&ty, text);
                }
            }
            widest = widest.max(measure(text));
        }
        (widest, missing)
    }

    /// The trash is shown (its columns say what they hold there).
    fn in_trash(&self) -> bool {
        matches!(self.vcx.core.place(), Some(filemar_fs::path::Place::Trash))
    }
}
