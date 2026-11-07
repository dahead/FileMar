//! Icon, thumbnail and type name cache of the UI. Lookups never block: a missing entry is requested from the
//! worker threads ([`worker`]) and shows up a few frames later. Keys are 64-bit hashes, so a lookup for a visible
//! row allocates nothing.
//!
//! Type icons and type names stay for the whole session. Item icons and thumbnails are keyed by folder and name: they
//! stay when another folder or tab is shown, so switching back shows them at once; only the waiting requests of the
//! old folder are dropped ([`Icons::new_folder`]). The least recently used ones go beyond [`MAX_THUMBNAILS`] and
//! [`MAX_ITEM_ICONS`] textures.

mod worker;

use egui::{ColorImage, TextureHandle, TextureId, TextureOptions, Vec2};
use filemar_core::folder_colors::Rgb;
use filemar_platform::Platform;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::ffi::OsStr;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};
use worker::{Done, Job, Output, Queue, Request};

/// Thumbnail textures kept at most, counted in units of up to 256 × 256 pixels (a 512 px thumbnail counts four);
/// the least recently shown go first.
const MAX_THUMBNAILS: usize = 400;
/// Pixels of one unit of [`MAX_THUMBNAILS`].
const THUMBNAIL_UNIT: usize = 256 * 256;
const MAX_ITEM_ICONS: usize = 2000;

enum Slot {
    Pending,
    Missing,
    /// `cost`: units of the thumbnail budget (1 for icons).
    Ready {
        texture: TextureHandle,
        last_used: u64,
        per_folder: bool,
        thumbnail: bool,
        cost: usize,
    },
}

#[derive(Clone, Copy)]
pub struct Icon {
    pub id: TextureId,
    /// Size in pixels.
    pub size: Vec2,
}

pub struct Icons {
    ctx: egui::Context,
    queue: Arc<Queue>,
    /// Thumbnails wait in a queue of their own (slow, see [`worker`]).
    thumbs: Arc<Queue>,
    rx: Receiver<Done>,
    current: Arc<AtomicU64>,
    generation: u64,
    frame: u64,
    slots: HashMap<u64, Slot>,
    names: HashMap<u64, Option<String>>,
    thumbnails: usize,
    /// Ready item icons (per file, e.g. programs and shortcuts on Windows).
    item_icons: usize,
}

impl Icons {
    pub fn new(ctx: egui::Context, platform: &'static dyn Platform) -> Self {
        let queue = Arc::new(Queue::default());
        let thumbs = Arc::new(Queue::default());
        let current = Arc::new(AtomicU64::new(1));
        let (tx, rx) = channel();
        let (n, t) = (worker::ICON_WORKERS, worker::THUMB_WORKERS);
        worker::spawn("icons", n, platform, queue.clone(), current.clone(), tx.clone(), ctx.clone());
        worker::spawn("thumbs", t, platform, thumbs.clone(), current.clone(), tx, ctx.clone());
        Self {
            ctx,
            queue,
            thumbs,
            rx,
            current,
            generation: 1,
            frame: 0,
            slots: HashMap::new(),
            names: HashMap::new(),
            thumbnails: 0,
            item_icons: 0,
        }
    }

    /// Takes finished work from the workers. Call once per frame before drawing.
    pub fn begin_frame(&mut self) {
        self.frame += 1;
        while let Ok(done) = self.rx.try_recv() {
            if done.generation != 0 && done.generation != self.generation {
                continue;
            }
            match done.out {
                Output::Name(name) => {
                    self.names.insert(done.key, name);
                }
                Output::Skipped => {
                    self.slots.remove(&done.key);
                }
                Output::Image(None) => {
                    self.slots.insert(done.key, Slot::Missing);
                }
                Output::Image(Some(image)) => {
                    let (w, h) = (image.width as usize, image.height as usize);
                    let color = ColorImage::from_rgba_unmultiplied([w, h], &image.rgba);
                    let texture = self.ctx.load_texture("icon", color, TextureOptions::LINEAR);
                    let thumbnail = done.key & 0xF == KIND_THUMB;
                    let per_folder = done.generation != 0;
                    let cost = if thumbnail { (w * h).div_ceil(THUMBNAIL_UNIT).max(1) } else { 1 };
                    if thumbnail {
                        self.thumbnails += cost;
                    }
                    self.item_icons += (per_folder && !thumbnail) as usize;
                    let slot = Slot::Ready { texture, last_used: self.frame, per_folder, thumbnail, cost };
                    self.slots.insert(done.key, slot);
                }
            }
        }
        if self.thumbnails > MAX_THUMBNAILS {
            self.thumbnails =
                self.thumbnails.saturating_sub(self.evict(true, self.thumbnails - MAX_THUMBNAILS * 3 / 4));
        }
        if self.item_icons > MAX_ITEM_ICONS {
            self.item_icons -= self.evict(false, self.item_icons - MAX_ITEM_ICONS * 3 / 4);
        }
    }

