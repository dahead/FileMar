//! Tags of the shown items (core `tags`): read on a worker after the folder is read (the shown order first), never
//! on the UI thread and never in the listing's hot path; the part `TagMasks` keeps them. A complete read of a folder
//! updates the tag index; tags found on files but missing in the tag list are added to it (gray). The dots painted
//! for an item's tags.

use super::tag_masks::{TagJob, TagRead};
use crate::app_state::settings_store::SettingsStore;
use crate::list::{Effects, FileList};
use crate::tag_index::TagIndexService;
use filemar_core::tags::TagMask;
use filemar_fs::listing::{ItemIx, ItemVec};
use filemar_fs::path::Place;
use filemar_fs::tags::TagSet;
use gpui::Context;
use std::path::PathBuf;

impl FileList {
    /// Tags are read in real folders and tag views (not in search results, archives, This PC or the trash).
    fn reads_tags(&self) -> bool {
        (!self.finding.in_search() && self.core.place().is_some_and(Place::items_local)) || self.in_tag_view()
    }

    /// The folder was read completely: reads the tags of all its items.
    pub(in crate::list) fn read_all_tags(&mut self, cx: &Context<Self>) {
        self.annotations.tags.reset_if_stale(self.core.content());
        if !self.reads_tags() || self.core.listing().is_empty() {
            self.sync_index(Vec::new(), cx);
            return;
        }
        if self.in_tag_view() {
            // Items of many folders: read one by one by their real paths.
            self.read_item_tags(self.all_tagged_items());
            return;
        }
        let order = self.core.shown().order().to_vec();
        let job = self.annotations.tags().full_read(self.core.content(), self.core.folder().to_path_buf(), order);
        self.send_tag_job(job);
    }

    /// Reads the tags of `items` again (watcher changes, tagging).
    pub(in crate::list) fn read_item_tags(&mut self, items: impl IntoIterator<Item = ItemIx>) {
        if !self.reads_tags() {
            return;
        }
        let items: Vec<(ItemIx, PathBuf)> = items.into_iter().map(|i| (i, self.item_path(i))).collect();
        if !items.is_empty() {
            self.send_tag_job(TagJob::Items { key: self.core.content().index_stamp(), items });
        }
    }

    fn send_tag_job(&mut self, job: TagJob) {
        let link = &self.link;
        self.annotations.tags.send(job, || link.sender());
    }

    /// Takes a batch of read tags.
    pub(in crate::list) fn receive_tags(&mut self, read: TagRead, cx: &mut Context<Self>) {
        if !self.core.content().accepts(read.key()) {
            return;
        }
        let mut list = SettingsStore::read(cx).list.tags.clone().unwrap_or_default();
        let taken = self.annotations.tags.take(read, self.core.content(), &mut list);
        if taken.missing {
            SettingsStore::change(cx, |s| {
                s.list.tags = Some(list);
            });
            cx.refresh_windows();
        }
        if taken.done {
            let tagged = self.annotations.tags().tagged(self.core.listing());
            self.sync_index(tagged, cx);
        }
        let fx = if !taken.changed {
            Effects::NONE
        } else if taken.fresh && self.uses_tag_order() {
            Effects::RESORT
        } else {
            Effects::when(self.finding.find().quick().tag.is_some(), Effects::REBUILD)
        };
        self.reshape(fx);
    }

    /// Tells the tag index which items of the shown folder carry tags.
    fn sync_index(&self, tagged: Vec<(String, String)>, cx: &gpui::App) {
        if self.reads_tags() && !self.in_tag_view() && self.browsing.error().is_none() {
            TagIndexService::get(cx).send(crate::tag_index::Msg::SyncFolder(self.core.folder().to_path_buf(), tagged));
        }
    }

    /// The list sorts or groups by tags.
    pub(in crate::list) fn uses_tag_order(&self) -> bool {
        self.core.shown().sort().key == filemar_fs::listing::SortKey::Tags
            || self.grouping.by() == filemar_fs::listing::GroupBy::Tags
    }

    /// The tags of `item` as bits by tag list position (0: none or not read yet).
    pub(in crate::list) fn tag_mask(&self, item: ItemIx) -> TagMask {
        self.info().tag_mask(item)
    }

    /// How many items are selected and, per tag list position, how many of them carry that tag (as read so far).
    pub(crate) fn selection_tag_counts(&self) -> (usize, Vec<usize>) {
        let mut counts = vec![0; self.annotations.tags().colors().len()];
        let mut total = 0;
        for i in self.core.sel().in_order(self.core.shown().view()) {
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
    pub(crate) fn tags_written(&mut self, paths: &[PathBuf]) {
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
                && let Some(i) = self.core.content_mut().lookup(name)
            {
                items.push(i);
            }
        }
        self.read_item_tags(items);
    }

    /// Per item index: the tag masks (grouping by tags); empty when no item has tags.
    pub(in crate::list) fn tag_masks(&self) -> ItemVec<u64> {
        self.annotations.tags().masks(self.core.content())
    }

    /// Per item index: the sort ranks by tags ([`TagSet::rank`]).
    pub(in crate::list) fn tag_ranks(&self) -> ItemVec<u64> {
        self.tag_masks().into_iter().map(|mask| TagSet::from_bits(mask).rank()).collect()
    }
}
