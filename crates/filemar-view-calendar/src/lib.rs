//! The calendar heatmap view (`MODE`, its UI-free [`model`]): one square per day in a GitHub-style grid per year (weeks
//! as columns, Monday first, months labeled above), the newest year on top, each square as strong in the accent color
//! as the number of files below the folder changed that day. The date counted (modified, created, accessed) is a
//! setting with three radio commands; switching recounts nothing, the scan counted all three. Clicking a day (Shift: a
//! range, a column head: its week, a month's label: the month) lists its files in the day list beside the years, where
//! they are selected, opened, dragged and given the context menu like the list's items. [`scan`] reads the table on a
//! worker, [`grid`] lays out and hit-tests the years, [`day_list`] the list, [`days`] holds the selected days and their
//! files, [`paint`] paints a frame, [`input`] handles mouse and keyboard, [`pick`] maps rows to the list's items,
//! [`picked`] keeps the picked deeper files, [`theme`] holds its sizes and colors.

mod day_list;
mod days;
mod grid;
mod input;
mod list_view;
mod model;
mod paint;
mod pick;
mod picked;
mod scan;
mod theme;

use crate::days::RangeKey;
use crate::model::Table;
use filemar_core::settings::ModeId;
use filemar_core::settings::ViewId;
use filemar_fs::day::{Day, DayRange, Year};
use filemar_fs::listing::DateKind;
use filemar_ui_base::geom::Rect;
use filemar_ui_base::pen::Pen;
use filemar_view::registry::{FolderChange, ModeIcon, ModeSpec, ViewSpec, empty_of, make_of};
use filemar_view::scan_job::{Feed, Source};
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_parts::{Hover, Picks, ScanSlot};
use std::sync::Arc;

pub(crate) use scan::CalendarMsg;

/// The view's id, the address of its worker messages.
pub(crate) const ID: ViewId = ViewId::new("calendar");
/// Its preferences: its section of the settings.
const PREFS: filemar_core::view_sections::Section<CalendarPrefs> = filemar_core::view_sections::Section::new(ID);

#[derive(Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct CalendarPrefs {
    /// Which date of the files the heatmap counts.
    date: DateKind,
}

/// The view's mode.
pub(crate) const MODE: ModeId = ModeId::new("Calendar");

/// A calendar sheet: its head with two rings and some days.
fn icon(p: &mut Pen<'_>) {
    p.rect(0.0, 1.0, 14.0, 12.0);
    p.line((-7.0, -2.0), (7.0, -2.0));
    p.line((-3.5, -7.0), (-3.5, -4.0));
    p.line((3.5, -7.0), (3.5, -4.0));
    for (x, y) in [(-3.5, 1.0), (0.0, 1.0), (3.5, 1.0), (-3.5, 4.2), (0.0, 4.2)] {
        p.fill_rect(x, y, 1.8, 1.8);
    }
}

/// The view's registration.
pub const SPEC: ViewSpec = ViewSpec {
    id: ID,
    modes: &[ModeSpec {
        mode: MODE,
        label: filemar_i18n::tr_mark!("cmd.calendar"),
        icon: ModeIcon(icon),
        submenu: Some(filemar_view::view_submenu::ViewSubmenu::DataViews),
        part: filemar_view::view_submenu::SubmenuPart::Second,
    }],
    commands: list_view::COMMANDS,
    make: make_of::<Calendar>,
    empty: empty_of::<Calendar>,
    folder_look: false,
    stays_on_browse: false,
    folder_change: FolderChange::TurnsPage,
    marks_type_ahead: false,
    filter_marks: &[],
    deep: filemar_view::registry::DeepUse::Drops,
    groups: filemar_view::registry::GroupUse::Passes,
    settings: None,
    forget_widths: None,
};

/// What lies under the pointer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Spot {
    Day(Day),
    /// The head of a week's column.
    Week {
        year: Year,
        column: u32,
    },
    /// A month's label: the month's first day.
    Month(Day),
    /// A row of the day list (an index into `files`): its name line, or its folder line.
    Row(usize),
    Folder(usize),
}

