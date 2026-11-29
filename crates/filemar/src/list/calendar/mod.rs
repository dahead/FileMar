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

use super::built::{Built, ViewStamp};
use super::core::IndexStamp;
use super::geom::Rect;
use super::scan_job::Source;
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::shared::Shared;
use filemar_core::settings::ViewMode;
use filemar_fs::listing::ItemIx;
use filemar_scenes::calendar::{self, Day};
use filemar_scenes::calendar::{DateKind, Table};
use std::path::PathBuf;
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
    /// The list item of every file in `files` (`None`: a file below a subfolder), and what it was found for.
    items: Built<(u64, ViewStamp), Vec<Option<ItemIx>>>,
    /// The list item of each file of a table taken from the list's items, for that table (counted by arrival) and
    /// the items it was taken from: search hits can share a name, so they are not found by name.
    flat: Built<(u64, IndexStamp), Vec<ItemIx>>,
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

impl Calendar {
    /// The tooltip to show: the hovered square or row on screen and a key of what it shows.
    pub(in crate::list) fn tip_spot(&self, vcx: &ViewRead<'_>) -> Option<(Rect, u64)> {
        let (rect, spot) = self.tip.filter(|_| vcx.core.mode() == ViewMode::Calendar)?;
        let key = match spot {
            Spot::Day(d) => d as u64,
            Spot::Row(k) | Spot::Folder(k) => (1 << 40) | k as u64,
            Spot::Week(..) | Spot::Month(_) => return None,
        };
        Some((rect, key))
    }

    /// The list was refreshed: the calendar scans again.
    pub(in crate::list) fn refreshed(&mut self) {
        self.refreshes += 1;
    }

    /// The watcher changed the shown folder: the calendar patches it in once its scan is done.
    pub(in crate::list) fn changes(&mut self, changed: bool) {
        if changed && self.root.is_some() {
            self.stale = true;
        }
    }

    /// The table the day list's files come from: the whole one, or the selected days' own.
    fn list_table(&self) -> Option<&Arc<Table>> {
        let table = self.table.as_ref()?;
        if table.complete() {
            return Some(table);
        }
        self.range_table.as_ref().filter(|(key, _)| self.files_key == Some(*key)).map(|(_, t)| t)
    }

    /// Keeps the root fitting the tab's folder (each paint): another folder is scanned, as is the same one after a
    /// refresh; a change the watcher saw is patched in (once the running scan is done and the list is read); the
    /// years stay until the new table arrives. Follows the date setting.
    fn sync(&mut self, vcx: &mut ViewMut<'_>, cx: &gpui::App) {
        let kind = Shared::get(cx).settings().calendar_date;
        if kind != self.kind {
            self.kind = kind;
            self.picked.clear();
            self.repick.clear();
        }
        let local = !vcx.in_search() && vcx.core.place().kind().items_local();
        if self.root.as_deref() != Some(vcx.core.folder()) {
            self.root = Some(vcx.core.folder().to_path_buf());
            self.table = None;
            self.picked.clear();
            self.repick.clear();
            (self.range, self.anchor, self.cursor, self.files_key, self.range_table) = (None, None, None, None, None);
            (self.hovered, self.tip, self.stale, self.scroll, self.list_scroll) = (None, None, false, 0.0, 0.0);
            self.files.clear();
            self.files_version += 1;
            self.scan(vcx, local);
        } else if !self.scan.job.fits(Source::of(local, vcx.built_stamp(), self.refreshes)) {
            self.stale = false;
            self.scan(vcx, local);
        } else if self.stale && !self.scan.job.running() && local && !vcx.is_loading() {
            self.stale = false;
            self.patch(vcx);
        }
        self.sync_files(vcx);
    }

    /// Finds the selected days' files after a new table, date or selection of days; a table that could not keep
    /// every file reads them with a scan of their own. For the same days in a new table the list keeps its scroll
    /// and the picked files are picked again.
    fn sync_files(&mut self, vcx: &mut ViewMut<'_>) {
        let (Some(range), Some(table)) = (self.range, self.table.clone()) else {
            if !self.files.is_empty() {
                self.files.clear();
                self.files_version += 1;
            }
            return;
        };
        let key = (self.tables, self.kind, range);
        if self.files_key == Some(key) {
            return;
        }
        let own = self.range_table.as_ref().filter(|r| r.0 == key).map(|r| r.1.clone());
        let source = if table.complete() { Some(table) } else { own };
        let same_days = self.files_key.is_some_and(|k| (k.1, k.2) == (key.1, key.2));
        if !same_days {
            self.list_scroll = 0.0;
            self.repick.clear();
        }
        (self.files_key, self.row_anchor) = (Some(key), None);
        self.files.clear();
        self.picked.clear();
        self.files_version += 1;
        match source {
            Some(t) => {
                t.files_in(self.kind, calendar::day_start(range.0), calendar::day_start(range.1 + 1), &mut self.files);
                repick(&t, &self.files, &mut self.repick, &mut self.picked);
            }
            None if !self.scan.range_for(key) => self.scan_range(vcx, key),
            None => {}
        }
    }

    /// Selects the days `from..=to` (in any order) and lists their files.
    fn set_range(&mut self, vcx: &mut ViewMut<'_>, from: Day, to: Day) {
        self.range = Some((from.min(to), from.max(to)));
        self.sync_files(vcx);
    }

    /// What the status bar says of the calendar: the running scan's totals, else the files below the folder.
    pub(in crate::list) fn status(&self, vcx: &ViewRead<'_>) -> Option<String> {
        use crate::format::{size_human, thousands};
        if vcx.core.mode() != ViewMode::Calendar {
            return None;
        }
        let (mut size, mut files) = (String::new(), String::new());
        if let Some(p) = self.scan.job.progress() {
            size_human(p.bytes, &mut size);
            thousands(p.files, &mut files);
            return Some(filemar_i18n::tf!("disk.scanning_files", size, files));
        }
        let table = self.table.as_deref()?;
        size_human(table.total_bytes(), &mut size);
        thousands(table.total_files(), &mut files);
        Some(filemar_i18n::tf!("disk.size_in_files", size, files))
    }
}
