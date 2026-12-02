//! The folder colors and place icons of the shown folder's subfolders, taken once per change of the colors (settings),
//! the places or the items.

use crate::places::Places;
use filemar_core::folder_colors::{FolderColors as ColorSettings, Rgb};
use filemar_fs::listing::ItemIx;
use filemar_platform::PlaceIcon;
use filemar_view::core::{IndexStamp, ListCore};
use std::collections::HashMap;

/// Folder colors of the shown folder's subfolders: the inherited color plus colors set on single subfolders; and
/// the subfolders that are places with their own icon (drives in This PC, Documents in the home folder).
#[derive(Default)]
pub(in crate::list) struct FolderColors {
    inherited: Option<Rgb>,
    items: HashMap<ItemIx, Rgb>,
    /// [`ColorSettings::version`] these colors were taken from.
    version: u64,
    places: HashMap<ItemIx, PlaceIcon>,
    /// The version of the shared places the places were taken from.
    places_version: u64,
    /// The items the colors and places are by (a reload renumbers them before the colors are taken again).
    stamp: IndexStamp,
}

impl FolderColors {
    /// The place `item` is (drive, user folder), which picks its icon.
    pub(in crate::list) fn place_of(&self, core: &ListCore, item: ItemIx) -> Option<PlaceIcon> {
        core.content().accepts(self.stamp).then(|| self.places.get(&item).copied()).flatten()
    }

    /// The color of `item`: its own, else the one the shown folder passes on.
    pub(in crate::list) fn color_of(&self, core: &ListCore, item: ItemIx) -> Option<Rgb> {
        let own = core.content().accepts(self.stamp).then(|| self.items.get(&item).copied()).flatten();
        own.or(self.inherited)
    }

    /// Whether the colors' or the places' version changed since the colors were taken.
    pub(in crate::list) fn outdated(&self, colors_version: u64, places_version: u64) -> bool {
        colors_version != self.version || places_version != self.places_version
    }

    /// Forgets the colors (keyed by items about to change).
    pub(in crate::list) fn clear(&mut self) {
        *self = FolderColors::default();
    }

    /// Takes the colors and places of the core's subfolders (none of them among search hits, which come from
    /// anywhere below).
    pub(in crate::list) fn take(
        &mut self,
        core: &ListCore,
        in_search: bool,
        colors: &ColorSettings,
        (places, places_version): (&Places, u64),
    ) {
        let stamp = core.content().index_stamp();
        *self = FolderColors { version: colors.version(), places_version, stamp, ..FolderColors::default() };
        if in_search {
            return;
        }
        let listing = core.listing();
        let here = places.children(core.folder());
        if !here.is_empty() {
            let case = filemar_platform::current().path_case();
            for i in listing.ixs() {
                let name = listing.os_name(i);
                if listing.item(i).is_dir()
                    && let Some((_, place)) = here.iter().find(|(n, _)| case.os_eq(n, name))
                {
                    self.places.insert(i, *place);
                }
            }
        }
        if colors.is_empty() {
            return;
        }
        self.inherited = colors.inherited(core.folder());
        let children = colors.children_of(core.folder());
        if children.is_empty() {
            return;
        }
        let case = colors.case();
        for i in listing.ixs() {
            if !listing.item(i).is_dir() {
                continue;
            }
            let key = case.key(listing.name(i));
            if let Some((_, color)) = children.iter().find(|(name, _)| *name == key) {
                self.items.insert(i, *color);
            }
        }
    }
}
