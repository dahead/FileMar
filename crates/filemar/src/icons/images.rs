//! The images of the cache by key: requested, missing or ready, with their pixel budgets. The least recently used item
//! icons and thumbnails go beyond [`MAX_THUMBNAIL_BYTES`] and [`MAX_ITEM_ICON_BYTES`] of pixels (images drawn in
//! the last batch always stay, so what a list shows is never dropped, however far it goes beyond the budget);
//! evicted images are dropped from the windows' sprite atlases as they paint.

use super::evicted::Evicted;
use super::key::CacheKey;
use super::worker::{Output, Scope};
use filemar_view::icon::Arrival;
use gpui::{App, Window, WindowId};
use std::collections::HashMap;
use std::collections::hash_map::Entry;

/// Bytes of thumbnail pixels kept (each image is held once more in the window's sprite atlas): 128 thumbnails of
/// 256 px, about 900 of 96 px. The least recently shown go first.
const MAX_THUMBNAIL_BYTES: usize = 32 << 20;
/// The same for item icons (per file: programs and shortcuts on Windows): 2,000 of 32 px.
const MAX_ITEM_ICON_BYTES: usize = 8 << 20;
/// "No image" answers remembered; one more forgets them all, and the files shown are asked for again.
const MAX_MISSING: usize = 4000;

pub(crate) use filemar_view::icon::Icon;

enum Slot {
    /// Requested for this scope.
    Pending(Scope),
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

/// What a lookup found.
pub(super) enum Found {
    Ready(Icon),
    /// Requested earlier, not there yet.
    Waiting,
    /// The system has no image for it.
    Missing,
    /// Not known: it is marked as requested now, the caller asks the workers.
    Asked,
}

pub(super) struct Images {
    slots: HashMap<CacheKey, Slot>,
    /// "Last used" of the images for eviction: bumped by a batch of results, but only once between two paints
    /// (several batches may arrive before the lists paint again, and what they show must not age meanwhile).
    frame: u64,
    /// An image was looked up since the last bump of `frame`: a list has painted.
    used: bool,
    /// Bytes of the ready thumbnails.
    thumbnails: usize,
    /// Bytes of the ready item icons (per file, e.g. programs and shortcuts on Windows).
    item_icons: usize,
    /// Entries that say "no image" ([`MAX_MISSING`]).
    missing: usize,
    /// Evicted images still in the windows' sprite atlases (each window drops them when its lists paint).
    evicted: Evicted<WindowId>,
}

impl Images {
    pub(super) fn new() -> Self {
        Images {
            slots: HashMap::new(),
            frame: 0,
            used: false,
            thumbnails: 0,
            item_icons: 0,
            missing: 0,
            evicted: Evicted::new(),
        }
    }

    /// A batch of results begins.
    pub(super) fn begin_batch(&mut self) {
        if std::mem::take(&mut self.used) {
            self.frame += 1;
        }
    }

    /// Stores one image result of the workers for `key`, requested for `scope`, which the cache got at `arrived`.
    pub(super) fn accept(&mut self, key: CacheKey, scope: Scope, out: Output, arrived: Arrival) {
        let slot = match out {
            Output::Name(_) => return,
            Output::Skipped => {
                if matches!(self.slots.get(&key), Some(Slot::Pending(s)) if *s == scope) {
                    self.slots.remove(&key);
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
            Output::Image(Some(made)) => {
                let icon = Icon { image: made.image, width: made.width, height: made.height, arrived };
                let thumbnail = key.is_thumbnail();
                let per_folder = key.is_per_folder();
                let cost = icon.width as usize * icon.height as usize * 4;
                if thumbnail {
                    self.thumbnails += cost;
                } else if per_folder {
                    self.item_icons += cost;
                }
                Slot::Ready { icon, last_used: self.frame, per_folder, thumbnail, cost }
            }
        };
        match self.slots.insert(key, slot) {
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
    pub(super) fn trim(&mut self) {
        if self.thumbnails > MAX_THUMBNAIL_BYTES {
            self.thumbnails -= self.evict(true, self.thumbnails - MAX_THUMBNAIL_BYTES * 3 / 4);
        }
        if self.item_icons > MAX_ITEM_ICON_BYTES {
            self.item_icons -= self.evict(false, self.item_icons - MAX_ITEM_ICON_BYTES * 3 / 4);
        }
    }

    /// Forgets the requests of `scope` (dropped from the queues), so they are asked for again when their folder is
    /// shown again.
    pub(super) fn drop_pending(&mut self, scope: Scope) {
        self.slots.retain(|_, slot| !matches!(slot, Slot::Pending(s) if *s == scope));
    }

    /// The image of `key`, marked as used now; an unknown key is marked as requested for `scope`.
    pub(super) fn lookup(&mut self, key: CacheKey, scope: Scope) -> Found {
        match self.slots.entry(key) {
            Entry::Occupied(e) => match e.into_mut() {
                Slot::Ready { icon, last_used, .. } => {
                    *last_used = self.frame;
                    self.used = true;
                    Found::Ready(icon.clone())
                }
                Slot::Pending(_) => Found::Waiting,
                Slot::Missing => Found::Missing,
            },
            Entry::Vacant(e) => {
                e.insert(Slot::Pending(scope));
                Found::Asked
            }
        }
    }

    /// The image of `key` if it is ready, without marking or asking anything.
    pub(super) fn ready(&self, key: CacheKey) -> Option<Icon> {
        match self.slots.get(&key) {
            Some(Slot::Ready { icon, .. }) => Some(icon.clone()),
            _ => None,
        }
    }

    /// Frees the sprite atlas space of the images evicted since `window` last did so.
    pub(super) fn drop_evicted(&mut self, window: &mut Window, cx: &App) {
        let id = window.window_handle().window_id();
        let alive = |w: WindowId| cx.windows().iter().any(|h| h.window_id() == w);
        self.evicted.drop_in(id, alive, |image| {
            let _ = window.drop_image(image);
        });
    }

    /// Drops the least recently used thumbnails (or item icons) until `excess` bytes are free; returns the bytes.
    /// Only waiting lists repaint after a batch, so an image shown by an idle list may go – it is asked for again
    /// when that list paints next.
    fn evict(&mut self, thumbnails: bool, excess: usize) -> usize {
        let mut ages: Vec<(u64, CacheKey, usize)> = self
            .slots
            .iter()
            .filter_map(|(k, s)| match s {
                Slot::Ready { thumbnail, per_folder: true, last_used, cost, .. }
                    // Not drawn by the last two paints between batches (visible ones are drawn by every paint).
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
