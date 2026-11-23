//! The calendar's scans on workers (core `calendar::scan`): every file below the root counted by its days, with
//! running totals about five times a second for the status bar. Started when the root changes, the list is
//! refreshed or the watcher saw a change, cancelled when another starts. A table that could not keep every file
//! reads the files of the selected days with a scan of their own. A folder that is not scanned (a server folder,
//! search results, a virtual folder) gets a table of the list's items once it is read.

use super::super::FileList;
use super::super::receive::Async;
use super::RangeKey;
use filemar_core::calendar::{self, Table};
use filemar_core::control::Control;
use filemar_core::disk_usage::ScanProgress;
use std::sync::Arc;

/// What a scan sends back.
pub(in crate::list) enum CalendarMsg {
    Progress(ScanProgress),
    Done(Arc<Table>),
    /// The files of the selected days, read for a table that could not keep them.
    Range(RangeKey, Arc<Table>),
}

/// What the table is for: read from disk (for which refresh), or taken from the list of a load.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Disk { refreshes: u64 },
    List { generation: u64 },
}

#[derive(Default)]
pub(super) struct ScanState {
    source: Option<Source>,
    job: Option<Control>,
    /// Counts the scans started; results of an older one are dropped.
    id: u64,
    progress: Option<ScanProgress>,
    /// The running or last scan of the selected days' files.
    range: Option<(RangeKey, Control)>,
}

impl ScanState {
    /// Whether the table (being) made fits the list's state.
    pub fn fits(&self, local: bool, generation: u64, refreshes: u64) -> bool {
        self.source == Some(if local { Source::Disk { refreshes } } else { Source::List { generation } })
    }

    pub fn running(&self) -> bool {
        self.job.is_some()
    }

    /// The running scan's totals so far.
    pub fn progress(&self) -> Option<ScanProgress> {
        self.job.as_ref().map(|_| self.progress.unwrap_or_default())
    }

    /// The selected days' files being read or read for `key`.
    pub fn range_for(&self, key: RangeKey) -> bool {
        self.range.as_ref().is_some_and(|r| r.0 == key)
    }

    /// Whether the selected days' files are being read.
    pub fn range_running(&self) -> bool {
        self.range.is_some()
    }

    fn cancel_range(&mut self) {
        if let Some((_, old)) = self.range.take() {
            old.cancel();
        }
    }
}

impl FileList {
    /// Starts reading the files below the root.
    pub(super) fn calendar_scan(&mut self, local: bool) {
        let loading = self.is_loading();
        let sc = &mut self.calendar.scan;
        if let Some(old) = sc.job.take() {
            old.cancel();
        }
        sc.cancel_range();
        sc.id += 1;
        sc.progress = None;
        let Some(root) = self.calendar.root.clone() else { return };
        if !local {
            if loading {
                sc.source = None;
                return;
            }
            sc.source = Some(Source::List { generation: self.load_generation });
            let listing = &self.listing;
            let files = self.view.iter().map(|&i| i as usize).filter(|&i| !listing.item(i).is_dir());
            let items = files.map(|i| {
                let it = listing.item(i);
                (listing.os_name(i), it.size, calendar::dates_of(it.modified, it.created, listing.accessed(i)))
            });
            let table = Table::flat(root, items);
            return self.calendar_swap_table(Arc::new(table));
        }
        sc.source = Some(Source::Disk { refreshes: self.calendar.refreshes });
        let control = Control::new();
        sc.job = Some(control.clone());
        let (id, send, reader) = (sc.id, self.sender(), self.platform.dir_reader());
        let _ = std::thread::Builder::new().name("calendar-scan".into()).spawn(move || {
            let mut progress = |p| send(Async::Calendar(id, CalendarMsg::Progress(p)));
            if let Ok(table) = calendar::scan::scan(&root, reader.as_ref(), &control, &mut progress) {
                send(Async::Calendar(id, CalendarMsg::Done(Arc::new(table))));
            }
        });
    }

    /// Starts reading the files of the selected days (`key`) for a table that could not keep them.
    pub(super) fn calendar_scan_range(&mut self, key: RangeKey) {
        let Some(root) = self.calendar.root.clone() else { return };
        let sc = &mut self.calendar.scan;
        sc.cancel_range();
        let control = Control::new();
        sc.range = Some((key, control.clone()));
        let (id, send, reader) = (sc.id, self.sender(), self.platform.dir_reader());
        let _ = std::thread::Builder::new().name("calendar-days".into()).spawn(move || {
            let (_, kind, days) = key;
            if let Ok(table) = calendar::scan::scan_range(&root, reader.as_ref(), &control, kind, days) {
                send(Async::Calendar(id, CalendarMsg::Range(key, Arc::new(table))));
            }
        });
    }

    /// A message of scan `id` arrived; one of an older scan is dropped.
    pub(in crate::list) fn set_calendar(&mut self, id: u64, msg: CalendarMsg) {
        if id != self.calendar.scan.id {
            return;
        }
        match msg {
            CalendarMsg::Progress(p) => self.calendar.scan.progress = Some(p),
            CalendarMsg::Done(table) => {
                self.calendar.scan.job = None;
                self.calendar.scan.progress = None;
                self.calendar_swap_table(table);
            }
            CalendarMsg::Range(key, table) => {
                let cal = &mut self.calendar;
                if cal.scan.range_for(key) {
                    cal.scan.range = None;
                    cal.range_table = Some((key, table));
                    cal.files_key = None;
                }
            }
        }
    }

    /// Shows `table`: the selected days stay, their files are found again in it.
    fn calendar_swap_table(&mut self, table: Arc<Table>) {
        let cal = &mut self.calendar;
        cal.scan.cancel_range();
        (cal.range_table, cal.files_key, cal.hovered, cal.tip) = (None, None, None, None);
        cal.picked.clear();
        cal.tables += 1;
        cal.table = Some(table);
    }
}
