//! The list's annotation parts and the routes of the changes that concern more than one of them.

use super::compare_marks::CompareMarks;
use super::compared::ComparedView;
use super::cut::CutMarks;
use super::facts::ItemFacts;
use super::folder_colors::FolderColors;
use super::notes::{AnnotationMsg, ReadNote};
use super::places::PlaceItems;
use super::summaries::Summaries;
use super::tag_masks::TagMasks;
use super::virtual_items::VirtualItems;
use crate::list::shaping::TagStage;
use crate::list::{Cleared, Lifecycle};
use crate::network::NetHandle;
use filemar_fs::listing::{ItemVec, Listing};
use filemar_fs::path::LocalPath;
use filemar_platform::Location;
use filemar_view::core::{Content, IndexStamp};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

/// The annotation parts of one list; no state of its own. The parts only the annotation modules reach are their
/// fields; the others have accessors for the rest of the list.
pub(in crate::list) struct Annotations {
    /// Calculated folder sizes and media facts.
    facts: ItemFacts,
    /// The clipboard's cut items in the shown folder.
    pub(super) cut: CutMarks,
    /// The marks of "Compare the two lists".
    compare: CompareMarks,
    /// The result a compare view shows and its checksums.
    compared: ComparedView,
    /// The place's labels, the unreachable drives and the cloud state.
    pub(super) places: PlaceItems,
    /// The trash's entries and the real paths of the views over many folders.
    virtual_items: VirtualItems,
    /// The items' tags.
    pub(super) tags: TagMasks,
    /// The last totals of the selection and the compare marks.
    pub(super) summaries: Summaries,
    /// The folder colors and place icons of the subfolders.
    colors: FolderColors,
}

/// What a folder in the cache keeps of the annotations; the rest is made again from the items.
#[derive(Default)]
pub(in crate::list) struct Stashed {
    /// A compare view's result and checksums (the loader finds the same result again on the re-read).
    compared: ComparedView,
    /// A tag or compare view's real paths by item index, kept with the listing they belong to.
    tagged: ItemVec<LocalPath>,
}

impl Stashed {
    /// Heap bytes it keeps (for the memory budget).
    pub(in crate::list) fn heap_bytes(&self) -> usize {
        let paths = self.tagged.capacity() * size_of::<PathBuf>();
        paths + self.tagged.iter().map(|p| p.as_os_str().len()).sum::<usize>()
    }
}

impl Annotations {
    pub(in crate::list) fn new(locations: Arc<OnceLock<Vec<Location>>>, net: NetHandle) -> Self {
        Annotations {
            facts: ItemFacts::default(),
            cut: CutMarks::default(),
            compare: CompareMarks::default(),
            compared: ComparedView::default(),
            places: PlaceItems::new(locations, net),
            virtual_items: VirtualItems::new(),
            tags: TagMasks::default(),
            summaries: Summaries::default(),
            colors: FolderColors::default(),
        }
    }

    pub(in crate::list) fn facts(&self) -> &ItemFacts {
        &self.facts
    }

    pub(in crate::list) fn facts_mut(&mut self) -> &mut ItemFacts {
        &mut self.facts
    }

    pub(in crate::list) fn cut(&self) -> &CutMarks {
        &self.cut
    }

    pub(in crate::list) fn compare(&self) -> &CompareMarks {
        &self.compare
    }

    /// What the window's bars read of them: the compare marks, chips and progress.
    pub(in crate::list) fn stamp(&self, h: &mut impl std::hash::Hasher) {
        std::hash::Hash::hash(&self.compare.version(), h);
    }

    pub(in crate::list) fn compare_mut(&mut self) -> &mut CompareMarks {
        &mut self.compare
    }

    pub(in crate::list) fn compared(&self) -> &ComparedView {
        &self.compared
    }

    pub(in crate::list) fn compared_mut(&mut self) -> &mut ComparedView {
        &mut self.compared
    }

