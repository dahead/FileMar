//! The timeline's folder scan on a worker (one level deep): each shown subfolder's count of entries, which makes its
//! segment taller. Started once the shown folder is read (again after a refresh), cancelled
//! when the list moves on. Search results, server folders, archives and virtual folders are not scanned.

use super::Timeline;
use crate::theme as tm;
use filemar_fs::listing::ItemIx;
use filemar_view::scan_job::{Feed, ScanJob};
use filemar_view::subfolder_counts::{CountRequest, Counted, SubfolderCounts};
use filemar_view::view_cx::{ViewMut, ViewRead};

/// A folder scan of the timeline's worker.
pub(super) struct Scanned {
    /// The list's load generation it was for.
    pub(super) load: u64,
    /// The refresh it was for.
    pub(super) refresh: u64,
    pub(super) counted: Counted,
}

/// A running or finished scan, for (load generation, refresh).
#[derive(Default)]
pub(crate) struct ScanState {
    job: ScanJob<(u64, u64)>,
}

impl Timeline {
    /// Starts the scan of the shown folder's subfolders when it is due.
    pub(super) fn scan(&mut self, vcx: &mut ViewMut<'_>) {
        let key = (vcx.core.content().load_generation(), vcx.core.content().refresh_generation());
        if self.weights.scan.job.fits(key) {
            return;
        }
        self.weights.scan.job.restart();
        // The counts of another load name other items: they go at once, not when the new folder is read. After a
        // refresh they stay (found by name) until the new ones come.
        let same_load = self.weights.scan.job.source().is_some_and(|k| k.0 == key.0);
        if !same_load && self.weights.counts.clear() {
            self.weights.scans += 1;
        }
        if vcx.is_loading() {
            return;
        }
        self.weights.scan.job.set_source(Some(key));
        if vcx.feed() == Feed::List {
            return;
        }
        let read = vcx.read();
        let Some(request) = CountRequest::of(&read, CountRequest::shown_folders(&read, tm::SCAN_FOLDERS)) else {
            return;
        };
        let (_, control) = self.weights.scan.job.start();
        let send = vcx.core.view_sender(super::ID);
        let started = filemar_ui_base::worker::spawn("timeline-scan", move || {
            if let Some(counted) = request.read(&control) {
                send.send(Scanned { load: key.0, refresh: key.1, counted });
            }
        });
        if !started {
            self.weights.scan.job.finish();
        }
    }

    /// A scan arrived from the worker; one for an older load or refresh is dropped.
    pub(super) fn set_folders(&mut self, vcx: &mut ViewMut<'_>, key: (u64, u64), counted: Counted) {
        if !self.weights.scan.job.fits(key) || key.0 != vcx.core.content().load_generation() {
            return;
        }
        self.weights.scan.job.finish();
        self.weights.counts = SubfolderCounts::from(counted);
        self.weights.scans += 1;
    }

    /// The count of entries of folder `item`, once its scan read it.
    pub(super) fn folder_count(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<u32> {
        self.weights.counts.count(vcx, item)
    }
}
