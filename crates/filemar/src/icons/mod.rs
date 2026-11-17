//! Icon, thumbnail and type name cache, one per process (a GPUI global shared by all windows). Lookups never block:
//! a missing entry is requested from the worker threads ([`worker`]) and shows up a little later – the lists that
//! missed something are notified when results arrive. Keys are 64-bit hashes, so a lookup for a visible row
//! allocates nothing. Images are GPUI [`RenderImage`]s made on the workers; GPUI uploads each to the window's
//! sprite atlas once and keeps it there until it is evicted here.
//!
//! Type icons and type names stay for the whole session. Item icons and thumbnails are keyed by folder and name: they
//! stay when another folder or tab is shown, so switching back shows them at once; only the waiting requests of the
//! left folder are dropped ([`Icons::new_folder`]). The least recently used ones go beyond [`MAX_THUMBNAIL_BYTES`]
//! and [`MAX_ITEM_ICON_BYTES`] of pixels (images drawn in the last batch always stay).

mod evicted;
pub mod place_glyph;
mod worker;

use crate::list::FileList;
use filemar_core::folder_colors::Rgb;
use filemar_platform::{PlaceIcon, Platform};
use futures::StreamExt as _;
use gpui::{App, Global, RenderImage, WeakEntity, Window, WindowId};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::ffi::OsStr;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use worker::{Done, Job, Live, Output, Queue, Request};

/// Bytes of thumbnail pixels kept (each image is held once more in the window's sprite atlas): 128 thumbnails of
/// 256 px, about 900 of 96 px. The least recently shown go first.
const MAX_THUMBNAIL_BYTES: usize = 32 << 20;
/// The same for item icons (per file: programs and shortcuts on Windows): 2,000 of 32 px.
const MAX_ITEM_ICON_BYTES: usize = 8 << 20;
/// "No image" answers remembered; one more forgets them all, and the files shown are asked for again.
const MAX_MISSING: usize = 4000;

enum Slot {
    /// Requested for this folder generation (0: any folder).
    Pending(u64),
    Missing,
    /// `cost`: bytes of pixels.
    Ready {
        icon: Icon,
        last_used: u64,
        per_folder: bool,
        thumbnail: bool,
        cost: usize,
    },
}

#[derive(Clone)]
pub struct Icon {
    pub image: Arc<RenderImage>,
    /// Size in pixels.
    pub width: u32,
    pub height: u32,
}

pub struct Icons {
    queue: Arc<Queue>,
    /// Thumbnails wait in a queue of their own (slow, see [`worker`]).
    thumbs: Arc<Queue>,
    rx: Receiver<Done>,
    live: Live,
    next_generation: u64,
    /// Bumped once per drain; "last used" of the images for eviction.
    frame: u64,
    slots: HashMap<u64, Slot>,
    names: HashMap<u64, Option<String>>,
    /// Bytes of the ready thumbnails.
    thumbnails: usize,
    /// Bytes of the ready item icons (per file, e.g. programs and shortcuts on Windows).
    item_icons: usize,
    /// Lists that looked up something not ready yet: notified when results arrive.
    waiting: Vec<WeakEntity<FileList>>,
    /// Windows (tab and navigation pane icons) waiting the same way.
    waiting_windows: Vec<WeakEntity<crate::app::Root>>,
    /// A lookup since [`Icons::take_missed`] found nothing ready.
    missed: bool,
    /// Entries that say "no image" ([`MAX_MISSING`]).
    missing: usize,
    /// Evicted images still in the windows' sprite atlases (each window drops them when its lists paint).
    evicted: evicted::Evicted<WindowId>,
}

impl Global for Icons {}

