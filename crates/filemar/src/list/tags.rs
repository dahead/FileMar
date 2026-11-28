//! Tags of the shown items (core `tags`): read on a worker after the folder is read (the shown order first), never
//! on the UI thread and never in the listing's hot path. Only tagged items are kept (few in any folder): their
//! stored value and a mask of their tags by tag list position, which the dots, the Tags column, sorting and grouping
//! use. A complete read of a folder updates the tag index; tags found on files but missing in the tag list are
//! added to it (gray).

use super::FileList;
use super::content::IndexStamp;
use super::geom::v2;
use super::receive::Async;
use super::text::Painter;
use crate::shared::Shared;
use crate::theme::metrics as m;
use crate::widgets::controls::rgb;
use filemar_core::listing::Listing;
use filemar_core::listing::{ItemIx, ItemVec};
use filemar_core::tags::{self, TagMask};
use gpui::{BorrowAppContext as _, Context, Rgba};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

/// Results go to the UI after this many items, or at least this often.
const BATCH_ITEMS: usize = 2048;
const BATCH_TIME: Duration = Duration::from_millis(80);

enum Job {
    /// Every item of the folder, in `order` (sorted: the top rows first). The worker drops it once `id` is not the
    /// newest full read any more.
    All { key: IndexStamp, id: u64, listing: Arc<Listing>, folder: PathBuf, order: Vec<ItemIx> },
    /// These items (watcher changes, tagging).
    Items { key: IndexStamp, items: Vec<(ItemIx, PathBuf)> },
}

/// A batch of read tags.
pub(super) struct TagRead {
    key: IndexStamp,
    /// Tagged items (item, stored value).
    found: Vec<(ItemIx, String)>,
    /// Items read without tags.
    untagged: Vec<ItemIx>,
    /// The full read with this id is complete.
    done: Option<u64>,
}

struct Tagged {
    mask: TagMask,
    value: Box<str>,
}

impl ItemTags {
    /// The tags of `item` as bits by tag list position (0: none or not read yet); none while the tags were read
    /// for other items than `stamp` names (another folder, search results).
    pub(super) fn mask_of(&self, item: ItemIx, stamp: IndexStamp) -> TagMask {
        if self.values.is_empty() || self.key != stamp { 0 } else { self.values.get(&item).map_or(0, |t| t.mask) }
    }

    /// Colors of the tag list positions.
    pub(super) fn colors(&self) -> &[Rgba] {
        &self.colors
    }
}

#[derive(Default)]
pub(super) struct ItemTags {
    key: IndexStamp,
    values: HashMap<ItemIx, Tagged>,
    /// Settings version the masks and colors follow.
    settings_version: Option<u64>,
    /// Color and name of each tag list position.
    colors: Vec<Rgba>,
    names: Vec<String>,
    worker: Option<Sender<Job>>,
    /// Id of the newest full read.
    current: Arc<AtomicU64>,
    /// Bumped with every change of the tags.
    pub(super) version: u64,
}

impl FileList {
    /// Tags are read in real folders and tag views (not in search results, archives, This PC or the trash).
    fn reads_tags(&self) -> bool {
        (self.search.is_none() && self.has_local_items()) || self.in_tag_view()
    }

    /// The folder was read completely: reads the tags of all its items.
    pub(super) fn read_all_tags(&mut self, cx: &Context<Self>) {
        self.reset_tags_if_stale();
        if !self.reads_tags() || self.core.listing.is_empty() {
            self.sync_index(Vec::new(), cx);
            return;
        }
        if self.in_tag_view() {
            // Items of many folders: read one by one by their real paths.
            self.read_item_tags(self.all_tagged_items());
            return;
        }
        let id = self.tags.current.fetch_add(1, Ordering::Relaxed) + 1;
        let job = Job::All {
            key: self.core.index_stamp(),
            id,
            listing: self.core.listing.clone(),
            folder: self.core.folder().to_path_buf(),
            order: self.order.clone(),
        };
        self.send_tag_job(job);
    }

    /// Reads the tags of `items` again (watcher changes, tagging).
    pub(super) fn read_item_tags(&mut self, items: impl IntoIterator<Item = ItemIx>) {
        if !self.reads_tags() {
            return;
        }
        let items: Vec<(ItemIx, PathBuf)> = items.into_iter().map(|i| (i, self.item_path(i))).collect();
        if !items.is_empty() {
            self.send_tag_job(Job::Items { key: self.core.index_stamp(), items });
        }
    }

    fn send_tag_job(&mut self, mut job: Job) {
        if let Some(worker) = &self.tags.worker {
            match worker.send(job) {
                Ok(()) => return,
                Err(e) => job = e.0,
            }
        }
        self.tags.worker = self.start_tag_worker();
        if let Some(worker) = &self.tags.worker {
            let _ = worker.send(job);
        }
    }

