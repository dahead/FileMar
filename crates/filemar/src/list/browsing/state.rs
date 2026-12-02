//! What the list knows about showing its folder: the read in progress, whether the folder changed while it could not
//! be merged, the status bar's error and message, the free space of the folder's drive, the recently shown folders
//! (Back, Forward and Up show them at once), a listing dropped for the memory budget, and the names to select once a
//! read is done.

use crate::list::annotations::Stashed;
use crate::list::loader::{Loader, Msg};
use crate::list::{Cleared, Lifecycle};
use filemar_fs::listing::{FolderPlacement, ItemIx, Listing, Selection, SortOrder};
use filemar_fs::path::PathCase;
use filemar_platform::DiskSpace;
use filemar_ui_base::geom::V2;
use std::collections::VecDeque;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

/// Results of the workers for [`Browsing`] alone.
pub(in crate::list) enum BrowsingMsg {
    /// A message for the status bar, in the error color.
    Error(String),
    /// Free space of the drive of a folder.
    Disk(PathBuf, Option<DiskSpace>),
}

/// Folders kept per list.
const CACHED_FOLDERS: usize = 8;

/// What the list itself puts into the cache and sets again: the folder, its items and how they were shown.
pub(super) struct CoreStash {
    pub(super) folder: PathBuf,
    pub(super) listing: Arc<Listing>,
    pub(super) order: Vec<ItemIx>,
    pub(super) sort: SortOrder,
    pub(super) folders: FolderPlacement,
    pub(super) sel: Selection,
    pub(super) scroll: V2,
}

/// A folder that was shown before.
pub(super) struct Snapshot {
    pub(super) core: CoreStash,
    /// The annotations' part (compare result, real paths).
    pub(super) annotations: Stashed,
    /// Browsing's own part, filled by `keep`: the drive's free space.
    disk: Option<DiskSpace>,
    /// When it was stashed (the memory budget drops the oldest first).
    stashed: Instant,
}

impl Snapshot {
    /// Heap bytes it keeps.
    fn heap_bytes(&self) -> usize {
        let core = self.core.listing.heap_bytes() + self.core.order.capacity() * size_of::<u32>();
        core + self.annotations.heap_bytes()
    }
}

/// A background tab's listing that was dropped: what it showed comes back with the next read.
struct Unloaded {
    scroll: V2,
    selected: Vec<String>,
}

/// The state of showing the list's folder (see the module comment).
pub(in crate::list) struct Browsing {
    loader: Option<Loader>,
    /// The running load replaces the shown items only when complete (refresh, cached folder): no flicker.
    reloading: bool,
    /// The folder changed while the list could not merge it: reload when it is shown.
    stale: bool,
    error: Option<String>,
    /// Message for the status bar (e.g. a file that could not be opened) and whether it is an error.
    message: Option<(String, bool)>,
    /// Recently shown folders of this list, newest last.
    cache: VecDeque<Snapshot>,
    /// The listing was dropped for the memory budget; read again when shown.
    unloaded: Option<Unloaded>,
    /// After a read: select these names again (refresh keeps the selection, rename selects the new name).
    reselect: Option<Vec<String>>,
    /// Last paint: when the list was last on screen (the memory budget drops the oldest first).
    shown_at: Instant,
    disk: Option<DiskSpace>,
}

impl Browsing {
    pub(in crate::list) fn new() -> Self {
        Browsing {
            loader: None,
            reloading: false,
            stale: false,
            error: None,
            message: None,
            cache: VecDeque::new(),
            unloaded: None,
            reselect: None,
            shown_at: Instant::now(),
            disk: None,
        }
    }

    /// A read of the folder runs.
    pub(in crate::list) fn is_reading(&self) -> bool {
        self.loader.is_some()
    }

    /// The running read keeps the current items on screen until it is complete.
    pub(in crate::list) fn is_reloading(&self) -> bool {
        self.reloading
    }

    /// The folder changed while the list could not merge the changes.
    pub(in crate::list) fn is_stale(&self) -> bool {
        self.stale
    }

    /// The items may not be unloaded: the read writes into them.
    pub(in crate::list) fn pins_items(&self) -> bool {
        self.is_reading()
    }