impl Icons {
    /// The process's cache, started on first use (worker threads and the task that takes their results).
    pub fn ensure(cx: &mut App) {
        if cx.has_global::<Icons>() {
            return;
        }
        let platform = crate::shared::Shared::get(cx).platform;
        let (wake_tx, mut wake_rx) = futures::channel::mpsc::unbounded::<()>();
        let wake: worker::Wake = Arc::new(move || {
            let _ = wake_tx.unbounded_send(());
        });
        let icons = Icons::new(platform, wake);
        cx.set_global(icons);
        cx.spawn(async move |cx| {
            while wake_rx.next().await.is_some() {
                while wake_rx.try_recv().is_ok() {}
                let (waiting, windows) = cx.update_global::<Icons, _>(|icons, _| {
                    let lists = icons.receive();
                    (lists, std::mem::take(&mut icons.waiting_windows))
                });
                cx.update(|cx| {
                    for list in waiting {
                        let _ = list.update(cx, |_, cx| cx.notify());
                    }
                    for window in windows {
                        let _ = window.update(cx, |_, cx| cx.notify());
                    }
                });
            }
        })
        .detach();
    }

    fn new(platform: &'static dyn Platform, wake: worker::Wake) -> Self {
        let queue = Arc::new(Queue::default());
        let thumbs = Arc::new(Queue::default());
        let live = Live::default();
        let (tx, rx) = channel();
        let (n, t) = (worker::ICON_WORKERS, worker::THUMB_WORKERS);
        worker::spawn("icons", n, platform, queue.clone(), live.clone(), tx.clone(), wake.clone());
        worker::spawn("thumbs", t, platform, thumbs.clone(), live.clone(), tx, wake);
        Self {
            queue,
            thumbs,
            rx,
            live,
            next_generation: 1,
            frame: 0,
            slots: HashMap::new(),
            names: HashMap::new(),
            thumbnails: 0,
            item_icons: 0,
            waiting: Vec::new(),
            waiting_windows: Vec::new(),
            missed: false,
            missing: 0,
            evicted: evicted::Evicted::new(),
        }
    }

    /// Takes finished work from the workers; returns the lists waiting for it.
    fn receive(&mut self) -> Vec<WeakEntity<FileList>> {
        self.frame += 1;
        while let Ok(done) = self.rx.try_recv() {
            self.accept(done);
        }
        self.trim();
        std::mem::take(&mut self.waiting)
    }

    /// Stores one result of the workers.
    fn accept(&mut self, done: Done) {
        let slot = match done.out {
            Output::Name(name) => {
                self.names.insert(done.key, name);
                return;
            }
            Output::Skipped => {
                if matches!(self.slots.get(&done.key), Some(Slot::Pending(g)) if *g == done.generation) {
                    self.slots.remove(&done.key);
                }
                return;
            }
            Output::Image(None) => {
                // "No image" is remembered so the file is not asked for with every frame – but not for good: the
                // table would grow with every file shown, and a failure may have been a passing one.
                if self.missing >= MAX_MISSING {
                    self.slots.retain(|_, slot| !matches!(slot, Slot::Missing));
                    self.missing = 0;
                }
                self.missing += 1;
                Slot::Missing
            }
            Output::Image(Some((image, width, height))) => {
                let thumbnail = done.key & 0xF == KIND_THUMB;
                let per_folder = is_per_folder(done.key);
                let cost = width as usize * height as usize * 4;
                if thumbnail {
                    self.thumbnails += cost;
                } else if per_folder {
                    self.item_icons += cost;
                }
                let icon = Icon { image, width, height };
                Slot::Ready { icon, last_used: self.frame, per_folder, thumbnail, cost }
            }
        };
        match self.slots.insert(done.key, slot) {
            Some(Slot::Missing) => self.missing -= 1,
            Some(old) => self.forget(old),
            None => {}
        }
    }

    /// Takes a replaced image out of the budgets.
    fn forget(&mut self, slot: Slot) {
        if let Slot::Ready { icon, per_folder, thumbnail, cost, .. } = slot {
            if thumbnail {
                self.thumbnails -= cost;
            } else if per_folder {
                self.item_icons -= cost;
            }
            self.evicted.push(icon.image, cost);
        }
    }

