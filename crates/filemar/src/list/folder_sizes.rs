//! "Calculate folder sizes" (View menu): the folders of the list get their total size in the Size column. A worker
//! computes one folder after the other and reports each as it is done, so sizes appear progressively; sorting by
//! size follows. Results for another folder (the list moved on) are dropped and stop the worker. A reload of the
//! folder keeps the sizes (by name), and results that arrive after a reload or an unload find their folder by name.

use super::FileList;
use super::core::ListingStamp;
use super::receive::Async;
use filemar_fs::control::Control;
use filemar_fs::listing::ItemIx;
use filemar_fs::listing::{ItemMeta, Listing};
use filemar_fs::usage;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::PathBuf;

/// Folders of one load generation whose size is known (their `size` holds the total).
#[derive(Default)]
pub(super) struct SizedDirs {
    generation: u64,
    items: HashSet<ItemIx>,
    job: Option<Control>,
}

impl SizedDirs {
    /// Whether the size of folder `item` of load `load` is known.
    pub(super) fn known(&self, load: u64, item: ItemIx) -> bool {
        self.generation == load && self.items.contains(&item)
    }

    /// Number of folders whose size is known.
    pub(super) fn count(&self) -> usize {
        self.items.len()
    }
}

impl FileList {
    /// Whether the view shows a folder (Calculate folder sizes has something to do).
    pub(crate) fn shows_folders(&self) -> bool {
        self.core.shown().view().iter().any(|&i| self.core.listing().item(i).is_dir())
    }

    /// Starts computing the sizes of the shown folders.
    pub(crate) fn calculate_folder_sizes(&mut self) {
        let dirs: Vec<(ItemIx, OsString, PathBuf)> = self
            .core
            .shown()
            .view()
            .iter()
            .filter(|&&i| self.core.listing().item(i).is_dir())
            .map(|&i| (i, self.core.listing().os_name(i).to_owned(), self.item_path(i)))
            .collect();
        if dirs.is_empty() || !self.has_local_items() {
            return;
        }
        if let Some(old) = self.sized.job.take() {
            old.cancel();
        }
        let control = Control::new();
        self.sized.job = Some(control.clone());
        let (tx, wake, stamp, reader) = (
            self.core.link().tx(),
            self.core.link().wake(),
            self.listing_stamp(),
            filemar_platform::current().dir_reader(),
        );
        let _ = crate::worker::start("folder-sizes", move || {
            for (item, name, path) in dirs {
                let Ok(size) = usage::folder_sizes(&path, reader.as_ref(), &control, &mut |_| {}) else { return };
                if tx.send(Async::FolderSize(FolderSize { stamp, item, name, bytes: size.bytes })).is_err() {
                    return;
                }
                wake();
            }
        });
    }

    /// A folder size arrived from the worker. The item index is only trusted while the indices still mean the same
    /// items; after a reload (renumbered) the folder is looked up by name, after an unload (no items) it is dropped.
    pub(super) fn set_folder_size(&mut self, size: FolderSize) {
        let generation = size.stamp.index.load;
        if generation != self.core.content().load_generation() {
            self.cancel_folder_sizes();
            return;
        }
        let item = if self.core.content().accepts(size.stamp.index) {
            Some(size.item).filter(|&i| self.core.listing().contains(i))
        } else {
            self.core.content_mut().lookup(&size.name)
        };
        let Some(item) = item.filter(|&i| self.core.listing()[i].is_dir()) else { return };
        if self.sized.generation != generation {
            self.sized = SizedDirs { generation, items: HashSet::new(), job: self.sized.job.take() };
        }
        let meta = ItemMeta { size: size.bytes, ..self.core.listing().meta(item) };
        self.listing_mut().set_meta(item, meta);
        self.sized.items.insert(item);
        if self.core.shown().sort().key == filemar_fs::listing::SortKey::Size {
            self.resort();
        }
    }

    /// Stops a running calculation (the list moved on, or its items were dropped for the memory budget).
    pub(super) fn cancel_folder_sizes(&mut self) {
        if let Some(job) = self.sized.job.take() {
            job.cancel();
        }
    }

    /// How many folder sizes are known (a change widens the Size column's auto width).
    pub(super) fn sized_count(&self) -> usize {
        self.info().sized_count()
    }

    /// The size of folder `item` is known (shown in the Size column).
    pub(super) fn folder_size_known(&self, item: ItemIx) -> bool {
        self.info().folder_size_known(&self.core, item)
    }

    /// A reload replaced `old` by the shown listing: the calculated sizes go over to the same names. Returns whether
    /// there were any.
    pub(super) fn carry_folder_sizes(&mut self, old: &Listing) -> bool {
        if self.sized.generation != self.core.content().load_generation() || self.sized.items.is_empty() {
            return false;
        }
        let sized = std::mem::take(&mut self.sized.items);
        self.sized.items = carry_sizes(old, &sized, self.listing_mut());
        true
    }
}

/// One folder's total size from the worker, with what the listing was when the calculation started.
pub(super) struct FolderSize {
    stamp: ListingStamp,
    item: ItemIx,
    name: OsString,
    bytes: u64,
}

/// Sets the sizes of the folders `sized` of `old` on the folders of the same name in `new`; returns their items there.
fn carry_sizes(old: &Listing, sized: &HashSet<ItemIx>, new: &mut Listing) -> HashSet<ItemIx> {
    let sizes: HashMap<&str, u64> = sized.iter().map(|&i| (old.name(i), old.meta(i).size)).collect();
    let mut items = HashSet::with_capacity(sizes.len());
    for i in new.ixs() {
        if !new[i].is_dir() {
            continue;
        }
        if let Some(&size) = sizes.get(new.name(i)) {
            new.set_meta(i, ItemMeta { size, ..new.meta(i) });
            items.insert(i);
        }
    }
    items
}
