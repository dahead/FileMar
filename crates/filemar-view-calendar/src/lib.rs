//! The calendar heatmap view (`MODE`, core `calendar`): one square per day in a GitHub-style grid
//! per year (weeks as columns, Monday first, months labeled above), the newest year on top, each square as strong in
//! the accent color as the number of files below the folder changed that day. The date counted (modified, created,
//! accessed) is a setting with three radio commands; switching recounts nothing, the scan counted all three.
//! Clicking a day (Shift: a range, a column head: its week, a month's label: the month) lists its files in the day
//! list beside the years, where they are selected, opened, dragged and given the context menu like the list's
//! items. [`scan`] reads the table on a worker, [`grid`] lays out and hit-tests the years, [`day_list`] the list,
//! [`days`] holds the selected days and their files, [`paint`] paints a frame, [`input`] handles mouse and keyboard,
//! [`pick`] maps rows to the list's items, [`picked`] keeps the picked deeper files, [`theme`] holds its sizes and colors.

mod day_list;
mod days;
mod grid;
mod input;
mod list_view;
mod paint;
mod pick;
mod picked;
mod scan;
mod theme;

use filemar_core::settings::ModeId;
use filemar_scenes::calendar::{self, Day};
use filemar_scenes::calendar::{DateKind, Table};
use filemar_ui_base::geom::Rect;
use filemar_view::registry::{ModeSpec, ViewSpec, empty_of, make_of};
use filemar_view::scan_job::Source;
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_link::ViewId;
use filemar_view::view_parts::{Hover, Picks, ScanSlot};
use std::sync::Arc;

pub(crate) use scan::CalendarMsg;

/// The view's id, the address of its worker messages.
pub(crate) const ID: ViewId = ViewId("calendar");
/// Its preferences: its section of the settings.
const PREFS: filemar_core::view_sections::Section<CalendarPrefs> = filemar_core::view_sections::Section::new(ID.0);

#[derive(Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct CalendarPrefs {
    /// Which date of the files the heatmap counts.
    date: DateKind,
}

/// The view's mode.
pub(crate) const MODE: ModeId = ModeId::new("Calendar");

/// The view's registration.
pub const SPEC: ViewSpec = ViewSpec {
    id: ID,
    modes: &[ModeSpec {
        mode: MODE,
        label: filemar_i18n::tr_mark!("cmd.calendar"),
        submenu: Some(filemar_i18n::tr_mark!("cmd.data_views")),
        part: 1,
    }],
    commands: list_view::COMMANDS,
    make: make_of::<Calendar>,
    empty: empty_of::<Calendar>,
    folder_look: false,
    stays_on_browse: false,
    marks_type_ahead: false,
    filter_marks: &[],
    deep: filemar_view::registry::DeepUse::Drops,
    settings: None,
};

/// What the selected days' files were found for: the table (counted by arrival), the date and the days.
pub(crate) type RangeKey = (u64, DateKind, (Day, Day));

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
pub(crate) struct Calendar {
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
    pub(crate) fn tip_spot(&self, vcx: &ViewRead<'_>) -> Option<(Rect, u64)> {
        let (rect, spot) = self.hover.tip().filter(|_| vcx.core.mode() == crate::MODE)?;
        let key = match spot {
            Spot::Day(d) => d as u64,
            Spot::Row(k) | Spot::Folder(k) => (1 << 40) | k as u64,
            Spot::Week(..) | Spot::Month(_) => return None,
        };
        Some((rect, key))
    }

    /// The watcher changed the shown folder: the calendar patches it in once its scan is done.
    pub(crate) fn changes(&mut self, changed: bool) {
        self.slot.changes(changed);
    }

    /// The table the day list's files come from: the whole one, or the selected days' own.
    fn list_table(&self) -> Option<&Arc<Table>> {
        self.days.list_table(self.slot.model())
    }

    /// The date the calendar counts by.
    pub(crate) fn date_kind(&self) -> DateKind {
        self.kind
    }

    /// Keeps the root fitting the tab's folder (each paint): another folder is scanned, as is the same one after a
    /// refresh; a change the watcher saw is patched in (once the running scan is done and the list is read); the
    /// years stay until the new table arrives. Follows the date setting.
    fn sync(&mut self, vcx: &mut ViewMut<'_>, cx: &gpui::App) {
        let kind = PREFS.get(&vcx.host().settings(cx).views).date;
        if kind != self.kind {
            self.kind = kind;
            self.picked.forget();
        }
        let local = !vcx.in_search() && vcx.core.place().kind().items_local();
        let refreshes = vcx.core.content().refresh_generation();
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
    pub(crate) fn status_line(&self, vcx: &ViewRead<'_>) -> Option<String> {
        use filemar_ui_base::format::{size_human, thousands};
        if vcx.core.mode() != crate::MODE {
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