    /// Evicts the least recently used images of a kind over its budget, down to three quarters of it.
    fn trim(&mut self) {
        if self.thumbnails > MAX_THUMBNAIL_BYTES {
            self.thumbnails -= self.evict(true, self.thumbnails - MAX_THUMBNAIL_BYTES * 3 / 4);
        }
        if self.item_icons > MAX_ITEM_ICON_BYTES {
            self.item_icons -= self.evict(false, self.item_icons - MAX_ITEM_ICON_BYTES * 3 / 4);
        }
    }

    /// A list shows another folder: `old` (its previous generation, 0 for none) is dropped with its waiting
    /// requests; returns the generation for the new folder's requests. What is ready stays.
    pub fn new_folder(&mut self, old: u64) -> u64 {
        let generation = self.next_generation;
        self.next_generation += 1;
        {
            let mut live = self.live.lock().unwrap_or_else(|e| e.into_inner());
            live.remove(&old);
            live.insert(generation);
        }
        if old != 0 {
            self.queue.drop_generation(old);
            self.thumbs.drop_generation(old);
            // Skipped requests are asked for again when their folder is shown again.
            self.slots.retain(|_, slot| !matches!(slot, Slot::Pending(g) if *g == old));
        }
        generation
    }

    /// The list owning generation `generation` went away.
    pub fn release(&mut self, generation: u64) {
        self.live.lock().unwrap_or_else(|e| e.into_inner()).remove(&generation);
        self.queue.drop_generation(generation);
        self.thumbs.drop_generation(generation);
        // Requests dropped from the queues would otherwise stay pending for good, and the files never asked for again.
        self.slots.retain(|_, slot| !matches!(slot, Slot::Pending(g) if *g == generation));
    }

    /// Whether a lookup since the last call found nothing ready (the caller registers with [`Self::wait`]).
    pub fn take_missed(&mut self) -> bool {
        std::mem::take(&mut self.missed)
    }

    pub fn wait(&mut self, list: WeakEntity<FileList>) {
        if !self.waiting.iter().any(|w| w.entity_id() == list.entity_id()) {
            self.waiting.push(list);
        }
    }

    /// A window drew an icon that is not ready yet: it is drawn again when results arrive.
    pub fn wait_window(&mut self, window: WeakEntity<crate::app::Root>) {
        if !self.waiting_windows.iter().any(|w| w.entity_id() == window.entity_id()) {
            self.waiting_windows.push(window);
        }
    }

    /// Frees the sprite atlas space of the images evicted since `window` last did so.
    pub fn drop_evicted(&mut self, window: &mut Window, cx: &App) {
        let id = window.window_handle().window_id();
        let alive = |w: WindowId| cx.windows().iter().any(|h| h.window_id() == w);
        self.evicted.drop_in(id, alive, |image| {
            let _ = window.drop_image(image);
        });
    }

    pub fn type_icon(&mut self, ext: &str, dir: bool, px: u32) -> Option<Icon> {
        let key = hash_key(KIND_TYPE, |h| (ext, dir, px).hash(h));
        self.lookup(key, 0, || Job::Type { ext: ext.to_owned(), dir, px })
    }

    pub fn item_icon(&mut self, folder: &Path, name: &OsStr, px: u32, generation: u64) -> Option<Icon> {
        let key = hash_key(KIND_ITEM, |h| (folder, name, px).hash(h));
        self.lookup(key, generation, || Job::Item { path: folder.join(name), px })
    }

    /// The icon of a custom command's program (valid everywhere, like type icons).
    pub fn program_icon(&mut self, program: &str, px: u32) -> Option<Icon> {
        let key = hash_key(KIND_TYPE, |h| ("program", program, px).hash(h));
        self.lookup(key, 0, || Job::Program { program: program.to_owned(), px })
    }

