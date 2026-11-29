//! The calendar heatmap view (`ViewMode::Calendar`, core `calendar`): one square per day in a GitHub-style grid
//! per year (weeks as columns, Monday first, months labeled above), the newest year on top, each square as strong in
//! the accent color as the number of files below the folder changed that day. The date counted (modified, created,
//! accessed) is a setting with three radio commands; switching recounts nothing, the scan counted all three.
//! Clicking a day (Shift: a range, a column head: its week, a month's label: the month) lists its files in the day
//! list beside the years, where they are selected, opened, dragged and given the context menu like the list's
//! items. [`scan`] reads the table on a worker, [`grid`] lays out and hit-tests the years, [`day_list`] the list,
//! [`days`] holds the selected days and their files, [`paint`] paints a frame, [`input`] handles mouse and keyboard,
//! [`pick`] maps rows to the list's items, [`picked`] keeps the picked deeper files.

mod day_list;
mod days;
mod grid;
mod input;
mod list_view;
mod paint;
mod pick;
mod picked;
mod scan;

use super::geom::Rect;
use super::scan_job::Source;
use super::view_parts::{Hover, Picks, ScanSlot};
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::shared::Shared;
use filemar_core::settings::ViewMode;
use filemar_scenes::calendar::{self, Day};
use filemar_scenes::calendar::{DateKind, Table};
use std::sync::Arc;

pub(super) use scan::CalendarMsg;

/// What the selected days' files were found for: the table (counted by arrival), the date and the days.
pub(in crate::list) type RangeKey = (u64, DateKind, (Day, Day));

/// What lies under the pointer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Spot {
    Day(Day),
    /// The head of a week's column: the year and the column.
    Week(i32, u32),
    /// A month's label: the month's first day.
    Month(Day),
    /// A row of the day list (an index into `files`): its name line, or its folder line.
    Row(usize),
    Folder(usize),
}

#[derive(Default)]
pub(super) struct Calendar {
    /// The scanned folder and its table (`None` while the first scan runs), counted by arrival.
    slot: ScanSlot<Table, scan::ScanState>,
    kind: DateKind,
    days: days::Days,
    /// The keyboard's day and the day a Shift click extends from.
    day_picks: Picks<Day>,
    picked: picked::PickedFiles,
    hover: Hover<Spot>,
    /// The view's area, its years' part and its day list's part.
    area: Rect,
    years: grid::Years,
    rows: day_list::DayRows,
    press: Option<input::Press>,
}

impl Calendar {
    /// The tooltip to show: the hovered square or row on screen and a key of what it shows.
    pub(in crate::list) fn tip_spot(&self, vcx: &ViewRead<'_>) -> Option<(Rect, u64)> {
        let (rect, spot) = self.hover.tip().filter(|_| vcx.core.mode() == ViewMode::Calendar)?;
        let key = match spot {
            Spot::Day(d) => d as u64,
            Spot::Row(k) | Spot::Folder(k) => (1 << 40) | k as u64,
            Spot::Week(..) | Spot::Month(_) => return None,
        };
        Some((rect, key))
    }

    /// The list was refreshed: the calendar scans again.
    pub(in crate::list) fn refreshed(&mut self) {
        self.slot.refreshed();
    }

    /// The watcher changed the shown folder: the calendar patches it in once its scan is done.
    pub(in crate::list) fn changes(&mut self, changed: bool) {
        self.slot.changes(changed);
    }

    /// The table the day list's files come from: the whole one, or the selected days' own.
    fn list_table(&self) -> Option<&Arc<Table>> {
        self.days.list_table(self.slot.model())
    }

    /// Keeps the root fitting the tab's folder (each paint): another folder is scanned, as is the same one after a
    /// refresh; a change the watcher saw is patched in (once the running scan is done and the list is read); the
    /// years stay until the new table arrives. Follows the date setting.
    fn sync(&mut self, vcx: &mut ViewMut<'_>, cx: &gpui::App) {
        let kind = Shared::get(cx).settings().calendar_date;
        if kind != self.kind {
            self.kind = kind;
            self.picked.forget();
        }
        let local = !vcx.in_search() && vcx.core.place().kind().items_local();
        let refreshes = self.slot.refreshes();
        if !self.slot.is_root(vcx.core.folder()) {
            self.slot.set_root(vcx.core.folder().to_path_buf());
            self.picked.forget();
            self.day_picks.clear();
            self.days.reset();
            self.hover.clear();
            self.years.reset_scroll();
            self.rows.reset_scroll();
            self.scan(vcx, local);
        } else if !self.slot.job().job.fits(Source::of(local, vcx.built_stamp(), refreshes)) {
            self.slot.set_stale(false);
            self.scan(vcx, local);
        } else if self.slot.is_stale() && !self.slot.job().job.running() && local && !vcx.is_loading() {
            self.slot.set_stale(false);
            self.patch(vcx);
        }
        self.sync_files(vcx);
    }

    /// Finds the selected days' files after a new table, date or selection of days; a table that could not keep
    /// every file reads them with a scan of their own. For the same days in a new table the list keeps its scroll
    /// and the picked files are picked again.
    fn sync_files(&mut self, vcx: &mut ViewMut<'_>) {
        let (Some(range), Some(table)) = (self.days.range(), self.slot.model().cloned()) else {
            self.days.clear_files();
            return;
        };
        let key = (self.slot.arrivals(), self.kind, range);
        if self.days.key() == Some(key) {
            return;
        }
        let source = if table.complete() { Some(table) } else { self.days.own_table(key) };
        if !self.days.same_days(key) {
            self.rows.reset_scroll();
            self.picked.forget_repick();
        }
        self.picked.start_over();
        let files = self.days.begin(key);
        match source {
            Some(t) => {
                t.files_in(self.kind, calendar::day_start(range.0), calendar::day_start(range.1 + 1), files);
                self.picked.repick(&t, self.days.files());
            }
            None if !self.slot.job().range_for(key) => self.scan_range(vcx, key),
            None => {}
        }
    }

    /// Selects the days `from..=to` (in any order) and lists their files.
    fn set_range(&mut self, vcx: &mut ViewMut<'_>, from: Day, to: Day) {
        self.days.set_range(from, to);
        self.sync_files(vcx);
    }

    /// What the status bar says of the calendar: the running scan's totals, else the files below the folder.
    pub(in crate::list) fn status(&self, vcx: &ViewRead<'_>) -> Option<String> {
        use crate::format::{size_human, thousands};
        if vcx.core.mode() != ViewMode::Calendar {
            return None;
        }
        let (mut size, mut files) = (String::new(), String::new());
        if let Some(p) = self.slot.job().job.progress() {
            size_human(p.bytes, &mut size);
            thousands(p.files, &mut files);
            return Some(filemar_i18n::tf!("disk.scanning_files", size, files));
        }
        let table = self.slot.model()?;
        size_human(table.total_bytes(), &mut size);
        thousands(table.total_files(), &mut files);
        Some(filemar_i18n::tf!("disk.size_in_files", size, files))
    }
}
