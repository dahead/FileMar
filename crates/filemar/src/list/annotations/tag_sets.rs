//! The tags of the shown items as the list keeps them (core `tags`): only tagged items (few in any folder), each with
//! its tags and their set of tag bits, kept for one index stamp; the tag list and its colors as of one settings
//! version; the worker that reads the tags, never on the UI thread.

use crate::list::receive::Async;
use filemar_core::tags::{ItemTags, TagDef, TagList};
use filemar_fs::listing::{ItemIx, ItemVec, Listing};
use filemar_fs::path::{FileName, LocalPath};
use filemar_fs::tags::{TagBit, TagId, TagName, TagSet};
use filemar_view::core::{Content, IndexStamp};
use gpui::Rgba;
use std::collections::HashMap;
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
    All { key: IndexStamp, id: u64, listing: Arc<Listing>, folder: LocalPath, order: Vec<ItemIx> },
    /// These items (watcher changes, tagging).
    Items { key: IndexStamp, items: Vec<(ItemIx, LocalPath)> },
}

/// A batch of read tags.
pub(in crate::list) struct TagRead {
    key: IndexStamp,
    /// Tagged items.
    found: Vec<(ItemIx, ItemTags)>,
    /// Items read without tags.
    untagged: Vec<ItemIx>,
    part: ReadPart,
}

/// Which job a batch of read tags belongs to.
#[derive(Clone, Copy)]
enum ReadPart {
    /// The full read `id`; `last`: this batch completes it.
    Full { id: u64, last: bool },
    /// A job reading single items.
    Items,
}

impl TagRead {
    fn new(key: IndexStamp, part: ReadPart) -> Self {
        TagRead { key, found: Vec::new(), untagged: Vec::new(), part }
    }

    /// The items this batch was read for.
    pub(super) fn key(&self) -> IndexStamp {
        self.key
    }
}

struct Tagged {
    set: TagSet,
    tags: ItemTags,
}

/// What taking a batch of read tags changed.
pub(super) struct Taken {
    /// The tag sets changed.
    pub(super) changed: bool,
    /// Tags were found that the tag list lacked: they are in `list` now.
    pub(super) missing: bool,
    /// The tags of every item are read, the batch completed the newest full read or changed items after it: the
    /// tag index is to hear of them.
    pub(super) complete: bool,
    /// The batch is not the last one of an outdated full read.
    pub(super) fresh: bool,
}

/// The tags of one list's items.
#[derive(Default)]
pub(in crate::list) struct TagSets {
    key: IndexStamp,
    values: HashMap<ItemIx, Tagged>,
    /// Settings version the sets, the list and the colors follow.
    settings_version: Option<u64>,
    list: TagList,
    /// The colors of the tags with a bit, by bit.
    colors: Vec<Rgba>,
    worker: Option<Sender<TagJob>>,
    /// Id of the newest full read.
    current: Arc<AtomicU64>,
    /// Id of the newest full read that completed for the items of `key`.
    completed: Option<u64>,
}

impl TagSets {
    /// The tags of `item` read so far (none for an item whose tags are not read yet); none while the tags were
    /// read for other items than `stamp` names (another folder, search results).
    pub(in crate::list) fn set_of(&self, item: ItemIx, stamp: IndexStamp) -> TagSet {
        if self.key != stamp { TagSet::EMPTY } else { self.values.get(&item).map_or(TagSet::EMPTY, |t| t.set) }
    }

    /// The colors of the tags with a bit, by bit.
    pub(in crate::list) fn colors(&self) -> &[Rgba] {
        &self.colors
    }

    /// The bit of `tag` in the tag list followed.
    pub(in crate::list) fn bit(&self, tag: &TagId) -> Option<TagBit> {
        self.list.bit(tag)
    }

    /// The name of the tag with bit `bit`.
    pub(in crate::list) fn name(&self, bit: TagBit) -> Option<&TagName> {
        self.list.at(bit).map(|d| &d.name)
    }

    /// Writes the names of the tags of `set`, in tag list order, into `buf` ("Red, Work").
    pub(in crate::list) fn names_into(&self, buf: &mut String, set: TagSet) {
        buf.clear();
        for name in set.iter().filter_map(|bit| self.name(bit)) {
            if !buf.is_empty() {
                buf.push_str(", ");
            }
            buf.push_str(name.as_str());
        }
    }

    /// The tags kept belong to other items than the content's: they go.
    pub(super) fn reset_if_stale(&mut self, content: &Content) {
        if !content.accepts(self.key) {
            self.key = content.index_stamp();
            self.values.clear();
            self.completed = None;
        }
    }

