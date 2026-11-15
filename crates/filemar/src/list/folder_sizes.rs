//! "Calculate folder sizes" (View menu): the folders of the list get their total size in the Size column. A worker
//! computes one folder after the other and reports each as it is done, so sizes appear progressively; sorting by
//! size follows. Results for another folder (the list moved on) are dropped and stop the worker. A reload of the
//! folder keeps the sizes (by name).

use super::FileList;
use super::receive::Async;
use filemar_core::control::Control;
use filemar_core::folder_sizes;
use filemar_core::listing::{ItemMeta, Listing};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// Folders of one load generation whose size is known (their `size` holds the total).
#[derive(Default)]
pub(super) struct SizedDirs {
    generation: u64,
    items: HashSet<u32>,
    job: Option<Control>,
}

impl FileList {
    /// Starts computing the sizes of the shown folders.
    pub fn calculate_folder_sizes(&mut self) {
        let dirs: Vec<(u32, PathBuf)> = self
            .view
            .iter()
            .filter(|&&i| self.listing.item(i as usize).is_dir())
            .map(|&i| (i, self.item_path(i as usize)))
            .collect();
        if dirs.is_empty() || self.is_read_only() {
            return;
        }
        if let Some(old) = self.sized.job.take() {
            old.cancel();
        }
        let control = Control::new();
        self.sized.job = Some(control.clone());
        let (tx, wake, generation, reader) =
            (self.async_tx.clone(), self.wake.clone(), self.load_generation, self.platform.dir_reader());
        let _ = std::thread::Builder::new().name("folder-sizes".into()).spawn(move || {
            for (item, path) in dirs {
                let Ok(size) = folder_sizes::compute(&path, reader.as_ref(), &control, &mut |_| {}) else { return };
                if tx.send(Async::FolderSize(generation, item, size.bytes)).is_err() {
                    return;
                }
                wake();
            }
        });
    }

    /// A folder size arrived from the worker.
    pub(super) fn set_folder_size(&mut self, generation: u64, item: u32, bytes: u64) {
        if generation != self.load_generation {
            if let Some(job) = self.sized.job.take() {
                job.cancel();
            }
            return;
        }
        if self.sized.generation != generation {
            self.sized = SizedDirs { generation, items: HashSet::new(), job: self.sized.job.take() };
        }
        let meta = ItemMeta { size: bytes, ..self.listing.meta(item as usize) };
        self.listing_mut().set_meta(item as usize, meta);
        self.sized.items.insert(item);
        if self.sort.key == filemar_core::listing::sort::SortKey::Size {
            self.resort();
        }
    }

    /// How many folder sizes are known (a change widens the Size column's auto width).
    pub(super) fn sized_count(&self) -> usize {
        self.sized.items.len()
    }

    /// The size of folder `item` is known (shown in the Size column).
    pub(super) fn folder_size_known(&self, item: u32) -> bool {
        self.sized.generation == self.load_generation && self.sized.items.contains(&item)
    }

    /// The calculated size of the folder `name`, if known (self-test).
    pub fn bench_folder_size(&self, name: &str) -> Option<u64> {
        let item = (0..self.listing.len()).find(|&i| self.listing.name(i) == name && self.listing.item(i).is_dir())?;
        self.folder_size_known(item as u32).then(|| self.listing.meta(item).size)
    }

    /// A reload replaced `old` by the shown listing: the calculated sizes go over to the same names. Returns whether
    /// there were any.
    pub(super) fn carry_folder_sizes(&mut self, old: &Listing) -> bool {
        if self.sized.generation != self.load_generation || self.sized.items.is_empty() {
            return false;
        }
        let sized = std::mem::take(&mut self.sized.items);
        self.sized.items = carry_sizes(old, &sized, self.listing_mut());
        true
    }
}

/// Sets the sizes of the folders `sized` of `old` on the folders of the same name in `new`; returns their items there.
fn carry_sizes(old: &Listing, sized: &HashSet<u32>, new: &mut Listing) -> HashSet<u32> {
    let sizes: HashMap<&str, u64> = sized.iter().map(|&i| (old.name(i as usize), old.meta(i as usize).size)).collect();
    let mut items = HashSet::with_capacity(sizes.len());
    for i in 0..new.len() {
        if !new.item(i).is_dir() {
            continue;
        }
        if let Some(&size) = sizes.get(new.name(i)) {
            new.set_meta(i, ItemMeta { size, ..new.meta(i) });
            items.insert(i as u32);
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use filemar_core::listing::ATTR_DIRECTORY;
    use std::ffi::OsStr;

    fn folder(size: u64) -> ItemMeta {
        ItemMeta { attrs: ATTR_DIRECTORY, size, ..Default::default() }
    }

    #[test]
    fn a_reload_keeps_the_calculated_sizes_by_name() {
        let mut old = Listing::default();
        old.push_os(OsStr::new("music"), folder(4_000));
        old.push_os(OsStr::new("photos"), folder(9_000));
        let mut new = Listing::default();
        for name in ["new", "photos", "music"] {
            new.push_os(OsStr::new(name), folder(0));
        }
        let items = carry_sizes(&old, &HashSet::from([1]), &mut new);
        assert_eq!(items, HashSet::from([1]));
        assert_eq!((new.meta(0).size, new.meta(1).size, new.meta(2).size), (0, 9_000, 0));
    }
}
