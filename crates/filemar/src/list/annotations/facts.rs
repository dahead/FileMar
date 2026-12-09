//! The facts read per item on workers: the calculated totals of folders ("Calculate folder sizes", kept per folder load,
//! carried over to the same names by a reload) and the media facts of the "Dimensions" and "Duration" columns (kept
//! per index stamp, read once per item by a worker that lives as long as the list).

use crate::list::receive::Async;
use filemar_fs::control::Control;
use filemar_fs::listing::{ItemIx, ItemMeta, Listing};
use filemar_fs::usage::{self, MediaFormat, MediaInfo};
use filemar_view::core::{IndexStamp, ListCore};
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};

/// A batch for the media worker. A refresh that renumbers the items changes the stamp, so facts read for the old
/// numbers are dropped.
pub(super) struct MediaJob {
    /// What the files' item indices mean.
    pub(super) stamp: IndexStamp,
    pub(super) files: Vec<MediaFile>,
}

/// A file whose header the media worker reads.
pub(super) struct MediaFile {
    pub(super) item: ItemIx,
    pub(super) path: PathBuf,
    pub(super) format: MediaFormat,
}

/// Calculated folder sizes and media facts of one list's items.
#[derive(Default)]
pub(in crate::list) struct ItemFacts {
    sizes: SizedDirs,
    media: MediaFacts,
}

/// Folders of one load generation whose size is known (their `size` in the listing holds the total).
#[derive(Default)]
struct SizedDirs {
    generation: u64,
    items: HashSet<ItemIx>,
    job: Option<Control>,
}

/// Media facts read for the items of one index stamp.
#[derive(Default)]
struct MediaFacts {
    key: IndexStamp,
    info: HashMap<ItemIx, MediaInfo>,
    requested: HashSet<ItemIx>,
    worker: Option<Sender<MediaJob>>,
}

impl ItemFacts {
    /// Whether the size of folder `item` of load `load` is known.
    pub(in crate::list) fn size_known(&self, load: u64, item: ItemIx) -> bool {
        self.sizes.generation == load && self.sizes.items.contains(&item)
    }

    /// Number of folders whose size is known.
    pub(in crate::list) fn sized_count(&self) -> usize {
        self.sizes.items.len()
    }

    /// A calculation starts with `control`; a running one stops.
    pub(super) fn start_sizes(&mut self, control: Control) {
        self.stop_sizes();
        self.sizes.job = Some(control);
    }

    /// Stops a running calculation (the list moved on, or its items were dropped for the memory budget).
    pub(super) fn stop_sizes(&mut self) {
        if let Some(job) = self.sizes.job.take() {
            job.cancel();
        }
    }

    /// The size of folder `item` of load `load` arrived (and is set in the listing); sizes of another load go.
    pub(super) fn sized(&mut self, load: u64, item: ItemIx) {
        if self.sizes.generation != load {
            self.sizes.generation = load;
            self.sizes.items = HashSet::new();
        }
        self.sizes.items.insert(item);
    }

    /// A reload replaced `old` by the content's listing: the calculated sizes go over to the folders of the same
    /// names. Returns whether there were any.
    pub(super) fn carry(&mut self, old: &Listing, core: &mut ListCore) -> bool {
        if self.sizes.generation != core.content().load_generation() || self.sizes.items.is_empty() {
            return false;
        }
        let sized = std::mem::take(&mut self.sizes.items);
        self.sizes.items = core.edit_items(|listing| carry_sizes(old, &sized, listing));
        true
    }

    /// What the header of `item` said, once it is read (`now`: what an item index means now).
    pub(in crate::list) fn media(&self, now: IndexStamp, item: ItemIx) -> Option<&MediaInfo> {
        (self.media.key == now).then(|| self.media.info.get(&item)).flatten()
    }

    /// Facts are asked for the items of stamp `now`: those of another stamp go.
    pub(super) fn ask_media(&mut self, now: IndexStamp) {
        if self.media.key != now {
            self.media.key = now;
            self.media.info.clear();
            self.media.requested.clear();
        }
    }

    /// Whether the facts of `item` were not asked for yet; from now on they are.
    pub(super) fn wants_media(&mut self, item: ItemIx) -> bool {
        self.media.requested.insert(item)
    }

    /// Hands `job` to the worker, starting it (again, when it ended) with the sender `send` makes for its answers.
    pub(super) fn send_media<S: Fn(Async) + Send + 'static>(&mut self, mut job: MediaJob, send: impl FnOnce() -> S) {
        if let Some(worker) = &self.media.worker {
            match worker.send(job) {
                Ok(()) => return,
                // The worker ended (it could not start a thread before): start it again.
                Err(e) => job = e.0,
            }
        }
        self.media.worker = start_media_worker(send());
        if let Some(worker) = &self.media.worker {
            let _ = worker.send(job);
        }
    }

    /// Media facts read for the items of stamp `key` arrived; kept while it is the stamp asked for and `now`.
    pub(in crate::list) fn set_media(
        &mut self,
        key: IndexStamp,
        now: IndexStamp,
        listing: &Listing,
        read: Vec<(ItemIx, MediaInfo)>,
    ) {
        if key == self.media.key && key == now {
            self.media.info.extend(read.into_iter().filter(|(i, _)| listing.contains(*i)));
        }
    }
}

fn start_media_worker(send: impl Fn(Async) + Send + 'static) -> Option<Sender<MediaJob>> {
    let (tx, rx) = channel::<MediaJob>();
    filemar_ui_base::worker::service("media-info", move || {
        for job in rx {
            let read = job.files.into_iter().map(|f| (f.item, usage::read_media(&f.path, f.format))).collect();
            send(Async::Annotations(super::AnnotationMsg::Media(job.stamp, read)));
        }
    })
    .ok()?;
    Some(tx)
}

/// Sets the sizes of the folders `sized` of `old` on the folders of the same name in `new`; returns their items there.
fn carry_sizes(old: &Listing, sized: &HashSet<ItemIx>, new: &mut Listing) -> HashSet<ItemIx> {
    let sizes: HashMap<&OsStr, u64> = sized.iter().map(|&i| (old.os_name(i), old.meta(i).size)).collect();
    let mut items = HashSet::with_capacity(sizes.len());
    for i in new.ixs() {
        if !new[i].is_dir() {
            continue;
        }
        if let Some(&size) = sizes.get(new.os_name(i)) {
            new.set_meta(i, ItemMeta { size, ..new.meta(i) });
            items.insert(i);
        }
    }
    items
}
