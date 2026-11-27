//! The calendar heatmap view (`ViewMode::Calendar`, core `calendar`): one square per day in a GitHub-style grid
//! per year (weeks as columns, Monday first, months labeled above), the newest year on top, each square as strong in
//! the accent color as the number of files below the folder changed that day. The date counted (modified, created,
//! accessed) is a setting with three radio commands; switching recounts nothing, the scan counted all three.
//! Clicking a day (Shift: a range, a column head: its week, a month's label: the month) lists its files in the day
//! list beside the years, where they are selected, opened, dragged and given the context menu like the list's
//! items. [`scan`] reads the table on a worker, [`grid`] lays out and hit-tests the years, [`day_list`] the list,
//! [`paint`] paints a frame, [`input`] handles mouse and keyboard, [`pick`] maps rows to the list's items and keeps
//! the picked deeper files.

mod day_list;
mod grid;
mod input;
mod list_view;
mod paint;
mod pick;
mod scan;
pub(in crate::list) use list_view::CalendarView;

use super::FileList;
use super::geom::Rect;
use super::scan_job::Source;
use crate::shared::Shared;
use filemar_core::calendar::days::{self, Day};
use filemar_core::calendar::{DateKind, Table};
use filemar_core::settings::ViewMode;
use std::path::PathBuf;
use std::sync::Arc;

pub(super) use scan::CalendarMsg;

/// No list item.
const NONE: u32 = u32::MAX;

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

/// A year's grid in the last frame: the year and where its title row starts (window coordinates).
#[derive(Clone, Copy)]
struct Block {
    year: i32,
    top: f32,
}

#[derive(Default)]
pub(super) struct Calendar {
    /// The scanned folder, and its table (`None` while the first scan runs).
    root: Option<PathBuf>,
    table: Option<Arc<Table>>,
    scan: scan::ScanState,
    /// Counts the tables that arrived and the refreshes (a refresh scans again).
    tables: u64,
    refreshes: u64,
    /// The watcher changed the folder: patch it in once the running scan is done.
    stale: bool,
    kind: DateKind,
    /// The selected days (`from..=to`), the day a Shift click extends from, and the keyboard's day.
    range: Option<(Day, Day)>,
    anchor: Option<Day>,
    cursor: Option<Day>,
    /// The files of the selected days (indices into the list's table, newest first), what they were found for, and
    /// a count of their changes.
    files: Vec<u32>,
    files_key: Option<RangeKey>,
    files_version: u64,
    /// The list item of every file in `files` (`NONE`: a file below a subfolder), and what it was found for.
    items: Vec<u32>,
    items_key: Option<(u64, u64, u64, u64)>,
    /// The table (counted by arrival) taken from the list's items, and the list item of each of its files: search
    /// hits can share a name, so they are not found by name.
    flat: (u64, Vec<u32>),
    /// The selected days' files read on their own, for a table that could not keep every file.
    range_table: Option<(RangeKey, Arc<Table>)>,
    /// Picked files that are not the list's own items (indices into the list's table), and the row Shift extends
    /// from.
    picked: Vec<u32>,
    row_anchor: Option<usize>,
    /// The paths of the picked files while a new table's files are found (they are picked again there).
    repick: Vec<PathBuf>,
    hovered: Option<Spot>,
    tip: Option<(Rect, Spot)>,
    /// The view's area, the years' part and the day list's part of it.
    area: Rect,
    chart: Rect,
    list_area: Rect,
    /// The squares' pitch, a year's height, the squares' left edge and the years' and the list's scroll offsets.
    pitch: f32,
    block_h: f32,
    left: f32,
    scroll: f32,
    list_scroll: f32,
    /// The years in view and the month labels drawn in the last frame (rectangle, first day of the month).
    blocks: Vec<Block>,
    months: Vec<(Rect, Day)>,
    press: Option<input::Press>,
}

/// Picks the files of `files` whose paths are in `paths` (emptied): only files with one of their names get a path.
fn repick(table: &Table, files: &[u32], paths: &mut Vec<PathBuf>, picked: &mut Vec<u32>) {
    if paths.is_empty() {
        return;
    }
    let wanted: std::collections::HashSet<PathBuf> = paths.drain(..).collect();
    let names: std::collections::HashSet<&std::ffi::OsStr> = wanted.iter().filter_map(|p| p.file_name()).collect();
    for &f in files {
        if names.contains(table.os_name(f)) && wanted.contains(&table.path(f)) {
            picked.push(f);
        }
    }
}

impl FileList {
    pub(super) fn is_calendar(&self) -> bool {
        self.core.mode() == ViewMode::Calendar
    }

    /// The tooltip to show: the hovered square or row on screen and a key of what it shows.
    pub(in crate::list) fn calendar_tip(&self) -> Option<(Rect, u64)> {
        let (rect, spot) = self.views.calendar.tip.filter(|_| self.is_calendar())?;
        let key = match spot {
            Spot::Day(d) => d as u64,
            Spot::Row(k) | Spot::Folder(k) => (1 << 40) | k as u64,
            Spot::Week(..) | Spot::Month(_) => return None,
        };
        Some((rect, key))
    }

