//! The images of the cache by key: requested, missing or ready, with their pixel budgets. The least recently used item
//! icons and thumbnails go beyond [`MAX_THUMBNAIL_BYTES`] and [`MAX_ITEM_ICON_BYTES`] of pixels (images drawn in
//! the last batch always stay, so what a list shows is never dropped, however far it goes beyond the budget);
//! evicted images are dropped from the windows' sprite atlases as they paint.

use super::evicted::Evicted;
use super::key::{CacheKey, SizedImage};
use super::worker::{Output, Scope};
use filemar_view::icon::{Arrival, Asked};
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
    /// Requested for this scope at this time.
    Pending(Scope, SizedImage, Asked),
    /// The answer that there is none, and when it came.
    Missing(Arrival),
    /// `cost`: bytes of pixels.
    Ready {
        icon: Icon,
        last_used: u64,
        per_folder: bool,
        thumbnail: bool,
        cost: usize,
        /// What it is an image of (`None`: its request was dropped before it came).
        of: Option<SizedImage>,
    },
}

/// What a lookup found.
pub(super) enum Found {
    Ready(Icon),
    /// Requested earlier, not there yet.
    Waiting(Asked, OtherSize),
    /// The system has no image for it.
    Missing(Arrival),
    /// Not known: it is marked as requested now, the caller asks the workers.
    Asked(Asked, OtherSize),
}

/// What is known of an image that is being made from the same at another size.
pub(super) enum OtherSize {
    /// It is shown until then.
    Shown(Icon),
    /// There was none at another size, so there will hardly be one at this.
    Refused(Arrival),
    Unknown,
}

impl OtherSize {
    pub(super) fn into_icon(self) -> Option<Icon> {
        match self {
            OtherSize::Shown(icon) => Some(icon),
            OtherSize::Refused(_) | OtherSize::Unknown => None,
        }
    }

    /// When it came into the cache.
    fn arrived(&self) -> Option<Arrival> {
        match self {
            OtherSize::Shown(icon) => Some(icon.arrived),
            OtherSize::Refused(answered) => Some(*answered),
            OtherSize::Unknown => None,
        }
    }
}

pub(super) struct Images {
    slots: HashMap<CacheKey, Slot>,
    /// The ready images of each subject: while another size of it is made, one stands in, so icons keep showing when
    /// the user zooms.
    sizes: HashMap<CacheKey, Vec<SizedImage>>,
    /// The subjects the system had no image of at some size, and when it said so.
    refused: HashMap<CacheKey, Arrival>,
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
            sizes: HashMap::new(),
            refused: HashMap::new(),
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
        let (of, asked) = match self.slots.get(&key) {
            Some(Slot::Pending(_, of, asked)) => (Some(*of), Some(*asked)),
            Some(Slot::Ready { .. } | Slot::Missing(_)) | None => (None, None),
        };
        let arrived = match asked.filter(|_| key.is_thumbnail()) {
            Some(asked) => arrived.of_thumbnail(asked),
            None => arrived,
        };
        // What takes the place of the same at another size is there at once, not faded in.
        let arrived = of.and_then(|of| self.other_size(of).1.arrived()).unwrap_or(arrived);
        let slot = match out {
            Output::Name(_) => return,
            Output::Skipped => {
                if matches!(self.slots.get(&key), Some(Slot::Pending(s, ..)) if *s == scope) {
                    self.slots.remove(&key);
                }
                return;
            }
            Output::Image(None) => {
                // "No image" is remembered so the file is not asked for with every frame – but not for good: the
                // table would grow with every file shown, and a failure may have been a passing one.
                if self.missing >= MAX_MISSING {
                    self.slots.retain(|_, slot| !matches!(slot, Slot::Missing(_)));
                    self.refused.clear();
                    self.missing = 0;
                }
                self.missing += 1;
                if let Some(of) = of {
                    self.refused.insert(of.subject, arrived);
                }
                Slot::Missing(arrived)
            }
            Output::Image(Some(made)) => {
                if let Some(of) = of {
                    self.refused.remove(&of.subject);
                    self.sizes.entry(of.subject).or_default().push(of);
                }
                let icon = Icon { image: made.image, width: made.width, height: made.height, arrived };
                let thumbnail = key.is_thumbnail();
                let per_folder = key.is_per_folder();
                let cost = icon.width as usize * icon.height as usize * 4;
                if thumbnail {
                    self.thumbnails += cost;
                } else if per_folder {
                    self.item_icons += cost;
                }
                Slot::Ready { icon, last_used: self.frame, per_folder, thumbnail, cost, of }
            }
        };
        match self.slots.insert(key, slot) {
            Some(Slot::Missing(_)) => self.missing -= 1,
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
        self.slots.retain(|_, slot| !matches!(slot, Slot::Pending(s, ..) if *s == scope));
    }