    /// Takes what the read said about its items, once they are the ones shown.
    pub(in crate::list) fn take_note(&mut self, note: ReadNote) {
        match note {
            ReadNote::Trash(entries) => self.virtual_items.set_trash(entries),
            ReadNote::Tagged(paths) => self.virtual_items.set_paths(paths),
            ReadNote::Compared(result, shown) => self.compared.set(result, shown),
        }
    }

    /// Display names of the items of a virtual folder by item name (drive labels in This PC).
    pub(in crate::list) fn set_labels(&mut self, labels: Vec<(String, String)>) {
        self.places.set_labels(labels);
    }

    /// Takes a worker's result for the items of `content`.
    pub(in crate::list) fn receive(&mut self, msg: AnnotationMsg, content: &Content) {
        match msg {
            AnnotationMsg::Media(key, read) => {
                self.facts.set_media(key, content.index_stamp(), content.listing(), read);
            }
            AnnotationMsg::Checksum(run, i, value) => self.compared.set_checksum(run, i, value),
        }
    }

    pub(in crate::list) fn places(&self) -> &PlaceItems {
        &self.places
    }

    pub(in crate::list) fn virtual_items(&self) -> &VirtualItems {
        &self.virtual_items
    }

    pub(in crate::list) fn tags(&self) -> &TagMasks {
        &self.tags
    }

    /// The tag chip's stage of building the shown items, for the chip `tag` and items `stamp` names.
    pub(in crate::list) fn tag_stage(&self, tag: Option<&str>, stamp: IndexStamp) -> Option<TagStage<'_>> {
        let bit = match self.tags.position(tag?) {
            Some(pos) if pos < filemar_core::tags::MAX_SHOWN => 1u64 << pos,
            _ => 0,
        };
        Some(TagStage { bit, masks: &self.tags, stamp })
    }

    pub(in crate::list) fn colors(&self) -> &FolderColors {
        &self.colors
    }

    pub(in crate::list) fn colors_mut(&mut self) -> &mut FolderColors {
        &mut self.colors
    }

    /// A read replaced the items `old` by the content's: the calculated folder sizes go over to the same names.
    /// Returns whether there were any.
    pub(in crate::list) fn replaced(&mut self, old: &Listing, content: &mut Content) -> bool {
        self.facts.carry(old, content)
    }

    /// The folder goes into the cache: what is worth keeping goes with it.
    pub(in crate::list) fn stash(&mut self) -> Stashed {
        Stashed { compared: self.compared.take(), tagged: self.virtual_items.take_paths() }
    }

    /// A cached folder is shown again.
    pub(in crate::list) fn restore(&mut self, stashed: Stashed) {
        self.compared = stashed.compared;
        self.virtual_items.set_paths(stashed.tagged);
    }

    /// Resets the parts `ev` makes outdated.
    pub(in crate::list) fn on_lifecycle(&mut self, ev: Lifecycle) {
        match ev {
            Lifecycle::FolderLeft => {
                // Not stashed (still loading, an error): what the cache would have kept goes now.
                drop(self.stash());
                self.places.leave();
            }
            // Keyed by the indices of the old items.
            Lifecycle::ItemsCleared(Cleared::Read | Cleared::Search) => self.colors.clear(),
            Lifecycle::ItemsCleared(Cleared::Gone) => {}
            // Work on the items stops, the compare marks go.
            Lifecycle::Unloaded => {
                self.facts.stop_sizes();
                self.compare = CompareMarks::default();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ComparedView, Stashed};
    use filemar_fs::listing::ItemVec;
    use filemar_fs::path::LocalPath;
    use std::path::PathBuf;

    #[test]
    fn stashed_counts_the_paths_and_their_text() {
        let tagged = ItemVec::from_vec(vec![LocalPath::from_system("/a/b"), LocalPath::from_system("/cd")]);
        let slots = tagged.capacity() * size_of::<PathBuf>();
        let stashed = Stashed { compared: ComparedView::default(), tagged };
        assert_eq!(stashed.heap_bytes(), slots + 4 + 3);
    }

    #[test]
    fn stashed_without_paths_keeps_nothing() {
        assert_eq!(Stashed::default().heap_bytes(), 0);
    }
}
