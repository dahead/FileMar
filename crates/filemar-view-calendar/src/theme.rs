//! Sizes and colors of the calendar heatmap (this crate): one square per day, five steps of the accent color
//! by the number of files changed that day, the empty ground's color where nothing changed, a day list beside the
//! years.

use crate::model::HeatLevel;
use filemar_ui_base::theme::{Palette, mix};
use gpui::Rgba;

/// Space around the view.
pub(crate) const MARGIN: f32 = 8.0;
/// The weekday labels' column left of the squares.
pub(crate) const LABEL_W: f32 = 36.0;
/// A day's square with the gap after it, at least and at most (the squares grow with the view's width).
pub(crate) const PITCH_MIN: f32 = 10.0;
pub(crate) const PITCH_MAX: f32 = 18.0;
/// The gap between two squares as a share of the pitch, and its least width.
pub(crate) const GAP_SHARE: f32 = 0.2;
pub(crate) const GAP_MIN: f32 = 2.0;
/// Columns a year's grid has at most (a year starting on a Sunday that is a leap year).
pub(crate) const COLUMNS: f32 = 54.0;
/// A year's title row, the month labels' row above the squares and the space below a year.
pub(crate) const YEAR_HEAD: f32 = 28.0;
pub(crate) const MONTH_HEAD: f32 = 18.0;
pub(crate) const YEAR_GAP: f32 = 18.0;
/// Corner radius of a square.
pub(crate) const RADIUS: f32 = 2.0;
/// Width of the outline of the selected days and of the keyboard's day.
pub(crate) const OUTLINE: f32 = 2.0;
/// Pixels a wheel notch scrolls the years.
pub(crate) const WHEEL_STEP: f32 = 60.0;
/// The day list: its share of the view's width and its least and largest width, the least width left for the
/// years beside it (narrower views show no list), the gap between them, its head's and a row's height.
pub(crate) const LIST_SHARE: f32 = 0.32;
pub(crate) const LIST_MIN: f32 = 240.0;
pub(crate) const LIST_MAX: f32 = 420.0;
pub(crate) const CHART_MIN: f32 = 300.0;
pub(crate) const LIST_GAP: f32 = 12.0;
pub(crate) const LIST_HEAD: f32 = 44.0;
pub(crate) const LIST_ROW: f32 = 40.0;
/// Space between a row's edge and its text, the file class swatch's side, the least room a name is drawn in.
pub(crate) const TEXT_PAD: f32 = 8.0;
pub(crate) const SWATCH: f32 = 10.0;
pub(crate) const TEXT_MIN: f32 = 28.0;
/// The least width of the rename field over a row.
pub(crate) const RENAME_MIN: f32 = 200.0;

pub(crate) struct CalendarColors {
    pub(crate) ground: Rgba,
    /// A day without files, one after today, and the color steps of the days with files.
    pub(crate) empty: Rgba,
    pub(crate) future: Rgba,
    pub(crate) steps: [Rgba; HeatLevel::COUNT],
    pub(crate) selected: Rgba,
    pub(crate) cursor: Rgba,
    pub(crate) hover: Rgba,
    pub(crate) divider: Rgba,
    pub(crate) text: Rgba,
    pub(crate) text_dim: Rgba,
}

impl CalendarColors {
    pub(crate) fn new(p: &Palette) -> CalendarColors {
        let shares = p.brightness.dark_or([0.3, 0.45, 0.6, 0.78, 1.0], [0.22, 0.4, 0.58, 0.78, 1.0]);
        let empty = mix(p.content, p.text, p.brightness.dark_or(0.1, 0.07));
        CalendarColors {
            ground: p.content,
            empty,
            future: mix(p.content, empty, 0.4),
            steps: shares.map(|s| mix(p.content, p.accent, s)),
            selected: p.text,
            cursor: p.accent,
            hover: p.text_secondary,
            divider: p.divider,
            text: p.text,
            text_dim: p.text_secondary,
        }
    }

    /// The square of a day at color step `level` (`None`: no files).
    pub(crate) fn level(&self, level: Option<HeatLevel>) -> Rgba {
        level.map_or(self.empty, |l| self.steps[l.index()])
    }
}
