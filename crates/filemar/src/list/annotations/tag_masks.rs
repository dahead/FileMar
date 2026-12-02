//! The tags of the shown items as the list keeps them (core `tags`): only tagged items (few in any folder), each with
//! its stored value and a mask of its tags by tag list position, kept for one index stamp; the tag list's colors and
//! names as of one settings version; the worker that reads the tags, never on the UI thread.

use crate::list::receive::Async;
use filemar_core::tags::{self, TagDef, TagMask};
use filemar_fs::listing::{ItemIx, ItemVec, Listing};
use filemar_view::core::{Content, IndexStamp};
use gpui::Rgba;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

/// Results go to the UI after this many items, or at least this often.
const BATCH_ITEMS: usize = 2048;
const BATCH_TIME: Duration = Duration::from_millis(80);

/// Work for the tag worker.
pub(super) enum TagJob {
    /// Every item of the folder, in `order` (sorted: the top rows first). The worker drops it once `id` is not the
    /// newest full read any more.
    All { key: IndexStamp, id: u64, listing: Arc<Listing>, folder: PathBuf, order: Vec<ItemIx> },
    /// These items (watcher changes, tagging).
    Items { key: IndexStamp, items: Vec<(ItemIx, PathBuf)> },
}

/// A batch of read tags.
pub(in crate::list) struct TagRead {
    key: IndexStamp,
    /// Tagged items (item, stored value).
    found: Vec<(ItemIx, String)>,
    /// Items read without tags.
    untagged: Vec<ItemIx>,
    /// The full read with this id is complete.
    done: Option<u64>,
}

impl TagRead {
    fn new(key: IndexStamp) -> Self {
        TagRead { key, found: Vec::new(), untagged: Vec::new(), done: None }
    }

    /// The items this batch was read for.
    pub(super) fn key(&self) -> IndexStamp {
        self.key
    }
}

struct Tagged {
    mask: TagMask,
    value: Box<str>,
}

/// What taking a batch of read tags changed.
pub(super) struct Taken {
    /// The masks changed.
    pub(super) changed: bool,
    /// Tags were found that the tag list lacked: they are in `list` now.
    pub(super) missing: bool,
    /// The newest full read is complete.
    pub(super) done: bool,
    /// The batch is not the last one of an outdated full read.
    pub(super) fresh: bool,
}

/// The tags of one list's items.
#[derive(Default)]
pub(in crate::list) struct TagMasks {
    key: IndexStamp,
    values: HashMap<ItemIx, Tagged>,
    /// Settings version the masks and colors follow.
    settings_version: Option<u64>,
    /// Color and name of each tag list position.
    colors: Vec<Rgba>,
    names: Vec<String>,
    worker: Option<Sender<TagJob>>,
    /// Id of the newest full read.
    current: Arc<AtomicU64>,
}

impl TagMasks {
    /// The tags of `item` as bits by tag list position (0: none or not read yet); none while the tags were read
    /// for other items than `stamp` names (another folder, search results).
    pub(in crate::list) fn mask_of(&self, item: ItemIx, stamp: IndexStamp) -> TagMask {
        if self.values.is_empty() || self.key != stamp { 0 } else { self.values.get(&item).map_or(0, |t| t.mask) }
    }

    /// Masks of `items` read for `key`.
    #[cfg(test)]
    pub(in crate::list) fn for_test(key: IndexStamp, items: &[(ItemIx, TagMask)]) -> Self {
        let values = items.iter().map(|&(i, mask)| (i, Tagged { mask, value: "".into() })).collect();
        TagMasks { key, values, ..TagMasks::default() }
    }

    /// Colors of the tag list positions.
    pub(in crate::list) fn colors(&self) -> &[Rgba] {
        &self.colors
    }

    /// The list position of the tag `name`.
    pub(in crate::list) fn position(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }

    /// Name of the tag at list position `pos`.
    pub(in crate::list) fn name(&self, pos: usize) -> &str {
        self.names.get(pos).map_or("", String::as_str)
    }

    /// Writes the names of the tags in `mask`, in tag list order, into `buf` ("Red, Work").
    pub(in crate::list) fn names_into(&self, buf: &mut String, mask: TagMask) {
        buf.clear();
        let mut rest = mask;
        while rest != 0 {
            let pos = rest.trailing_zeros() as usize;
            rest &= rest - 1;
            if !buf.is_empty() {
                buf.push_str(", ");
            }
            buf.push_str(self.name(pos));
        }
    }

    /// The tags kept belong to other items than the content's: they go.
    pub(super) fn reset_if_stale(&mut self, content: &Content) {
        if !content.accepts(self.key) {
            self.key = content.index_stamp();
            self.values.clear();
        }
    }

    /// A job reading every item of the content in `order`, the newest full read from now on.
    pub(super) fn full_read(&self, content: &Content, folder: PathBuf, order: Vec<ItemIx>) -> TagJob {
        let id = self.current.fetch_add(1, Ordering::Relaxed) + 1;
        TagJob::All { key: content.index_stamp(), id, listing: content.shared(), folder, order }
    }

