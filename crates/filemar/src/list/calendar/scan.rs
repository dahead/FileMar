//! The calendar's scans on workers (core `calendar::scan`): every file below the root counted by its days, with
//! running totals about five times a second for the status bar. Started when the root changes or the list is
//! refreshed, cancelled when another starts. A change the watcher saw in the shown folder is patched in on a worker
//! from the list's items (core `calendar::patch`, walking only new subfolders); deeper changes wait for a refresh.
//! A table that could not keep every file is walked again instead, and reads the files of the selected days with a
//! scan of their own. A folder that is not scanned (a server folder,
//! search results, a virtual folder) gets a table of the list's items once it is read.

use super::super::receive::Async;
use super::super::scan_job::{ScanJob, Source};
use super::Calendar;
use super::RangeKey;
use crate::list::view_cx::ViewMut;
use filemar_fs::control::Control;
use filemar_fs::listing::ATTR_REPARSE;
use filemar_fs::listing::ItemIx;
use filemar_fs::usage::ScanProgress;
use filemar_scenes::calendar::{self, Table};
use std::path::Path;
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
    pub(super) job: ScanJob<Source>,
    /// The running or last scan of the selected days' files.
    range: Option<(RangeKey, Control)>,
}

impl ScanState {
    /// The selected days' files being read or read for `key`.
    pub(super) fn range_for(&self, key: RangeKey) -> bool {
        self.range.as_ref().is_some_and(|r| r.0 == key)
    }

