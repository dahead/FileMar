//! Tags of the shown items (core `tags`): read on a worker after the folder is read (the shown order first), never
//! on the UI thread and never in the listing's hot path; the part `TagSets` keeps them. A complete read of a folder
//! updates the tag index; tags found on files but missing in the tag list are added to it (gray). How many selected
//! items carry each tag (`SelectionTags`).

use super::tag_sets::{TagJob, TagRead};
use crate::app_state::settings_store::SettingsStore;
use crate::list::{Effects, FileList};
use crate::tag_index::TagIndexService;
use filemar_core::tags::ItemTags;
use filemar_fs::listing::{ItemIx, ItemVec};
use filemar_fs::path::{FileName, LocalPath, Place};
use filemar_fs::tags::{TagBit, TagSet};
use gpui::Context;
use std::path::PathBuf;

/// How many items are selected and how many of them carry each tag with a bit (as read so far).
#[derive(Clone, Debug, Default)]
pub(crate) struct SelectionTags {
    total: usize,
    /// By bit.
    carrying: Vec<usize>,
}

/// Whether the selected items carry a tag: the check mark of its menu entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TagCheck {
    None,
    Some,
    All,
}

impl SelectionTags {
    pub(crate) fn is_empty(&self) -> bool {
        self.total == 0
    }

    /// Whether the selected items carry the tag with `bit` (`None`: a tag without a bit, which no item shows).
    pub(crate) fn check(&self, bit: Option<TagBit>) -> TagCheck {
        match bit.and_then(|b| self.carrying.get(b.position())).copied().unwrap_or(0) {
            0 => TagCheck::None,
            n if n == self.total => TagCheck::All,
            _ => TagCheck::Some,
        }
    }
}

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
        let Some(folder) = self.core.place().and_then(Place::local_folder).cloned() else { return };
        let order = self.core.shown().order().to_vec();
        let job = self.annotations.tags().full_read(self.core.content(), folder, order);
        self.send_tag_job(job);
    }

    /// Reads the tags of `items` again (watcher changes, tagging).
    pub(in crate::list) fn read_item_tags(&mut self, items: impl IntoIterator<Item = ItemIx>) {
        if !self.reads_tags() {
            return;
        }
        // Tags are read only for items on this computer.
        let local = |i| Some((i, crate::archive::local_path(&self.item_path(i))?));
        let items: Vec<(ItemIx, LocalPath)> = items.into_iter().filter_map(local).collect();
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
    fn sync_index(&self, tagged: Vec<(FileName, ItemTags)>, cx: &gpui::App) {
        let folder = self.core.place().and_then(Place::local_folder);
        if let Some(folder) =
            folder.filter(|_| self.reads_tags() && !self.in_tag_view() && self.browsing.error().is_none())
        {
            TagIndexService::get(cx).send(crate::tag_index::Msg::SyncFolder(folder.clone(), tagged));
        }
    }

    /// The list sorts or groups by tags.
    pub(in crate::list) fn uses_tag_order(&self) -> bool {
        self.core.shown().sort().key == filemar_fs::listing::SortKey::Tags
            || self.grouping.by() == filemar_fs::listing::GroupBy::Tags
    }

    /// The tags of `item` read so far.
    pub(in crate::list) fn tag_set(&self, item: ItemIx) -> TagSet {
        self.info().tag_set(item)
    }

    /// How many items are selected and how many of them carry each tag (as read so far).
    pub(crate) fn selection_tags(&self) -> SelectionTags {
        let mut counts = SelectionTags { total: 0, carrying: vec![0; self.annotations.tags().colors().len()] };
        for i in self.core.sel().in_order(self.core.shown().view()) {
            counts.total += 1;
            for bit in self.tag_set(i).iter() {
                if let Some(c) = counts.carrying.get_mut(bit.position()) {
                    *c += 1;
                }
            }
        }
        counts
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

    /// Per item index: the tag sets (grouping by tags); empty when no item has tags.
    pub(in crate::list) fn tag_sets(&self) -> ItemVec<TagSet> {
        self.annotations.tags().sets(self.core.content())
    }

    /// Per item index: the sort ranks by tags ([`TagSet::rank`]).
    pub(in crate::list) fn tag_ranks(&self) -> ItemVec<u64> {
        self.tag_sets().into_iter().map(TagSet::rank).collect()
    }
}