    /// The thumbnail of a file as it is now: `stamp` is its modification time and size, so a file that was
    /// overwritten gets a new picture (the old one ages out of the cache).
    pub fn thumbnail(
        &mut self,
        folder: &Path,
        name: &OsStr,
        stamp: (i64, u64),
        px: u32,
        generation: u64,
    ) -> Option<Icon> {
        let key = hash_key(KIND_THUMB, |h| (folder, name, stamp, px).hash(h));
        self.lookup(key, generation, || Job::Thumb { path: folder.join(name), px })
    }

    /// The folder icon painted in `color` (folder colors).
    pub fn folder_icon(&mut self, color: Rgb, px: u32) -> Option<Icon> {
        let key = hash_key(KIND_FOLDER, |h| (color, px).hash(h));
        self.lookup(key, 0, || Job::Folder { color, px })
    }

    /// The icon of a place (drive, user folder, This PC, …); valid for the whole session like type icons. `path`
    /// only counts where the platform's icon depends on it ([`PlaceIcon::per_path`]).
    pub fn place_icon(&mut self, place: PlaceIcon, path: &Path, px: u32) -> Option<Icon> {
        let path = if place.per_path() { path } else { Path::new("") };
        let key = hash_key(KIND_PLACE, |h| (place, path, px).hash(h));
        self.lookup(key, 0, || Job::Place { place, path: path.to_path_buf(), px })
    }

    /// The icon of a folder shown by its path if it is ready – without asking for it: the icon of `place` (as
    /// [`Icons::place_icon`]), else the folder icon painted in `color`, else the plain one.
    pub fn ready_path_icon(&self, place: Option<PlaceIcon>, path: &Path, color: Option<Rgb>, px: u32) -> Option<Icon> {
        let key = match (place, color) {
            (Some(place), _) => {
                let path = if place.per_path() { path } else { Path::new("") };
                hash_key(KIND_PLACE, |h| (place, path, px).hash(h))
            }
            (None, Some(color)) => hash_key(KIND_FOLDER, |h| (color, px).hash(h)),
            (None, None) => hash_key(KIND_TYPE, |h| ("", true, px).hash(h)),
        };
        match self.slots.get(&key) {
            Some(Slot::Ready { icon, .. }) => Some(icon.clone()),
            _ => None,
        }
    }

    /// Display name of a file type ("Text Document"); `None` while loading or if the system has none.
    pub fn type_name(&mut self, ext: &str, dir: bool) -> Option<&str> {
        let key = hash_key(KIND_NAME, |h| (ext, dir).hash(h));
        match self.names.entry(key) {
            Entry::Occupied(e) => e.into_mut().as_deref(),
            Entry::Vacant(e) => {
                e.insert(None);
                self.missed = true;
                self.queue.push(Request { key, job: Job::TypeName { ext: ext.to_owned(), dir }, generation: 0 });
                None
            }
        }
    }

    fn lookup(&mut self, key: u64, generation: u64, job: impl FnOnce() -> Job) -> Option<Icon> {
        match self.slots.entry(key) {
            Entry::Occupied(e) => match e.into_mut() {
                Slot::Ready { icon, last_used, .. } => {
                    *last_used = self.frame;
                    Some(icon.clone())
                }
                Slot::Pending(_) => {
                    self.missed = true;
                    None
                }
                Slot::Missing => None,
            },
            Entry::Vacant(e) => {
                e.insert(Slot::Pending(generation));
                self.missed = true;
                let queue = if key & 0xF == KIND_THUMB { &self.thumbs } else { &self.queue };
                queue.push(Request { key, job: job(), generation });
                None
            }
        }
    }