    /// Whether the selected days' files are being read.
    pub(super) fn range_running(&self) -> bool {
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

impl Calendar {
    /// Starts reading the files below the root.
    pub(super) fn scan(&mut self, vcx: &mut ViewMut<'_>, local: bool) {
        let (loading, stamp) = (vcx.is_loading(), vcx.built_stamp());
        self.slot.job_mut().job.restart();
        self.slot.job_mut().cancel_range();
        if local || loading {
            self.forget_flat();
        }
        let Some(root) = self.slot.root().map(Path::to_path_buf) else { return };
        let refreshes = self.slot.refreshes();
        let sc = self.slot.job_mut();
        if !local {
            if loading {
                sc.job.set_source(None);
                return;
            }
            sc.job.set_source(Some(Source::List { generation: stamp }));
            let listing = vcx.core.listing();
            let files: Vec<ItemIx> =
                vcx.core.shown().view().iter().copied().filter(|&i| !listing.item(i).is_dir()).collect();
            let items = files.iter().map(|&i| {
                let it = &listing[i];
                (listing.os_name(i), it.size, calendar::dates_of(it.modified, it.created, listing.accessed(i)))
            });
            let table = Table::flat(root, items);
            self.swap_table(vcx, Arc::new(table));
            // A flat table keeps every file in the order given: its rows are these items, even with equal names.
            self.days.set_flat((self.slot.arrivals(), stamp.index), files);
            return;
        }
        sc.job.set_source(Some(Source::Disk { refreshes }));
        let (id, control) = sc.job.start();
        let (send, reader) = (vcx.core.link().sender(), filemar_platform::current().dir_reader());
        let _ = crate::worker::start("calendar-scan", move || {
            let mut progress = |p| send(Async::Calendar(id, CalendarMsg::Progress(p)));
            if let Ok(table) = calendar::scan(&root, reader.as_ref(), &control, &mut progress) {
                send(Async::Calendar(id, CalendarMsg::Done(Arc::new(table))));
            }
        });
    }

    /// Brings the shown folder's files and subfolders in the table up to date with the list's items on a worker
    /// (the watcher saw a change there), walking only subfolders that are new; a table that did not keep every file
    /// is walked again.
    pub(super) fn patch(&mut self, vcx: &mut ViewMut<'_>) {
        let Some(table) = self.slot.model().cloned().filter(|t| t.complete() && t.root() == vcx.core.folder()) else {
            return self.scan(vcx, true);
        };
        let (id, control) = self.slot.job_mut().job.start_patch();
        let (send, listing, reader) =
            (vcx.core.link().sender(), vcx.core.content().shared(), filemar_platform::current().dir_reader());
        let _ = crate::worker::start("calendar-patch", move || {
            let volumes = reader.volumes(table.root());
            let items = listing.ixs().filter(|&i| !listing[i].is_removed()).map(|i| {
                let it = listing.item(i);
                let dates = calendar::dates_of(it.modified, it.created, listing.accessed(i));
                (listing.os_name(i), it.size, it.attrs, dates)
            });
            let mut scan_new = |name: &std::ffi::OsStr, attrs: u32| {
                let path = table.root().join(name);
                let enters = (attrs & ATTR_REPARSE == 0 && volumes.mount_points.is_empty())
                    || volumes.enters(reader.as_ref(), &path, attrs);
                enters.then(|| calendar::scan(&path, reader.as_ref(), &control, &mut |_| {}).ok()).flatten()
            };
            let patched = calendar::patch_root(&table, items, &mut scan_new);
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
    pub(super) fn scan_range(&mut self, vcx: &mut ViewMut<'_>, key: RangeKey) {
        let Some(root) = self.slot.root().map(Path::to_path_buf) else { return };
        let sc = self.slot.job_mut();
        sc.cancel_range();
        let control = Control::new();
        sc.range = Some((key, control.clone()));
        let (id, send, reader) = (sc.job.run(), vcx.core.link().sender(), filemar_platform::current().dir_reader());
        let _ = crate::worker::start("calendar-days", move || {
            let (_, kind, days) = key;
            if let Ok(table) = calendar::scan_range(&root, reader.as_ref(), &control, kind, days) {
                send(Async::Calendar(id, CalendarMsg::Range(key, Arc::new(table))));
            }
        });
    }

    /// The view went: its walk of the disk stops (a stopped patch or reading of the selected days is made again
    /// when it comes back).
    pub(in crate::list) fn stop_walk(&mut self) {
        if self.slot.job().range_running() {
            self.days.forget_key();
        }
        if self.slot.job_mut().stop() {
            self.slot.set_stale(true);
        }
    }

    /// A message of scan `id` arrived; one of an older scan is dropped.
    pub(in crate::list) fn receive(&mut self, vcx: &mut ViewMut<'_>, id: u64, msg: CalendarMsg) {
        let sc = self.slot.job_mut();
        if id != sc.job.run() {
            return;
        }
        match msg {
            CalendarMsg::Progress(p) => sc.job.set_progress(p),
            CalendarMsg::Done(table) => {
                sc.job.finish();
                self.swap_table(vcx, table);
            }
            CalendarMsg::Unpatched => {
                sc.job.finish_patch();
                self.scan(vcx, true);
            }
            CalendarMsg::Range(key, table) => {
                if sc.range_for(key) {
                    sc.range = None;
                    self.days.set_own_table(key, table);
                }
            }
        }
    }

    /// Lets a table taken from the list's items go: its files stand for the items of a list that is gone or being
    /// read again, so a click, key or drop on them until the next table would act on other items. The selected days
    /// stay.
    fn forget_flat(&mut self) {
        if self.slot.model().is_none() || !self.days.forget_flat(self.slot.arrivals()) {
            return;
        }
        self.slot.drop_model();
        self.hover.clear();
        self.picked.reset();
    }

    /// Shows `table`: the selected days stay, their files and the picked ones among them are found again in it.
    fn swap_table(&mut self, vcx: &mut ViewMut<'_>, table: Arc<Table>) {
        if let Some(old) = self.list_table().cloned() {
            self.picked.keep_paths(&old);
        }
        self.slot.job_mut().cancel_range();
        self.days.drop_own_table();
        self.hover.clear();
        self.slot.put_model(table);
        // The day list's rows are indices into the shown table: find them in the new one now, not at the next
        // paint, so a click or key in between does not read the new table with the old indices.
        self.sync_files(vcx);
    }
}
