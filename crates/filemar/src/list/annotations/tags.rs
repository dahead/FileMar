//! Tags of the shown items (core `tags`): read on a worker after the folder is read (the shown order first), never
//! on the UI thread and never in the listing's hot path; the part `TagMasks` keeps them. A complete read of a folder
//! updates the tag index; tags found on files but missing in the tag list are added to it (gray). The dots painted
//! for an item's tags.

use super::tag_masks::{TagJob, TagRead};
use crate::list::FileList;
use crate::list::geom::v2;
use crate::list::text::Painter;
use crate::shared::Shared;
use crate::theme::metrics as m;
use crate::theme::rgb;
use filemar_core::tags::TagMask;
use filemar_fs::listing::{ItemIx, ItemVec};
use gpui::{Context, Rgba};
use std::path::PathBuf;

impl FileList {
    /// Tags are read in real folders and tag views (not in search results, archives, This PC or the trash).
    fn reads_tags(&self) -> bool {
        (!self.finding.in_search() && self.has_local_items()) || self.in_tag_view()
    }

    /// The folder was read completely: reads the tags of all its items.
    pub(in crate::list) fn read_all_tags(&mut self, cx: &Context<Self>) {
        self.annotations.tags_mut().reset_if_stale(self.core.content());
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
        let core = &self.core;
        self.annotations.tags_mut().send(job, || core.link().sender());
    }

    /// Takes a batch of read tags.
    pub(in crate::list) fn receive_tags(&mut self, read: TagRead, cx: &mut Context<Self>) {
        if !self.core.content().accepts(read.key()) {
            return;
        }
        let mut list = Shared::get(cx).settings().tags.clone().unwrap_or_default();
        let taken = self.annotations.tags_mut().take(read, self.core.content(), &mut list);
        if taken.missing {
            Shared::change_settings(cx, |s| {
                s.tags = Some(list);
            });
            cx.refresh_windows();
        }
        if taken.done {
            let tagged = self.annotations.tags().tagged(self.core.listing());
            self.sync_index(tagged, cx);
        }
        if taken.changed && taken.fresh && self.uses_tag_order() {
            self.resort();
        } else if taken.changed && self.finding.find().quick().tag.is_some() {
            self.rebuild_view();
        }
    }

    /// Tells the tag index which items of the shown folder carry tags.
    fn sync_index(&self, tagged: Vec<(String, String)>, cx: &gpui::App) {
        if self.reads_tags() && !self.in_tag_view() && self.browsing.error().is_none() {
            Shared::get(cx)
                .tag_index()
                .send(crate::tag_index::Msg::SyncFolder(self.core.folder().to_path_buf(), tagged));
        }
    }

    /// The list sorts or groups by tags.
    fn uses_tag_order(&self) -> bool {
        self.core.shown().sort().key == filemar_fs::listing::SortKey::Tags
            || self.grouping.by() == filemar_fs::listing::GroupBy::Tags
    }

    /// Follows a changed tag list (names, colors, order): masks and colors again.
    pub(in crate::list) fn sync_tag_list(&mut self, cx: &Context<Self>) {
        let shared = Shared::get(cx);
        let list = shared.settings().tags.as_deref().unwrap_or_default();
        let changed = self.annotations.tags_mut().sync_list(shared.settings_version(), list, |t| rgb(t.color));
        if changed == Some(true) && self.uses_tag_order() {
            self.resort();
        }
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

    /// Writes the names of the tags in `mask`, in tag list order, into `buf` ("Red, Work").
    pub(in crate::list) fn tag_names_into(&self, mask: TagMask, buf: &mut String) {
        self.annotations.tags().names_into(buf, mask);
    }

    /// Colors of the tag list positions.
    pub(in crate::list) fn tag_colors(&self) -> &[Rgba] {
        self.info().tag_colors()
    }

    /// Per item index: the tag masks (grouping by tags); empty when no item has tags.
    pub(in crate::list) fn tag_masks(&self) -> ItemVec<u64> {
        self.annotations.tags().masks(self.core.content())
    }

    /// Per item index: the sort ranks by tags ([`filemar_fs::listing::tag_rank`]).
    pub(in crate::list) fn tag_ranks(&self) -> ItemVec<u64> {
        self.tag_masks().into_iter().map(filemar_fs::listing::tag_rank).collect()
    }
}

/// Width of the dots of `mask` (at most [`MAX_DOTS`] dots; 0 without tags).
pub(in crate::list) fn dots_width(mask: TagMask) -> f32 {
    match mask.count_ones().min(MAX_DOTS) {
        0 => 0.0,
        n => m::TAG_DOT + (n - 1) as f32 * m::TAG_DOT_STEP,
    }
}

/// At most this many dots are drawn for an item (Finder: overlapping, the first tag on top).
const MAX_DOTS: u32 = 3;

/// Paints the dots of `mask` from `left`, centered on `cy`, each with a ring in `ring` (the background) that
/// separates the overlapping dots; returns their width.
pub(in crate::list) fn paint_dots(
    painter: &mut Painter,
    left: f32,
    cy: f32,
    mask: TagMask,
    colors: &[Rgba],
    ring: Rgba,
) -> f32 {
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