    /// Hands `job` to the worker, starting it (again, when it ended) with the sender `send` makes for its answers.
    pub(super) fn send<S: Fn(Async) + Send + 'static>(&mut self, mut job: TagJob, send: impl FnOnce() -> S) {
        if let Some(worker) = &self.worker {
            match worker.send(job) {
                Ok(()) => return,
                Err(e) => job = e.0,
            }
        }
        self.worker = start_worker(send(), self.current.clone());
        if let Some(worker) = &self.worker {
            let _ = worker.send(job);
        }
    }

    /// Takes a batch read for the content's items (the caller checked its key); tags found that the tag `list`
    /// lacks are added to it.
    pub(super) fn take(&mut self, read: TagRead, content: &Content, list: &mut Vec<TagDef>) -> Taken {
        self.reset_if_stale(content);
        let changed = !read.found.is_empty() || (!self.values.is_empty() && !read.untagged.is_empty());
        if !self.values.is_empty() {
            for i in &read.untagged {
                self.values.remove(i);
            }
        }
        let mut missing = false;
        for (_, value) in &read.found {
            missing |= tags::add_missing(list, value);
        }
        for (i, value) in read.found {
            if !content.listing().contains(i) {
                continue;
            }
            let mask = tags::mask(list, &value);
            self.values.insert(i, Tagged { mask, value: value.into() });
        }
        let done = read.done.is_some_and(|id| id == self.current.load(Ordering::Relaxed));
        Taken { changed, missing, done, fresh: done || read.done.is_none() }
    }

    /// The tagged items by name with their stored values (for the tag index).
    pub(super) fn tagged(&self, listing: &Listing) -> Vec<(String, String)> {
        self.values.iter().map(|(&i, t)| (listing.name(i).to_owned(), t.value.to_string())).collect()
    }

    /// Follows the tag `list` of settings version `version` (names, colors, order); returns whether the colors,
    /// names or masks changed, `None` when the version was followed already.
    pub(super) fn sync_list(&mut self, version: u64, list: &[TagDef], color: impl Fn(&TagDef) -> Rgba) -> Option<bool> {
        if self.settings_version == Some(version) {
            return None;
        }
        self.settings_version = Some(version);
        let colors: Vec<Rgba> = list.iter().take(tags::MAX_SHOWN).map(color).collect();
        let names = list.iter().take(tags::MAX_SHOWN).map(|t| &t.name);
        let mut changed = colors != self.colors || !names.clone().eq(self.names.iter());
        self.colors = colors;
        self.names = names.cloned().collect();
        for t in self.values.values_mut() {
            let mask = tags::mask(list, &t.value);
            changed |= mask != t.mask;
            t.mask = mask;
        }
        Some(changed)
    }

    /// Per item index of the content: the tag masks; empty when no item has tags.
    pub(super) fn masks(&self, content: &Content) -> ItemVec<u64> {
        if self.values.is_empty() || !content.accepts(self.key) {
            return ItemVec::new();
        }
        let mut masks = ItemVec::filled(content.listing().len(), 0);
        for (&i, t) in &self.values {
            if let Some(m) = masks.get_mut(i) {
                *m = t.mask;
            }
        }
        masks
    }
}

fn start_worker(send: impl Fn(Async) + Send + 'static, current: Arc<AtomicU64>) -> Option<Sender<TagJob>> {
    let (tx, rx) = channel::<TagJob>();
    let store = filemar_platform::current().tags();
    filemar_ui_base::worker::service("tags", move || {
        for job in rx {
            match job {
                TagJob::All { key, id, listing, folder, order } => {
                    let mut path = folder;
                    let mut read = TagRead::new(key);
                    let mut since = Instant::now();
                    for (n, &i) in order.iter().enumerate() {
                        if current.load(Ordering::Relaxed) != id {
                            break;
                        }
                        path.push(listing.os_name(i));
                        match store.read(&path) {
                            Ok(Some(value)) => read.found.push((i, value)),
                            _ => read.untagged.push(i),
                        }
                        path.pop();
                        let last = n + 1 == order.len();
                        if last {
                            read.done = Some(id);
                        }
                        if last || read.untagged.len() >= BATCH_ITEMS || since.elapsed() >= BATCH_TIME {
                            send(Async::Tags(std::mem::replace(&mut read, TagRead::new(key))));
                            since = Instant::now();
                        }
                    }
                }
                TagJob::Items { key, items } => {
                    let mut read = TagRead::new(key);
                    for (i, path) in items {
                        match store.read(&path) {
                            Ok(Some(value)) => read.found.push((i, value)),
                            _ => read.untagged.push(i),
                        }
                    }
                    send(Async::Tags(read));
                }
            }
        }
    })
    .ok()?;
    Some(tx)
}
