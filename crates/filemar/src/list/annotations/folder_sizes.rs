//! "Calculate folder sizes" (View menu): the folders of the list get their total size in the Size column. A worker
//! computes one folder after the other and reports each as it is done, so sizes appear progressively; sorting by
//! size follows. Results for another folder (the list moved on) are dropped and stop the worker. A reload of the
//! folder keeps the sizes (by name), and results that arrive after a reload or an unload find their folder by name.

use crate::app_state::lanes::{SizesTask, WorkerLanes, log_failed};
use crate::list::receive::Async;
use crate::list::{Effects, FileList};
use filemar_fs::control::Control;
use filemar_fs::listing::ItemIx;
use filemar_fs::listing::ItemMeta;
use filemar_fs::path::LocalPath;
use filemar_fs::path::Place;
use filemar_fs::usage;
use filemar_ui_base::worker::LaneJob;
use filemar_view::core::ListingStamp;
use std::ffi::OsString;

impl FileList {
    /// Whether the view shows a folder (Calculate folder sizes has something to do).
    pub(crate) fn shows_folders(&self) -> bool {
        self.core.shown().view().iter().any(|&i| self.core.listing().item(i).is_dir())
    }

    /// Starts computing the sizes of the shown folders.
    pub(crate) fn calculate_folder_sizes(&mut self, cx: &gpui::App) {
        if !self.core.place().is_some_and(Place::items_local) {
            return;
        }
        // A search's results lie in subfolders: each item's own path.
        let dirs: Vec<(ItemIx, OsString, LocalPath)> = self
            .core
            .shown()
            .view()
            .iter()
            .filter(|&&i| self.core.listing().item(i).is_dir())
            .filter_map(|&i| {
                let path = crate::archive::local_path(&self.item_path(i))?;
                Some((i, self.core.listing().os_name(i).to_owned(), path))
            })
            .collect();
        if dirs.is_empty() {
            return;
        }
        let control = Control::new();
        self.annotations.facts_mut().start_sizes(control.clone());
        let (tx, wake, stamp, reader) =
            (self.link.tx(), self.link.wake(), self.listing_stamp(), filemar_platform::current().dir_reader());
        // One run per drive: a newer one stops the running one before it waits for the drive.
        let lane = WorkerLanes::drive(self.core.folder(), cx);
        let stop = control.clone();
        let job: LaneJob = Box::new(move || {
            for (item, name, path) in dirs {
                let Ok(size) = usage::folder_sizes(&path, reader.as_ref(), &stop, &mut |_| {}) else { return };
                if tx.send(Async::FolderSize(FolderSize { stamp, item, name, bytes: size.bytes })).is_err() {
                    return;
                }
                wake();
            }
        });
        log_failed("folder-sizes", WorkerLanes::get(cx).sizes.submit(lane, SizesTask { control, job }));
    }

    /// A folder size arrived from the worker. The item index is only trusted while the indices still mean the same
    /// items; after a reload (renumbered) the folder is looked up by name, after an unload (no items) it is dropped.
    pub(in crate::list) fn set_folder_size(&mut self, size: FolderSize) {
        let generation = size.stamp.index.load;
        if generation != self.core.content().load_generation() {
            self.annotations.facts_mut().stop_sizes();
            return;
        }
        let item = if self.core.content().accepts(size.stamp.index) {
            Some(size.item).filter(|&i| self.core.listing().contains(i))
        } else {
            self.core.content_mut().lookup(&size.name)
        };
        let Some(item) = item.filter(|&i| self.core.listing()[i].is_dir()) else { return };
        let meta = ItemMeta { size: size.bytes, ..self.core.listing().meta(item) };
        self.listing_mut().set_meta(item, meta);
        self.annotations.facts_mut().sized(generation, item);
        self.reshape(Effects::when(
            self.core.shown().sort().key == filemar_core::settings::ColumnId::SIZE,
            Effects::RESORT,
        ));
    }
}

/// One folder's total size from the worker, with what the listing was when the calculation started.
pub(in crate::list) struct FolderSize {
    stamp: ListingStamp,
    item: ItemIx,
    name: OsString,
    bytes: u64,
}