/// What a tooltip tells of: a day, or a row of the day list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Tip {
    Day(Day),
    Row(usize),
}

impl Tip {
    /// The tooltip of what lies under the pointer, where it has one.
    fn of(spot: Spot) -> Option<Tip> {
        match spot {
            Spot::Day(day) => Some(Tip::Day(day)),
            Spot::Row(k) | Spot::Folder(k) => Some(Tip::Row(k)),
            Spot::Week { .. } | Spot::Month(_) => None,
        }
    }

    /// A number of its own for every tip, which the window tells the view's tooltips apart by: even for a day, odd
    /// for a row.
    pub(crate) fn piece(self) -> u64 {
        match self {
            Tip::Day(day) => u64::from(day.number().cast_unsigned()) << 1,
            Tip::Row(k) => ((k as u64) << 1) | 1,
        }
    }
}

/// A tooltip to show: the square or row on screen and what it tells of.
#[derive(Clone, Copy)]
pub(crate) struct TipAt {
    pub(crate) rect: Rect,
    pub(crate) tip: Tip,
}

#[derive(Default)]
pub(crate) struct Calendar {
    /// The view's own preferences (its section of the settings), from the last `settings_changed`.
    prefs: std::sync::Arc<CalendarPrefs>,
    /// The scanned folder and its table (`None` while the first scan runs), counted by arrival.
    slot: ScanSlot<Table, scan::ScanState>,
    kind: DateKind,
    days: days::Days,
    /// The keyboard's day and the day a Shift click extends from.
    day_picks: Picks<Day>,
    picked: picked::PickedFiles,
    hover: Hover<Spot, Tip>,
    /// The view's area, its years' part and its day list's part.
    area: Rect,
    years: grid::Years,
    rows: day_list::DayRows,
    press: Option<input::Press>,
}

impl Calendar {
    /// The tooltip to show: of the hovered square or row.
    pub(crate) fn tip_at(&self, vcx: &ViewRead<'_>) -> Option<TipAt> {
        let (rect, tip) = self.hover.tip().filter(|_| vcx.core.mode() == crate::MODE)?;
        Some(TipAt { rect, tip })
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
    fn sync(&mut self, vcx: &mut ViewMut<'_>) {
        let kind = self.prefs.date;
        if kind != self.kind {
            self.kind = kind;
            self.picked.forget();
        }
        let feed = vcx.feed();
        let refreshes = vcx.core.content().refresh_generation();
        if !self.slot.is_root(vcx.core.folder()) {
            self.slot.set_root(vcx.core.folder().to_path_buf());
            self.picked.forget();
            self.day_picks.clear();
            self.days.reset();
            self.hover.clear();
            self.years.reset_scroll();
            self.rows.reset_scroll();
            self.scan(vcx, feed);
        } else if !self.slot.job().job.fits(Source::of(feed, vcx.built_stamp(), refreshes)) {
            self.slot.set_stale(false);
            self.scan(vcx, feed);
        } else if self.slot.is_stale() && !self.slot.job().job.running() && feed == Feed::Disk && !vcx.is_loading() {
            self.slot.set_stale(false);
            self.patch(vcx);
        }
        self.sync_files(vcx);
    }

    /// Finds the selected days' files after a new table, date or selection of days; a table that could not keep
    /// every file reads them with a scan of their own. For the same days in a new table the list keeps its scroll
    /// and the picked files are picked again.
    fn sync_files(&mut self, vcx: &mut ViewMut<'_>) {
        let (Some(days), Some(table)) = (self.days.range(), self.slot.model().cloned()) else {
            self.days.clear_files();
            return;
        };
        let key = RangeKey { table: self.slot.arrivals(), kind: self.kind, days };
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
                t.files_in(self.kind, days.times(), files);
                self.picked.repick(&t, self.days.files());
            }
            None if !self.slot.job().range_for(key) => self.scan_range(vcx, key),
            None => {}
        }
    }

    /// Selects `days` and lists their files.
    fn set_range(&mut self, vcx: &mut ViewMut<'_>, days: DayRange) {
        self.days.set_range(days);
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