    /// Drops the least recently used thumbnails (or item icons) until `excess` bytes are free; returns the bytes.
    /// Only waiting lists repaint after a batch, so an image shown by an idle list may go – it is asked for again
    /// when that list paints next.
    fn evict(&mut self, thumbnails: bool, excess: usize) -> usize {
        let mut ages: Vec<(u64, u64, usize)> = self
            .slots
            .iter()
            .filter_map(|(k, s)| match s {
                Slot::Ready { thumbnail, per_folder: true, last_used, cost, .. }
                    // Not drawn since the previous batch of results (visible ones are drawn after every batch).
                    if *thumbnail == thumbnails && *last_used + 1 < self.frame =>
                {
                    Some((*last_used, *k, *cost))
                }
                _ => None,
            })
            .collect();
        ages.sort_unstable();
        let mut removed = 0;
        for (_, key, cost) in ages {
            if removed >= excess {
                break;
            }
            if let Some(Slot::Ready { icon, .. }) = self.slots.remove(&key) {
                self.evicted.push(icon.image, cost);
            }
            removed += cost;
        }
        removed
    }
}

// The kind lives in the low 4 bits of the key, so per-folder entries can be told apart without a lookup.
const KIND_TYPE: u64 = 1;
const KIND_ITEM: u64 = 2;
const KIND_THUMB: u64 = 3;
const KIND_FOLDER: u64 = 4;
const KIND_NAME: u64 = 5;
const KIND_PLACE: u64 = 6;

fn is_per_folder(key: u64) -> bool {
    matches!(key & 0xF, KIND_ITEM | KIND_THUMB)
}

fn hash_key(kind: u64, add: impl FnOnce(&mut DefaultHasher)) -> u64 {
    let mut h = DefaultHasher::new();
    add(&mut h);
    (h.finish() & !0xF) | kind
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thumbnail(icons: &mut Icons, n: u64, px: u32) {
        let key = hash_key(KIND_THUMB, |h| n.hash(h));
        let image = filemar_platform::Image { width: px, height: px, rgba: vec![0; (px * px * 4) as usize] };
        let out = Output::Image(worker::render_image(image));
        icons.accept(Done { key, generation: 1, out });
    }

    #[test]
    fn thumbnails_stay_within_their_byte_budget() {
        let mut icons = Icons::new(filemar_platform::current(), Arc::new(|| {}));
        // 200 thumbnails of 256 px are 50 MB of pixels, shown one batch after another.
        for n in 0..200 {
            icons.frame += 1;
            thumbnail(&mut icons, n, 256);
            icons.trim();
        }
        assert!(icons.thumbnails <= MAX_THUMBNAIL_BYTES, "{} bytes kept", icons.thumbnails);
        let kept: usize = icons.slots.values().map(|s| if let Slot::Ready { cost, .. } = s { *cost } else { 0 }).sum();
        assert_eq!(kept, icons.thumbnails);
        // The newest ones stay.
        assert!(matches!(icons.slots.get(&hash_key(KIND_THUMB, |h| 199u64.hash(h))), Some(Slot::Ready { .. })));
    }

    #[test]
    fn a_replaced_thumbnail_leaves_the_budget() {
        let mut icons = Icons::new(filemar_platform::current(), Arc::new(|| {}));
        thumbnail(&mut icons, 1, 64);
        thumbnail(&mut icons, 1, 64);
        assert_eq!(icons.thumbnails, 64 * 64 * 4);
        assert_eq!(icons.evicted.len(), 1);
    }

    #[test]
    fn released_requests_are_asked_for_again() {
        let mut icons = Icons::new(filemar_platform::current(), Arc::new(|| {}));
        let generation = icons.new_folder(0);
        let (folder, name) = (Path::new("/nowhere"), OsStr::new("a.png"));
        assert!(icons.thumbnail(folder, name, (0, 0), 64, generation).is_none());
        icons.release(generation);
        icons.take_missed();
        assert!(icons.thumbnail(folder, name, (0, 0), 64, 0).is_none());
        assert!(icons.take_missed(), "requested again, not left pending");
        assert!(matches!(icons.slots.values().next(), Some(Slot::Pending(0))));
    }
}