    /// A job reading every item of the content in `order`, the newest full read from now on.
    pub(super) fn full_read(&self, content: &Content, folder: LocalPath, order: Vec<ItemIx>) -> TagJob {
        let id = self.current.fetch_add(1, Ordering::Relaxed) + 1;
        TagJob::All { key: content.index_stamp(), id, listing: content.shared(), folder, order }
    }

    /// The content has no items to read: its (empty) full read counts as complete.
    pub(super) fn read_nothing(&mut self) {
        let id = self.current.fetch_add(1, Ordering::Relaxed) + 1;
        self.completed = Some(id);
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
    pub(super) fn take(&mut self, read: TagRead, content: &Content, list: &mut TagList) -> Taken {
        self.reset_if_stale(content);
        let changed = !read.found.is_empty() || (!self.values.is_empty() && !read.untagged.is_empty());
        if !self.values.is_empty() {
            for i in &read.untagged {
                self.values.remove(i);
            }
        }
        let mut missing = false;
        for (_, tags) in &read.found {
            missing |= list.add_missing(tags);
        }
        for (i, tags) in read.found {
            if !content.listing().contains(i) {
                continue;
            }
            self.values.insert(i, Tagged { set: list.set_of(&tags), tags });
        }
        let current = self.current.load(Ordering::Relaxed);
        let (complete, fresh) = match read.part {
            ReadPart::Full { id, last: true } => {
                let done = id == current;
                if done {
                    self.completed = Some(id);
                }
                (done, done)
            }
            ReadPart::Full { last: false, .. } => (false, true),
            // Items read again after the full read (watcher changes, tagging): the index learns of them, too.
            ReadPart::Items => (self.completed == Some(current), true),
        };
        Taken { changed, missing, complete, fresh }
    }

    /// The tagged items by name with their tags (for the tag index).
    pub(super) fn tagged(&self, listing: &Listing) -> Vec<(FileName, ItemTags)> {
        self.values.iter().filter_map(|(&i, t)| Some((FileName::new(listing.name(i))?, t.tags.clone()))).collect()
    }

    /// Follows the tag `list` of settings version `version` (names, colors, order); returns whether the colors,
    /// the names with a bit or the sets changed, `None` when the version was followed already.
    pub(super) fn sync_list(&mut self, version: u64, list: &TagList, color: impl Fn(&TagDef) -> Rgba) -> Option<bool> {
        if self.settings_version == Some(version) {
            return None;
        }
        self.settings_version = Some(version);
        let colors: Vec<Rgba> = list.shown().map(|(_, d)| color(d)).collect();
        let names = |l: &TagList| l.shown().map(|(_, d)| d.name.clone()).collect::<Vec<_>>();
        let mut changed = colors != self.colors || names(list) != names(&self.list);
        self.colors = colors;
        self.list = list.clone();
        for t in self.values.values_mut() {
            let set = list.set_of(&t.tags);
            changed |= set != t.set;
            t.set = set;
        }
        Some(changed)
    }

    /// Per item index of the content: the tag sets; empty when no item has tags.
    pub(super) fn sets(&self, content: &Content) -> ItemVec<TagSet> {
        if self.values.is_empty() || !content.accepts(self.key) {
            return ItemVec::new();
        }
        let mut sets = ItemVec::filled(content.listing().len(), TagSet::EMPTY);
        for (&i, t) in &self.values {
            if let Some(s) = sets.get_mut(i) {
                *s = t.set;
            }
        }
        sets
    }
}

fn start_worker(send: impl Fn(Async) + Send + 'static, current: Arc<AtomicU64>) -> Option<Sender<TagJob>> {
    let (tx, rx) = channel::<TagJob>();
    let store = filemar_platform::current().tags();
    filemar_ui_base::worker::service("tags", move || {
        for job in rx {
            match job {
                TagJob::All { key, id, listing, folder, order } => {
                    let part = ReadPart::Full { id, last: false };
                    let mut read = TagRead::new(key, part);
                    let mut since = Instant::now();
                    for (n, &i) in order.iter().enumerate() {
                        if current.load(Ordering::Relaxed) != id {
                            break;
                        }
                        match store.read(&folder.join(listing.os_name(i))) {
                            Ok(tags) if !tags.is_empty() => read.found.push((i, tags)),
                            _ => read.untagged.push(i),
                        }
                        let last = n + 1 == order.len();
                        if last {
                            read.part = ReadPart::Full { id, last: true };
                        }
                        if last || read.untagged.len() >= BATCH_ITEMS || since.elapsed() >= BATCH_TIME {
                            send(Async::Tags(std::mem::replace(&mut read, TagRead::new(key, part))));
                            since = Instant::now();
                        }
                    }
                }
                TagJob::Items { key, items } => {
                    let mut read = TagRead::new(key, ReadPart::Items);
                    for (i, path) in items {
                        match store.read(&path) {
                            Ok(tags) if !tags.is_empty() => read.found.push((i, tags)),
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
