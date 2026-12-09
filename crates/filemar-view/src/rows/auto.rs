//! Auto widths of the details view's columns: the smallest width that keeps a column's header and text readable,
//! used while the user has not sized the column (and again after a double click on its border). Dates are measured
//! from samples in the user's date format, the others as their descriptions say (a sample, or measured from the
//! items: the largest size, the folder's file types). Measured again only when the folder, its types, the date
//! format or the language changed, and while type names are still on their way.

use super::RowsCx;
use super::header::ColumnWidth;
use crate::columns::{AutoWidth, MeasureCx};
use crate::view_host::ItemIcons;
use filemar_core::settings::ColumnId;
use filemar_fs::time::Timestamp;
use filemar_i18n::t;
use filemar_ui_base::format;
use filemar_ui_base::text::{Painter, Size};
use filemar_ui_base::theme::metrics as m;
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

/// How often the widths are measured again while type names are still missing.
const PENDING_RETRY: Duration = Duration::from_millis(250);

#[derive(Default)]
pub struct AutoWidths {
    widths: Vec<ColumnWidth>,
    key: u64,
    /// Some type names were not known yet when measured, and when.
    pending: Option<Instant>,
}

impl AutoWidths {
    /// The auto width of `c` (`None`: not measured, or a column without one).
    pub fn width(&self, c: ColumnId) -> Option<f32> {
        ColumnWidth::of(&self.widths, c)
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
            self.vcx.status().sized_folders,
        )
            .hash(&mut h);
        // The date format and the language (a sample date and the headers in the current one).
        let mut sample = String::new();
        format::date(Some(Timestamp::now()), &mut sample);
        sample.hash(&mut h);
        for spec in self.vcx.host().columns().specs() {
            if !matches!(spec.auto, AutoWidth::None) {
                t(spec.label).hash(&mut h);
            }
        }
        h.finish()
    }

    /// Measures the auto widths of every column that has one.
    pub fn measure_auto_widths(&mut self, painter: &mut Painter, icons: &mut dyn ItemIcons) {
        let key = self.auto_widths_key();
        let color = self.vcx.core.palette().text;
        let mut text = String::new();
        let mut measure = |s: &str| f32::from(painter.shape(s, Size::Body, color).width());
        let mut pending = false;
        let mut widths = Vec::new();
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
        let view = self.vcx.read();
        for &spec in self.vcx.host().columns().specs() {
            let content = match spec.auto {
                AutoWidth::None => continue,
                AutoWidth::Content(width) => width,
                AutoWidth::Sample(sample) => measure(sample),
                AutoWidth::Dates => dates,
                AutoWidth::Measure(of) => {
                    let mut mcx =
                        MeasureCx { view: &view, icons: &mut *icons, measure: &mut measure, text: &mut text, pending };
                    let width = of(&mut mcx);
                    pending = mcx.pending;
                    width
                }
            };
            // Every column sorts: each keeps room for the sort chevron at the right edge, whichever is sorted.
            let arrow = 2.0 * m::SORT_ARROW_HALF + m::SORT_ARROW_GAP;
            let header = measure(t(spec.label)) + arrow;
            let width = (content.max(header) + 2.0 * m::CELL_PAD + 2.0).ceil().max(m::COLUMN_MIN_WIDTH);
            widths.push(ColumnWidth { column: spec.id, width });
        }
        let auto = &mut self.header.auto;
        auto.widths = widths;
        auto.key = key;
        auto.pending = pending.then(Instant::now);
    }
}
