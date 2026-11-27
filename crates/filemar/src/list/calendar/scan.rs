//! The calendar's scans on workers (core `calendar::scan`): every file below the root counted by its days, with
//! running totals about five times a second for the status bar. Started when the root changes or the list is
//! refreshed, cancelled when another starts. A change the watcher saw in the shown folder is patched in on a worker
//! from the list's items (core `calendar::patch`, walking only new subfolders); deeper changes wait for a refresh.
//! A table that could not keep every file is walked again instead, and reads the files of the selected days with a
//! scan of their own. A folder that is not scanned (a server folder,
//! search results, a virtual folder) gets a table of the list's items once it is read.

use super::super::FileList;
use super::super::receive::Async;
use super::super::scan_job::{ScanJob, Source};
use super::RangeKey;
use filemar_core::calendar::{self, Table};
use filemar_core::control::Control;
use filemar_core::disk_usage::ScanProgress;
use filemar_core::listing::ATTR_REPARSE;
use std::sync::Arc;

/// What a scan sends back.
pub(in crate::list) enum CalendarMsg {
    Progress(ScanProgress),
    Done(Arc<Table>),
    /// The files of the selected days, read for a table that could not keep them.
    Range(RangeKey, Arc<Table>),
    /// A patch could not be made (a table that did not keep every file): walk it all again.
    Unpatched,
}

/// The scan of the table and the reading of the selected days' files for a table that could not keep them.
#[derive(Default)]
pub(super) struct ScanState {
    pub job: ScanJob<Source>,
    /// The running or last scan of the selected days' files.
    range: Option<(RangeKey, Control)>,
}

impl ScanState {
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

    /// Stops a running scan, patch and reading of the selected days, dropping their results on the way; a stopped
    /// scan starts again when the view comes back. Returns whether a patch was stopped.
    fn stop(&mut self) -> bool {
        self.cancel_range();
        self.job.stop()
    }
}

/// A closed tab stops its reading of the selected days.
impl Drop for ScanState {
    fn drop(&mut self) {
        self.cancel_range();
    }
}

impl FileList {
    /// Starts reading the files below the root.
    pub(super) fn calendar_scan(&mut self, local: bool) {
        let (loading, stamp) = (self.is_loading(), self.built_stamp());
        let cal = &mut *self.views.calendar;
        let sc = &mut cal.scan;
        sc.job.restart();
        sc.cancel_range();
        let Some(root) = cal.root.clone() else { return };
        if !local {
            if loading {
                sc.job.set_source(None);
                return;
            }
            sc.job.set_source(Some(Source::List { generation: stamp }));
            let listing = &self.core.listing;
            let files: Vec<u32> =
                self.core.view.iter().copied().filter(|&i| !listing.item(i as usize).is_dir()).collect();
            let items = files.iter().map(|&i| {
                let (i, it) = (i as usize, listing.item(i as usize));
                (listing.os_name(i), it.size, calendar::dates_of(it.modified, it.created, listing.accessed(i)))
            });
            let table = Table::flat(root, items);
            self.calendar_swap_table(Arc::new(table));
            // A flat table keeps every file in the order given: its rows are these items, even with equal names.
            self.views.calendar.flat = (self.views.calendar.tables, files);
            return;
        }
        sc.job.set_source(Some(Source::Disk { refreshes: cal.refreshes }));
        let (id, control) = sc.job.start();
        let (send, reader) = (self.sender(), self.core.platform.dir_reader());
        let _ = std::thread::Builder::new().name("calendar-scan".into()).spawn(move || {
            let mut progress = |p| send(Async::Calendar(id, CalendarMsg::Progress(p)));
            if let Ok(table) = calendar::scan::scan(&root, reader.as_ref(), &control, &mut progress) {
                send(Async::Calendar(id, CalendarMsg::Done(Arc::new(table))));
            }
        });
    }

