//! The list's annotation parts and the routes of the changes that concern more than one of them.

use super::compare_marks::CompareMarks;
use super::compared::ComparedView;
use super::cut::CutMarks;
use super::facts::ItemFacts;
use super::favorite_marks::FavoriteMarks;
use super::folder_colors::FolderColors;
use super::item_source::ItemSource;
use super::notes::{AnnotationMsg, ReadNote};
use super::places::PlaceItems;
use super::summaries::Summaries;
use super::tag_sets::TagSets;
use crate::list::shaping::TagStage;
use crate::list::{Cleared, Lifecycle};
use crate::network::NetHandle;
use crate::places::SharedPlaces;
use filemar_core::folder_colors::FolderColors as ColorSettings;
use filemar_fs::listing::Listing;
use filemar_fs::tags::TagId;
use filemar_platform::Location;
use filemar_view::columns::Needs;
use filemar_view::core::{Content, IndexStamp, ListCore};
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
    /// The unreachable drives and the cloud state.
    pub(super) places: PlaceItems,
    /// Where the items lie: in the place, or at the paths the virtual places' read gave them.
    pub(super) source: ItemSource,
    /// The items' tags.
    pub(super) tags: TagSets,
    /// The last totals of the selection and the compare marks.
    pub(super) summaries: Summaries,
    /// The folder colors and place icons of the subfolders.
    colors: FolderColors,
    /// The favorites the items are told from.
    pub(super) favorites: FavoriteMarks,
}

/// What a folder in the cache keeps of the annotations; the rest is made again from the items.
#[derive(Default)]
pub(in crate::list) struct Stashed {
    /// A compare view's result and checksums (the loader finds the same result again on the re-read).
    compared: ComparedView,
    /// Where the items lie, kept with the listing it belongs to.
    source: ItemSource,
}

impl Stashed {
    /// Heap bytes it keeps (for the memory budget).
    pub(in crate::list) fn heap_bytes(&self) -> usize {
        self.source.heap_bytes()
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
            source: ItemSource::Place,
            tags: TagSets::default(),
            summaries: Summaries::default(),
            colors: FolderColors::default(),
            favorites: FavoriteMarks::default(),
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
            ReadNote::Trash(entries) => self.source = ItemSource::Trash(entries),
            ReadNote::Drives(drives) => self.source = ItemSource::Drives(drives),
            ReadNote::RealPaths(paths) => self.source = ItemSource::RealPaths(paths),
            ReadNote::Compared(result, shown) => self.compared.set(result, shown),
        }
    }

    /// Takes a worker's result for the items of `content`; returns the kind of facts that arrived.
    pub(in crate::list) fn receive(&mut self, msg: AnnotationMsg, content: &Content) -> Needs {
        match msg {
            AnnotationMsg::Media(key, read) => {
                self.facts.set_media(key, content.index_stamp(), content.listing(), read);
                Needs::MEDIA
            }
            AnnotationMsg::Checksum(run, i, value) => {
                self.compared.set_checksum(run, i, value);
                Needs::CHECKSUMS
            }
        }
    }

    pub(in crate::list) fn places(&self) -> &PlaceItems {
        &self.places
    }

    /// Where the items lie.
    pub(in crate::list) fn source(&self) -> &ItemSource {
        &self.source
    }

    pub(in crate::list) fn tags(&self) -> &TagSets {
        &self.tags
    }

    /// The tag chip's stage of building the shown items, for the chip `tag` and items `stamp` names.
    pub(in crate::list) fn tag_stage(&self, tag: Option<&TagId>, stamp: IndexStamp) -> Option<TagStage<'_>> {
        Some(TagStage { bit: self.tags.bit(tag?), sets: &self.tags, stamp })
    }

    pub(in crate::list) fn colors(&self) -> &FolderColors {
        &self.colors
    }

    pub(in crate::list) fn favorites(&self) -> &FavoriteMarks {
        &self.favorites
    }

    /// Takes the folder colors and place icons of the core's subfolders again (none among search hits:
    /// `in_search`), from the settings' `colors` and the shared `places`.
    pub(in crate::list) fn take_colors(
        &mut self,
        core: &ListCore,
        in_search: bool,
        colors: &ColorSettings,
        places: &SharedPlaces,
    ) {
        self.colors.take(core, &self.source, in_search, colors, places);
    }

    /// A read replaced the items `old` by the content's: the calculated folder sizes go over to the same names.
    /// Returns whether there were any.
    pub(in crate::list) fn replaced(&mut self, old: &Listing, core: &mut ListCore) -> bool {
        self.facts.carry(old, core)
    }

    /// The folder goes into the cache: what is worth keeping goes with it.
    pub(in crate::list) fn stash(&mut self) -> Stashed {
        Stashed { compared: self.compared.take(), source: std::mem::take(&mut self.source) }
    }

    /// A cached folder is shown again.
    pub(in crate::list) fn restore(&mut self, stashed: Stashed) {
        self.compared = stashed.compared;
        self.source = stashed.source;
    }

    /// Resets the parts `ev` makes outdated.
    pub(in crate::list) fn on_lifecycle(&mut self, ev: Lifecycle) {
        match ev {
            Lifecycle::FolderLeft => {
                // Not stashed (still loading, an error): what the cache would have kept goes now.
                drop(self.stash());
                self.places.leave();
            }
            // Keyed by the indices of the old items; the next read or the search hits say where the new ones lie.
            Lifecycle::ItemsCleared(Cleared::Read | Cleared::Search) => {
                self.colors.clear();
                self.source = ItemSource::Place;
            }
            Lifecycle::ItemsCleared(Cleared::Gone) => self.source = ItemSource::Place,
            // Work on the items stops, the compare marks go.
            Lifecycle::Unloaded => {
                self.facts.stop_sizes();
                self.compare = CompareMarks::default();
            }
        }
    }
}
