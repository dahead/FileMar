//! The pictures' sizes in pixels ([`Sizes`]), read from the files' headers by one worker at a time, a batch of them
//! each ([`SizeMsg`] is its answer). A picture is known by its name and what the file was like ([`PictureKey`]), so
//! its size outlives a refresh of the folder, and a file that changed is read again.

use crate::model::is_picture;
use filemar_fs::listing::ItemIx;
use filemar_fs::path::LocalPath;
use filemar_fs::usage::{Dimensions, MediaFormat, read_media};
use filemar_view::view_cx::ViewMut;
use filemar_view::view_host::ThumbStamp;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The pictures one batch reads at most: the next one begins with what is in view then.
pub(crate) const BATCH: usize = 512;

/// What a picture is known by. Two files of one name (search hits in several folders) that were also written at the
/// same time and are equally large are taken for copies of one picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PictureKey {
    name: u64,
    stamp: ThumbStamp,
}

impl PictureKey {
    /// The picture item `item` is: a file whose content is here; `None` for any other item.
    pub(crate) fn of(vcx: &ViewMut<'_>, item: ItemIx) -> Option<PictureKey> {
        let listing = vcx.core.listing();
        let stamp = ThumbStamp::for_thumbnail(listing.item(item))?;
        is_picture(&listing.file_type(item)).then(|| PictureKey { name: vcx.core.content().name_key(item), stamp })
    }
}

/// What is known of a picture's size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PictureSize {
    /// It was not read yet.
    Unread,
    /// The file does not say it, or in a format filemar cannot read it from.
    Unknown,
    Known(Dimensions),
}

/// A picture for the worker.
struct Wanted {
    key: PictureKey,
    path: LocalPath,
    format: MediaFormat,
}

/// A worker's answer: the sizes of its batch, as far as it came.
pub(crate) struct SizeMsg(Vec<(PictureKey, Option<Dimensions>)>);

#[derive(Default)]
pub(crate) struct Sizes {
    read: HashMap<PictureKey, Option<Dimensions>>,
    /// Bumped whenever sizes arrive or go.
    version: u64,
    /// The running batch: set to end it early.
    running: Option<Arc<AtomicBool>>,
}

impl Sizes {
    pub(crate) fn of(&self, key: PictureKey) -> PictureSize {
        match self.read.get(&key) {
            None => PictureSize::Unread,
            Some(None) => PictureSize::Unknown,
            Some(&Some(size)) => PictureSize::Known(size),
        }
    }

    /// Bumped whenever a size read before may be another one now.
    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    /// Whether a worker is reading.
    pub(crate) fn is_reading(&self) -> bool {
        self.running.is_some()
    }

    /// Has a worker read the sizes of the first [`BATCH`] of `items` that are pictures of unread size, unless one is
    /// reading: the paint after its answer asks again.
    pub(crate) fn read(&mut self, vcx: &ViewMut<'_>, items: impl Iterator<Item = ItemIx>) {
        if self.is_reading() {
            return;
        }
        let mut batch = Vec::new();
        for item in items {
            let Some(key) = PictureKey::of(vcx, item).filter(|key| self.of(*key) == PictureSize::Unread) else {
                continue;
            };
            let format = vcx.core.listing().ext(item).and_then(MediaFormat::of);
            match (format, vcx.local_item(item)) {
                (Some(format), Some(local)) => batch.push(Wanted { key, path: local.path(), format }),
                // Nothing to read it from: known to be unknown, so it is not asked for with every paint.
                (_, None) | (None, _) => {
                    self.read.insert(key, None);
                    self.version += 1;
                }
            }
            if batch.len() >= BATCH {
                break;
            }
        }
        if batch.is_empty() {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let (stopped, send) = (stop.clone(), vcx.core.view_sender(crate::ID));
        let keys: Vec<PictureKey> = batch.iter().map(|wanted| wanted.key).collect();
        let started = filemar_ui_base::worker::detach("picture-sizes", move || {
            let going = batch.into_iter().take_while(|_| !stopped.load(Ordering::Relaxed));
            send.send(SizeMsg(going.map(|w| (w.key, read_media(w.path.as_path(), w.format).dimensions)).collect()));
        });
        if started {
            self.running = Some(stop);
        } else {
            // No thread: the pictures go without a size instead of being asked for with every paint.
            self.read.extend(keys.into_iter().map(|key| (key, None)));
            self.version += 1;
        }
    }

    /// Takes a worker's answer; the list repaints.
    pub(crate) fn take(&mut self, vcx: &mut ViewMut<'_>, SizeMsg(sizes): SizeMsg) {
        self.running = None;
        self.read.extend(sizes);
        self.version += 1;
        vcx.notify();
    }

    /// The shown folder or the view is left: the sizes are forgotten and the running batch ends early.
    pub(crate) fn forget(&mut self) {
        self.read = HashMap::new();
        self.version += 1;
        if let Some(stop) = &self.running {
            stop.store(true, Ordering::Relaxed);
        }
    }
}