    /// The image `of`, marked as used now; an unknown one is marked as requested for `scope` at `now`.
    pub(super) fn lookup(&mut self, of: SizedImage, scope: Scope, now: Asked) -> Found {
        match self.slots.get(&of.key()) {
            Some(Slot::Ready { icon, .. }) => {
                let icon = icon.clone();
                self.mark_used(of);
                Found::Ready(icon)
            }
            Some(&Slot::Missing(answered)) => Found::Missing(answered),
            Some(&Slot::Pending(_, _, asked)) => Found::Waiting(asked, self.show_other_size(of)),
            None => {
                self.slots.insert(of.key(), Slot::Pending(scope, of, now));
                Found::Asked(now, self.show_other_size(of))
            }
        }
    }

    fn mark_used(&mut self, of: SizedImage) {
        if let Some(Slot::Ready { last_used, .. }) = self.slots.get_mut(&of.key()) {
            *last_used = self.frame;
            self.used = true;
        }
    }

    /// The best other size of what `of` shows, marked as used now.
    fn show_other_size(&mut self, of: SizedImage) -> OtherSize {
        let (other, known) = self.other_size(of);
        if let Some(other) = other {
            self.mark_used(other);
        }
        known
    }

    /// What is known of `of` from other sizes, and the image that is from.
    fn other_size(&self, of: SizedImage) -> (Option<SizedImage>, OtherSize) {
        match (self.scaled_to(of), self.refused.get(&of.subject)) {
            (Some((other, icon)), _) => (Some(other), OtherSize::Shown(icon)),
            (None, Some(&answered)) => (None, OtherSize::Refused(answered)),
            (None, None) => (None, OtherSize::Unknown),
        }
    }

    /// The best other size of what `of` shows, scaled to its size.
    fn scaled_to(&self, of: SizedImage) -> Option<(SizedImage, Icon)> {
        let other = of.nearest(self.sizes.get(&of.subject)?)?;
        let scale = other.scale_to(of)?;
        let icon = self.ready(other)?;
        // A picture smaller than its size is shown as small as it is at every size.
        let scale = if other.is_filled_by(icon.width.max(icon.height)) { scale } else { scale.min(1.0) };
        let scaled = |side: u32| ((side as f32 * scale).round() as u32).max(1);
        Some((other, Icon { width: scaled(icon.width), height: scaled(icon.height), ..icon }))
    }

    /// The image `of` if it is ready, without marking or asking anything.
    pub(super) fn ready(&self, of: SizedImage) -> Option<Icon> {
        match self.slots.get(&of.key()) {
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
            if let Some(Slot::Ready { icon, of, .. }) = self.slots.remove(&key) {
                if let Some(of) = of
                    && let Entry::Occupied(mut sizes) = self.sizes.entry(of.subject)
                {
                    sizes.get_mut().retain(|&size| size != of);
                    if sizes.get().is_empty() {
                        sizes.remove();
                    }
                }
                self.evicted.push(icon.image, cost);
            }
            removed += cost;
        }
        removed
    }
}