    /// The list was refreshed: the calendar scans again.
    pub(in crate::list) fn calendar_refreshed(&mut self) {
        // A state not made yet has no scan to tell apart from a refreshed one.
        if let Some(state) = self.views.calendar.made_mut() {
            state.refreshes += 1;
        }
    }

    /// The watcher changed the shown folder: the calendar patches it in once its scan is done.
    pub(in crate::list) fn calendar_changes(&mut self, changed: bool) {
        if changed && self.views.calendar.root.is_some() {
            self.views.calendar.stale = true;
        }
    }

    /// The table the day list's files come from: the whole one, or the selected days' own.
    fn calendar_list_table(&self) -> Option<&Arc<Table>> {
        let cal = &*self.views.calendar;
        let table = cal.table.as_ref()?;
        if table.complete {
            return Some(table);
        }
        cal.range_table.as_ref().filter(|(key, _)| cal.files_key == Some(*key)).map(|(_, t)| t)
    }

    /// Keeps the root fitting the tab's folder (each paint): another folder is scanned, as is the same one after a
    /// refresh; a change the watcher saw is patched in (once the running scan is done and the list is read); the
    /// years stay until the new table arrives. Follows the date setting.
    fn calendar_sync(&mut self, cx: &gpui::App) {
        let kind = Shared::get(cx).settings.calendar_date;
        if kind != self.views.calendar.kind {
            self.views.calendar.kind = kind;
            self.views.calendar.picked.clear();
            self.views.calendar.repick.clear();
        }
        let local = self.search.is_none() && self.has_local_items();
        if self.views.calendar.root.as_deref() != Some(self.core.folder.as_path()) {
            let cal = &mut *self.views.calendar;
            cal.root = Some(self.core.folder.clone());
            cal.table = None;
            cal.picked.clear();
            cal.repick.clear();
            (cal.range, cal.anchor, cal.cursor, cal.files_key, cal.range_table) = (None, None, None, None, None);
            (cal.hovered, cal.tip, cal.stale, cal.scroll, cal.list_scroll) = (None, None, false, 0.0, 0.0);
            cal.files.clear();
            cal.files_version += 1;
            self.calendar_scan(local);
        } else if !self.views.calendar.scan.job.fits(Source::of(
            local,
            self.built_stamp(),
            self.views.calendar.refreshes,
        )) {
            self.views.calendar.stale = false;
            self.calendar_scan(local);
        } else if self.views.calendar.stale && !self.views.calendar.scan.job.running() && local && !self.is_loading() {
            self.views.calendar.stale = false;
            self.calendar_patch();
        }
        self.calendar_sync_files();
    }

    /// Finds the selected days' files after a new table, date or selection of days; a table that could not keep
    /// every file reads them with a scan of their own. For the same days in a new table the list keeps its scroll
    /// and the picked files are picked again.
    fn calendar_sync_files(&mut self) {
        let cal = &*self.views.calendar;
        let (Some(range), Some(table)) = (cal.range, cal.table.clone()) else {
            if !self.views.calendar.files.is_empty() {
                self.views.calendar.files.clear();
                self.views.calendar.files_version += 1;
            }
            return;
        };
        let key = (cal.tables, cal.kind, range);
        if cal.files_key == Some(key) {
            return;
        }
        let own = cal.range_table.as_ref().filter(|r| r.0 == key).map(|r| r.1.clone());
        let source = if table.complete { Some(table) } else { own };
        let same_days = cal.files_key.is_some_and(|k| (k.1, k.2) == (key.1, key.2));
        let cal = &mut *self.views.calendar;
        if !same_days {
            cal.list_scroll = 0.0;
            cal.repick.clear();
        }
        (cal.files_key, cal.row_anchor) = (Some(key), None);
        cal.files.clear();
        cal.picked.clear();
        cal.files_version += 1;
        match source {
            Some(t) => {
                t.files_in(cal.kind, days::start(range.0), days::start(range.1 + 1), &mut cal.files);
                repick(&t, &cal.files, &mut cal.repick, &mut cal.picked);
            }
            None if !cal.scan.range_for(key) => self.calendar_scan_range(key),
            None => {}
        }
    }

    /// Selects the days `from..=to` (in any order) and lists their files.
    fn calendar_set_range(&mut self, from: Day, to: Day) {
        self.views.calendar.range = Some((from.min(to), from.max(to)));
        self.calendar_sync_files();
    }

    /// What the status bar says of the calendar: the running scan's totals, else the files below the folder.
    pub(in crate::list) fn calendar_status(&self) -> Option<String> {
        use super::format::{size_human, thousands};
        if !self.is_calendar() {
            return None;
        }
        let (mut size, mut files) = (String::new(), String::new());
        if let Some(p) = self.views.calendar.scan.job.progress() {
            size_human(p.bytes, &mut size);
            thousands(p.files, &mut files);
            return Some(filemar_core::tf!("disk.scanning_files", size, files));
        }
        let table = self.views.calendar.table.as_deref()?;
        size_human(table.total_bytes, &mut size);
        thousands(table.total_files, &mut files);
        Some(filemar_core::tf!("disk.size_in_files", size, files))
    }
}