    /// What the window's bars read of it.
    pub(in crate::list) fn stamp(&self, h: &mut impl Hasher) {
        (self.reloading, self.stale, &self.error, &self.message).hash(h);
        self.disk.map(|d| (d.total, d.free)).hash(h);
    }

    /// The listing was dropped for the memory budget.
    pub(in crate::list) fn is_unloaded(&self) -> bool {
        self.unloaded.is_some()
    }

    /// Why the folder could not be read.
    pub(in crate::list) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The status bar's message and whether it is an error.
    pub(in crate::list) fn message(&self) -> &Option<(String, bool)> {
        &self.message
    }

    /// Space on the shown folder's drive, if known.
    pub(in crate::list) fn disk(&self) -> Option<DiskSpace> {
        self.disk
    }

    /// When the list was last painted.
    pub(in crate::list) fn shown_at(&self) -> Instant {
        self.shown_at
    }

    /// The cached folders for the memory budget: when each was stashed and the heap bytes it keeps.
    pub(in crate::list) fn cached(&self) -> impl Iterator<Item = (Instant, usize)> + '_ {
        self.cache.iter().map(|s| (s.stashed, s.heap_bytes()))
    }

    /// `loader` reads the folder from now on (a running read is cancelled); `keep`: the current items stay on screen
    /// until it is complete. The error and the message go.
    pub(in crate::list) fn start(&mut self, loader: Loader, keep: bool) {
        self.reloading = keep;
        self.error = None;
        self.message = None;
        self.loader = Some(loader);
    }

    /// The next message of the running read.
    pub(in crate::list) fn poll(&self) -> Option<Msg> {
        self.loader.as_ref().and_then(Loader::poll)
    }

    /// The running read (for what it holds until its listing comes).
    pub(in crate::list) fn loader_mut(&mut self) -> Option<&mut Loader> {
        self.loader.as_mut()
    }

    /// The read is done with `result`; returns whether the order is to be sorted again (a first read, or one that
    /// failed).
    pub(in crate::list) fn finish(&mut self, result: Result<(), String>) -> bool {
        self.loader = None;
        self.error = result.err();
        !std::mem::take(&mut self.reloading) || self.error.is_some()
    }

    /// Search hits replace the items: the read stops, the error and the message go.
    fn clear(&mut self) {
        self.loader = None;
        self.error = None;
        self.message = None;
    }

    /// There is nothing to read (a saved search that is gone): the read stops and `error` says why.
    pub(in crate::list) fn fail(&mut self, error: String) {
        self.loader = None;
        self.error = Some(error);
    }

    pub(in crate::list) fn on_lifecycle(&mut self, ev: Lifecycle) {
        match ev {
            Lifecycle::FolderLeft => self.leave(),
            Lifecycle::ItemsCleared(Cleared::Search) => self.clear(),
            Lifecycle::ItemsCleared(Cleared::Read | Cleared::Gone) | Lifecycle::Unloaded => {}
        }
    }

    /// Another folder is shown: the read of this one stops (none of its batches reach the next folder's items), and
    /// nothing is reselected, stale or unloaded.
    fn leave(&mut self) {
        self.loader = None;
        self.reloading = false;
        self.reselect = None;
        self.stale = false;
        self.unloaded = None;
    }

    /// Shows a message in the status bar (`error`: in the error color).
    pub(in crate::list) fn set_message(&mut self, text: String, error: bool) {
        self.message = Some((text, error));
    }

    /// Takes a worker's result while `shown` is the list's folder.
    pub(in crate::list) fn receive(&mut self, msg: BrowsingMsg, shown: &Path) {
        match msg {
            BrowsingMsg::Error(e) => self.set_message(e, true),
            BrowsingMsg::Disk(folder, space) if folder == shown => self.disk = space,
            BrowsingMsg::Disk(..) => {}
        }
    }

    pub(in crate::list) fn set_disk(&mut self, disk: Option<DiskSpace>) {
        self.disk = disk;
    }

    /// The folder changed and the changes could not be merged: it is read again when possible.
    pub(in crate::list) fn mark_stale(&mut self) {
        self.stale = true;
    }

    /// Whether the folder was stale; it is not any more.
    pub(in crate::list) fn take_stale(&mut self) -> bool {
        std::mem::take(&mut self.stale)
    }

    /// Keeps a folder that was shown (the oldest goes beyond the limit), with the drive's free space as known now.
    pub(super) fn keep(&mut self, core: CoreStash, annotations: Stashed) {
        if self.cache.len() == CACHED_FOLDERS {
            self.cache.pop_front();
        }
        let snapshot = Snapshot { core, annotations, disk: self.disk, stashed: Instant::now() };
        self.cache.push_back(snapshot);
    }

    /// Takes `folder` out of the cache, the newest if it is there twice; its free space is shown again.
    pub(super) fn take_cached(&mut self, folder: &Path, case: PathCase) -> Option<Snapshot> {
        let at = self.cache.iter().rposition(|s| case.same_path(&s.core.folder, folder))?;
        let snapshot = self.cache.remove(at)?;
        self.disk = snapshot.disk;
        Some(snapshot)
    }

    /// Drops the cached folder stashed at `at`; whether it was still there.
    pub(in crate::list) fn drop_cached(&mut self, at: Instant) -> bool {
        let before = self.cache.len();
        self.cache.retain(|s| s.stashed != at);
        self.cache.len() != before
    }

    /// The listing was dropped for the memory budget: the folder is read again when shown, scrolled to `scroll` with
    /// the `selected` names selected.
    pub(in crate::list) fn unload(&mut self, scroll: V2, selected: Vec<String>) {
        self.unloaded = Some(Unloaded { scroll, selected });
        self.stale = true;
    }

    /// The dropped listing is read again: its names are selected once read (unless others wait) and its scroll
    /// position comes back; `None` if the listing was not dropped.
    pub(in crate::list) fn take_unloaded(&mut self) -> Option<V2> {
        let u = self.unloaded.take()?;
        self.stale = false;
        if self.reselect.is_none() {
            self.reselect = Some(u.selected);
        }
        Some(u.scroll)
    }

    /// Selects `names` once the running read is done.
    pub(in crate::list) fn reselect(&mut self, names: Vec<String>) {
        self.reselect = Some(names);
    }

    pub(in crate::list) fn take_reselect(&mut self) -> Option<Vec<String>> {
        self.reselect.take()
    }

    /// The list is painted now.
    pub(in crate::list) fn mark_shown(&mut self) {
        self.shown_at = Instant::now();
    }
}