    fn start_tag_worker(&self) -> Option<Sender<Job>> {
        let (tx, rx) = channel::<Job>();
        let send = self.sender();
        let store = filemar_platform::current().tags();
        let current = self.tags.current.clone();
        std::thread::Builder::new()
            .name("tags".into())
            .spawn(move || {
                for job in rx {
                    match job {
                        Job::All { key, id, listing, folder, order } => {
                            let mut path = folder;
                            let mut read = TagRead { key, found: Vec::new(), untagged: Vec::new(), done: None };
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
                                    let next = TagRead { key, found: Vec::new(), untagged: Vec::new(), done: None };
                                    send(Async::Tags(std::mem::replace(&mut read, next)));
                                    since = Instant::now();
                                }
                            }
                        }
                        Job::Items { key, items } => {
                            let mut read = TagRead { key, found: Vec::new(), untagged: Vec::new(), done: None };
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

    fn reset_tags_if_stale(&mut self) {
        if !self.core.accepts(self.tags.key) {
            self.tags.key = self.core.index_stamp();
            self.tags.values.clear();
            self.tags.version += 1;
        }
    }

    /// Takes a batch of read tags.
    pub(super) fn receive_tags(&mut self, read: TagRead, cx: &mut Context<Self>) {
        if !self.core.accepts(read.key) {
            return;
        }
        self.reset_tags_if_stale();
        let changed = !read.found.is_empty() || (!self.tags.values.is_empty() && !read.untagged.is_empty());
        if !self.tags.values.is_empty() {
            for i in &read.untagged {
                self.tags.values.remove(i);
            }
        }
        let mut list = Shared::get(cx).settings.tags.clone().unwrap_or_default();
        let mut missing = false;
        for (_, value) in &read.found {
            missing |= tags::add_missing(&mut list, value);
        }
        for (i, value) in read.found {
            if !self.core.listing.contains(i) {
                continue;
            }
            let mask = tags::mask(&list, &value);
            self.tags.values.insert(i, Tagged { mask, value: value.into() });
        }
        if missing {
            cx.update_global::<Shared, _>(|s, cx| {
                s.settings.tags = Some(list);
                s.save_settings(cx);
            });
            cx.refresh_windows();
        }
        if changed {
            self.tags.version += 1;
        }
        let done = read.done.is_some_and(|id| id == self.tags.current.load(Ordering::Relaxed));
        if done {
            let tagged =
                self.tags.values.iter().map(|(&i, t)| (self.core.listing.name(i).to_owned(), t.value.to_string()));
            self.sync_index(tagged.collect(), cx);
        }
        if changed && (done || read.done.is_none()) && self.uses_tag_order() {
            self.resort();
        } else if changed && self.find.quick.tag.is_some() {
            self.rebuild_view();
        }
    }

    /// Tells the tag index which items of the shown folder carry tags.
    fn sync_index(&self, tagged: Vec<(String, String)>, cx: &gpui::App) {
        if self.reads_tags() && !self.in_tag_view() && self.error.is_none() {
            Shared::get(cx).tag_index.send(crate::tag_index::Msg::SyncFolder(self.core.folder().to_path_buf(), tagged));
        }
    }

    /// The list sorts or groups by tags.
    fn uses_tag_order(&self) -> bool {
        self.core.sort.key == filemar_core::listing::sort::SortKey::Tags
            || self.group_by == filemar_core::listing::group::GroupBy::Tags
    }

    /// Follows a changed tag list (names, colors, order): masks and colors again.
    pub(super) fn sync_tag_list(&mut self, cx: &Context<Self>) {
        let shared = Shared::get(cx);
        if self.tags.settings_version == Some(shared.settings_version) {
            return;
        }
        self.tags.settings_version = Some(shared.settings_version);
        let list = shared.settings.tags.as_deref().unwrap_or_default();
        let colors: Vec<Rgba> = list.iter().take(tags::MAX_SHOWN).map(|t| rgb(t.color)).collect();
        let names = list.iter().take(tags::MAX_SHOWN).map(|t| &t.name);
        let mut changed = colors != self.tags.colors || !names.clone().eq(self.tags.names.iter());
        self.tags.colors = colors;
        self.tags.names = names.cloned().collect();
        for t in self.tags.values.values_mut() {
            let mask = tags::mask(list, &t.value);
            changed |= mask != t.mask;
            t.mask = mask;
        }
        if changed {
            self.tags.version += 1;
            if self.uses_tag_order() {
                self.resort();
            }
        }
    }

    /// The tags of `item` as bits by tag list position (0: none or not read yet).
    pub(super) fn tag_mask(&self, item: ItemIx) -> TagMask {
        self.info().tag_mask(item)
    }

    /// How many items are selected and, per tag list position, how many of them carry that tag (as read so far).
    pub fn selection_tag_counts(&self) -> (usize, Vec<usize>) {
        let mut counts = vec![0; self.tags.colors.len()];
        let mut total = 0;
        for i in self.core.sel.in_order(self.core.view()) {
            total += 1;
            let mut rest = self.tag_mask(i);
            while rest != 0 {
                if let Some(c) = counts.get_mut(rest.trailing_zeros() as usize) {
                    *c += 1;
                }
                rest &= rest - 1;
            }
        }
        (total, counts)
    }

    /// filemar wrote the tags of `paths`: the items among them shown here are read again.
    pub fn tags_written(&mut self, paths: &[PathBuf]) {
        if self.in_tag_view() {
            self.read_item_tags(self.all_tagged_items());
            return;
        }
        let case = filemar_platform::current().path_case();
        let folder = case.path_key(self.core.folder());
        let mut items = Vec::new();
        for path in paths {
            let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else { continue };
            if case.path_key(parent) == folder
                && let Some(i) = self.core.names.lookup(&self.core.listing, name)
            {
                items.push(i);
            }
        }
        self.read_item_tags(items);
    }

    /// The list position of the tag `name`.
    pub(super) fn tag_position(&self, name: &str) -> Option<usize> {
        self.tags.names.iter().position(|n| n == name)
    }

    /// Name of the tag at list position `pos`.
    pub(super) fn tag_name(&self, pos: usize) -> &str {
        self.tags.names.get(pos).map_or("", String::as_str)
    }

    /// Writes the names of the tags in `mask`, in tag list order, into `buf` ("Red, Work").
    pub(super) fn tag_names_into_buf(&mut self, mask: TagMask) {
        self.buf.clear();
        let mut rest = mask;
        while rest != 0 {
            let pos = rest.trailing_zeros() as usize;
            rest &= rest - 1;
            if !self.buf.is_empty() {
                self.buf.push_str(", ");
            }
            self.buf.push_str(self.tags.names.get(pos).map_or("", String::as_str));
        }
    }

    /// Colors of the tag list positions.
    pub(super) fn tag_colors(&self) -> &[Rgba] {
        self.info().tag_colors()
    }

    /// Per item index: the tag masks (grouping by tags); empty when no item has tags.
    pub(super) fn tag_masks(&self) -> ItemVec<u64> {
        if self.tags.values.is_empty() || !self.core.accepts(self.tags.key) {
            return ItemVec::new();
        }
        let mut masks = ItemVec::filled(self.core.listing.len(), 0);
        for (&i, t) in &self.tags.values {
            if let Some(m) = masks.get_mut(i) {
                *m = t.mask;
            }
        }
        masks
    }

    /// Per item index: the sort ranks by tags ([`filemar_core::listing::sort::tag_rank`]).
    pub(super) fn tag_ranks(&self) -> ItemVec<u64> {
        self.tag_masks().into_iter().map(filemar_core::listing::sort::tag_rank).collect()
    }
}

/// Width of the dots of `mask` (at most [`MAX_DOTS`] dots; 0 without tags).
pub(super) fn dots_width(mask: TagMask) -> f32 {
    match mask.count_ones().min(MAX_DOTS) {
        0 => 0.0,
        n => m::TAG_DOT + (n - 1) as f32 * m::TAG_DOT_STEP,
    }
}

/// At most this many dots are drawn for an item (Finder: overlapping, the first tag on top).
const MAX_DOTS: u32 = 3;

/// Paints the dots of `mask` from `left`, centered on `cy`, each with a ring in `ring` (the background) that
/// separates the overlapping dots; returns their width.
pub(super) fn paint_dots(painter: &mut Painter, left: f32, cy: f32, mask: TagMask, colors: &[Rgba], ring: Rgba) -> f32 {
    let mut shown = [0usize; MAX_DOTS as usize];
    let mut n = 0;
    let mut rest = mask;
    while rest != 0 && n < shown.len() {
        shown[n] = rest.trailing_zeros() as usize;
        rest &= rest - 1;
        n += 1;
    }
    let r = m::TAG_DOT / 2.0;
    for k in (0..n).rev() {
        let Some(&color) = colors.get(shown[k]) else { continue };
        let c = v2(left + r + k as f32 * m::TAG_DOT_STEP, cy);
        painter.circle_filled(c, r + 1.0, ring);
        painter.circle_filled(c, r, color);
    }
    dots_width(mask)
}
