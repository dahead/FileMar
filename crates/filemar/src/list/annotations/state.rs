//! The list's annotation parts and the routes of the changes that concern more than one of them.

use super::compare_marks::CompareMarks;
use super::compared::ComparedView;
use super::cut::CutMarks;
use super::facts::ItemFacts;
use super::folder_colors::FolderColors;
use super::places::PlaceItems;
use super::summaries::Summaries;
use super::tag_masks::TagMasks;
use super::virtual_items::VirtualItems;
use crate::list::{Cleared, Lifecycle};
use crate::network::NetHandle;
use filemar_fs::listing::Listing;
use filemar_platform::Location;
use filemar_view::core::Content;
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
    places: PlaceItems,
    /// The trash's entries and the real paths of the views over many folders.
    virtual_items: VirtualItems,
    /// The items' tags.
    pub(super) tags: TagMasks,
    /// The last totals of the selection and the compare marks.
    pub(super) summaries: Summaries,
    /// The folder colors and place icons of the subfolders.
    colors: FolderColors,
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

    pub(in crate::list) fn compare_mut(&mut self) -> &mut CompareMarks {
        &mut self.compare
    }

    pub(in crate::list) fn compared(&self) -> &ComparedView {
        &self.compared
    }

    pub(in crate::list) fn compared_mut(&mut self) -> &mut ComparedView {
        &mut self.compared
    }

    pub(in crate::list) fn places(&self) -> &PlaceItems {
        &self.places
    }

    pub(in crate::list) fn places_mut(&mut self) -> &mut PlaceItems {
        &mut self.places
    }

    pub(in crate::list) fn virtual_items(&self) -> &VirtualItems {
        &self.virtual_items
    }

    pub(in crate::list) fn virtual_items_mut(&mut self) -> &mut VirtualItems {
        &mut self.virtual_items
    }

    pub(in crate::list) fn tags(&self) -> &TagMasks {
        &self.tags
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

    /// Resets the parts `ev` makes outdated.
    pub(in crate::list) fn on_lifecycle(&mut self, ev: Lifecycle) {
        match ev {
            Lifecycle::FolderLeft => {
                // Not stashed (still loading, an error): the result and the paths go now.
                drop(self.compared.take());
                drop(self.virtual_items.take_paths());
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