    /// Brings the shown folder's files and subfolders in the table up to date with the list's items on a worker
    /// (the watcher saw a change there), walking only subfolders that are new; a table that did not keep every file
    /// is walked again.
    pub(super) fn calendar_patch(&mut self) {
        let Some(table) = self.views.calendar.table.clone().filter(|t| t.complete && t.root == self.core.folder) else {
            return self.calendar_scan(true);
        };
        let (id, control) = self.views.calendar.scan.job.start_patch();
        let (send, listing, reader) = (self.sender(), self.core.listing.clone(), self.core.platform.dir_reader());
        let _ = std::thread::Builder::new().name("calendar-patch".into()).spawn(move || {
            let volumes = reader.volumes(&table.root);
            let items = (0..listing.len()).filter(|&i| !listing.item(i).is_removed()).map(|i| {
                let it = listing.item(i);
                let dates = calendar::dates_of(it.modified, it.created, listing.accessed(i));
                (listing.os_name(i), it.size, it.attrs, dates)
            });
            let mut scan_new = |name: &std::ffi::OsStr, attrs: u32| {
                let path = table.root.join(name);
                let enters = (attrs & ATTR_REPARSE == 0 && volumes.mount_points.is_empty())
                    || volumes.enters(reader.as_ref(), &path, attrs);
                enters.then(|| calendar::scan::scan(&path, reader.as_ref(), &control, &mut |_| {}).ok()).flatten()
            };
            let patched = calendar::patch::patch_root(&table, items, &mut scan_new);
            if control.is_cancelled() {
                return;
            }
            let msg = match patched {
                Some(table) => CalendarMsg::Done(Arc::new(table)),
                None => CalendarMsg::Unpatched,
            };
            send(Async::Calendar(id, msg));
        });
    }

    /// Starts reading the files of the selected days (`key`) for a table that could not keep them.
    pub(super) fn calendar_scan_range(&mut self, key: RangeKey) {
        let Some(root) = self.views.calendar.root.clone() else { return };
        let sc = &mut self.views.calendar.scan;
        sc.cancel_range();
        let control = Control::new();
        sc.range = Some((key, control.clone()));
        let (id, send, reader) = (sc.job.run(), self.sender(), self.core.platform.dir_reader());
        let _ = std::thread::Builder::new().name("calendar-days".into()).spawn(move || {
            let (_, kind, days) = key;
            if let Ok(table) = calendar::scan::scan_range(&root, reader.as_ref(), &control, kind, days) {
                send(Async::Calendar(id, CalendarMsg::Range(key, Arc::new(table))));
            }
        });
    }

    /// The view went: its walk of the disk stops (a stopped patch or reading of the selected days is made again
    /// when it comes back).
    pub(in crate::list) fn calendar_leave(&mut self) {
        if self.views.calendar.scan.range_running() {
            self.views.calendar.files_key = None;
        }
        if self.views.calendar.scan.stop() {
            self.views.calendar.stale = true;
        }
    }

    /// A message of scan `id` arrived; one of an older scan is dropped.
    pub(in crate::list) fn set_calendar(&mut self, id: u64, msg: CalendarMsg) {
        if id != self.views.calendar.scan.job.run() {
            return;
        }
        match msg {
            CalendarMsg::Progress(p) => self.views.calendar.scan.job.set_progress(p),
            CalendarMsg::Done(table) => {
                self.views.calendar.scan.job.finish();
                self.calendar_swap_table(table);
            }
            CalendarMsg::Unpatched => {
                self.views.calendar.scan.job.finish_patch();
                self.calendar_scan(true);
            }
            CalendarMsg::Range(key, table) => {
                let cal = &mut *self.views.calendar;
                if cal.scan.range_for(key) {
                    cal.scan.range = None;
                    cal.range_table = Some((key, table));
                    cal.files_key = None;
                }
            }
        }
    }

    /// Shows `table`: the selected days stay, their files and the picked ones among them are found again in it.
    fn calendar_swap_table(&mut self, table: Arc<Table>) {
        if let Some(old) = self.calendar_list_table().cloned() {
            let picked = std::mem::take(&mut self.views.calendar.picked);
            self.views.calendar.repick.extend(picked.iter().map(|&f| old.path(f)));
        }
        let cal = &mut *self.views.calendar;
        cal.scan.cancel_range();
        (cal.range_table, cal.hovered, cal.tip) = (None, None, None);
        cal.tables += 1;
        cal.table = Some(table);
        // The day list's rows are indices into the shown table: find them in the new one now, not at the next
        // paint, so a click or key in between does not read the new table with the old indices.
        self.calendar_sync_files();
    }
}
