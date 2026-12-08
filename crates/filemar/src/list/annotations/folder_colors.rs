//! The folder colors and place icons of the shown folder's subfolders, taken once per change of the colors (settings),
//! the places or the items.

use super::item_source::{ItemSource, SourceItem};
use crate::places::{PlacesVersion, SharedPlaces};
use filemar_core::folder_colors::{FolderColors as ColorSettings, Rgb};
use filemar_fs::listing::ItemIx;
use filemar_fs::path::Place;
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
    places_version: PlacesVersion,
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
    pub(in crate::list) fn outdated(&self, colors_version: u64, places_version: PlacesVersion) -> bool {
        colors_version != self.version || places_version != self.places_version
    }

    /// Forgets the colors (keyed by items about to change).
    pub(in crate::list) fn clear(&mut self) {
        *self = FolderColors::default();
    }

    /// Takes the colors and places of the core's subfolders (none of them among search hits, which come from
    /// anywhere below); `source`: where the items lie (This PC's drives).
    pub(in crate::list) fn take(
        &mut self,
        core: &ListCore,
        source: &ItemSource,
        in_search: bool,
        colors: &ColorSettings,
        shared: &SharedPlaces,
    ) {
        let (places, places_version) = (&shared.places, shared.version);
        let stamp = core.content().index_stamp();
        *self = FolderColors { version: colors.version(), places_version, stamp, ..FolderColors::default() };
        if in_search {
            return;
        }
        let listing = core.listing();
        match core.place() {
            Some(Place::ThisPc) => {
                for i in listing.ixs() {
                    if let SourceItem::Drive(drive) = source.item(i)
                        && let Some(icon) = places.drive(&drive.root)
                    {
                        self.places.insert(i, icon);
                    }
                }
            }
            Some(Place::Folder(folder)) => {
                let here = places.subfolders(folder);
                let case = filemar_platform::current().path_case();
                for i in listing.ixs().filter(|&i| !here.is_empty() && listing.item(i).is_dir()) {
                    let name = listing.os_name(i);
                    if let Some((_, icon)) = here.iter().find(|(n, _)| case.os_eq(n, name)) {
                        self.places.insert(i, *icon);
                    }
                }
            }
            _ => {}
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
            let name = listing.name(i);
            if let Some(child) = children.iter().find(|c| c.is_named(name, case)) {
                self.items.insert(i, child.color);
            }
        }
    }
}