    /// Another folder (or tab) is shown: the waiting requests of the old one are skipped; what is ready stays.
    pub fn new_folder(&mut self) {
        self.generation += 1;
        self.current.store(self.generation, Ordering::Relaxed);
        self.queue.retain_generation(self.generation);
        self.thumbs.retain_generation(self.generation);
        // Skipped requests are asked for again when their folder is shown again.
        self.slots.retain(|key, slot| !matches!(slot, Slot::Pending) || !is_per_folder(*key));
    }

    pub fn type_icon(&mut self, ext: &str, dir: bool, px: u32) -> Option<Icon> {
        let key = hash_key(KIND_TYPE, |h| (ext, dir, px).hash(h));
        self.lookup(key, 0, || Job::Type { ext: ext.to_owned(), dir, px })
    }

    pub fn item_icon(&mut self, folder: &Path, name: &OsStr, px: u32) -> Option<Icon> {
        let key = hash_key(KIND_ITEM, |h| (folder, name, px).hash(h));
        self.lookup(key, self.generation, || Job::Item { path: folder.join(name), px })
    }

    pub fn thumbnail(&mut self, folder: &Path, name: &OsStr, px: u32) -> Option<Icon> {
        let key = hash_key(KIND_THUMB, |h| (folder, name, px).hash(h));
        self.lookup(key, self.generation, || Job::Thumb { path: folder.join(name), px })
    }

    /// The folder icon painted in `color` (folder colors).
    pub fn folder_icon(&mut self, color: Rgb, px: u32) -> Option<Icon> {
        let key = hash_key(KIND_FOLDER, |h| (color, px).hash(h));
        self.lookup(key, 0, || Job::Folder { color, px })
    }

    /// Display name of a file type ("Text Document"); `None` while loading or if the system has none.
    pub fn type_name(&mut self, ext: &str, dir: bool) -> Option<&str> {
        let key = hash_key(KIND_NAME, |h| (ext, dir).hash(h));
        match self.names.entry(key) {
            Entry::Occupied(e) => e.into_mut().as_deref(),
            Entry::Vacant(e) => {
                e.insert(None);
                self.queue.push(Request { key, job: Job::TypeName { ext: ext.to_owned(), dir }, generation: 0 });
                None
            }
        }
    }

    fn lookup(&mut self, key: u64, generation: u64, job: impl FnOnce() -> Job) -> Option<Icon> {
        match self.slots.entry(key) {
            Entry::Occupied(e) => match e.into_mut() {
                Slot::Ready { texture, last_used, .. } => {
                    *last_used = self.frame;
                    Some(Icon { id: texture.id(), size: texture.size_vec2() })
                }
                Slot::Pending | Slot::Missing => None,
            },
            Entry::Vacant(e) => {
                e.insert(Slot::Pending);
                let queue = if key & 0xF == KIND_THUMB { &self.thumbs } else { &self.queue };
                queue.push(Request { key, job: job(), generation });
                None
            }
        }
    }

    /// Drops up to `excess` per-folder textures (thumbnails or item icons) not drawn this frame, least recently used
    /// first; returns how many went.
    /// Drops the least recently used thumbnails (or item icons) until `excess` units are free; returns the units.
    fn evict(&mut self, thumbnails: bool, excess: usize) -> usize {
        let mut ages: Vec<(u64, u64, usize)> = self
            .slots
            .iter()
            .filter_map(|(k, s)| match s {
                Slot::Ready { thumbnail, per_folder: true, last_used, cost, .. }
                    if *thumbnail == thumbnails && *last_used < self.frame =>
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
            self.slots.remove(&key);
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

fn is_per_folder(key: u64) -> bool {
    matches!(key & 0xF, KIND_ITEM | KIND_THUMB)
}

fn hash_key(kind: u64, add: impl FnOnce(&mut DefaultHasher)) -> u64 {
    let mut h = DefaultHasher::new();
    add(&mut h);
    (h.finish() & !0xF) | kind
}