#[cfg(test)]
mod tests {
    use super::{Browsing, CACHED_FOLDERS, CoreStash};
    use crate::list::annotations::Stashed;
    use filemar_fs::path::PathCase;
    use filemar_platform::DiskSpace;
    use filemar_ui_base::geom::V2;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    fn core(folder: &str) -> CoreStash {
        CoreStash {
            folder: PathBuf::from(folder),
            listing: Arc::default(),
            order: Vec::new(),
            sort: Default::default(),
            folders: Default::default(),
            sel: Default::default(),
            scroll: V2::ZERO,
        }
    }

    #[test]
    fn a_cached_folder_brings_its_free_space_back() {
        let mut b = Browsing::new();
        let space = DiskSpace { total: 100, free: 40 };
        b.set_disk(Some(space));
        b.keep(core("/one"), Stashed::default());
        b.set_disk(None);
        assert!(b.take_cached(Path::new("/two"), PathCase::Sensitive).is_none());
        assert_eq!(b.disk(), None);
        let s = b.take_cached(Path::new("/one"), PathCase::Sensitive).expect("cached");
        assert_eq!(s.core.folder, Path::new("/one"));
        assert_eq!(b.disk(), Some(space));
        assert!(b.take_cached(Path::new("/one"), PathCase::Sensitive).is_none());
    }

    #[test]
    fn the_oldest_folder_drops_out_beyond_the_limit() {
        let mut b = Browsing::new();
        for i in 0..=CACHED_FOLDERS {
            b.keep(core(&format!("/f{i}")), Stashed::default());
        }
        assert_eq!(b.cached().count(), CACHED_FOLDERS);
        assert!(b.take_cached(Path::new("/f0"), PathCase::Sensitive).is_none());
        assert!(b.take_cached(Path::new("/f1"), PathCase::Sensitive).is_some());
    }
}
